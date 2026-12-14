//! Weapon-space animation for two-handed melee weapons.
//!
//! Instead of posing the right arm and hoping the left hand lands on the handle, every key
//! places the weapon itself (grip point + blade direction in the upper-body frame) and both
//! arms reach the handle by IK. Swings follow arcs around the chest, the blade turns with
//! a quaternion slerp, and the leading edge / striking face always points along the swing.

use crate::engine::mesh::WeaponAnimKind;
use glam::{Mat3, Quat, Vec3};

/// Two-handed melee families animated in weapon space.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TwoHandFamily {
    Blade,
    Hammer,
    Spear,
    Scythe,
}

impl TwoHandFamily {
    pub(crate) const ALL: [TwoHandFamily; 4] =
        [TwoHandFamily::Blade, TwoHandFamily::Hammer, TwoHandFamily::Spear, TwoHandFamily::Scythe];
}

/// Bows, crossbows and twinblades keep their bespoke rigs.
pub(crate) fn family(kind: WeaponAnimKind) -> Option<TwoHandFamily> {
    match kind {
        WeaponAnimKind::GreatswordSweep
        | WeaponAnimKind::StraightSword
        | WeaponAnimKind::DaggerFlurry
        | WeaponAnimKind::WhipLash
        | WeaponAnimKind::ArcaneCenser => Some(TwoHandFamily::Blade),
        WeaponAnimKind::GreatHammerSlam => Some(TwoHandFamily::Hammer),
        WeaponAnimKind::PolearmThrust => Some(TwoHandFamily::Spear),
        WeaponAnimKind::PolearmReap => Some(TwoHandFamily::Scythe),
        WeaponAnimKind::CrossbowAim | WeaponAnimKind::BowDraw | WeaponAnimKind::TwinbladeFlurry => None,
    }
}

/// Left-hand grip along the handle in weapon-local space (+Y = toward the tip). The right hand
/// holds the weapon origin; the left hand sits toward the pommel (spears: ahead on the shaft).
pub(crate) fn offhand_local(fam: TwoHandFamily, kind: WeaponAnimKind) -> Vec3 {
    let along = match fam {
        TwoHandFamily::Blade if kind == WeaponAnimKind::GreatswordSweep => -0.20,
        TwoHandFamily::Blade => -0.14,
        TwoHandFamily::Hammer => -0.28,
        TwoHandFamily::Spear => 0.34,
        TwoHandFamily::Scythe => -0.30,
    };
    Vec3::new(0.0, along, 0.0)
}

/// Upper-body body channels + weapon placement (upper-body / torso frame).
#[derive(Debug, Clone, Copy)]
pub(crate) struct GripPose {
    /// `[hip_drop, step_z, torso_pitch, torso_yaw, torso_roll]`
    pub body: [f32; 5],
    /// Right (dominant) hand = weapon origin.
    pub grip: Vec3,
    /// Weapon rotation: local +Y = blade direction, local +X = leading edge / striking face.
    pub rot: Quat,
}

/// Chest center the swings arc around.
const ARC_CENTER: Vec3 = Vec3::new(0.0, 0.40, 0.0);

fn basis(dir: Vec3, edge_hint: Vec3) -> Quat {
    let y = dir.normalize_or(Vec3::Y);
    let mut x = edge_hint - y * edge_hint.dot(y);
    if x.length_squared() < 1e-6 {
        let alt = if y.x.abs() < 0.9 { Vec3::X } else { Vec3::Z };
        x = alt - y * alt.dot(y);
    }
    let x = x.normalize();
    let z = x.cross(y);
    Quat::from_mat3(&Mat3::from_cols(x, y, z)).normalize()
}

/// Keys give the handle MIDPOINT between the two hands; `place` turns it into the right-hand
/// grip for a given left-hand offset along the handle.
fn pose(body: [f32; 5], mid: [f32; 3], dir: [f32; 3], edge: [f32; 3]) -> GripPose {
    GripPose { body, grip: Vec3::from(mid), rot: basis(Vec3::from(dir), Vec3::from(edge)) }
}

const R_SHOULDER: Vec3 = Vec3::new(-0.28, 0.50, 0.0);
const L_SHOULDER: Vec3 = Vec3::new(0.28, 0.50, 0.0);
const R_REACH: f32 = (0.28 + 0.27) * 0.97;
const L_REACH: f32 = (0.29 + 0.28) * 0.97;

