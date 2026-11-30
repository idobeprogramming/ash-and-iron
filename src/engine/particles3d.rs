use crate::engine::terminal::Rgb;
use glam::Vec3;
use rand::Rng;

#[derive(Debug, Clone)]
pub struct Particle3D {
    pub pos: Vec3,
    pub vel: Vec3,
    pub gravity: f32,
    pub color: Rgb,
    pub ch: char,
    pub life: f32,
    pub max_life: f32,
    pub emissive: bool,
}

/// Persistent ground decals (blood splatters, scorch marks) rendered in 3D until resting at a Spike Tomb.
#[derive(Debug, Clone)]
pub struct GroundDecal {
    pub pos: Vec3,
    pub radius: f32,
    pub color: Rgb,
    pub ch: char,
    pub ttl: Option<f32>, // None = persists until Spike Tomb rest
}

pub struct ParticleSystem3D {
    pub particles: Vec<Particle3D>,
    pub decals: Vec<GroundDecal>,
    max_particles: usize,
    max_decals: usize,
}

impl ParticleSystem3D {
    pub fn new() -> Self {
        Self {
            particles: Vec::with_capacity(512),
            decals: Vec::with_capacity(180),
            max_particles: 450,
            max_decals: 160,
        }
    }

    pub fn clear_decals(&mut self) {
        self.decals.clear();
    }

    pub fn update(&mut self, dt: f32) {
        for p in &mut self.particles {
            p.vel.y += p.gravity * dt;
            p.pos += p.vel * dt;
            p.life -= dt;
        }
        self.particles.retain(|p| p.life > 0.0);

        for d in &mut self.decals {
            if let Some(ref mut t) = d.ttl {
                *t -= dt;
            }
        }
        self.decals.retain(|d| d.ttl.map_or(true, |t| t > 0.0));
    }

    fn push_particle(&mut self, p: Particle3D) {
        if self.particles.len() >= self.max_particles {
            self.particles.swap_remove(0);
        }
        self.particles.push(p);
    }

    pub fn spawn_blood_burst(&mut self, origin: Vec3, floor_y: f32, count: usize, intense: bool) {
        let mut rng = rand::thread_rng();
        for _ in 0..count {
            let dir = Vec3::new(
                rng.gen_range(-1.0..1.0),
                rng.gen_range(0.2..1.4),
                rng.gen_range(-1.0..1.0),
            )
            .normalize_or_zero();
            let speed = if intense {
                rng.gen_range(2.2..6.5)
            } else {
                rng.gen_range(1.2..4.2)
            };
            self.push_particle(Particle3D {
                pos: origin,
                vel: dir * speed,
                gravity: -9.5,
                color: if rng.gen_bool(0.65) {
                    Rgb::BLOOD
                } else {
                    Rgb::DARK_BLOOD
                },
                ch: if rng.gen_bool(0.5) { '*' } else { '.' },
                life: rng.gen_range(0.3..0.75),
                max_life: 0.75,
                emissive: false,
            });
        }

        // Persistent bloodstain decal on the floor
        if self.decals.len() >= self.max_decals {
            self.decals.remove(0);
        }
        self.decals.push(GroundDecal {
            pos: Vec3::new(
                origin.x + rng.gen_range(-0.4..0.4),
                floor_y + 0.04,
                origin.z + rng.gen_range(-0.4..0.4),
            ),
            radius: if intense { 0.85 } else { 0.45 },
            color: Rgb::DARK_BLOOD,
            ch: '~',
            ttl: None,
        });
    }

    pub fn spawn_sparks(&mut self, origin: Vec3, color: Rgb, count: usize) {
        let mut rng = rand::thread_rng();
        for _ in 0..count {
            let dir = Vec3::new(
                rng.gen_range(-1.0..1.0),
                rng.gen_range(0.1..1.2),
                rng.gen_range(-1.0..1.0),
            )
            .normalize_or_zero();
            self.push_particle(Particle3D {
                pos: origin,
                vel: dir * rng.gen_range(3.0..8.0),
                gravity: -7.0,
                color,
                ch: if rng.gen_bool(0.5) { '+' } else { '*' },
                life: rng.gen_range(0.18..0.45),
                max_life: 0.45,
                emissive: true,
            });
        }
    }

