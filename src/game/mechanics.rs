//! Phase E traversal mechanics of the open world: wind gusts, springboards, slippery ice,
//! tides (rising and falling water or lava) and orbiting platforms (see `MovingPlatform`).

use glam::Vec3;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MechanicKind {
    /// Periodic gusts pushing along `dir` (unit, horizontal) up to `strength` m/s.
    Wind { dir: Vec3, strength: f32, period: f32 },
    /// Launches a grounded player straight up at `launch` m/s.
    Springboard { launch: f32 },
}

#[derive(Debug, Clone, Copy)]
pub struct MechanicZone {
    pub name: &'static str,
    pub kind: MechanicKind,
    pub min: Vec3,
    pub max: Vec3,
}

impl MechanicZone {
    #[inline]
    pub fn contains(&self, p: Vec3) -> bool {
        p.cmpge(self.min).all() && p.cmple(self.max).all()
    }
}

/// Gust envelope in `[0, 1]`: calm, then a sharp gust, every `period` seconds.
#[inline]
pub fn gust(time: f32, period: f32, phase: f32) -> f32 {
    let s = ((time / period.max(0.5) + phase) * std::f32::consts::TAU).sin().max(0.0);
    s * s * s
}

/// Wind velocity (m/s) at `pos` and `time`.
pub fn wind_at(zones: &[MechanicZone], pos: Vec3, time: f32) -> Vec3 {
    let mut v = Vec3::ZERO;
    for (k, z) in zones.iter().enumerate() {
        if let MechanicKind::Wind { dir, strength, period } = z.kind {
            if z.contains(pos) {
                v += dir * strength * gust(time, period, k as f32 * 0.37);
            }
        }
    }
    v
}

/// Launch speed of a springboard under `pos`, if any.
pub fn springboard_at(zones: &[MechanicZone], pos: Vec3) -> Option<f32> {
    zones.iter().find_map(|z| match z.kind {
        MechanicKind::Springboard { launch } if z.contains(pos) => Some(launch),
        _ => None,
    })
}

/// Launch speed needed to rise `h` metres under the player's gravity (22.5 m/s^2).
pub fn launch_for_height(h: f32) -> f32 {
    (2.0 * 22.5 * h.max(0.0)).sqrt() + 0.6
}

/// A basin whose water or lava surface rises and falls between `low` and `high`.
#[derive(Debug, Clone, Copy)]
pub struct Tide {
    pub name: &'static str,
    pub min_x: f32,
    pub max_x: f32,
    pub min_z: f32,
    pub max_z: f32,
    pub low: f32,
    pub high: f32,
    pub period: f32,
    pub phase: f32,
    pub lava: bool,
    pub dps: f32,
}

impl Tide {
    #[inline]
    pub fn level(&self, time: f32) -> f32 {
        let s = 0.5 - 0.5 * ((time / self.period.max(1.0) + self.phase) * std::f32::consts::TAU).cos();
        self.low + (self.high - self.low) * s
    }
    #[inline]
    pub fn contains_xz(&self, x: f32, z: f32) -> bool {
        x >= self.min_x && x <= self.max_x && z >= self.min_z && z <= self.max_z
    }
    /// Surface over `pos` when `pos` is in the basin and below the surface.
    pub fn surface_over(&self, pos: Vec3, time: f32) -> Option<f32> {
        if !self.contains_xz(pos.x, pos.z) || pos.y < self.low - 4.0 {
            return None;
        }
        let lv = self.level(time);
        (pos.y <= lv + if self.lava { 0.55 } else { 0.05 }).then_some(lv)
    }
}

/// Ice momentum: blends the wanted velocity into the sliding one (`grip` per second).
pub fn ice_slide(current: Vec3, wanted: Vec3, grip: f32, dt: f32) -> Vec3 {
    let k = 1.0 - (-grip * dt).exp();
    current + (wanted - current) * k
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tides_cycle_between_low_and_high() {
        let t = Tide { name: "t", min_x: 0.0, max_x: 1.0, min_z: 0.0, max_z: 1.0, low: 2.0, high: 5.0, period: 10.0, phase: 0.0, lava: false, dps: 0.0 };
        assert!((t.level(0.0) - 2.0).abs() < 1e-4);
        assert!((t.level(5.0) - 5.0).abs() < 1e-3);
        assert!(t.surface_over(Vec3::new(0.5, 3.0, 0.5), 5.0).is_some());
        assert!(t.surface_over(Vec3::new(0.5, 3.0, 0.5), 0.0).is_none());
    }

    #[test]
    fn gusts_come_and_go() {
        let calm = (0..100).filter(|&i| gust(i as f32 * 0.1, 6.0, 0.0) < 0.01).count();
        assert!(calm > 30 && calm < 80);
        assert!((launch_for_height(14.0) - 25.7).abs() < 0.2);
    }
}
