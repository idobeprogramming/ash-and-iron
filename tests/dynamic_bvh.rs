//! Correctness checks for the per-frame dynamic BVH (enemies, player, FX).
use ash_and_iron::engine::raytracer::{BvhNode, GpuTri, RtScene};
use ash_and_iron::engine::renderer3d::Triangle3D;
use ash_and_iron::engine::terminal::Rgb;
use glam::{Mat4, Vec3};

struct Rng(u64);
impl Rng {
    fn f(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % 1_000_000) as f32 / 1_000_000.0
    }
}

fn tri(a: Vec3, b: Vec3, c: Vec3) -> Triangle3D {
    let mut t = Triangle3D::new(a, b, c, Rgb::new(120, 120, 120), 0);
    t.double_sided = true;
    t
}

/// Clusters of small tris (like enemy meshes) + a few large ones + exact duplicates.
fn sample_tris(rng: &mut Rng, clusters: usize, per: usize) -> Vec<Triangle3D> {
    let mut out = Vec::new();
    for _ in 0..clusters {
        let base = Vec3::new(rng.f() * 200.0 - 100.0, rng.f() * 4.0, rng.f() * 200.0 - 100.0);
        for _ in 0..per {
            let c = base + Vec3::new(rng.f() - 0.5, rng.f() * 2.0, rng.f() - 0.5);
            let a = c + Vec3::new(rng.f() * 0.3, rng.f() * 0.3, rng.f() * 0.3);
            let b = c + Vec3::new(-rng.f() * 0.3, rng.f() * 0.3, -rng.f() * 0.3);
            out.push(tri(c, a, b));
        }
    }
    // Degenerate stack: identical triangles (forces the median fallback).
    for _ in 0..37 {
        out.push(tri(Vec3::new(5.0, 1.0, 5.0), Vec3::new(5.5, 1.0, 5.0), Vec3::new(5.0, 1.5, 5.0)));
    }
    // A couple of large ribbons spanning many clusters.
    out.push(tri(Vec3::new(-90.0, 0.5, -90.0), Vec3::new(90.0, 0.5, -90.0), Vec3::new(0.0, 6.0, 90.0)));
    out
}

fn build(tris: &[Triangle3D]) -> RtScene {
    let mut sc = RtScene::empty();
    sc.begin_dynamic();
    sc.push_dynamic_triangles(tris, Mat4::IDENTITY, None, 0.0);
    sc.finalize_dynamic();
    sc
}

fn contains(n: &BvhNode, p: [f32; 3]) -> bool {
    (0..3).all(|k| p[k] >= n.aabb_min[k] - 1e-4 && p[k] <= n.aabb_max[k] + 1e-4)
}

fn check_node(nodes: &[BvhNode], tris: &[GpuTri], idx: usize, seen: &mut [u32]) {
    let n = &nodes[idx];
    if n.count > 0 {
        for t in &tris[n.left_or_first as usize..(n.left_or_first + n.count) as usize] {
            let v0 = Vec3::from(t.v0);
            for v in [v0, v0 + Vec3::from(t.e1), v0 + Vec3::from(t.e2)] {
                assert!(contains(n, v.to_array()), "leaf {idx} does not contain its triangle");
            }
        }
        for i in n.left_or_first..n.left_or_first + n.count {
            seen[i as usize] += 1;
        }
    } else {
        for c in [n.left_or_first as usize, n.left_or_first as usize + 1] {
            assert!(c < nodes.len());
            assert!(contains(n, nodes[c].aabb_min) && contains(n, nodes[c].aabb_max), "child {c} escapes parent {idx}");
            check_node(nodes, tris, c, seen);
        }
    }
}

#[test]
fn dynamic_bvh_bounds_cover_every_triangle_exactly_once() {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    for &(clusters, per) in &[(0usize, 0usize), (1, 1), (1, 5), (3, 7), (40, 180)] {
        let tris = sample_tris(&mut rng, clusters, per);
        let sc = build(&tris);
        let mut gpu = Vec::new();
        sc.write_dyn_gpu_tris(&mut gpu);
        assert_eq!(gpu.len(), tris.len());
        let mut seen = vec![0u32; gpu.len()];
        check_node(sc.dyn_nodes(), &gpu, 0, &mut seen);
        assert!(seen.iter().all(|&s| s == 1), "every triangle must sit in exactly one leaf");
    }
}

#[test]
fn dynamic_bvh_closest_hit_matches_brute_force() {
    let mut rng = Rng(0xDEAD_BEEF_1234_5678);
    let tris = sample_tris(&mut rng, 40, 180);
    let sc = build(&tris);
    // Möller–Trumbore over every source triangle (all double-sided).
    let brute = |o: Vec3, d: Vec3| -> Option<f32> {
        let mut best: Option<f32> = None;
        for t in &tris {
            let e1 = t.v[1] - t.v[0];
            let e2 = t.v[2] - t.v[0];
            let p = d.cross(e2);
            let det = e1.dot(p);
            if det.abs() < 1e-9 {
                continue;
            }
            let inv = 1.0 / det;
            let s = o - t.v[0];
            let u = s.dot(p) * inv;
            if !(0.0..=1.0).contains(&u) {
                continue;
            }
            let q = s.cross(e1);
            let v = d.dot(q) * inv;
            if v < 0.0 || u + v > 1.0 {
                continue;
            }
            let tt = e2.dot(q) * inv;
            if tt > 1e-4 && best.map_or(true, |b| tt < b) {
                best = Some(tt);
            }
        }
        best
    };
    let mut hits = 0;
    for i in 0..300 {
        // Aim most rays at a random triangle so they mostly hit something.
        let target = if i % 4 == 0 {
            Vec3::new(rng.f() * 200.0 - 100.0, rng.f() * 6.0, rng.f() * 200.0 - 100.0)
        } else {
            let t = &tris[(rng.f() * tris.len() as f32) as usize % tris.len()];
            (t.v[0] + t.v[1] + t.v[2]) / 3.0
        };
        let origin = Vec3::new(rng.f() * 260.0 - 130.0, 3.0 + rng.f() * 20.0, rng.f() * 260.0 - 130.0);
        let dir = (target - origin).normalize();
        let got = sc.closest_hit(origin, dir, 1e4).map(|h| h.t);
        let want = brute(origin, dir);
        match (got, want) {
            (Some(a), Some(b)) => {
                assert!((a - b).abs() < 1e-3, "ray {i}: bvh t={a} brute t={b}");
                hits += 1;
            }
            (None, None) => {}
            _ => panic!("ray {i}: bvh {got:?} vs brute {want:?}"),
        }
    }
    assert!(hits > 150, "test rays should mostly hit ({hits})");
}