/// Converts a midpoint-key pose into the final right-hand grip for the left-hand offset `off`
/// (weapon local), then slides the weapon toward the shoulders until both hands can reach
/// the handle, so the hands never float off the grip whatever the blend.
pub(crate) fn place(mut p: GripPose, off: Vec3) -> GripPose {
    p.grip -= p.rot * (off * 0.5);
    for _ in 0..6 {
        let r = p.grip;
        let l = p.grip + p.rot * off;
        let er = (r - R_SHOULDER).length() - R_REACH;
        let el = (l - L_SHOULDER).length() - L_REACH;
        if er <= 0.0 && el <= 0.0 {
            break;
        }
        let mut shift = Vec3::ZERO;
        if er > 0.0 {
            shift += (R_SHOULDER - r).normalize_or_zero() * er;
        }
        if el > 0.0 {
            shift += (L_SHOULDER - l).normalize_or_zero() * el;
        }
        p.grip += shift;
    }
    p
}

/// Three swing keys (wind-up, strike, follow-through); each leading edge is taken from the
/// blade's own motion so cuts lead with the edge and hammers with the face.
fn swing(keys: [([f32; 5], [f32; 3], [f32; 3]); 3]) -> [GripPose; 3] {
    let d: [Vec3; 3] = [0, 1, 2].map(|i| Vec3::from(keys[i].2).normalize());
    let edges = [d[1] - d[0], d[2] - d[0], d[2] - d[1]];
    [0, 1, 2].map(|i| GripPose {
        body: keys[i].0,
        grip: Vec3::from(keys[i].1),
        rot: basis(d[i], edges[i]),
    })
}

/// Arc blend: body lerps, the grip travels around the chest, the blade turns by slerp.
pub(crate) fn blend(a: &GripPose, b: &GripPose, t: f32) -> GripPose {
    let t = t.clamp(0.0, 1.0);
    let mut body = [0.0; 5];
    for i in 0..5 {
        body[i] = a.body[i] + (b.body[i] - a.body[i]) * t;
    }
    let (ra, rb) = (a.grip - ARC_CENTER, b.grip - ARC_CENTER);
    let (la, lb) = (ra.length(), rb.length());
    let grip = if la > 1e-3 && lb > 1e-3 && ra.normalize().dot(rb.normalize()) > -0.95 {
        let dir = Quat::from_rotation_arc(ra / la, rb / lb);
        let partial = Quat::IDENTITY.slerp(dir, t);
        ARC_CENTER + partial * (ra / la) * (la + (lb - la) * t)
    } else {
        a.grip.lerp(b.grip, t)
    };
    GripPose { body, grip, rot: a.rot.slerp(b.rot, t).normalize() }
}

pub(crate) fn idle_pose(fam: TwoHandFamily) -> GripPose {
    match fam {
        // Middle guard: hilt before the belly, blade forward & up.
        TwoHandFamily::Blade => pose([0.0, 0.02, 0.06, -0.12, 0.0], [-0.04, 0.24, 0.32], [0.08, 0.62, 0.78], [0.0, -0.78, 0.62]),
        // Haft across the body, head resting low by the right foot.
        TwoHandFamily::Hammer => pose([-0.03, 0.02, 0.08, -0.18, 0.0], [-0.10, 0.14, 0.30], [-0.30, -0.62, 0.72], [0.0, 0.70, 0.70]),
        // Spear couched at the hip, point forward.
        TwoHandFamily::Spear => pose([-0.03, 0.03, 0.06, -0.30, 0.0], [-0.18, 0.16, -0.02], [0.30, 0.10, 0.95], [1.0, 0.0, -0.30]),
        // Scythe shouldered: shaft diagonal, blade high behind the right shoulder.
        TwoHandFamily::Scythe => pose([-0.02, 0.0, 0.06, -0.15, 0.0], [-0.12, 0.22, 0.26], [-0.20, 0.90, -0.40], [-0.90, -0.10, -0.40]),
    }
}

/// Blocking with the weapon: flat/haft braced across the body in front of the chest.
pub(crate) fn guard_pose(fam: TwoHandFamily) -> GripPose {
    match fam {
        TwoHandFamily::Blade => pose([-0.06, -0.02, 0.10, -0.10, 0.0], [0.02, 0.30, 0.32], [0.42, 0.88, 0.22], [0.0, 0.0, 1.0]),
        TwoHandFamily::Hammer => pose([-0.08, -0.02, 0.12, -0.10, 0.0], [-0.04, 0.30, 0.32], [0.98, 0.18, 0.05], [0.0, 0.0, 1.0]),
        TwoHandFamily::Spear => pose([-0.08, -0.02, 0.10, -0.12, 0.0], [-0.12, 0.18, 0.30], [0.30, 0.94, 0.15], [0.0, 0.0, 1.0]),
        TwoHandFamily::Scythe => pose([-0.08, -0.02, 0.10, -0.12, 0.0], [-0.04, 0.26, 0.30], [0.35, 0.92, 0.18], [0.0, 0.0, 1.0]),
    }
}

