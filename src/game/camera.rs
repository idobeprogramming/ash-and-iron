//! 3D orbital Souls-like camera with spring-arm wall anti-clipping, Lock-On framing,
//! screen-shake, Spike Tomb ritual close-up, and 1st-person toggle.

use crate::game::world3d::World3D;
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CameraMode {
    #[default]
    ThirdPerson,
    FirstPerson,
}

impl CameraMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ThirdPerson => "ThirdPerson",
            Self::FirstPerson => "FirstPerson",
        }
    }

    pub fn toggle(self) -> Self {
        match self {
            Self::ThirdPerson => Self::FirstPerson,
            Self::FirstPerson => Self::ThirdPerson,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Camera3D {
    pub mode: CameraMode,
    pub yaw: f32,
    pub pitch: f32,
    pub nominal_dist: f32,
    pub clamped_dist: f32,
    pub fov_y_rad: f32,
    pub pos: Vec3,
    pub target: Vec3,
    pub shake_intensity: f32,
    pub shake_timer: f32,
}

impl Default for Camera3D {
    fn default() -> Self {
        Self {
            mode: CameraMode::ThirdPerson,
            yaw: 0.0,
            pitch: 0.22,
            nominal_dist: 3.8,
            clamped_dist: 3.8,
            fov_y_rad: 62.0_f32.to_radians(),
            pos: Vec3::new(0.0, 2.2, -3.8),
            target: Vec3::new(0.0, 1.3, 0.0),
            shake_intensity: 0.0,
            shake_timer: 0.0,
        }
    }
}

impl Camera3D {
    pub fn add_shake(&mut self, intensity: f32, duration: f32) {
        if intensity >= self.shake_intensity || self.shake_timer <= 0.0 {
            self.shake_intensity = intensity.clamp(0.0, 0.65);
            self.shake_timer = duration.max(self.shake_timer);
        }
    }

    /// Horizontal forward vector on the XZ plane aligned with camera yaw.
    #[inline]
    pub fn forward_xz(&self) -> Vec3 {
        Vec3::new(self.yaw.sin(), 0.0, self.yaw.cos()).normalize_or_zero()
    }

    /// Horizontal right vector on the XZ plane aligned with camera yaw.
    #[inline]
    pub fn right_xz(&self) -> Vec3 {
        // Right of forward (sin, 0, cos) in right-handed Y-up is (-cos, 0, sin) or (cos, 0, -sin):
        // Forward x Up = (sin, 0, cos) x (0, 1, 0) = (-cos, 0, sin)
        Vec3::new(-self.yaw.cos(), 0.0, self.yaw.sin()).normalize_or_zero()
    }

    pub fn update(
        &mut self,
        dt: f32,
        look_input: Vec2,
        player_pos: Vec3,
        lock_target_pos: Option<Vec3>,
        world: &World3D,
        unlocked_shortcuts: &[bool],
        time: f32,
    ) {
        if self.shake_timer > 0.0 {
            self.shake_timer = (self.shake_timer - dt).max(0.0);
            if self.shake_timer <= 0.0 {
                self.shake_intensity = 0.0;
            }
        }

        if let Some(target_pos) = lock_target_pos {
            // Smoothly orient yaw & pitch toward locked enemy
            let to_enemy = (target_pos + Vec3::new(0.0, 1.15, 0.0))
                - (player_pos + Vec3::new(0.0, 1.35, 0.0));
            let horiz = Vec2::new(to_enemy.x, to_enemy.z).length().max(0.01);
            let desired_yaw = to_enemy.x.atan2(to_enemy.z);
            let desired_pitch = (-to_enemy.y / horiz).atan().clamp(-0.65, 0.75) + 0.14;
            let diff = wrap_angle(desired_yaw - self.yaw);
            self.yaw = wrap_angle(self.yaw + diff * (dt * 10.0).min(1.0));
            self.pitch += (desired_pitch - self.pitch) * (dt * 8.0).min(1.0);
        } else {
            // Free orbital look from right stick / arrow keys
            let yaw_speed = 2.6;
            let pitch_speed = 1.9;
            self.yaw = wrap_angle(self.yaw - look_input.x * yaw_speed * dt);
            self.pitch = (self.pitch - look_input.y * pitch_speed * dt).clamp(-1.25, 1.25);
        }

        let pivot = player_pos + Vec3::new(0.0, 1.55, 0.0);
        let look_dir = Vec3::new(
            self.yaw.sin() * self.pitch.cos(),
            -self.pitch.sin(),
            self.yaw.cos() * self.pitch.cos(),
        )
        .normalize_or_zero();

        match self.mode {
            CameraMode::FirstPerson => {
                self.clamped_dist = 0.0;
                self.pos = player_pos + Vec3::new(0.0, 1.62, 0.0) + look_dir * 0.14;
                self.target = self.pos + look_dir * 6.0;
            }
            CameraMode::ThirdPerson => {
                // Camera sits behind pivot along -look_dir
                let back_dir = (-look_dir).normalize_or_zero();
                let mut dist = self.nominal_dist;
                if let Some(hit_t) =
                    world.raycast_walls(pivot, back_dir, self.nominal_dist, unlocked_shortcuts)
                {
                    dist = (hit_t - 0.35).clamp(0.75, self.nominal_dist);
                }
                self.clamped_dist = dist;
                self.pos = pivot + back_dir * dist + Vec3::new(0.0, 0.32, 0.0);
                // Ground & water anti-clipping: keep camera safely above walkable ground and water
                if let Some((gy, _)) =
                    world.sample_ground(self.pos.x, player_pos.y, self.pos.z, unlocked_shortcuts)
                {
                    if self.pos.y < gy + 0.45 {
                        self.pos.y = gy + 0.45;
                    }
                }
                if let Some(wy) = world.water_height_at(self.pos) {
                    if self.pos.y < wy + 0.35 {
                        self.pos.y = wy + 0.35;
                    }
                }
                self.target = if let Some(lt) = lock_target_pos {
                    pivot.lerp(lt + Vec3::new(0.0, 1.1, 0.0), 0.45)
                } else {
                    pivot + look_dir * 3.5
                };
            }
        }

        // Apply decaying 3D screen-shake offset
        if self.shake_intensity > 0.001 && self.shake_timer > 0.0 {
            let amp = self.shake_intensity * (self.shake_timer / 0.35).clamp(0.2, 1.0);
            let offset = Vec3::new(
                (time * 67.0).sin() * amp,
                (time * 83.0).cos() * amp * 0.85,
                (time * 53.0).sin() * amp * 0.6,
            );
            self.pos += offset;
            self.target += offset * 0.4;
        }
    }

    /// Dramatic close-up framing during the Iron Spike Tomb lid-slamming ritual.
    pub fn update_tomb_ritual(&mut self, tomb_pos: Vec3, tomb_yaw: f32, anim_t: f32, time: f32) {
        let forward = Vec3::new(tomb_yaw.sin(), 0.0, tomb_yaw.cos());
        let right = Vec3::new(tomb_yaw.cos(), 0.0, -tomb_yaw.sin());
        let angle_shift = (anim_t * 0.4).clamp(0.0, 0.4);
        let cam_offset = forward * (3.1 - angle_shift) + right * 1.45 + Vec3::new(0.0, 2.05, 0.0);
        self.pos = tomb_pos + cam_offset;
        self.target = tomb_pos + Vec3::new(0.0, 0.85, 0.0);
        if self.shake_intensity > 0.001 && self.shake_timer > 0.0 {
            let amp = self.shake_intensity;
            self.pos += Vec3::new(
                (time * 79.0).sin() * amp,
                (time * 97.0).cos() * amp,
                0.0,
            );
        }
    }

    /// Slow sweeping orbiting camera showcasing the Pantheon of the Reflecting Pool on the Title Screen.
    pub fn update_title_orbit(&mut self, time: f32) {
        let angle = time * 0.22;
        let radius = 12.2;
        let center = Vec3::new(0.0, 29.8, 1.0);
        self.pos = center + Vec3::new(angle.sin() * radius, 3.2, angle.cos() * radius);
        self.target = center;
    }
}

#[inline]
pub fn wrap_angle(mut a: f32) -> f32 {
    while a > std::f32::consts::PI {
        a -= std::f32::consts::TAU;
    }
    while a < -std::f32::consts::PI {
        a += std::f32::consts::TAU;
    }
    a
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_arm_clamps_distance_near_wall() {
        let world = World3D::build();
        let mut cam = Camera3D::default();
        // Stand right in front of the Pantheon South wall at z = -23.0 facing +Z
        cam.yaw = 0.0;
        cam.pitch = 0.05;
        cam.update(
            0.016,
            Vec2::ZERO,
            Vec3::new(0.0, 28.0, -21.8),
            None,
            &world,
            &[false; 9],
            0.0,
        );
        assert!(cam.clamped_dist < cam.nominal_dist);
    }
}
