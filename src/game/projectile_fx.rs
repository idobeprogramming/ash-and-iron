//! Visible in-flight projectiles: every arrow, bolt, thrown item and spell gets a real 3D
//! mesh oriented along its velocity, a short glowing motion ribbon and a particle trail,
//! on top of the dynamic point light it already casts.

use crate::engine::particles3d::ParticleSystem3D;
use crate::engine::renderer3d::{Triangle3D, MAT_EMISSIVE, MAT_ICE, MAT_METAL, MAT_STONE};
use crate::engine::terminal::Rgb;
use crate::game::combat::{Projectile3D, ProjectileKind};
use crate::game::weapons::ElementKind;
use glam::{Mat4, Quat, Vec3};
use std::f32::consts::{PI, TAU};

/// Visual family of a projectile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectileLook {
    /// Arrow / crossbow bolt (player bows & crossbows).
    Bolt,
    /// Bone bolt fired by enemies.
    BoneBolt,
    /// Volcanic fireball / explosive orb.
    Fireball,
    /// Pale soul orb with a crystal core and spinning halo (sorceries, dark soul bolts).
    SoulOrb,
    /// Long crackling spear of light (Lightning Spear, Comet Spear).
    LightSpear,
    /// Travelling crescent wave (Pale Flame Wave, Chaos Lava Surge).
    Wave,
    /// Spinning throwing dagger.
    Dagger,
    /// Glass flask with a white-hot core.
    Flashbang,
    /// Clay pitch pot with a lit fuse.
    Firebomb,
}

pub fn look_of(p: &Projectile3D) -> ProjectileLook {
    match p.kind {
        ProjectileKind::Flashbang => ProjectileLook::Flashbang,
        ProjectileKind::Firebomb => ProjectileLook::Firebomb,
        ProjectileKind::ThrowingDagger => ProjectileLook::Dagger,
        ProjectileKind::CrossbowBolt | ProjectileKind::TrapDart => ProjectileLook::Bolt,
        ProjectileKind::EnemyCrossbowBolt => ProjectileLook::BoneBolt,
        ProjectileKind::ExplosiveBolt => ProjectileLook::Fireball,
        ProjectileKind::PaleFlameWave => ProjectileLook::Wave,
        ProjectileKind::ArcaneBolt => match p.element {
            ElementKind::Fire => ProjectileLook::Fireball,
            ElementKind::Light => ProjectileLook::LightSpear,
            _ => ProjectileLook::SoulOrb,
        },
    }
}

// ---------------------------------------------------------------------------------------------
// Tiny local mesh kit (local space: +Z = direction of travel, +Y = up)
// ---------------------------------------------------------------------------------------------

struct Kit {
    tris: Vec<Triangle3D>,
}

impl Kit {
    fn new() -> Self {
        Self {
            tris: Vec::with_capacity(96),
        }
    }