// --- Swing templates (torso frame: +X = character's left, +Y up, +Z forward) -------------

/// High right over the shoulder -> low left (the classic diagonal cut / smash).
fn diag_rl(depth: f32) -> [GripPose; 3] {
    swing([
        ([-0.04, -0.06, -0.08, -0.55, -0.08], [-0.20, 0.58, 0.10], [-0.80, 0.35, -0.45]),
        ([-0.10, 0.18, 0.16 + depth * 0.5, 0.05, 0.06], [-0.02, 0.34, 0.40], [0.45, -0.05, 0.89]),
        ([-0.12 - depth * 0.3, 0.24, 0.24 + depth, 0.60, 0.12], [0.08, 0.18, 0.32], [0.58, -0.62, -0.05]),
    ])
}

/// Backhand from the left side, sweeping across to the right at chest height.
fn horiz_lr() -> [GripPose; 3] {
    swing([
        ([-0.04, -0.02, 0.04, 0.55, 0.06], [0.14, 0.34, 0.22], [0.85, 0.20, -0.45]),
        ([-0.08, 0.16, 0.10, 0.0, 0.0], [-0.02, 0.34, 0.42], [-0.30, 0.12, 0.95]),
        ([-0.10, 0.20, 0.12, -0.55, -0.06], [-0.22, 0.32, 0.22], [-0.85, 0.15, -0.40]),
    ])
}

/// Right side across to the left at waist height (reaping / wide sweep).
fn horiz_rl(depth: f32) -> [GripPose; 3] {
    swing([
        ([-0.06, -0.04, 0.06, -0.62, -0.06], [-0.24, 0.32, 0.12], [-0.85, 0.25, -0.40]),
        ([-0.12, 0.18, 0.12 + depth * 0.3, 0.0, 0.0], [-0.02, 0.30, 0.38], [0.20, 0.10, 0.97]),
        ([-0.14, 0.22, 0.14 + depth * 0.3, 0.62, 0.06], [0.16, 0.28, 0.22], [0.88, 0.15, -0.35]),
    ])
}

/// Raised overhead, brought straight down in front.
fn overhead(depth: f32) -> [GripPose; 3] {
    swing([
        ([0.0, -0.06, -0.16, -0.15, 0.0], [-0.06, 0.76, 0.06], [0.0, 0.75, -0.66]),
        ([-0.10, 0.16, 0.18 + depth * 0.4, -0.02, 0.0], [-0.02, 0.52, 0.36], [0.02, 0.45, 0.89]),
        ([-0.16 - depth * 0.4, 0.26, 0.30 + depth, 0.04, 0.0], [-0.02, 0.20, 0.38], [0.02, -0.45, 0.89]),
    ])
}

/// Heavy: full wind-up behind the head, step in, drive it into the ground.
fn heavy_overhead(depth: f32) -> [GripPose; 3] {
    swing([
        ([0.02, -0.10, -0.24, -0.28, 0.0], [-0.08, 0.80, 0.0], [-0.05, 0.10, -0.99]),
        ([-0.10, 0.22, 0.20 + depth * 0.4, 0.0, 0.0], [0.0, 0.58, 0.40], [0.0, 0.60, 0.80]),
        ([-0.24 - depth * 0.3, 0.34, 0.40 + depth, 0.05, 0.0], [0.0, 0.16, 0.38], [0.0, -0.55, 0.83]),
    ])
}

/// Low left -> high right rising cut.
fn upswing_lr() -> [GripPose; 3] {
    swing([
        ([-0.10, 0.0, 0.18, 0.45, 0.05], [0.10, 0.18, 0.30], [0.55, -0.70, 0.45]),
        ([-0.06, 0.16, 0.08, 0.0, 0.0], [0.0, 0.34, 0.42], [0.0, 0.20, 0.98]),
        ([-0.02, 0.20, -0.08, -0.45, -0.05], [-0.22, 0.60, 0.12], [-0.40, 0.80, -0.45]),
    ])
}

/// Spear thrust: draw back, drive forward, extend.
fn thrust(height: f32, lunge: f32) -> [GripPose; 3] {
    swing([
        ([-0.04, -0.12, 0.0, -0.40, 0.0], [-0.20, 0.18 + height, -0.14], [0.32, 0.06 - height * 0.3, 0.95]),
        ([-0.10, 0.30 + lunge, 0.16, -0.10, 0.0], [-0.08, 0.24 + height, 0.30], [0.16, -height * 0.4, 0.99]),
        ([-0.12, 0.36 + lunge, 0.20, -0.04, 0.0], [-0.06, 0.26 + height, 0.32], [0.14, -height * 0.5, 0.99]),
    ])
}