    pub fn spawn_flashbang_blast(&mut self, origin: Vec3) {
        let mut rng = rand::thread_rng();
        for _ in 0..48 {
            let dir = Vec3::new(
                rng.gen_range(-1.0..1.0),
                rng.gen_range(-0.2..1.0),
                rng.gen_range(-1.0..1.0),
            )
            .normalize_or_zero();
            self.push_particle(Particle3D {
                pos: origin,
                vel: dir * rng.gen_range(4.0..14.0),
                gravity: -1.2,
                color: if rng.gen_bool(0.7) {
                    Rgb::FLASH_WHITE
                } else {
                    Rgb::GOLD
                },
                ch: if rng.gen_bool(0.5) { '@' } else { '*' },
                life: rng.gen_range(0.35..0.95),
                max_life: 0.95,
                emissive: true,
            });
        }
        if self.decals.len() >= self.max_decals {
            self.decals.remove(0);
        }
        self.decals.push(GroundDecal {
            pos: Vec3::new(origin.x, origin.y - 0.65, origin.z),
            radius: 1.6,
            color: Rgb::FLASH_WHITE,
            ch: '*',
            ttl: Some(15.0),
        });
    }

    pub fn spawn_shockwave_ring(&mut self, origin: Vec3, radius: f32, color: Rgb, count: usize) {
        for i in 0..count {
            let a = (i as f32 / count as f32) * std::f32::consts::TAU;
            let dir = Vec3::new(a.cos(), 0.15, a.sin());
            self.push_particle(Particle3D {
                pos: origin + Vec3::new(0.0, 0.12, 0.0),
                vel: dir * (radius * 2.4),
                gravity: -2.0,
                color,
                ch: '#',
                life: 0.42,
                max_life: 0.42,
                emissive: true,
            });
        }
    }

    pub fn spawn_ambient_ash(&mut self, around: Vec3, outdoor: bool) {
        let mut rng = rand::thread_rng();
        if !rng.gen_bool(if outdoor { 0.35 } else { 0.10 }) {
            return;
        }
        let offset = Vec3::new(
            rng.gen_range(-12.0..12.0),
            rng.gen_range(3.5..9.0),
            rng.gen_range(-12.0..12.0),
        );
        self.push_particle(Particle3D {
            pos: around + offset,
            vel: Vec3::new(
                rng.gen_range(-0.6..0.9),
                rng.gen_range(-1.1..-0.4),
                rng.gen_range(-0.6..0.6),
            ),
            gravity: 0.0,
            color: if rng.gen_bool(0.15) {
                Rgb::EMBER
            } else {
                Rgb::ASH
            },
            ch: if rng.gen_bool(0.35) { ',' } else { '.' },
            life: rng.gen_range(2.5..5.0),
            max_life: 5.0,
            emissive: false,
        });
    }

    pub fn spawn_ember(&mut self, origin: Vec3, color: Rgb) {
        let mut rng = rand::thread_rng();
        if !rng.gen_bool(0.25) {
            return;
        }
        self.push_particle(Particle3D {
            pos: origin
                + Vec3::new(
                    rng.gen_range(-0.35..0.35),
                    rng.gen_range(0.1..0.5),
                    rng.gen_range(-0.35..0.35),
                ),
            vel: Vec3::new(
                rng.gen_range(-0.3..0.3),
                rng.gen_range(0.9..2.1),
                rng.gen_range(-0.3..0.3),
            ),
            gravity: 0.1,
            color,
            ch: if rng.gen_bool(0.5) { '^' } else { '\'' },
            life: rng.gen_range(0.6..1.4),
            max_life: 1.4,
            emissive: true,
        });
    }

    pub fn spawn_fire_patch(&mut self, origin: Vec3, floor_y: f32) {
        self.spawn_shockwave_ring(origin, 2.5, Rgb::EMBER, 18);
        if self.decals.len() >= self.max_decals {
            self.decals.remove(0);
        }
        self.decals.push(GroundDecal {
            pos: Vec3::new(origin.x, floor_y + 0.06, origin.z),
            radius: 1.8,
            color: Rgb::EMBER,
            ch: '^',
            ttl: Some(4.5),
        });
    }
}