    fn tri(&mut self, a: Vec3, b: Vec3, c: Vec3, col: Rgb, emissive: f32, mat: u8) {
        if emissive > 0.0 {
            // Shading is albedo * (ambient + lights + emissive) and every projectile already
            // carries its own point light: darken the albedo so the product keeps its hue
            // instead of clipping to white.
            let e = 0.25 + emissive * 0.35;
            self.tris
                .push(Triangle3D::emissive(a, b, c, col.scale(0.42), e, mat));
        } else {
            let mut t = Triangle3D::new(a, b, c, col, mat);
            t.double_sided = true;
            self.tris.push(t);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn quad(&mut self, a: Vec3, b: Vec3, c: Vec3, d: Vec3, col: Rgb, emissive: f32, mat: u8) {
        self.tri(a, b, c, col, emissive, mat);
        self.tri(a, c, d, col, emissive, mat);
    }

    /// Double cone along local Z: tips at `z_back` / `z_front`, ring of `sides` at `z_mid`.
    #[allow(clippy::too_many_arguments)]
    fn bipyramid(
        &mut self,
        center: Vec3,
        z_back: f32,
        z_front: f32,
        radius: f32,
        sides: usize,
        twist: f32,
        col: Rgb,
        emissive: f32,
        mat: u8,
    ) {
        let n = sides.max(3);
        let front = center + Vec3::new(0.0, 0.0, z_front);
        let back = center + Vec3::new(0.0, 0.0, z_back);
        for i in 0..n {
            let a0 = twist + TAU * i as f32 / n as f32;
            let a1 = twist + TAU * (i + 1) as f32 / n as f32;
            let p0 = center + Vec3::new(a0.cos() * radius, a0.sin() * radius, 0.0);
            let p1 = center + Vec3::new(a1.cos() * radius, a1.sin() * radius, 0.0);
            self.tri(front, p0, p1, col, emissive, mat);
            self.tri(back, p1, p0, col, emissive, mat);
        }
    }

    /// Open-ended prism (shaft) along local Z.
    #[allow(clippy::too_many_arguments)]
    fn shaft(&mut self, z0: f32, z1: f32, radius: f32, sides: usize, col: Rgb, emissive: f32, mat: u8) {
        let n = sides.max(3);
        for i in 0..n {
            let a0 = TAU * i as f32 / n as f32;
            let a1 = TAU * (i + 1) as f32 / n as f32;
            let (c0, s0) = (a0.cos() * radius, a0.sin() * radius);
            let (c1, s1) = (a1.cos() * radius, a1.sin() * radius);
            self.quad(
                Vec3::new(c0, s0, z0),
                Vec3::new(c1, s1, z0),
                Vec3::new(c1, s1, z1),
                Vec3::new(c0, s0, z1),
                col,
                emissive,
                mat,
            );
        }
    }

    /// Flat ring in the plane spanned by `u` and `v` (halos, shockwave bands).
    #[allow(clippy::too_many_arguments)]
    fn ring(&mut self, center: Vec3, u: Vec3, v: Vec3, r_in: f32, r_out: f32, segs: usize, col: Rgb, emissive: f32) {
        for i in 0..segs {
            let a0 = TAU * i as f32 / segs as f32;
            let a1 = TAU * (i + 1) as f32 / segs as f32;
            let d0 = u * a0.cos() + v * a0.sin();
            let d1 = u * a1.cos() + v * a1.sin();
            self.quad(
                center + d0 * r_in,
                center + d0 * r_out,
                center + d1 * r_out,
                center + d1 * r_in,
                col,
                emissive,
                MAT_EMISSIVE,
            );
        }
    }

    fn into_tris(self) -> Vec<Triangle3D> {
        self.tris
    }
}

#[inline]
fn hash01(seed: f32) -> f32 {
    let x = (seed * 12.9898).sin() * 43_758.547;
    x - x.floor()
}

/// Local-space mesh for a projectile (call `projectile_transform` for the world matrix).
pub fn build_projectile_mesh(p: &Projectile3D, time: f32) -> Vec<Triangle3D> {
    let mut k = Kit::new();
    let col = p.color;
    // Per-projectile phase so twin bolts do not flicker in lock-step.
    let phase = hash01(p.pos.x * 0.37 + p.pos.z * 0.11) * TAU;
    let t = time + phase;
    match look_of(p) {
        ProjectileLook::Bolt => {
            k.shaft(-0.55, 0.32, 0.035, 4, Rgb::new(150, 108, 72), 0.0, MAT_STONE);
            k.bipyramid(Vec3::new(0.0, 0.0, 0.32), -0.02, 0.24, 0.07, 4, 0.0, Rgb::IRON, 0.0, MAT_METAL);
            // Glinting tip so the bolt reads even in pitch darkness.
            k.bipyramid(Vec3::new(0.0, 0.0, 0.50), -0.04, 0.08, 0.035, 4, 0.0, col, 1.2, MAT_EMISSIVE);
            for i in 0..3 {
                let a = TAU * i as f32 / 3.0;
                let d = Vec3::new(a.cos(), a.sin(), 0.0);
                k.tri(
                    d * 0.03 + Vec3::new(0.0, 0.0, -0.52),
                    d * 0.13 + Vec3::new(0.0, 0.0, -0.58),
                    d * 0.03 + Vec3::new(0.0, 0.0, -0.30),
                    col,
                    0.5,
                    MAT_EMISSIVE,
                );
            }
        }
        ProjectileLook::BoneBolt => {
            k.shaft(-0.5, 0.3, 0.04, 4, Rgb::ASH, 0.0, MAT_STONE);
            k.bipyramid(Vec3::new(0.0, 0.0, 0.3), -0.03, 0.22, 0.08, 3, 0.0, Rgb::WHITE, 0.0, MAT_STONE);
            k.bipyramid(Vec3::new(0.0, 0.0, 0.46), -0.04, 0.08, 0.04, 3, 0.0, Rgb::BLOOD, 1.1, MAT_EMISSIVE);
            for i in 0..3 {
                let a = TAU * i as f32 / 3.0 + 0.5;
                let d = Vec3::new(a.cos(), a.sin(), 0.0);
                k.tri(
                    d * 0.03 + Vec3::new(0.0, 0.0, -0.48),
                    d * 0.14 + Vec3::new(0.0, 0.0, -0.55),
                    d * 0.03 + Vec3::new(0.0, 0.0, -0.28),
                    Rgb::DARK_BLOOD,
                    0.4,
                    MAT_EMISSIVE,
                );
            }
        }
        ProjectileLook::Fireball => {
            let pulse = 1.0 + 0.12 * (t * 23.0).sin();
            k.bipyramid(Vec3::ZERO, -0.26 * pulse, 0.26 * pulse, 0.24 * pulse, 6, t * 3.0, Rgb::GOLD, 2.4, MAT_EMISSIVE);
            // Licking flame tongues, trailing backwards.
            for i in 0..8 {
                let a = TAU * i as f32 / 8.0 + t * 5.0;
                let wob = 0.75 + 0.35 * (t * 17.0 + i as f32 * 1.7).sin();
                let base = Vec3::new(a.cos() * 0.2, a.sin() * 0.2, 0.0);
                let tip = Vec3::new(a.cos() * 0.34, a.sin() * 0.34, -0.42 * wob);
                let side = Vec3::new(-a.sin(), a.cos(), 0.0) * 0.09;
                k.tri(base - side, base + side, tip, col, 1.7, MAT_EMISSIVE);
            }
            k.bipyramid(Vec3::new(0.0, 0.0, -0.35), -0.45, 0.1, 0.16, 5, -t * 4.0, Rgb::RUST, 1.2, MAT_EMISSIVE);
        }
        ProjectileLook::SoulOrb => {
            k.bipyramid(Vec3::ZERO, -0.2, 0.2, 0.17, 4, t * 4.0, Rgb::FLASH_WHITE, 2.2, MAT_EMISSIVE);
            k.bipyramid(Vec3::ZERO, -0.3, 0.3, 0.26, 6, -t * 2.5, col, 0.9, MAT_ICE);
            // Two counter-rotating halos.
            let (s1, c1) = (t * 3.1).sin_cos();
            let u1 = Vec3::new(c1, s1, 0.0);
            let v1 = Vec3::new(-s1 * 0.4, c1 * 0.4, 0.92).normalize();
            k.ring(Vec3::ZERO, u1, v1, 0.32, 0.38, 12, col, 1.6);
            let (s2, c2) = (-t * 2.3 + 1.2).sin_cos();
            let u2 = Vec3::new(c2, 0.0, s2);
            k.ring(Vec3::ZERO, u2, Vec3::Y, 0.36, 0.41, 12, col, 1.2);
            k.bipyramid(Vec3::new(0.0, 0.0, -0.3), -0.55, 0.05, 0.12, 4, t, col, 1.0, MAT_EMISSIVE);
        }
        ProjectileLook::LightSpear => {
            k.bipyramid(Vec3::ZERO, -0.95, 0.75, 0.08, 4, t * 6.0, Rgb::FLASH_WHITE, 2.6, MAT_EMISSIVE);
            k.bipyramid(Vec3::new(0.0, 0.0, -0.1), -0.7, 0.55, 0.14, 4, -t * 4.0, col, 1.5, MAT_EMISSIVE);
            // Crackling arcs that re-roll every few frames.
            let frame = (t * 24.0).floor();
            for i in 0..4 {
                let r = hash01(frame + i as f32 * 3.7);
                let a = r * TAU;
                let z0 = -0.8 + 0.4 * i as f32;
                let off = Vec3::new(a.cos(), a.sin(), 0.0);
                let p0 = Vec3::new(0.0, 0.0, z0) + off * 0.06;
                let p1 = Vec3::new(0.0, 0.0, z0 + 0.18) + off * (0.22 + 0.12 * r);
                let p2 = Vec3::new(0.0, 0.0, z0 + 0.36) + off * 0.05;
                let w = Vec3::new(-off.y, off.x, 0.0) * 0.025;
                k.quad(p0 - w, p0 + w, p1 + w, p1 - w, col, 2.0, MAT_EMISSIVE);
                k.quad(p1 - w, p1 + w, p2 + w, p2 - w, col, 2.0, MAT_EMISSIVE);
            }
        }
        ProjectileLook::Wave => {
            // Upright crescent facing the direction of travel, hugging the ground.
            let segs = 10;
            let half = 0.95;
            for layer in 0..2 {
                let z = -0.22 * layer as f32;
                let scale = 1.0 - 0.18 * layer as f32;
                let em = if layer == 0 { 2.0 } else { 1.1 };
                for i in 0..segs {
                    let u0 = -1.0 + 2.0 * i as f32 / segs as f32;
                    let u1 = -1.0 + 2.0 * (i + 1) as f32 / segs as f32;
                    let x0 = u0 * half * scale;
                    let x1 = u1 * half * scale;
                    let bend0 = -0.35 * u0 * u0;
                    let bend1 = -0.35 * u1 * u1;
                    let h0 = (0.55 + 0.1 * (t * 14.0 + u0 * 4.0).sin()) * (1.0 - u0.abs() * 0.6) * scale;
                    let h1 = (0.55 + 0.1 * (t * 14.0 + u1 * 4.0).sin()) * (1.0 - u1.abs() * 0.6) * scale;
                    k.quad(
                        Vec3::new(x0, -0.05, z + bend0),
                        Vec3::new(x1, -0.05, z + bend1),
                        Vec3::new(x1, h1, z + bend1 - 0.08),
                        Vec3::new(x0, h0, z + bend0 - 0.08),
                        if layer == 0 { col } else { col.lerp(Rgb::FLASH_WHITE, 0.35) },
                        em,
                        MAT_EMISSIVE,
                    );
                }
            }
        }
        ProjectileLook::Dagger => {
            // Tumbling end over end.
            let spin = Mat4::from_rotation_x(t * 22.0);
            let mut d = Kit::new();
            d.bipyramid(Vec3::new(0.0, 0.0, 0.08), -0.02, 0.26, 0.05, 4, PI * 0.25, Rgb::IRON, 0.0, MAT_METAL);
            d.shaft(-0.16, 0.06, 0.025, 4, Rgb::DARK_STONE, 0.0, MAT_STONE);
            d.bipyramid(Vec3::new(0.0, 0.0, 0.3), -0.03, 0.04, 0.03, 4, 0.0, Rgb::FLASH_WHITE, 1.0, MAT_EMISSIVE);
            for tri in d.into_tris() {
                let mut tri = tri;
                for v in tri.v.iter_mut() {
                    *v = spin.transform_point3(*v);
                }
                k.tris.push(tri);
            }
        }
        ProjectileLook::Flashbang => {
            let spin = Mat4::from_rotation_x(t * 9.0) * Mat4::from_rotation_y(t * 5.0);
            let mut f = Kit::new();
            f.bipyramid(Vec3::ZERO, -0.12, 0.12, 0.1, 6, 0.0, Rgb::PALE_FLAME, 0.4, MAT_ICE);
            f.bipyramid(Vec3::ZERO, -0.06, 0.06, 0.05, 4, t * 8.0, Rgb::FLASH_WHITE, 2.4, MAT_EMISSIVE);
            f.shaft(0.1, 0.18, 0.035, 4, Rgb::RUST, 0.0, MAT_STONE);
            for tri in f.into_tris() {
                let mut tri = tri;
                for v in tri.v.iter_mut() {
                    *v = spin.transform_point3(*v);
                }
                k.tris.push(tri);
            }
        }
        ProjectileLook::Firebomb => {
            let spin = Mat4::from_rotation_x(t * 7.0);
            let mut f = Kit::new();
            f.bipyramid(Vec3::ZERO, -0.14, 0.14, 0.13, 6, 0.0, Rgb::RUST, 0.0, MAT_STONE);
            f.shaft(0.12, 0.2, 0.03, 4, Rgb::DARK_STONE, 0.0, MAT_STONE);
            let flick = 1.4 + 0.8 * (t * 31.0).sin().abs();
            f.bipyramid(Vec3::new(0.0, 0.0, 0.24), -0.03, 0.09, 0.04, 4, t * 9.0, Rgb::EMBER, flick, MAT_EMISSIVE);
            for tri in f.into_tris() {
                let mut tri = tri;
                for v in tri.v.iter_mut() {
                    *v = spin.transform_point3(*v);
                }
                k.tris.push(tri);
            }
        }
    }
    k.into_tris()
}

/// World matrix aligning the local +Z axis with the projectile's velocity.
pub fn projectile_transform(p: &Projectile3D) -> Mat4 {
    let dir = p.vel.normalize_or_zero();
    let rot = if dir.length_squared() < 1e-6 {
        Quat::IDENTITY
    } else {
        // Keep waves upright: align yaw only.
        let d = if look_of(p) == ProjectileLook::Wave {
            Vec3::new(dir.x, 0.0, dir.z).normalize_or_zero()
        } else {
            dir
        };
        if d.length_squared() < 1e-6 {
            Quat::IDENTITY
        } else {
            Quat::from_rotation_arc(Vec3::Z, d)
        }
    };
    Mat4::from_rotation_translation(rot, p.pos)
}

/// Short glowing motion ribbon behind the projectile: `(points, width, color)`.
pub fn projectile_trail(p: &Projectile3D) -> Option<(Vec<Vec3>, f32, Rgb)> {
    let speed = p.vel.length();
    if speed < 1.0 {
        return None;
    }
    let (len, width) = match look_of(p) {
        ProjectileLook::Bolt | ProjectileLook::BoneBolt => (1.6, 0.07),
        ProjectileLook::LightSpear => (2.6, 0.16),
        ProjectileLook::SoulOrb => (1.8, 0.22),
        ProjectileLook::Fireball => (1.5, 0.3),
        ProjectileLook::Wave => return None,
        ProjectileLook::Dagger => (0.9, 0.05),
        ProjectileLook::Flashbang | ProjectileLook::Firebomb => (0.8, 0.06),
    };
    // Follow the arc of gravity-affected shots.
    let g = Vec3::new(0.0, p.gravity, 0.0);
    let steps = 6;
    let total_t = len / speed;
    let pts = (0..=steps)
        .map(|i| {
            let tt = total_t * (steps - i) as f32 / steps as f32;
            p.pos - p.vel * tt + g * (0.5 * tt * tt)
        })
        .collect::<Vec<_>>();
    Some((pts, width, p.color))
}

/// Sheds a few glowing particles behind every projectile (call once per simulation step).
pub fn emit_trail_particles(projectiles: &[Projectile3D], particles: &mut ParticleSystem3D, time: f32, dt: f32) {
    // ~30 puffs per second per projectile, independent of the simulation rate.
    let ticks = ((time * 30.0).floor() - ((time - dt) * 30.0).floor()) as i32;
    if ticks <= 0 {
        return;
    }
    for p in projectiles {
        let look = look_of(p);
        let (count, ch_a, ch_b, color) = match look {
            ProjectileLook::Fireball => (2, '*', '^', if (time * 40.0) as i32 % 2 == 0 { Rgb::EMBER } else { Rgb::GOLD }),
            ProjectileLook::SoulOrb => (1, '*', '.', p.color),
            ProjectileLook::LightSpear => (2, '+', '\'', p.color.lerp(Rgb::FLASH_WHITE, 0.5)),
            ProjectileLook::Wave => (2, '~', '^', p.color),
            ProjectileLook::Firebomb => (1, '^', '\'', Rgb::EMBER),
            ProjectileLook::Flashbang => (1, '.', '\'', Rgb::FLASH_WHITE),
            ProjectileLook::Bolt | ProjectileLook::BoneBolt | ProjectileLook::Dagger => (1, '.', '\'', p.color),
        };
        particles.spawn_projectile_trail(p.pos, p.vel, color, count as usize, ch_a, ch_b);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::weapons::DamageType;
    use crate::game::world3d::ZoneId;

    fn proj(kind: ProjectileKind, element: ElementKind, vel: Vec3) -> Projectile3D {
        Projectile3D {
            kind,
            pos: Vec3::new(1.0, 2.0, 3.0),
            vel,
            gravity: -1.5,
            damage: 10.0,
            poise_damage: 5.0,
            damage_type: DamageType::Thrust,
            element,
            color: Rgb::PALE_FLAME,
            life: 2.0,
            from_player: true,
            zone: ZoneId::AshenSanctuary,
        }
    }

    const KINDS: [ProjectileKind; 9] = [
        ProjectileKind::Flashbang,
        ProjectileKind::Firebomb,
        ProjectileKind::ThrowingDagger,
        ProjectileKind::ArcaneBolt,
        ProjectileKind::CrossbowBolt,
        ProjectileKind::ExplosiveBolt,
        ProjectileKind::PaleFlameWave,
        ProjectileKind::EnemyCrossbowBolt,
        ProjectileKind::TrapDart,
    ];

    #[test]
    fn every_projectile_kind_and_spell_element_has_a_visible_glowing_mesh() {
        for kind in KINDS {
            for el in [ElementKind::Physical, ElementKind::Fire, ElementKind::Frost, ElementKind::Light] {
                let p = proj(kind, el, Vec3::new(0.0, 0.0, 20.0));
                let tris = build_projectile_mesh(&p, 1.3);
                assert!(tris.len() >= 8, "{:?}/{:?} mesh too small", kind, el);
                assert!(tris.iter().any(|t| t.emissive > 0.3), "{:?}/{:?} needs a glowing part", kind, el);
                for t in &tris {
                    for v in t.v {
                        assert!(v.is_finite() && v.length() < 1.6, "{:?} vertex {:?} out of bounds", kind, v);
                    }
                }
            }
        }
    }

    #[test]
    fn spells_map_to_distinct_looks() {
        let v = Vec3::Z * 20.0;
        assert_eq!(look_of(&proj(ProjectileKind::ArcaneBolt, ElementKind::Fire, v)), ProjectileLook::Fireball);
        assert_eq!(look_of(&proj(ProjectileKind::ArcaneBolt, ElementKind::Light, v)), ProjectileLook::LightSpear);
        assert_eq!(look_of(&proj(ProjectileKind::ArcaneBolt, ElementKind::Frost, v)), ProjectileLook::SoulOrb);
        assert_eq!(look_of(&proj(ProjectileKind::ExplosiveBolt, ElementKind::Fire, v)), ProjectileLook::Fireball);
        assert_eq!(look_of(&proj(ProjectileKind::PaleFlameWave, ElementKind::Fire, v)), ProjectileLook::Wave);
    }

    #[test]
    fn meshes_point_along_the_velocity() {
        for dir in [Vec3::X, -Vec3::Z, Vec3::new(0.3, -0.2, 0.9).normalize()] {
            let p = proj(ProjectileKind::CrossbowBolt, ElementKind::Physical, dir * 25.0);
            let m = projectile_transform(&p);
            let nose = m.transform_point3(Vec3::new(0.0, 0.0, 1.0));
            assert!(((nose - p.pos).normalize() - dir).length() < 1e-3);
        }
        let wave = proj(ProjectileKind::PaleFlameWave, ElementKind::Light, Vec3::new(0.0, -5.0, 10.0));
        let up = projectile_transform(&wave).transform_vector3(Vec3::Y);
        assert!(up.y > 0.99, "waves stay upright");
    }

    #[test]
    fn trails_start_behind_and_end_at_the_projectile() {
        let p = proj(ProjectileKind::ArcaneBolt, ElementKind::Frost, Vec3::new(0.0, 0.0, 24.0));
        let (pts, w, _) = projectile_trail(&p).expect("trail");
        assert!(w > 0.0 && pts.len() >= 2);
        assert!((pts.last().unwrap().distance(p.pos)) < 1e-4);
        assert!(pts[0].z < p.pos.z - 1.0);
    }
}