/// `(wind-up, strike, follow-through)` for a two-handed attack (`0..=2` light combo, `3` heavy,
/// `4` weapon art).
pub(crate) fn attack_keys(fam: TwoHandFamily, tag: u8) -> [GripPose; 3] {
    match (fam, tag) {
        (TwoHandFamily::Blade, 0) => diag_rl(0.0),
        (TwoHandFamily::Blade, 1) => horiz_lr(),
        (TwoHandFamily::Blade, 2) => overhead(0.0),
        (TwoHandFamily::Blade, 3) => heavy_overhead(0.0),
        (TwoHandFamily::Blade, _) => horiz_rl(0.1),
        (TwoHandFamily::Hammer, 0) => diag_rl(0.15),
        (TwoHandFamily::Hammer, 1) => overhead(0.15),
        (TwoHandFamily::Hammer, 2) => upswing_lr(),
        (TwoHandFamily::Hammer, 3) => heavy_overhead(0.20),
        (TwoHandFamily::Hammer, _) => horiz_rl(0.2),
        (TwoHandFamily::Spear, 0) => thrust(0.0, 0.0),
        (TwoHandFamily::Spear, 1) => thrust(0.16, 0.04),
        (TwoHandFamily::Spear, 2) => horiz_rl(0.0),
        (TwoHandFamily::Spear, 3) => thrust(0.06, 0.16),
        (TwoHandFamily::Spear, _) => horiz_rl(0.1),
        (TwoHandFamily::Scythe, 0) => horiz_rl(0.1),
        (TwoHandFamily::Scythe, 1) => horiz_lr(),
        (TwoHandFamily::Scythe, 2) => overhead(0.05),
        (TwoHandFamily::Scythe, 3) => heavy_overhead(0.1),
        (TwoHandFamily::Scythe, _) => horiz_rl(0.25),
    }
}

#[cfg(test)]
mod tests {
    use super::*;


    fn all_poses(fam: TwoHandFamily) -> Vec<(String, GripPose)> {
        let mut v = vec![("idle".to_string(), idle_pose(fam)), ("guard".to_string(), guard_pose(fam))];
        for tag in 0..5u8 {
            for (i, k) in attack_keys(fam, tag).into_iter().enumerate() {
                v.push((format!("atk{tag}.{i}"), k));
            }
        }
        v
    }

    #[test]
    fn both_hands_reach_the_handle_in_every_key() {
        let mut bad = Vec::new();
        for fam in TwoHandFamily::ALL {
            for kind in [WeaponAnimKind::GreatswordSweep, WeaponAnimKind::StraightSword] {
                let off = offhand_local(fam, kind);
                for (name, key) in all_poses(fam) {
                    let p = place(key, off);
                    let r = (p.grip - R_SHOULDER).length();
                    let left = p.grip + p.rot * off;
                    let l = (left - L_SHOULDER).length();
                    if r > R_REACH + 0.01 || l > L_REACH + 0.01 {
                        bad.push(format!("{fam:?}/{kind:?} {name}: right {r:.3} left {l:.3}"));
                    }
                    // Keys should be authored close to reachable: big corrections look wrong.
                    let moved = (p.grip - (key.grip - key.rot * (off * 0.5))).length();
                    if moved > 0.20 {
                        bad.push(format!("{fam:?}/{kind:?} {name}: key needed a {moved:.2} m correction"));
                    }
                }
            }
        }
        assert!(bad.is_empty(), "two-handed keys out of reach:\n{}", bad.join("\n"));
    }

    #[test]
    fn swings_lead_with_the_edge_and_blends_stay_on_the_arc() {
        for fam in TwoHandFamily::ALL {
            for tag in 0..5u8 {
                let k = attack_keys(fam, tag);
                for w in k.windows(2) {
                    let mid = blend(&w[0], &w[1], 0.5);
                    assert!(mid.rot.is_normalized());
                    let tip_a = w[0].rot * Vec3::Y;
                    let tip_b = w[1].rot * Vec3::Y;
                    // Leading edge (+X) points the way the blade travels.
                    let edge = w[0].rot * Vec3::X;
                    if (tip_b - tip_a).length() > 0.2 {
                        assert!(edge.dot(tip_b - tip_a) > -0.05, "{fam:?} tag {tag}: edge trails the swing");
                    }
                }
            }
        }
    }
}
