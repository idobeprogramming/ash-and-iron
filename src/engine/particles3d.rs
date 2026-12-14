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
            particles: Vec::with_capacity(2640),
            decals: Vec::with_capacity(280),
            max_particles: 2600,
            max_decals: 260,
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

    pub fn spawn_water_splash(&mut self, origin: Vec3, intensity: f32) {
        let mut rng = rand::thread_rng();
        let count = ((intensity * 10.0) as usize).clamp(4, 22);
        for _ in 0..count {
            let a = rng.gen_range(0.0..std::f32::consts::TAU);
            let spd = rng.gen_range(1.1..3.2) * intensity.clamp(0.5, 1.8);
            let dir = Vec3::new(a.cos(), rng.gen_range(0.55..1.45), a.sin()).normalize_or_zero();
            self.push_particle(Particle3D {
                pos: origin + Vec3::new(rng.gen_range(-0.22..0.22), 0.08, rng.gen_range(-0.22..0.22)),
                vel: dir * spd,
                gravity: -9.8,
                color: if rng.gen_bool(0.55) {
                    Rgb::new(150, 195, 235)
                } else {
                    Rgb::new(210, 232, 250)
                },
                ch: if rng.gen_bool(0.5) { '~' } else { '.' },
                life: rng.gen_range(0.22..0.52),
                max_life: 0.52,
                emissive: false,
            });
        }
    }

    /// One falling rain streak; `life` is its time to reach the ground.
    pub fn spawn_rain_drop(&mut self, pos: Vec3, vel: Vec3, life: f32) {
        let mut rng = rand::thread_rng();
        let shade = rng.gen_range(0.75..1.0);
        self.push_particle(Particle3D {
            pos,
            vel,
            gravity: 0.0,
            color: Rgb::new((150.0 * shade) as u8, (166.0 * shade) as u8, (192.0 * shade) as u8),
            ch: if vel.x.abs() + vel.z.abs() > 2.2 { '/' } else { '|' },
            life: life.clamp(0.05, 1.2),
            max_life: life.clamp(0.05, 1.2) * 1.6,
            emissive: false,
        });
    }

    /// A raindrop bursting on the ground or on water.
    pub fn spawn_rain_splash(&mut self, pos: Vec3) {
        let mut rng = rand::thread_rng();
        self.push_particle(Particle3D {
            pos,
            vel: Vec3::new(rng.gen_range(-0.4..0.4), rng.gen_range(0.6..1.4), rng.gen_range(-0.4..0.4)),
            gravity: -9.8,
            color: Rgb::new(176, 192, 214),
            ch: if rng.gen_bool(0.5) { '.' } else { ',' },
            life: rng.gen_range(0.10..0.22),
            max_life: 0.22,
            emissive: false,
        });
    }

    pub fn spawn_snow_ambient(&mut self, around: Vec3) {
        let mut rng = rand::thread_rng();
        if !rng.gen_bool(0.55) {
            return;
        }
        let offset = Vec3::new(
            rng.gen_range(-16.0..16.0),
            rng.gen_range(4.0..11.0),
            rng.gen_range(-16.0..16.0),
        );
        self.push_particle(Particle3D {
            pos: around + offset,
            vel: Vec3::new(
                rng.gen_range(-1.1..1.4),
                rng.gen_range(-1.6..-0.6),
                rng.gen_range(-0.8..0.8),
            ),
            gravity: 0.0,
            color: if rng.gen_bool(0.65) {
                Rgb::new(225, 235, 248)
            } else {
                Rgb::new(180, 200, 225)
            },
            ch: if rng.gen_bool(0.45) { '*' } else { '.' },
            life: rng.gen_range(2.8..5.2),
            max_life: 5.2,
            emissive: false,
        });
    }

    pub fn spawn_volcano_ember(&mut self, around: Vec3) {
        let mut rng = rand::thread_rng();
        if !rng.gen_bool(0.5) {
            return;
        }
        let offset = Vec3::new(
            rng.gen_range(-16.0..16.0),
            rng.gen_range(-1.0..6.0),
            rng.gen_range(-16.0..16.0),
        );
        self.push_particle(Particle3D {
            pos: around + offset,
            vel: Vec3::new(
                rng.gen_range(-0.9..0.9),
                rng.gen_range(1.4..3.2),
                rng.gen_range(-0.9..0.9),
            ),
            gravity: 0.25,
            color: if rng.gen_bool(0.6) {
                Rgb::EMBER
            } else {
                Rgb::new(255, 110, 35)
            },
            ch: if rng.gen_bool(0.5) { '^' } else { '*' },
            life: rng.gen_range(1.4..3.0),
            max_life: 3.0,
            emissive: true,
        });
    }

    pub fn spawn_stone_debris(&mut self, origin: Vec3, count: usize) {
        let mut rng = rand::thread_rng();
        for _ in 0..count {
            let dir = Vec3::new(
                rng.gen_range(-1.0..1.0),
                rng.gen_range(0.1..1.5),
                rng.gen_range(-1.0..1.0),
            )
            .normalize_or_zero();
            self.push_particle(Particle3D {
                pos: origin + Vec3::new(rng.gen_range(-0.6..0.6), rng.gen_range(0.2..2.2), rng.gen_range(-0.6..0.6)),
                vel: dir * rng.gen_range(2.5..8.5),
                gravity: -14.0,
                color: if rng.gen_bool(0.5) {
                    Rgb::STONE
                } else {
                    Rgb::ASH
                },
                ch: if rng.gen_bool(0.5) { '#' } else { 'o' },
                life: rng.gen_range(0.45..1.1),
                max_life: 1.1,
                emissive: false,
            });
        }
    }

    pub fn spawn_invader_smoke_vortex(&mut self, origin: Vec3, phase: f32) {
        let mut rng = rand::thread_rng();
        for i in 0..14 {
            let a = phase * 5.0 + (i as f32 / 14.0) * std::f32::consts::TAU;
            let rad = rng.gen_range(0.4..1.45);
            let p = origin + Vec3::new(a.cos() * rad, rng.gen_range(0.1..2.1), a.sin() * rad);
            let tangent = Vec3::new(-a.sin(), 0.75, a.cos()).normalize_or_zero();
            let crimson = rng.gen_bool(0.38);
            self.push_particle(Particle3D {
                pos: p,
                vel: tangent * rng.gen_range(1.6..3.6),
                gravity: 0.4,
                color: if crimson {
                    Rgb::BLOOD
                } else {
                    Rgb::new(28, 18, 32)
                },
                ch: if crimson { '*' } else { '%' },
                life: rng.gen_range(0.45..0.95),
                max_life: 0.95,
                emissive: crimson,
            });
        }
    }

    pub fn spawn_void_motes(&mut self, origin: Vec3) {
        let mut rng = rand::thread_rng();
        if !rng.gen_bool(0.45) {
            return;
        }
        let off = Vec3::new(
            rng.gen_range(-0.75..0.75),
            rng.gen_range(-0.35..0.55),
            rng.gen_range(-0.75..0.75),
        );
        self.push_particle(Particle3D {
            pos: origin + off,
            vel: -off * 1.9,
            gravity: 0.0,
            color: if rng.gen_bool(0.4) {
                Rgb::new(155, 85, 245)
            } else {
                Rgb::new(16, 6, 26)
            },
            ch: if rng.gen_bool(0.5) { '.' } else { '~' },
            life: 0.42,
            max_life: 0.42,
            emissive: true,
        });
    }

    pub fn spawn_cape_fire(&mut self, origin: Vec3, magma: bool) {
        let mut rng = rand::thread_rng();
        if !rng.gen_bool(0.55) {
            return;
        }
        self.push_particle(Particle3D {
            pos: origin + Vec3::new(rng.gen_range(-0.28..0.28), rng.gen_range(-0.2..0.2), rng.gen_range(-0.28..0.28)),
            vel: Vec3::new(rng.gen_range(-0.4..0.4), rng.gen_range(0.8..2.2), rng.gen_range(-0.4..0.4)),
            gravity: 0.2,
            color: if magma {
                Rgb::new(255, 95, 25)
            } else {
                Rgb::EMBER
            },
            ch: if rng.gen_bool(0.5) { '^' } else { '\'' },
            life: rng.gen_range(0.28..0.65),
            max_life: 0.65,
            emissive: true,
        });
    }

    /// Glowing puffs shed behind an in-flight projectile or spell.
    pub fn spawn_projectile_trail(&mut self, pos: Vec3, vel: Vec3, color: Rgb, count: usize, ch_a: char, ch_b: char) {
        let mut rng = rand::thread_rng();
        let back = -vel.normalize_or_zero();
        for _ in 0..count {
            let jitter = Vec3::new(
                rng.gen_range(-0.08..0.08),
                rng.gen_range(-0.08..0.08),
                rng.gen_range(-0.08..0.08),
            );
            self.push_particle(Particle3D {
                pos: pos + back * rng.gen_range(0.1..0.5) + jitter,
                vel: back * rng.gen_range(0.3..1.2) + jitter * 4.0,
                gravity: 0.4,
                color,
                ch: if rng.gen_bool(0.5) { ch_a } else { ch_b },
                life: rng.gen_range(0.18..0.4),
                max_life: 0.4,
                emissive: true,
            });
        }
    }

    pub fn spawn_spell_burst(&mut self, origin: Vec3, color: Rgb, count: usize) {
        let mut rng = rand::thread_rng();
        for _ in 0..count {
            let dir = Vec3::new(
                rng.gen_range(-1.0..1.0),
                rng.gen_range(-0.4..1.1),
                rng.gen_range(-1.0..1.0),
            )
            .normalize_or_zero();
            self.push_particle(Particle3D {
                pos: origin,
                vel: dir * rng.gen_range(2.2..9.5),
                gravity: -1.5,
                color,
                ch: if rng.gen_bool(0.5) { '*' } else { '+' },
                life: rng.gen_range(0.25..0.68),
                max_life: 0.68,
                emissive: true,
            });
        }
    }

    /// Warm flickering torch/campfire flame core + rising ember spark.
    pub fn spawn_torch_flame(&mut self, origin: Vec3) {
        let mut rng = rand::thread_rng();
        let ch = match rng.gen_range(0..3) {
            0 => '^',
            1 => '*',
            _ => '\'',
        };
        let col = if rng.gen_bool(0.35) {
            Rgb::new(255, 225, 130)
        } else {
            Rgb::EMBER
        };
        self.push_particle(Particle3D {
            pos: origin + Vec3::new(rng.gen_range(-0.14..0.14), 0.0, rng.gen_range(-0.14..0.14)),
            vel: Vec3::new(
                rng.gen_range(-0.35..0.35),
                rng.gen_range(1.1..2.4),
                rng.gen_range(-0.35..0.35),
            ),
            gravity: 0.45,
            color: col,
            ch,
            life: rng.gen_range(0.28..0.62),
            max_life: 0.62,
            emissive: true,
        });
    }

    /// Slow rising chimney smoke column from towns & taverns (visible from Frostpeak Summit!).
    pub fn spawn_chimney_smoke(&mut self, origin: Vec3) {
        let mut rng = rand::thread_rng();
        let ch = match rng.gen_range(0..3) {
            0 => 'o',
            1 => 'O',
            _ => '~',
        };
        let shade = rng.gen_range(115..165);
        self.push_particle(Particle3D {
            pos: origin + Vec3::new(rng.gen_range(-0.35..0.35), 0.0, rng.gen_range(-0.35..0.35)),
            vel: Vec3::new(
                rng.gen_range(0.35..0.95),
                rng.gen_range(1.3..2.1),
                rng.gen_range(-0.3..0.3),
            ),
            gravity: 0.08,
            color: Rgb::new(shade, shade, shade + 8),
            ch,
            life: rng.gen_range(2.6..4.8),
            max_life: 4.8,
            emissive: false,
        });
    }

    /// Drifting low ground-hugging mist wisp in graveyards, swamps, valleys & catacombs.
    pub fn spawn_ground_fog_wisp(&mut self, center: Vec3, radius: f32, color: Rgb) {
        let mut rng = rand::thread_rng();
        let ang = rng.gen_range(0.0..std::f32::consts::TAU);
        let r = rng.gen_range(1.5..radius.max(2.0));
        self.push_particle(Particle3D {
            pos: Vec3::new(
                center.x + ang.cos() * r,
                center.y + rng.gen_range(0.15..1.1),
                center.z + ang.sin() * r,
            ),
            vel: Vec3::new(
                rng.gen_range(-0.55..0.55),
                rng.gen_range(-0.04..0.10),
                rng.gen_range(-0.55..0.55),
            ),
            gravity: 0.0,
            color,
            ch: if rng.gen_bool(0.6) { '~' } else { '.' },
            life: rng.gen_range(1.8..3.4),
            max_life: 3.4,
            emissive: false,
        });
    }

    /// Fluttering autumn/woodland leaves in Whispering Woods & Ashenvale.
    pub fn spawn_falling_leaf(&mut self, center: Vec3, radius: f32, color: Rgb) {
        let mut rng = rand::thread_rng();
        let ang = rng.gen_range(0.0..std::f32::consts::TAU);
        let r = rng.gen_range(1.0..radius.max(2.0));
        let ch = match rng.gen_range(0..3) {
            0 => ',',
            1 => '\'',
            _ => 'v',
        };
        self.push_particle(Particle3D {
            pos: Vec3::new(
                center.x + ang.cos() * r,
                center.y + rng.gen_range(3.5..8.5),
                center.z + ang.sin() * r,
            ),
            vel: Vec3::new(
                rng.gen_range(-0.9..0.9),
                rng.gen_range(-1.1..-0.45),
                rng.gen_range(-0.9..0.9),
            ),
            gravity: -0.12,
            color,
            ch,
            life: rng.gen_range(2.2..4.2),
            max_life: 4.2,
            emissive: false,
        });
    }

    /// Bobbing golden-green firefly / lantern mote in towns, forests, and lakesides.
    pub fn spawn_firefly(&mut self, center: Vec3, radius: f32) {
        let mut rng = rand::thread_rng();
        let ang = rng.gen_range(0.0..std::f32::consts::TAU);
        let r = rng.gen_range(1.2..radius.max(2.0));
        let col = if rng.gen_bool(0.55) {
            Rgb::new(220, 245, 130)
        } else {
            Rgb::new(255, 200, 110)
        };
        self.push_particle(Particle3D {
            pos: Vec3::new(
                center.x + ang.cos() * r,
                center.y + rng.gen_range(0.6..2.6),
                center.z + ang.sin() * r,
            ),
            vel: Vec3::new(
                rng.gen_range(-0.45..0.45),
                rng.gen_range(-0.2..0.35),
                rng.gen_range(-0.45..0.45),
            ),
            gravity: 0.0,
            color: col,
            ch: if rng.gen_bool(0.5) { '*' } else { '.' },
            life: rng.gen_range(1.4..2.8),
            max_life: 2.8,
            emissive: true,
        });
    }

    /// Cozy crackling sparks inside tavern hearths & blacksmith forges.
    pub fn spawn_hearth_sparks(&mut self, origin: Vec3) {
        let mut rng = rand::thread_rng();
        for _ in 0..2 {
            self.push_particle(Particle3D {
                pos: origin + Vec3::new(rng.gen_range(-0.45..0.45), 0.15, rng.gen_range(-0.25..0.25)),
                vel: Vec3::new(
                    rng.gen_range(-0.4..0.4),
                    rng.gen_range(1.2..2.6),
                    rng.gen_range(-0.4..0.4),
                ),
                gravity: -0.6,
                color: if rng.gen_bool(0.5) { Rgb::EMBER } else { Rgb::GOLD },
                ch: if rng.gen_bool(0.6) { '\'' } else { '^' },
                life: rng.gen_range(0.4..0.95),
                max_life: 0.95,
                emissive: true,
            });
        }
    }
}
