//! 3D combat resolution, Flashbang room illumination, 3D projectiles,
//! boss weaknesses, bleed/burn/frost statuses, backstab/riposte, hitstop, and rumble.

use crate::engine::audio::{ElementSoundKind, HitSoundKind, MonsterVoiceIntent, SoundEvent};
use crate::engine::input::RumbleKind;
use crate::engine::particles3d::ParticleSystem3D;
use crate::engine::raytracer::RtScene;
use crate::engine::renderer3d::PointLight;
use crate::engine::terminal::Rgb;
use crate::game::armors::ArmorId;
use crate::game::enemies::{Enemy, EnemyAiState, EnemyArchetype, EnemyAttackKind};
use crate::game::items::{
    flashbang_intensity_at, FLASHBANG_AMBIENT_BOOST, FLASHBANG_BLIND_DURATION_SEC,
    FLASHBANG_EXPOSE_DURATION_SEC, FLASHBANG_ILLUMINATION_DURATION_SEC,
    FLASHBANG_ILLUMINATION_INTENSITY, FLASHBANG_ILLUMINATION_RADIUS,
    FLASHBANG_STAGGER_DURATION_SEC, PITCH_FIREBOMB_BURN_BUILDUP, PITCH_FIREBOMB_DAMAGE,
    PITCH_FIREBOMB_RADIUS, THROWING_DAGGER_DAMAGE, THROWING_DAGGER_POISE_DAMAGE,
};
use crate::game::magic::{compute_spell_power, SpellDelivery};
use crate::game::player::{AttackKind, Player, PlayerAction};
use crate::game::shields::{compute_shield_bash, HandEquipment};
use crate::game::weapons::{compute_weapon_damage, DamageType, ElementKind, StatusKind, WeaponArtKind, WeaponId};
use crate::game::world3d::{World3D, ZoneId};
use glam::Vec3;

#[derive(Debug, Clone)]
pub struct ActiveFlashbang {
    pub pos: Vec3,
    pub zone: ZoneId,
    pub elapsed_sec: f32,
    pub duration_sec: f32,
    pub base_intensity: f32,
}

impl ActiveFlashbang {
    pub fn remaining_sec(&self) -> f32 {
        (self.duration_sec - self.elapsed_sec).max(0.0)
    }

    pub fn normalized_intensity(&self) -> f32 {
        if self.duration_sec >= FLASHBANG_ILLUMINATION_DURATION_SEC - 0.1 {
            flashbang_intensity_at(self.elapsed_sec) * self.base_intensity
        } else {
            let t = (1.0 - self.elapsed_sec / self.duration_sec.max(0.01)).clamp(0.0, 1.0);
            t.powf(0.65) * self.base_intensity
        }
    }
}

#[derive(Debug, Clone)]
pub struct ActiveFirePatch {
    pub pos: Vec3,
    pub zone: ZoneId,
    pub radius: f32,
    pub remaining_sec: f32,
    pub tick_acc: f32,
    pub color: Rgb,
    pub from_player: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectileKind {
    Flashbang,
    Firebomb,
    ThrowingDagger,
    ArcaneBolt,
    CrossbowBolt,
    ExplosiveBolt,
    PaleFlameWave,
    EnemyCrossbowBolt,
    TrapDart,
}

#[derive(Debug, Clone)]
pub struct Projectile3D {
    pub kind: ProjectileKind,
    pub pos: Vec3,
    pub vel: Vec3,
    pub gravity: f32,
    pub damage: f32,
    pub poise_damage: f32,
    pub damage_type: DamageType,
    pub element: ElementKind,
    pub color: Rgb,
    pub life: f32,
    pub from_player: bool,
    pub zone: ZoneId,
}

#[derive(Debug, Default)]
pub struct CombatOutcomes {
    pub hitstop_sec: f32,
    pub shake_intensity: f32,
    pub shake_duration: f32,
    pub flash_tint: Option<(Rgb, f32)>,
    pub rumble: Option<RumbleKind>,
    pub events: Vec<String>,
    pub sounds: Vec<(SoundEvent, Option<Vec3>)>,
    pub interaction_msg: Option<String>,
    pub boss_defeated: Option<(usize, WeaponId)>,
    pub player_died: bool,
}

impl CombatOutcomes {
    pub fn add_rumble(&mut self, kind: RumbleKind) {
        self.rumble = Some(kind);
    }

    pub fn add_sound(&mut self, ev: SoundEvent, world_pos: Option<Vec3>) {
        self.sounds.push((ev, world_pos));
    }
}

/// Detonates a Lumen Flashbang at `origin` in `zone`: floods the room with light for ~15s,
/// reveals & staggers Shadow Stalkers and Syrith, and interrupts Vaelor's Phase 2 darkness cast.
pub fn detonate_flashbang(
    origin: Vec3,
    zone: ZoneId,
    flashbangs: &mut Vec<ActiveFlashbang>,
    enemies: &mut [Enemy],
    particles: &mut ParticleSystem3D,
    out: &mut CombatOutcomes,
) {
    flashbangs.push(ActiveFlashbang {
        pos: origin + Vec3::new(0.0, 0.9, 0.0),
        zone,
        elapsed_sec: 0.0,
        duration_sec: FLASHBANG_ILLUMINATION_DURATION_SEC,
        base_intensity: 1.0,
    });
    particles.spawn_flashbang_blast(origin + Vec3::new(0.0, 0.8, 0.0));
    out.flash_tint = Some((Rgb::FLASH_WHITE, 0.88));
    out.shake_intensity = out.shake_intensity.max(0.28);
    out.shake_duration = out.shake_duration.max(0.32);
    out.add_rumble(RumbleKind::Flashbang);

    for e in enemies.iter_mut() {
        if !e.alive || e.zone != zone {
            continue;
        }
        let dist = e.pos.distance(origin);
        if dist <= FLASHBANG_ILLUMINATION_RADIUS || e.zone == zone {
            e.illuminated = true;
            e.illuminated_timer = FLASHBANG_EXPOSE_DURATION_SEC;
            e.targetable = true;
            e.blinded = true;
            e.blind_timer = FLASHBANG_BLIND_DURATION_SEC;
            e.add_status_tag(StatusKind::Blind);

            // Interrupt Vaelor's Phase 2 darkness cast
            if e.archetype == EnemyArchetype::Vaelor
                && e.phase >= 2
                && e.active_windup_kind() == Some(EnemyAttackKind::DarknessCast)
            {
                e.ai_state = EnemyAiState::Staggered {
                    remaining_ms: 1900,
                    parried: false,
                };
                out.events
                    .push("Flashbang interrupted Vaelor darkness cast".to_string());
            } else if matches!(
                e.archetype,
                EnemyArchetype::Syrith | EnemyArchetype::ShadowStalker | EnemyArchetype::HollowHusk
            ) || dist <= 16.0
            {
                let stagger_ms = (FLASHBANG_STAGGER_DURATION_SEC * 1000.0) as u32;
                e.ai_state = EnemyAiState::Staggered {
                    remaining_ms: stagger_ms,
                    parried: false,
                };
            }
        }
    }

    out.events
        .push("Lumen Flashbang detonated (~15s illumination)".to_string());
}

/// Applies direct damage + status + poise + boss weaknesses/drops to a single enemy.
#[allow(clippy::too_many_arguments)]
pub fn apply_damage_to_enemy(
    enemy: &mut Enemy,
    player: &mut Player,
    raw_damage: f32,
    poise_damage: f32,
    dmg_type: DamageType,
    element: ElementKind,
    status: Option<(StatusKind, f32)>,
    is_heavy: bool,
    is_backstab_angle: bool,
    armor_crack_mult: f32,
    defeated_bosses: &mut [bool],
    particles: &mut ParticleSystem3D,
    out: &mut CombatOutcomes,
) -> f32 {
    if !enemy.alive {
        return 0.0;
    }

    // Concealed Shadow Stalker cannot be hit cleanly in pitch darkness until illuminated
    if enemy.is_concealed() {
        out.interaction_msg = Some(if enemy.phantom {
            "Your blade passes through something cold... light it up!".to_string()
        } else {
            "Shadow Stalker concealed in darkness".to_string()
        });
        return 0.0;
    }

    let mut mult = enemy.weakness_multiplier(dmg_type, element, is_heavy);
    let mut is_crit = false;

    // Riposte on parried target
    if enemy.is_parried() {
        let crit = player.active_weapon().stats().crit_multiplier.max(1.4);
        mult *= 2.0 * crit;
        enemy.ai_state = EnemyAiState::Recover { remaining_ms: 420 };
        player.ripostes_landed += 1;
        is_crit = true;
        out.events.push("Landed Riposte".to_string());
    } else if is_backstab_angle && !enemy.archetype.is_boss() && enemy.archetype != EnemyArchetype::AshHound {
        let crit = player.active_weapon().stats().crit_multiplier.max(1.4);
        mult *= 1.75 * crit;
        player.backstabs_landed += 1;
        is_crit = true;
        out.events.push("Landed Backstab".to_string());
    }

    // Black Iron Knight guard break on Strike / Heavy
    if enemy.archetype == EnemyArchetype::BlackIronKnight && (dmg_type == DamageType::Strike || is_heavy) {
        if enemy.guarding || !enemy.is_staggered() {
            out.events.push("BlackIronKnight guard broken".to_string());
        }
        enemy.guarding = false;
        enemy.ai_state = EnemyAiState::Staggered {
            remaining_ms: 1500,
            parried: false,
        };
    }

    // Malakor carapace armor cracking on Fire or Strike / Heavy
    if enemy.archetype == EnemyArchetype::Malakor && !enemy.armor_cracked {
        let crack_power = if element == ElementKind::Fire {
            100.0
        } else if dmg_type == DamageType::Strike || is_heavy {
            65.0 * armor_crack_mult.max(1.0)
        } else {
            12.0
        };
        enemy.armor_integrity = (enemy.armor_integrity - crack_power).max(0.0);
        if enemy.armor_integrity <= 0.0 || element == ElementKind::Fire || dmg_type == DamageType::Strike || is_heavy {
            enemy.armor_cracked = true;
            enemy.armor_integrity = 0.0;
            let cause = if element == ElementKind::Fire { "Fire" } else { "Strike" };
            out.events
                .push(format!("Malakor armor cracked by {}", cause));
            particles.spawn_sparks(enemy.pos + Vec3::new(0.0, 1.5, 0.0), Rgb::EMBER, 24);
            out.shake_intensity = out.shake_intensity.max(0.32);
            out.shake_duration = out.shake_duration.max(0.30);
        }
    }

    let mut total_dmg = (raw_damage * mult).max(1.0);

    // Status effects (Bleed, Burn, Frost)
    if let Some((sk, amount)) = status {
        enemy.add_status_tag(sk);
        match sk {
            StatusKind::Bleed => {
                enemy.bleed_buildup += amount;
                if enemy.bleed_buildup >= 80.0 {
                    enemy.bleed_buildup = 0.0;
                    let burst = (enemy.max_hp * 0.14).clamp(45.0, 110.0);
                    total_dmg += burst;
                    particles.spawn_blood_burst(enemy.pos + Vec3::Y, enemy.pos.y, 24, true);
                    out.events
                        .push(format!("Hemorrhage burst on {}", enemy.archetype.code_name()));
                }
            }
            StatusKind::Burn => {
                enemy.burn_timer = 5.0;
            }
            StatusKind::Frost => {
                enemy.frost_timer = 7.0;
            }
            StatusKind::Blind => {
                enemy.blinded = true;
                enemy.blind_timer = FLASHBANG_BLIND_DURATION_SEC;
            }
        }
    }

    enemy.hp = (enemy.hp - total_dmg).max(0.0);
    enemy.hit_flash_timer = 0.14;
    particles.spawn_blood_burst(enemy.pos + Vec3::new(0.0, 1.1, 0.0), enemy.pos.y, 12, is_crit || is_heavy);

    // Poise break -> Stagger
    enemy.poise = (enemy.poise - poise_damage).max(0.0);
    if enemy.poise <= 0.0 && !enemy.is_staggered() && !crate::game::enemy_ai::has_hyper_armor(enemy) {
        enemy.poise = enemy.max_poise;
        enemy.ai_state = EnemyAiState::Staggered {
            remaining_ms: 1400,
            parried: false,
        };
        particles.spawn_sparks(enemy.pos + Vec3::new(0.0, 1.3, 0.0), Rgb::GOLD, 12);
    }

    // Hitstop & rumble (scaled with weapon weight so heavy weapons feel thunderous)
    let weight_norm = ((player.active_weapon().stats().weight - 4.0) / 17.0).clamp(0.0, 1.0);
    let weight_hitstop = weight_norm * 0.020;
    let weight_shake = weight_norm * 0.09;
    out.hitstop_sec = out.hitstop_sec.max(if is_crit {
        0.065 + weight_hitstop * 0.5
    } else if is_heavy {
        0.045 + weight_hitstop
    } else {
        0.024 + weight_hitstop * 0.85
    });
    out.shake_intensity = out.shake_intensity.max(if is_crit {
        0.24 + weight_shake * 0.5
    } else if is_heavy {
        0.16 + weight_shake
    } else {
        0.07 + weight_shake * 0.8
    });
    out.shake_duration = out.shake_duration.max(0.16);
    out.add_rumble(if is_crit || is_heavy {
        RumbleKind::HeavyHit
    } else {
        RumbleKind::LightHit
    });
    let hit_snd_kind = match dmg_type {
        DamageType::Slash => HitSoundKind::Slash,
        DamageType::Thrust => HitSoundKind::Thrust,
        DamageType::Strike | DamageType::Arcane => HitSoundKind::Strike,
    };
    let elem_snd_kind = match element {
        ElementKind::Fire => ElementSoundKind::Fire,
        ElementKind::Frost => ElementSoundKind::Frost,
        ElementKind::Physical => ElementSoundKind::Physical,
        _ => ElementSoundKind::Arcane,
    };
    out.add_sound(
        SoundEvent::WeaponHitEnemy {
            damage_type: hit_snd_kind,
            is_heavy,
            is_critical: is_crit,
            element: elem_snd_kind,
        },
        Some(enemy.pos),
    );
    if enemy.hp > 0.0 {
        out.add_sound(
            SoundEvent::MonsterVoice {
                archetype_id: enemy.archetype.audio_id(),
                intent: MonsterVoiceIntent::Hurt,
            },
            Some(enemy.pos),
        );
    }

    // Boss Phase 2 transition at <= 50% HP
    if enemy.archetype.is_boss() && enemy.hp > 0.0 && enemy.hp <= enemy.max_hp * 0.5 && enemy.phase == 1 {
        enemy.phase = 2;
        particles.spawn_shockwave_ring(
            enemy.pos,
            4.5,
            match enemy.archetype {
                EnemyArchetype::Syrith => Rgb::UMBRAL,
                EnemyArchetype::Malakor => Rgb::EMBER,
                _ => Rgb::PALE_FLAME,
            },
            24,
        );
        out.shake_intensity = out.shake_intensity.max(0.36);
        out.shake_duration = out.shake_duration.max(0.40);
        out.add_rumble(RumbleKind::BossShockwave);
        out.add_sound(
            SoundEvent::MonsterVoice {
                archetype_id: enemy.archetype.audio_id(),
                intent: MonsterVoiceIntent::PhaseRoar,
            },
            Some(enemy.pos),
        );
        out.events
            .push(format!("{} entered Phase 2", enemy.archetype.code_name()));
    }

    // Enemy death & Boss unique weapon drop
    if enemy.hp <= 0.0 {
        enemy.alive = false;
        player.ash = player.ash.saturating_add(enemy.ash_reward);
        out.add_sound(
            SoundEvent::MonsterVoice {
                archetype_id: enemy.archetype.audio_id(),
                intent: MonsterVoiceIntent::Death,
            },
            Some(enemy.pos),
        );
        if enemy.archetype.is_boss() {
            out.add_sound(SoundEvent::BossDefeated, None);
        }
        out.events.push(format!(
            "Defeated {} (+{} Ash)",
            enemy.archetype.code_name(),
            enemy.ash_reward
        ));
        if let Some(bidx) = enemy.boss_slot {
            if !defeated_bosses[bidx] {
                defeated_bosses[bidx] = true;
                let manor = bidx == crate::game::world_manor::MANOR_BOSS_SLOT;
                if manor {
                    use crate::game::armors::CapeId;
                    if player.unlock_armor(ArmorId::MourningGarb) {
                        out.events.push("Acquired Hollowmere Mourning Garb".to_string());
                    }
                    if player.unlock_cape(CapeId::SpectralShroud) {
                        out.events.push("Acquired Spectral Shroud".to_string());
                    }
                }
                let drop = if manor { Some(WeaponId::WidowsCandleblade) } else { enemy.archetype.boss_weapon_drop() };
                if let Some(drop_w) = drop {
                    player.unlock_weapon(drop_w);
                    out.boss_defeated = Some((bidx, drop_w));
                    out.events.push(format!("Acquired {:?}", drop_w));
                }
                if bidx == 0 {
                    player.large_iron_shards = player.large_iron_shards.saturating_add(3);
                    out.events
                        .push("Acquired 3 Large Iron Shards".to_string());
                } else if bidx == 1 {
                    player.black_iron_chunks = player.black_iron_chunks.saturating_add(6);
                    out.events
                        .push("Acquired 6 Black Iron Chunks".to_string());
                    if player.unlock_armor(ArmorId::BlackIronJuggernaut) {
                        out.events
                            .push("Acquired Black Iron Juggernaut armor".to_string());
                    }
                } else if bidx == 2 {
                    player.pale_ash_slabs = player.pale_ash_slabs.saturating_add(1);
                    out.events.push("Acquired Pale Ash Slab".to_string());
                    if player.unlock_armor(ArmorId::SepulcherLordRegalia) {
                        out.events
                            .push("Acquired Sepulcher Lord Regalia armor".to_string());
                    }
                } else if bidx == 3 {
                    player.pale_ash_slabs = player.pale_ash_slabs.saturating_add(1);
                    out.events.push("Acquired Pale Ash Slab".to_string());
                    if player.unlock_armor(ArmorId::CalderaObsidianPlate) {
                        out.events
                            .push("Acquired Caldera Obsidian Plate armor".to_string());
                    }
                }
            }
        }
    }

    total_dmg
}

/// Resolves player melee/weapon-art/ranged attack release against enemies.
#[allow(clippy::too_many_arguments)]
pub fn resolve_player_attack_release(
    player: &mut Player,
    kind: AttackKind,
    enemies: &mut [Enemy],
    projectiles: &mut Vec<Projectile3D>,
    flashbangs: &mut Vec<ActiveFlashbang>,
    fire_patches: &mut Vec<ActiveFirePatch>,
    particles: &mut ParticleSystem3D,
    defeated_bosses: &mut [bool],
    locked_target_idx: Option<usize>,
    force_backstab: bool,
    out: &mut CombatOutcomes,
) {
    let w_id = player.active_weapon();
    let stats = w_id.stats();
    let breakdown = player.active_weapon_damage_breakdown();

    // Handle Ray-Traced Magic Spell Release (12 Chargeable Spells across Sorcery / Pyromancy / Miracle!)
    if let AttackKind::CastSpell { spell, charge_ratio_pct } = kind {
        let st = spell.stats();
        let has_cat = matches!(player.active_left_hand(), HandEquipment::Catalyst(_));
        let power = compute_spell_power(spell, player.int, player.fth, has_cat, charge_ratio_pct);
        let dir = if let Some(ti) = locked_target_idx.filter(|&i| i < enemies.len() && enemies[i].alive) {
            ((enemies[ti].pos + Vec3::new(0.0, 1.1, 0.0)) - (player.pos + Vec3::new(0.0, 1.25, 0.0)))
                .normalize_or_zero()
        } else {
            player.forward()
        };
        particles.spawn_spell_burst(player.pos + Vec3::new(0.0, 1.25, 0.0) + dir * 0.5, st.light_color, 20);
        out.events.push(if charge_ratio_pct >= 50 {
            format!("Cast Charged {} ({}%)", st.name, charge_ratio_pct)
        } else {
            format!("Cast {}", st.name)
        });
        match st.delivery {
            SpellDelivery::SelfHeal => {
                let heal = power.max(player.max_hp * 0.38);
                player.hp = (player.hp + heal).min(player.max_hp);
                player.bleed_buildup = 0.0;
                flashbangs.push(ActiveFlashbang {
                    pos: player.pos + Vec3::Y,
                    zone: player.zone,
                    elapsed_sec: 0.0,
                    duration_sec: 1.6,
                    base_intensity: 0.45,
                });
                out.flash_tint = Some((Rgb::GOLD, 0.25));
            }
            SpellDelivery::SelfBuff => {
                player.iron_vow_timer = st.base_power * (1.0 + 0.35 * (charge_ratio_pct as f32 / 100.0));
                player.poise = player.max_poise + 35.0;
                particles.spawn_shockwave_ring(player.pos, 2.4, Rgb::GOLD, 18);
                out.flash_tint = Some((Rgb::GOLD, 0.22));
            }
            SpellDelivery::Projectile => {
                projectiles.push(Projectile3D {
                    kind: ProjectileKind::ArcaneBolt,
                    pos: player.pos + Vec3::new(0.0, 1.25, 0.0) + dir * 0.65,
                    vel: dir * st.projectile_speed.max(20.0),
                    gravity: 0.0,
                    damage: power,
                    poise_damage: st.poise_damage * (1.0 + 0.5 * (charge_ratio_pct as f32 / 100.0)),
                    damage_type: st.damage_type,
                    element: st.element,
                    color: st.light_color,
                    life: 2.2,
                    from_player: true,
                    zone: player.zone,
                });
            }
            SpellDelivery::BurstFan3 => {
                for bi in -1..=1 {
                    let rot_dir = glam::Mat3::from_rotation_y(bi as f32 * 0.14) * dir;
                    projectiles.push(Projectile3D {
                        kind: ProjectileKind::ArcaneBolt,
                        pos: player.pos + Vec3::new(0.0, 1.25, 0.0) + rot_dir * 0.65,
                        vel: rot_dir * st.projectile_speed.max(18.0),
                        gravity: 0.0,
                        damage: power,
                        poise_damage: st.poise_damage,
                        damage_type: st.damage_type,
                        element: st.element,
                        color: st.light_color,
                        life: 2.0,
                        from_player: true,
                        zone: player.zone,
                    });
                }
            }
            SpellDelivery::ExplosiveOrb => {
                projectiles.push(Projectile3D {
                    kind: ProjectileKind::ExplosiveBolt,
                    pos: player.pos + Vec3::new(0.0, 1.28, 0.0) + dir * 0.65,
                    vel: dir * st.projectile_speed.max(16.0),
                    gravity: -4.2,
                    damage: power,
                    poise_damage: st.poise_damage,
                    damage_type: st.damage_type,
                    element: st.element,
                    color: st.light_color,
                    life: 2.4,
                    from_player: true,
                    zone: player.zone,
                });
            }
            SpellDelivery::GroundWave => {
                particles.spawn_shockwave_ring(player.pos + dir * 1.6, 3.2, st.light_color, 26);
                for step in [2.6f32, 5.4f32] {
                    fire_patches.push(ActiveFirePatch {
                        pos: player.pos + dir * step,
                        zone: player.zone,
                        radius: 2.8,
                        remaining_sec: 4.5,
                        tick_acc: 0.0,
                        color: st.light_color,
                        from_player: true,
                    });
                }
                projectiles.push(Projectile3D {
                    kind: ProjectileKind::PaleFlameWave,
                    pos: player.pos + Vec3::new(0.0, 0.55, 0.0) + dir * 0.9,
                    vel: dir * st.projectile_speed.max(14.0),
                    gravity: 0.0,
                    damage: power,
                    poise_damage: st.poise_damage,
                    damage_type: st.damage_type,
                    element: st.element,
                    color: st.light_color,
                    life: 1.0,
                    from_player: true,
                    zone: player.zone,
                });
            }
            SpellDelivery::MeleeSweep | SpellDelivery::RadialBlast => {
                let is_radial = st.delivery == SpellDelivery::RadialBlast;
                particles.spawn_shockwave_ring(
                    player.pos + if is_radial { Vec3::ZERO } else { dir * 1.4 },
                    st.range.max(2.6),
                    st.light_color,
                    28,
                );
                if is_radial {
                    flashbangs.push(ActiveFlashbang {
                        pos: player.pos + Vec3::Y,
                        zone: player.zone,
                        elapsed_sec: 0.0,
                        duration_sec: 3.5,
                        base_intensity: 0.72,
                    });
                    out.shake_intensity = out.shake_intensity.max(0.32);
                    out.shake_duration = out.shake_duration.max(0.30);
                }
                for e in enemies.iter_mut() {
                    if !e.alive || e.zone != player.zone {
                        continue;
                    }
                    let to_e = Vec3::new(e.pos.x - player.pos.x, 0.0, e.pos.z - player.pos.z);
                    let dist = to_e.length();
                    if dist <= st.range + e.collision_radius + 0.4
                        && (is_radial || dist < 1.2 || to_e.normalize_or_zero().dot(dir) >= 0.15)
                    {
                        if is_radial {
                            e.illuminated = true;
                            e.illuminated_timer = 10.0;
                            e.targetable = true;
                        }
                        apply_damage_to_enemy(
                            e,
                            player,
                            power,
                            st.poise_damage,
                            st.damage_type,
                            st.element,
                            st.status,
                            true,
                            false,
                            1.5,
                            defeated_bosses,
                            particles,
                            out,
                        );
                    }
                }
            }
        }
        return;
    }

    // Handle Shield Bash / Greatshield Slam (Left-Hand Attack with any of 7 Shields!)
    if let AttackKind::ShieldBash(sid) = kind {
        let s = sid.stats();
        let temper = player.shield_temper_levels[sid.index()];
        let (bash_dmg, bash_poise, bash_dtype, bash_elem, bash_status) =
            compute_shield_bash(sid, temper, player.str_stat);
        let forward = player.forward();
        // Shields are tight close-quarters shoves/slams with heavy stagger & knockback.
        let reach: f32 = if s.is_greatshield { 1.65 } else { 1.35 };
        if s.bash_shockwave_radius > 0.1 {
            let col = if bash_elem == ElementKind::Fire { Rgb::EMBER } else { Rgb::GOLD };
            particles.spawn_shockwave_ring(
                player.pos + forward * 0.9,
                s.bash_shockwave_radius.min(2.2),
                col,
                22,
            );
            if bash_elem == ElementKind::Fire {
                fire_patches.push(ActiveFirePatch {
                    pos: player.pos + forward * 1.1,
                    zone: player.zone,
                    radius: s.bash_shockwave_radius.min(2.2),
                    remaining_sec: 3.0,
                    tick_acc: 0.0,
                    color: Rgb::EMBER,
                    from_player: true,
                });
            }
            out.shake_intensity = out.shake_intensity.max(0.28);
            out.shake_duration = out.shake_duration.max(0.25);
        } else {
            particles.spawn_sparks(player.pos + Vec3::new(0.0, 1.1, 0.0) + forward * 0.7, Rgb::IRON, 12);
        }
        out.events.push(format!("{} bash!", s.name));
        for e in enemies.iter_mut() {
            if !e.alive || e.zone != player.zone {
                continue;
            }
            let to_e = Vec3::new(e.pos.x - player.pos.x, 0.0, e.pos.z - player.pos.z);
            let dist = to_e.length();
            let shock_r = s.bash_shockwave_radius.min(2.2);
            let max_d = reach.max(shock_r) + e.collision_radius + 0.15;
            if dist <= max_d
                && (dist < 1.05
                    || shock_r > 0.1
                    || to_e.normalize_or_zero().dot(forward) >= 0.38)
            {
                apply_damage_to_enemy(
                    e,
                    player,
                    bash_dmg,
                    bash_poise,
                    bash_dtype,
                    bash_elem,
                    bash_status,
                    s.is_greatshield,
                    false,
                    if s.is_greatshield { 2.15 } else { 1.55 },
                    defeated_bosses,
                    particles,
                    out,
                );
            }
        }
        return;
    }

    // Handle Left-Hand Weapon Attack & Dual-Wield Powerstance Strike!
    if matches!(kind, AttackKind::LeftWeaponLight | AttackKind::DualPowerstance) {
        let forward = player.forward();
        let is_powerstance = kind == AttackKind::DualPowerstance;
        let (l_dmg, l_poise, l_range, l_arc, l_dtype, l_elem, l_status) =
            match player.active_left_hand() {
                HandEquipment::Weapon(lwid) => {
                    let ls = lwid.stats();
                    let lbd = compute_weapon_damage(
                        lwid,
                        player.temper_levels[lwid.index()],
                        player.str_stat,
                        player.dex,
                        player.arc,
                        None,
                    );
                    if is_powerstance {
                        (
                            (lbd.total + breakdown.total) * 0.82,
                            (ls.poise_damage + stats.poise_damage) * 0.78,
                            ls.range.max(stats.range) + 0.25,
                            ls.swing_arc_rad.max(stats.swing_arc_rad).max(1.8),
                            ls.damage_type,
                            lbd.active_element,
                            lbd.applied_status.or(breakdown.applied_status),
                        )
                    } else {
                        (
                            lbd.total,
                            ls.poise_damage,
                            ls.range + 0.15,
                            ls.swing_arc_rad.max(1.2),
                            ls.damage_type,
                            lbd.active_element,
                            lbd.applied_status,
                        )
                    }
                }
                _ => (14.0 + player.str_stat as f32 * 0.6, 12.0, 1.55, 1.4, DamageType::Strike, ElementKind::Physical, None),
            };
        let cos_half = (l_arc * 0.5).cos().min(0.45);
        particles.spawn_sparks(player.pos + Vec3::new(0.0, 1.1, 0.0) + forward * 0.85, if is_powerstance { Rgb::GOLD } else { Rgb::IRON }, if is_powerstance { 16 } else { 8 });
        for e in enemies.iter_mut() {
            if !e.alive || e.zone != player.zone {
                continue;
            }
            let to_e = Vec3::new(e.pos.x - player.pos.x, 0.0, e.pos.z - player.pos.z);
            let dist = to_e.length();
            if dist <= l_range + e.collision_radius + 0.35 && (dist < 1.15 || to_e.normalize_or_zero().dot(forward) >= cos_half) {
                apply_damage_to_enemy(
                    e,
                    player,
                    l_dmg,
                    l_poise,
                    l_dtype,
                    l_elem,
                    l_status,
                    is_powerstance,
                    false,
                    1.15,
                    defeated_bosses,
                    particles,
                    out,
                );
            }
        }
        return;
    }

    // Unarmed Bare-Fist Punching (when right-hand weapon is unequipped)
    if player.right_hand_unarmed {
        let is_heavy = matches!(
            kind,
            AttackKind::Heavy
                | AttackKind::ChargedHeavy { .. }
                | AttackKind::GuardCounter
                | AttackKind::JumpHeavy
        );
        let combo_mult = match kind {
            AttackKind::Light(2) => 1.22,
            AttackKind::Heavy | AttackKind::ChargedHeavy { .. } => 1.55,
            AttackKind::GuardCounter => 1.65,
            AttackKind::JumpLight => 1.28,
            AttackKind::JumpHeavy => 1.60,
            _ => 1.0,
        };
        let reach = if is_heavy { 1.65 } else { 1.35 };
        let forward = player.forward();
        particles.spawn_sparks(
            player.pos + Vec3::new(0.0, 1.15, 0.0) + forward * 0.85,
            Rgb::ASH,
            if is_heavy { 10 } else { 5 },
        );
        for e in enemies.iter_mut() {
            if !e.alive || e.zone != player.zone {
                continue;
            }
            let to_e = Vec3::new(e.pos.x - player.pos.x, 0.0, e.pos.z - player.pos.z);
            let dist = to_e.length();
            if dist > reach + e.collision_radius + 0.25 {
                continue;
            }
            if dist >= 0.95 && to_e.normalize_or_zero().dot(forward) < 0.35 {
                continue;
            }
            let raw_dmg = breakdown.total * combo_mult;
            let poise_dmg = if is_heavy { 28.0 } else { 15.0 };
            let backstab = force_backstab
                || (dist < 1.85 && to_e.normalize_or_zero().dot(e.forward()) > 0.62);
            apply_damage_to_enemy(
                e,
                player,
                raw_dmg,
                poise_dmg,
                DamageType::Strike,
                ElementKind::Physical,
                None,
                is_heavy,
                backstab,
                1.0,
                defeated_bosses,
                particles,
                out,
            );
        }
        return;
    }

    // Ranged primary weapons (Bows, Greatbows, Crossbows, Siege Arbalests, Censer) launch 3D projectiles
    if stats.is_ranged && !matches!(kind, AttackKind::WeaponArt(_)) {
        let fp_aiming = player.is_aiming_ranged && player.aim_dir.is_some();
        let dir = if let Some(aim) = player.aim_dir.filter(|_| player.is_aiming_ranged) {
            aim.normalize_or_zero()
        } else if let Some(ti) = locked_target_idx.filter(|&i| i < enemies.len() && enemies[i].alive) {
            ((enemies[ti].pos + Vec3::new(0.0, 1.1, 0.0)) - (player.pos + Vec3::new(0.0, 1.25, 0.0)))
                .normalize_or_zero()
        } else {
            player.forward()
        };
        let charge_bonus = match kind {
            AttackKind::ChargedHeavy { charge_ratio_pct } => {
                1.0 + 0.65 * (charge_ratio_pct as f32 / 100.0)
            }
            _ => 1.0,
        };
        let fp_precision_mult = if fp_aiming { 1.20 } else { 1.0 };
        let is_heavy = matches!(kind, AttackKind::Heavy | AttackKind::JumpHeavy | AttackKind::ChargedHeavy { .. });
        let dmg = breakdown.total
            * if is_heavy { stats.heavy_damage_mult } else { 1.0 }
            * charge_bonus
            * fp_precision_mult;
        let burst = stats.burst_count.max(1) as i32;
        let proj_kind = if stats.explosive_radius > 0.5 {
            ProjectileKind::ExplosiveBolt
        } else if w_id == WeaponId::CursedCenser {
            ProjectileKind::ArcaneBolt
        } else {
            ProjectileKind::CrossbowBolt
        };
        let origin_y = if fp_aiming { 1.48 } else { 1.25 };
        let base_grav = if stats.weight >= 14.0 { -2.2 } else { -1.4 };
        for bi in 0..burst {
            let spread_yaw = if burst > 1 {
                (bi as f32 - (burst - 1) as f32 * 0.5) * 0.09
            } else {
                0.0
            };
            let rot_dir = glam::Mat3::from_rotation_y(spread_yaw) * dir;
            projectiles.push(Projectile3D {
                kind: proj_kind,
                pos: player.pos + Vec3::new(0.0, origin_y, 0.0) + rot_dir * 0.65,
                vel: rot_dir
                    * stats.projectile_speed.max(16.0)
                    * (1.0 + (charge_bonus - 1.0) * 0.35)
                    * fp_precision_mult,
                gravity: if fp_aiming { base_grav * 0.72 } else { base_grav },
                damage: dmg,
                poise_damage: stats.poise_damage * if is_heavy { 1.35 * charge_bonus } else { 1.0 } * fp_precision_mult,
                damage_type: stats.damage_type,
                element: breakdown.active_element,
                color: stats.trail_color,
                life: 2.5,
                from_player: true,
                zone: player.zone,
            });
        }
        particles.spawn_sparks(player.pos + Vec3::new(0.0, origin_y, 0.0) + dir * 0.6, stats.trail_color, 8);
        let is_crossbow = matches!(
            w_id,
            WeaponId::BoneCrossbow | WeaponId::RepeatingCrossbow
        ) || stats.explosive_radius > 0.5;
        let is_greatbow = w_id == WeaponId::BlackIronGreatbow || stats.explosive_radius > 0.5;
        if w_id == WeaponId::CursedCenser {
            out.add_sound(SoundEvent::SpellCast { element: ElementSoundKind::Arcane }, None);
        } else {
            out.add_sound(SoundEvent::BowRelease { is_crossbow, is_greatbow }, None);
        }
        out.events.push(if fp_aiming {
            format!("Fired aimed shot from {:?}", w_id)
        } else {
            format!("Fired 3D projectile from {:?}", w_id)
        });
        return;
    }

    // Handle Weapon Arts (Special Attacks on EVERY weapon!)
    if let AttackKind::WeaponArt(art_kind) = kind {
        if let Some(art) = stats.weapon_art {
            let mut is_aoe = false;
            match art_kind {
                WeaponArtKind::ShadowstepLunge | WeaponArtKind::QuickstepFlurry => {
                    particles.spawn_sparks(player.pos + Vec3::Y, stats.trail_color, 24);
                    out.events.push(art.name.to_string());
                }
                WeaponArtKind::EarthshatterSlam | WeaponArtKind::VolcanicEruption => {
                    is_aoe = true;
                    let col = if art.element == ElementKind::Fire { Rgb::EMBER } else { Rgb::GOLD };
                    particles.spawn_shockwave_ring(player.pos, art.aoe_radius.max(3.6), col, 28);
                    if art.element == ElementKind::Fire {
                        fire_patches.push(ActiveFirePatch {
                            pos: player.pos,
                            zone: player.zone,
                            radius: art.aoe_radius.max(3.6),
                            remaining_sec: 3.5,
                            tick_acc: 0.0,
                            color: Rgb::EMBER,
                            from_player: true,
                        });
                    }
                    out.shake_intensity = out.shake_intensity.max(0.35);
                    out.shake_duration = out.shake_duration.max(0.35);
                    out.add_rumble(RumbleKind::BossShockwave);
                    out.events.push(art.name.to_string());
                }
                WeaponArtKind::PaleIgnitionWave => {
                    let dir = player.forward();
                    particles.spawn_shockwave_ring(player.pos + dir * 1.4, 3.0, Rgb::PALE_FLAME, 22);
                    flashbangs.push(ActiveFlashbang {
                        pos: player.pos + dir * 2.5 + Vec3::Y,
                        zone: player.zone,
                        elapsed_sec: 0.0,
                        duration_sec: art.flash_light_duration_sec.max(3.5),
                        base_intensity: 0.65,
                    });
                    fire_patches.push(ActiveFirePatch {
                        pos: player.pos + dir * 2.8,
                        zone: player.zone,
                        radius: 2.6,
                        remaining_sec: 4.0,
                        tick_acc: 0.0,
                        color: Rgb::PALE_FLAME,
                        from_player: true,
                    });
                    projectiles.push(Projectile3D {
                        kind: ProjectileKind::PaleFlameWave,
                        pos: player.pos + Vec3::new(0.0, 0.55, 0.0) + dir * 1.0,
                        vel: dir * 13.0,
                        gravity: 0.0,
                        damage: breakdown.total * art.damage_multiplier,
                        poise_damage: art.poise_damage,
                        damage_type: DamageType::Arcane,
                        element: ElementKind::Fire,
                        color: Rgb::PALE_FLAME,
                        life: 0.9,
                        from_player: true,
                        zone: player.zone,
                    });
                    out.events.push(art.name.to_string());
                }
                WeaponArtKind::BloodSlash | WeaponArtKind::LionsClaw | WeaponArtKind::FrostReap => {
                    let dir = player.forward();
                    let ring_col = match art_kind {
                        WeaponArtKind::BloodSlash => Rgb::BLOOD,
                        WeaponArtKind::FrostReap => Rgb::PALE_FLAME,
                        _ => Rgb::GOLD,
                    };
                    particles.spawn_shockwave_ring(player.pos + dir * 1.6, art.aoe_radius.max(2.4), ring_col, 22);
                    out.shake_intensity = out.shake_intensity.max(0.24);
                    out.shake_duration = out.shake_duration.max(0.22);
                    out.events.push(art.name.to_string());
                }
                WeaponArtKind::WhipTempest => {
                    is_aoe = true;
                    particles.spawn_shockwave_ring(player.pos, art.aoe_radius.max(4.2), stats.trail_color, 30);
                    out.shake_intensity = out.shake_intensity.max(0.22);
                    out.shake_duration = out.shake_duration.max(0.22);
                    out.events.push(art.name.to_string());
                }
                WeaponArtKind::PiercingVolley => {
                    let dir = if let Some(ti) = locked_target_idx.filter(|&i| i < enemies.len() && enemies[i].alive) {
                        ((enemies[ti].pos + Vec3::new(0.0, 1.1, 0.0)) - (player.pos + Vec3::new(0.0, 1.25, 0.0)))
                            .normalize_or_zero()
                    } else {
                        player.forward()
                    };
                    for bi in -1..=1 {
                        let rot_dir = glam::Mat3::from_rotation_y(bi as f32 * 0.11) * dir;
                        projectiles.push(Projectile3D {
                            kind: ProjectileKind::CrossbowBolt,
                            pos: player.pos + Vec3::new(0.0, 1.25, 0.0) + rot_dir * 0.65,
                            vel: rot_dir * stats.projectile_speed.max(28.0),
                            gravity: -0.9,
                            damage: breakdown.total * art.damage_multiplier * 0.65,
                            poise_damage: art.poise_damage,
                            damage_type: DamageType::Thrust,
                            element: breakdown.active_element,
                            color: Rgb::GOLD,
                            life: 2.4,
                            from_player: true,
                            zone: player.zone,
                        });
                    }
                    particles.spawn_sparks(player.pos + Vec3::new(0.0, 1.25, 0.0) + dir * 0.7, Rgb::GOLD, 16);
                    out.events.push(art.name.to_string());
                    return;
                }
            }

            let reach = art.range.max(art.aoe_radius).max(3.6);
            let raw_dmg = breakdown.total * art.damage_multiplier;
            let status = art.status_effect.or(breakdown.applied_status);
            for e in enemies.iter_mut() {
                if !e.alive || e.zone != player.zone {
                    continue;
                }
                let to_e = e.pos - player.pos;
                let dist = Vec3::new(to_e.x, 0.0, to_e.z).length();
                if dist <= reach + e.collision_radius {
                    if is_aoe || dist < 1.2 || to_e.normalize_or_zero().dot(player.forward()) > 0.15 {
                        apply_damage_to_enemy(
                            e,
                            player,
                            raw_dmg,
                            art.poise_damage,
                            if is_aoe { DamageType::Strike } else { stats.active_damage_type(player.weapon_transformed) },
                            art.element,
                            status,
                            true,
                            false,
                            stats.armor_crack_mult,
                            defeated_bosses,
                            particles,
                            out,
                        );
                    }
                }
            }
            return;
        }
    }

    // Standard melee light / heavy / jump plunge / Bloodborne Transform Attack
    let tf = if player.weapon_transformed { stats.trick_form } else { None };
    let tf_dmg_mult = tf.map_or(1.0, |t| t.damage_mult);
    let tf_poise_mult = tf.map_or(1.0, |t| t.poise_mult);
    let active_range = stats.active_range(player.weapon_transformed);
    let active_arc = stats.active_swing_arc(player.weapon_transformed);
    let active_dtype = stats.active_damage_type(player.weapon_transformed);
    let active_elem = if player.active_resin.as_ref().map_or(false, |r| r.is_active()) {
        breakdown.active_element
    } else {
        stats.active_element(player.weapon_transformed)
    };

    let is_heavy = matches!(
        kind,
        AttackKind::Heavy
            | AttackKind::ChargedHeavy { .. }
            | AttackKind::GuardCounter
            | AttackKind::JumpHeavy
            | AttackKind::TransformAttack
    );
    let is_jump = matches!(kind, AttackKind::JumpLight | AttackKind::JumpHeavy);
    let combo_mult = match kind {
        AttackKind::Light(2) => 1.18,
        AttackKind::Heavy => stats.heavy_damage_mult,
        AttackKind::ChargedHeavy { charge_ratio_pct } => {
            stats.heavy_damage_mult * (1.0 + 0.65 * (charge_ratio_pct as f32 / 100.0))
        }
        AttackKind::GuardCounter => (stats.heavy_damage_mult * 1.18).max(1.60),
        AttackKind::JumpLight => 1.32,
        AttackKind::JumpHeavy => (stats.heavy_damage_mult * 1.15).max(1.55),
        AttackKind::TransformAttack => 1.48,
        _ => 1.0,
    };
    let is_thrust = active_dtype == DamageType::Thrust;
    let reach = active_range
        + if is_heavy {
            if is_thrust { 0.75 } else { 0.55 }
        } else if is_jump {
            0.35
        } else if is_thrust {
            0.35
        } else {
            0.12
        };
    // Honor narrow spear/thrust corridors while keeping sweeping greatswords/scythes wide!
    let cos_half = (active_arc.clamp(0.55, std::f32::consts::PI * 1.65) * 0.5).cos();
    let forward = player.forward();
    if is_thrust {
        particles.spawn_sparks(
            player.pos + Vec3::new(0.0, 1.15, 0.0) + forward * (reach * 0.85),
            stats.trail_color,
            8,
        );
    }

    // Charged Heavy full-release burst, Guard Counter chime, Transform Attack sparks, or Hammer/Jump shockwave
    if let AttackKind::ChargedHeavy { charge_ratio_pct } = kind {
        if charge_ratio_pct >= 80 {
            particles.spawn_shockwave_ring(player.pos + forward * (active_range * 0.6), 2.8, Rgb::GOLD, 20);
            out.shake_intensity = out.shake_intensity.max(0.24);
            out.shake_duration = out.shake_duration.max(0.22);
        }
    } else if matches!(kind, AttackKind::GuardCounter) {
        particles.spawn_sparks(player.pos + Vec3::new(0.0, 1.2, 0.0) + forward * 0.9, Rgb::GOLD, 22);
        out.events.push("Guard Counter!".to_string());
    } else if matches!(kind, AttackKind::TransformAttack) {
        particles.spawn_sparks(player.pos + Vec3::new(0.0, 1.1, 0.0) + forward * 1.0, Rgb::GOLD, 18);
    }
    if (stats.shockwave_radius > 0.1 && is_heavy) || matches!(kind, AttackKind::JumpHeavy) {
        let rad = stats.shockwave_radius.max(2.6);
        particles.spawn_shockwave_ring(
            player.pos + forward * (active_range * 0.55),
            rad,
            if matches!(kind, AttackKind::JumpHeavy) { Rgb::GOLD } else { Rgb::EMBER },
            18,
        );
        if matches!(kind, AttackKind::JumpHeavy) {
            out.shake_intensity = out.shake_intensity.max(0.18);
            out.shake_duration = out.shake_duration.max(0.20);
        }
    }

    for e in enemies.iter_mut() {
        if !e.alive || e.zone != player.zone {
            continue;
        }
        let to_e = Vec3::new(e.pos.x - player.pos.x, 0.0, e.pos.z - player.pos.z);
        let dist = to_e.length();
        let max_d = reach.max(stats.shockwave_radius) + e.collision_radius + 0.35;
        if dist > max_d {
            continue;
        }
        let in_arc = dist < 1.15
            || (stats.shockwave_radius > 0.1 && is_heavy)
            || to_e.normalize_or_zero().dot(forward) >= cos_half;
        if !in_arc {
            continue;
        }

        // Sweet-spot tip bonus for Spears, Polearms & Whips at extended spacing
        let tip_mult = if stats.sweet_spot_tip_mult > 1.0 && dist >= active_range * 0.58 {
            stats.sweet_spot_tip_mult
        } else {
            1.0
        };
        let raw_dmg = breakdown.total * combo_mult * tip_mult * tf_dmg_mult;
        let two_hand_poise_mult = if player.is_two_handing_weapon() { 1.25 } else { 1.0 };
        let poise_dmg = stats.poise_damage
            * tf_poise_mult
            * two_hand_poise_mult
            * match kind {
                AttackKind::ChargedHeavy { charge_ratio_pct } => {
                    1.45 + 0.85 * (charge_ratio_pct as f32 / 100.0)
                }
                AttackKind::GuardCounter => 1.85,
                AttackKind::JumpHeavy => 1.75,
                AttackKind::TransformAttack => 1.55,
                AttackKind::JumpLight => 1.35,
                AttackKind::Heavy => 1.45,
                _ => 1.0,
            };

        // Check geometric Backstab (player behind enemy's back)
        let backstab = force_backstab
            || (dist < 2.2 && to_e.normalize_or_zero().dot(e.forward()) > 0.62);

        apply_damage_to_enemy(
            e,
            player,
            raw_dmg,
            poise_dmg,
            active_dtype,
            active_elem,
            breakdown.applied_status,
            is_heavy,
            backstab,
            stats.armor_crack_mult,
            defeated_bosses,
            particles,
            out,
        );
    }
}

/// Resolves an enemy strike hitting the player (respecting i-frames, parry, guard, stamina & bleed).
pub fn resolve_enemy_hit_on_player(
    enemy: &mut Enemy,
    attack_kind: EnemyAttackKind,
    player: &mut Player,
    particles: &mut ParticleSystem3D,
    out: &mut CombatOutcomes,
) {
    if player.is_invulnerable() {
        out.events
            .push("Evaded hit with dodge i-frames".to_string());
        return;
    }

    // Active Parry window (LT/L2)
    if player.is_parry_window_active() {
        if attack_kind.is_parryable() {
            enemy.ai_state = EnemyAiState::Staggered {
                remaining_ms: 2100,
                parried: true,
            };
            player.parries_landed += 1;
            particles.spawn_sparks(player.pos + Vec3::new(0.0, 1.2, 0.0), Rgb::GOLD, 26);
            out.hitstop_sec = out.hitstop_sec.max(0.07);
            out.shake_intensity = out.shake_intensity.max(0.24);
            out.shake_duration = out.shake_duration.max(0.24);
            out.add_rumble(RumbleKind::Parry);
            out.add_sound(SoundEvent::ParryClang, None);
            out.events
                .push(format!("Parried {}", enemy.archetype.code_name()));
            return;
        } else {
            out.interaction_msg = Some("Cannot parry heavy ground slam".to_string());
        }
    }

    let raw_dmg = match attack_kind {
        EnemyAttackKind::Slam => enemy.base_damage * 1.25,
        EnemyAttackKind::DarknessCast => enemy.base_damage * 1.15,
        _ => enemy.base_damage,
    };
    let armor = player.combined_armor_stats();
    let def_ratio = if attack_kind == EnemyAttackKind::DarknessCast {
        armor.elem_def
    } else {
        armor.phys_def
    };
    let vow_mult = if player.iron_vow_timer > 0.0 { 0.75 } else { 1.0 };
    let mitigated_dmg = (raw_dmg * (1.0 - def_ratio) * vow_mult).max(1.0);

    if player.is_guarding || player.is_shield_bash_guarding() {
        let shield_st = if player.is_two_handing_weapon() {
            None
        } else {
            player.equipped_shield().map(|s| s.stats())
        };
        // No shield in hand (or two-handing): the weapon itself takes the blow.
        let (phys_block, elem_block, stam_mult) = match shield_st {
            Some(s) => (s.phys_block, s.elem_block, s.guard_stamina_mult),
            None => {
                let g = player.weapon_guard_stats();
                (g.phys_block, g.elem_block, g.guard_stamina_mult)
            }
        };
        let block_ratio = if attack_kind == EnemyAttackKind::DarknessCast {
            elem_block
        } else {
            phys_block
        };
        let stam_cost = (if attack_kind == EnemyAttackKind::Slam { 28.0 } else { 18.0 }) * stam_mult;
        if player.stamina < 10.0 && !player.is_shield_bash_guarding() {
            player.guard_broken = true;
            player.is_guarding = false;
            player.stamina = 0.0;
            player.action = PlayerAction::Staggered { remaining_ms: 520 };
            player.hp = (player.hp - mitigated_dmg * 0.75).max(0.0);
            player.hit_flash_timer = 0.22;
            particles.spawn_sparks(player.pos + Vec3::Y, Rgb::BLOOD, 14);
            out.add_rumble(RumbleKind::PlayerDamaged);
            out.add_sound(SoundEvent::GuardBreak, None);
            out.events.push("Guard broken".to_string());
        } else {
            player.stamina = (player.stamina - stam_cost).max(0.0);
            player.stamina_regen_delay = 0.55;
            player.guard_counter_window = 0.65; // Enables golden Guard-Counter on next Heavy!
            player.hp = (player.hp - mitigated_dmg * (1.0 - block_ratio)).max(0.0);
            particles.spawn_sparks(player.pos + Vec3::new(0.0, 1.15, 0.0), Rgb::IRON, 12);
            out.add_rumble(RumbleKind::LightHit);
            out.add_sound(
                SoundEvent::ShieldBlock {
                    is_heavy_shield: shield_st.map_or(false, |s| s.weight >= 8.0),
                    is_two_hand_weapon: player.is_two_handing_weapon(),
                },
                None,
            );
            out.events.push("Guarded incoming strike".to_string());
        }
    } else {
        player.hp = (player.hp - mitigated_dmg).max(0.0);
        player.hit_flash_timer = 0.20;
        particles.spawn_blood_burst(player.pos + Vec3::Y, player.pos.y, 16, false);
        out.flash_tint = Some((Rgb::DARK_BLOOD, 0.35));
        out.shake_intensity = out.shake_intensity.max(0.22);
        out.shake_duration = out.shake_duration.max(0.22);
        out.add_rumble(RumbleKind::PlayerDamaged);
        out.add_sound(
            SoundEvent::PlayerHurt {
                heavy: matches!(attack_kind, EnemyAttackKind::Slam),
            },
            None,
        );

        if matches!(
            enemy.archetype,
            EnemyArchetype::BloodFlagellant | EnemyArchetype::Syrith
        ) {
            let bleed_add = 42.0 * (1.0 - armor.bleed_res);
            player.bleed_buildup += bleed_add;
            if player.bleed_buildup >= 100.0 {
                player.bleed_buildup = 0.0;
                player.hp = (player.hp - player.max_hp * 0.18).max(0.0);
                out.events.push("Player suffered Bleed hemorrhage".to_string());
            }
        }

        let poise_dmg = match attack_kind {
            EnemyAttackKind::Slam => 68.0,
            EnemyAttackKind::DarknessCast => 46.0,
            _ => 44.0,
        };
        player.poise = (player.poise - poise_dmg).max(0.0);
        if !player.has_hyper_armor() && player.hp > 0.0 && player.poise <= 0.0 {
            player.poise = player.max_poise;
            player.action = PlayerAction::Staggered { remaining_ms: 280 };
        }
    }

    if player.hp <= 0.0 {
        player.hp = 0.0;
        out.player_died = true;
        out.add_rumble(RumbleKind::Death);
        out.flash_tint = Some((Rgb::DARK_BLOOD, 0.72));
    }
}

/// Updates flying 3D projectiles, checking wall/pillar occlusion and actor collisions.
#[allow(clippy::too_many_arguments)]
#[allow(clippy::too_many_arguments)]
pub fn tick_projectiles(
    dt: f32,
    projectiles: &mut Vec<Projectile3D>,
    flashbangs: &mut Vec<ActiveFlashbang>,
    fire_patches: &mut Vec<ActiveFirePatch>,
    player: &mut Player,
    enemies: &mut [Enemy],
    world: &World3D,
    unlocked_shortcuts: &[bool],
    defeated_bosses: &mut [bool],
    destroyed_walls: &[bool],
    rt_scene: Option<&RtScene>,
    active_mask: u64,
    particles: &mut ParticleSystem3D,
    out: &mut CombatOutcomes,
) {
    let mut i = 0;
    while i < projectiles.len() {
        projectiles[i].life -= dt;
        let old_pos = projectiles[i].pos;
        projectiles[i].vel.y += projectiles[i].gravity * dt;
        let step = projectiles[i].vel * dt;
        let new_pos = old_pos + step;
        let step_len = step.length();

        let mut hit_surface = projectiles[i].life <= 0.0;
        if step_len > 1e-4 {
            let dir = step / step_len;
            let hit_collider = world
                .raycast_walls_complete(
                    old_pos,
                    dir,
                    step_len,
                    unlocked_shortcuts,
                    defeated_bosses,
                    destroyed_walls,
                )
                .is_some();
            let hit_bvh = rt_scene
                .and_then(|rt| rt.raycast_static_solid(old_pos, dir, step_len, active_mask))
                .is_some();
            if hit_collider || hit_bvh {
                hit_surface = true;
                if projectiles[i].kind == ProjectileKind::EnemyCrossbowBolt {
                    out.events
                        .push("Crossbow bolt blocked by stone pillar".to_string());
                }
            }
        }
        if let Some((gy, _)) =
            world.sample_ground_full(new_pos.x, old_pos.y, new_pos.z, unlocked_shortcuts, destroyed_walls)
        {
            if new_pos.y <= gy + 0.08 {
                hit_surface = true;
            }
        }

        let mut hit_actor = false;
        let p_kind = projectiles[i].kind;
        let p_from_player = projectiles[i].from_player;
        let p_zone = projectiles[i].zone;
        let p_dmg = projectiles[i].damage;
        let p_poise = projectiles[i].poise_damage;
        let p_dtype = projectiles[i].damage_type;
        let p_elem = projectiles[i].element;
        let p_vel = projectiles[i].vel;

        if p_from_player {
            for e in enemies.iter_mut() {
                if !e.alive || e.zone != p_zone {
                    continue;
                }
                let center = e.pos + Vec3::new(0.0, 1.1, 0.0);
                if center.distance(new_pos) <= e.collision_radius + 0.65 {
                    hit_actor = true;
                    if !matches!(p_kind, ProjectileKind::Flashbang | ProjectileKind::Firebomb) {
                        apply_damage_to_enemy(
                            e,
                            player,
                            p_dmg,
                            p_poise,
                            p_dtype,
                            p_elem,
                            None,
                            false,
                            false,
                            1.0,
                            defeated_bosses,
                            particles,
                            out,
                        );
                    }
                    break;
                }
            }
        } else {
            let p_center = player.pos + Vec3::new(0.0, 1.0, 0.0);
            if p_center.distance(new_pos) <= 0.75 {
                if p_kind == ProjectileKind::TrapDart {
                    // Dodge rolls / tomb transitions cleanly bypass incoming trap darts
                    if player.iframe_timer <= 0.0 {
                        hit_actor = true;
                        let armor = player.combined_armor_stats();
                        let def_ratio = if p_elem == ElementKind::Physical {
                            armor.phys_def
                        } else {
                            armor.elem_def
                        };
                        let vow_mult = if player.iron_vow_timer > 0.0 { 0.75 } else { 1.0 };
                        let mitigated = (p_dmg * (1.0 - def_ratio) * vow_mult).max(2.0);
                        let pf = Vec3::new(player.yaw.sin(), 0.0, player.yaw.cos());
                        let incoming = Vec3::new(-p_vel.x, 0.0, -p_vel.z).normalize_or_zero();
                        let blocked = (player.is_guarding || player.is_shield_bash_guarding())
                            && (incoming.length_squared() < 1e-4 || pf.dot(incoming) > -0.15);
                        if blocked {
                            let shield_st = if player.is_two_handing_weapon() {
                                None
                            } else {
                                player.equipped_shield().map(|s| s.stats())
                            };
                            let (phys_block, elem_block, stam_mult) = match shield_st {
                                Some(s) => (s.phys_block, s.elem_block, s.guard_stamina_mult),
                                None => {
                                    let g = player.weapon_guard_stats();
                                    (g.phys_block, g.elem_block, g.guard_stamina_mult)
                                }
                            };
                            let block_ratio = if p_elem == ElementKind::Physical {
                                phys_block
                            } else {
                                elem_block
                            };
                            let stam_cost = 14.0 * stam_mult;
                            if player.stamina < 8.0 && !player.is_shield_bash_guarding() {
                                player.guard_broken = true;
                                player.is_guarding = false;
                                player.stamina = 0.0;
                                player.action = PlayerAction::Staggered { remaining_ms: 480 };
                                player.hp = (player.hp - mitigated * 0.75).max(0.0);
                                player.hit_flash_timer = 0.22;
                                particles.spawn_sparks(player.pos + Vec3::Y, Rgb::BLOOD, 14);
                                out.add_rumble(RumbleKind::PlayerDamaged);
                                out.add_sound(SoundEvent::GuardBreak, None);
                                out.events.push("Guard broken by Trap Dart".to_string());
                            } else {
                                player.stamina = (player.stamina - stam_cost).max(0.0);
                                player.stamina_regen_delay = 0.45;
                                player.guard_counter_window = 0.55;
                                player.hp = (player.hp - mitigated * (1.0 - block_ratio)).max(0.0);
                                particles.spawn_sparks(player.pos + Vec3::new(0.0, 1.15, 0.0), Rgb::IRON, 10);
                                out.add_rumble(RumbleKind::LightHit);
                                out.add_sound(
                                    SoundEvent::ShieldBlock {
                                        is_heavy_shield: shield_st.map_or(false, |s| s.weight >= 8.0),
                                        is_two_hand_weapon: player.is_two_handing_weapon(),
                                    },
                                    None,
                                );
                                out.events.push("Blocked Trap Dart".to_string());
                            }
                        } else {
                            player.hp = (player.hp - mitigated).max(0.0);
                            player.hit_flash_timer = 0.20;
                            particles.spawn_blood_burst(player.pos + Vec3::Y, player.pos.y, 12, false);
                            out.flash_tint = Some((Rgb::DARK_BLOOD, 0.30));
                            out.shake_intensity = out.shake_intensity.max(0.18);
                            out.shake_duration = out.shake_duration.max(0.18);
                            out.add_rumble(RumbleKind::PlayerDamaged);
                            out.add_sound(SoundEvent::PlayerHurt { heavy: false }, None);
                            let bleed_add = 14.0 * (1.0 - armor.bleed_res);
                            player.bleed_buildup += bleed_add;
                            if player.bleed_buildup >= 100.0 {
                                player.bleed_buildup = 0.0;
                                player.hp = (player.hp - player.max_hp * 0.18).max(0.0);
                                out.events.push("Player suffered Bleed hemorrhage".to_string());
                            }
                            out.events.push("Struck by Trap Dart".to_string());
                        }
                        if player.hp <= 0.0 {
                            out.player_died = true;
                            out.add_rumble(RumbleKind::Death);
                        }
                    }
                } else {
                    hit_actor = true;
                    // Attribute the hit to the shooter (not just the first enemy in the zone).
                    crate::game::enemy_ai::resolve_enemy_projectile_hit(enemies, p_zone, player, particles, out);
                }
            }
        }

        if hit_surface || hit_actor {
            let impact_pos = if hit_surface { old_pos } else { new_pos };
            match p_kind {
                ProjectileKind::Flashbang => {
                    out.add_sound(
                        SoundEvent::ProjectileImpact {
                            is_explosive: false,
                            is_flashbang: true,
                            is_firebomb: false,
                        },
                        Some(impact_pos),
                    );
                    detonate_flashbang(impact_pos, p_zone, flashbangs, enemies, particles, out);
                }
                ProjectileKind::Firebomb => {
                    out.add_sound(
                        SoundEvent::ProjectileImpact {
                            is_explosive: false,
                            is_flashbang: false,
                            is_firebomb: true,
                        },
                        Some(impact_pos),
                    );
                    particles.spawn_fire_patch(impact_pos, impact_pos.y);
                    fire_patches.push(ActiveFirePatch {
                        pos: impact_pos,
                        zone: p_zone,
                        radius: PITCH_FIREBOMB_RADIUS,
                        remaining_sec: 4.5,
                        tick_acc: 0.0,
                        color: Rgb::EMBER,
                        from_player: true,
                    });
                    for e in enemies.iter_mut() {
                        if e.alive && e.zone == p_zone && e.pos.distance(impact_pos) <= PITCH_FIREBOMB_RADIUS + 2.0 {
                            apply_damage_to_enemy(
                                e,
                                player,
                                PITCH_FIREBOMB_DAMAGE,
                                32.0,
                                DamageType::Arcane,
                                ElementKind::Fire,
                                Some((StatusKind::Burn, PITCH_FIREBOMB_BURN_BUILDUP)),
                                true,
                                false,
                                1.5,
                                defeated_bosses,
                                particles,
                                out,
                            );
                        }
                    }
                    out.shake_intensity = out.shake_intensity.max(0.24);
                    out.shake_duration = out.shake_duration.max(0.25);
                    out.add_rumble(RumbleKind::HeavyHit);
                    out.events.push("Threw Pitch Firebomb".to_string());
                }
                ProjectileKind::ThrowingDagger => {
                    particles.spawn_sparks(impact_pos, Rgb::IRON, 6);
                    let _ = (THROWING_DAGGER_DAMAGE, THROWING_DAGGER_POISE_DAMAGE);
                }
                ProjectileKind::ExplosiveBolt => {
                    particles.spawn_shockwave_ring(impact_pos, 3.4, Rgb::EMBER, 24);
                    particles.spawn_fire_patch(impact_pos, impact_pos.y);
                    fire_patches.push(ActiveFirePatch {
                        pos: impact_pos,
                        zone: p_zone,
                        radius: 3.4,
                        remaining_sec: 4.0,
                        tick_acc: 0.0,
                        color: Rgb::EMBER,
                        from_player: true,
                    });
                    for e in enemies.iter_mut() {
                        if e.alive && e.zone == p_zone && e.pos.distance(impact_pos) <= 4.0 {
                            apply_damage_to_enemy(
                                e,
                                player,
                                p_dmg * 0.65,
                                p_poise * 0.7,
                                DamageType::Strike,
                                ElementKind::Fire,
                                Some((StatusKind::Burn, 42.0)),
                                true,
                                false,
                                1.5,
                                defeated_bosses,
                                particles,
                                out,
                            );
                        }
                    }
                    out.shake_intensity = out.shake_intensity.max(0.24);
                    out.shake_duration = out.shake_duration.max(0.24);
                    out.add_rumble(RumbleKind::HeavyHit);
                }
                _ => {
                    particles.spawn_sparks(impact_pos, projectiles[i].color, 10);
                    if hit_surface {
                        out.add_sound(
                            SoundEvent::WeaponHitWall { is_metal_surface: false },
                            Some(impact_pos),
                        );
                    }
                }
            }
            projectiles.swap_remove(i);
        } else {
            projectiles[i].pos = new_pos;
            i += 1;
        }
    }
}

/// Computes aggregate active Flashbang room-illumination ambient boost & injects dynamic PointLights.
pub fn collect_combat_lights(
    flashbangs: &[ActiveFlashbang],
    fire_patches: &[ActiveFirePatch],
    projectiles: &[Projectile3D],
    cur_zone: ZoneId,
    out_lights: &mut Vec<PointLight>,
) -> (f32, f32) {
    let mut ambient_boost = 0.0f32;
    let mut max_intensity = 0.0f32;

    for fb in flashbangs {
        let norm = fb.normalized_intensity();
        if norm <= 0.005 {
            continue;
        }
        out_lights.push(PointLight::new(
            fb.pos,
            Rgb::FLASH_WHITE,
            FLASHBANG_ILLUMINATION_RADIUS,
            FLASHBANG_ILLUMINATION_INTENSITY * norm,
        ));
        if fb.zone == cur_zone {
            ambient_boost = (ambient_boost + FLASHBANG_AMBIENT_BOOST * norm).min(0.85);
            max_intensity = (max_intensity + norm * 0.95).min(1.0);
        }
    }

    for fp in fire_patches {
        let fade = (fp.remaining_sec / 4.0).clamp(0.2, 1.0);
        out_lights.push(PointLight::new(
            fp.pos + Vec3::new(0.0, 0.65, 0.0),
            fp.color,
            12.0,
            2.2 * fade,
        ));
    }

    for p in projectiles {
        out_lights.push(PointLight::new(
            p.pos,
            p.color,
            7.0,
            1.5,
        ));
    }

    (ambient_boost, max_intensity)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::save::SaveData;

    #[test]
    fn flashbang_illuminates_room_and_exposes_syrith_and_shadow_stalker() {
        let mut enemies = vec![
            Enemy::spawn("ShadowStalker_01", EnemyArchetype::ShadowStalker, ZoneId::WeepingCatacombs, Vec3::new(12.0, -6.0, 80.0), false),
            Enemy::spawn("Syrith", EnemyArchetype::Syrith, ZoneId::WeepingCatacombs, Vec3::new(14.0, -6.0, 82.0), false),
        ];
        assert!(!enemies[0].illuminated);
        assert!(!enemies[0].targetable);
        assert!(!enemies[1].illuminated);

        let mut flashbangs = Vec::new();
        let mut particles = ParticleSystem3D::new();
        let mut out = CombatOutcomes::default();
        detonate_flashbang(
            Vec3::new(12.0, -6.0, 78.0),
            ZoneId::WeepingCatacombs,
            &mut flashbangs,
            &mut enemies,
            &mut particles,
            &mut out,
        );

        assert_eq!(flashbangs.len(), 1);
        assert!(enemies[0].illuminated && enemies[0].targetable && enemies[0].blinded);
        assert!(enemies[1].illuminated && enemies[1].blinded && enemies[1].is_staggered());

        let mut lights = Vec::new();
        let (boost, intensity) = collect_combat_lights(&flashbangs, &[], &[], ZoneId::WeepingCatacombs, &mut lights);
        assert!(boost > 0.45);
        assert!(intensity > 0.8);
        assert_eq!(lights.len(), 1);
    }

    #[test]
    fn killing_boss_guarantees_unique_weapon_drop() {
        let save = SaveData::default();
        let mut player = Player::from_save(&save);
        let mut malakor = Enemy::spawn("Malakor", EnemyArchetype::Malakor, ZoneId::OssuarySpan, Vec3::ZERO, false);
        malakor.hp = 20.0;
        let mut defeated = [false; 3];
        let mut particles = ParticleSystem3D::new();
        let mut out = CombatOutcomes::default();

        apply_damage_to_enemy(
            &mut malakor,
            &mut player,
            90.0,
            50.0,
            DamageType::Strike,
            ElementKind::Fire,
            None,
            true,
            false,
            1.5,
            &mut defeated,
            &mut particles,
            &mut out,
        );

        assert!(!malakor.alive);
        assert!(defeated[1]);
        assert!(malakor.armor_cracked);
        assert!(player.unlocked_weapons.contains(&WeaponId::OssuaryGreathammer));
        assert!(player.unlocked_armors.contains(&ArmorId::BlackIronJuggernaut));
        assert_eq!(out.boss_defeated, Some((1, WeaponId::OssuaryGreathammer)));
    }

    #[test]
    fn armor_mitigates_damage_bleed_and_grants_poise_absorption() {
        let save = SaveData::default();
        assert_eq!(save.unlocked_armors, vec![ArmorId::TatteredShroud]);

        let mut light_player = Player::from_save(&save);
        let mut heavy_player = Player::from_save(&save);
        heavy_player.unlock_armor(ArmorId::BlackIronJuggernaut);
        assert!(heavy_player.equip_armor(ArmorId::BlackIronJuggernaut));

        let mut enemy = Enemy::spawn(
            "BloodFlagellant_01",
            EnemyArchetype::BloodFlagellant,
            ZoneId::WeepingCatacombs,
            Vec3::ZERO,
            false,
        );
        let mut particles = ParticleSystem3D::new();
        let mut out_l = CombatOutcomes::default();
        let mut out_h = CombatOutcomes::default();

        resolve_enemy_hit_on_player(
            &mut enemy,
            EnemyAttackKind::Melee,
            &mut light_player,
            &mut particles,
            &mut out_l,
        );
        resolve_enemy_hit_on_player(
            &mut enemy,
            EnemyAttackKind::Melee,
            &mut heavy_player,
            &mut particles,
            &mut out_h,
        );

        assert!(heavy_player.hp > light_player.hp + 6.0);
        assert!(heavy_player.bleed_buildup < light_player.bleed_buildup - 10.0);
        assert!(matches!(light_player.action, PlayerAction::Staggered { .. }));
        assert!(
            matches!(heavy_player.action, PlayerAction::Idle),
            "BlackIronJuggernaut poise should withstand first melee hit without staggering"
        );
    }

    #[test]
    fn hold_to_charge_shield_bash_dual_wield_and_guard_counter_work() {
        use crate::game::shields::ShieldId;
        let save = SaveData::default();
        let mut p = Player::from_save(&save);
        p.pos = Vec3::ZERO;
        p.yaw = 0.0;
        p.zone = ZoneId::AshenSanctuary;
        p.left_hand = HandEquipment::Shield(ShieldId::SpikedBoneShield);

        // 1. Hold-to-charge builds charge_t pose and deals boosted damage!
        p.try_start_charge_heavy().expect("start charge");
        if let PlayerAction::Charging { elapsed_ms, max_charge_ms, .. } = &mut p.action {
            *elapsed_ms = *max_charge_ms;
        }
        assert!(p.build_pose().charge_t >= 0.99);
        let pct = p.release_charge_attack().expect("release charge");
        assert_eq!(pct, 100);
        assert!(matches!(
            p.action,
            PlayerAction::Attacking { kind: AttackKind::ChargedHeavy { charge_ratio_pct: 100 }, .. }
        ));

        // 2. Shield Bash deals real damage + Bleed + grants guard frames!
        p.action = PlayerAction::Idle;
        p.stamina = p.max_stamina;
        let label = p.try_start_left_hand_attack().expect("shield bash");
        assert_eq!(label, "Shield Bash");
        assert!(p.is_shield_bash_guarding());
        let mut target = Enemy::spawn("Husk", EnemyArchetype::HollowHusk, ZoneId::AshenSanctuary, Vec3::new(0.0, 0.0, 1.5), false);
        let start_hp = target.hp;
        let mut projs = Vec::new();
        let mut fbs = Vec::new();
        let mut fps = Vec::new();
        let mut parts = ParticleSystem3D::new();
        let mut bosses = [false; 4];
        let mut out = CombatOutcomes::default();
        resolve_player_attack_release(
            &mut p,
            AttackKind::ShieldBash(ShieldId::SpikedBoneShield),
            std::slice::from_mut(&mut target),
            &mut projs,
            &mut fbs,
            &mut fps,
            &mut parts,
            &mut bosses,
            None,
            false,
            &mut out,
        );
        assert!(target.hp < start_hp - 30.0, "Spiked Bone Shield bash must deal real damage");
        assert!(target.bleed_buildup > 0.0, "Spiked Bone Shield bash must apply Bleed");

        // 3. Guarding opens Guard-Counter window -> Heavy triggers GuardCounter!
        p.action = PlayerAction::Idle;
        p.is_guarding = true;
        p.stamina = p.max_stamina;
        resolve_enemy_hit_on_player(&mut target, EnemyAttackKind::Melee, &mut p, &mut parts, &mut out);
        assert!(p.guard_counter_window > 0.5);
        p.try_start_charge_heavy().expect("guard counter");
        assert!(matches!(
            p.action,
            PlayerAction::Attacking { kind: AttackKind::GuardCounter, .. }
        ));

        // 4. Dual-wielding Left-Hand weapon triggers Powerstance Strike!
        p.action = PlayerAction::Idle;
        p.guard_counter_window = 0.0;
        p.stamina = p.max_stamina;
        p.left_hand = HandEquipment::Weapon(WeaponId::BloodlettingDirk);
        let ps_label = p.try_start_left_hand_attack().expect("powerstance");
        assert_eq!(ps_label, "Dual Powerstance Strike");
        assert!(matches!(
            p.action,
            PlayerAction::Attacking { kind: AttackKind::DualPowerstance, .. }
        ));
    }

    #[test]
    fn shield_bash_hits_close_while_spears_attack_much_further() {
        use crate::game::shields::ShieldId;
        let mut p = Player::from_save(&SaveData::default());
        p.pos = Vec3::ZERO;
        p.yaw = 0.0; // facing +Z
        p.zone = ZoneId::AshenSanctuary;
        let mut projs = Vec::new();
        let mut fbs = Vec::new();
        let mut fps = Vec::new();
        let mut parts = ParticleSystem3D::new();
        let mut bosses = [false; crate::game::save::BOSS_COUNT];

        // 1. Shield Bash hits up close (1.5m), but MISSES at mid-range (2.6m)
        let close_enemy = Enemy::spawn("CloseHusk", EnemyArchetype::HollowHusk, ZoneId::AshenSanctuary, Vec3::new(0.0, 0.0, 1.5), false);
        let mid_enemy = Enemy::spawn("MidHusk", EnemyArchetype::HollowHusk, ZoneId::AshenSanctuary, Vec3::new(0.0, 0.0, 2.6), false);
        let close_hp0 = close_enemy.hp;
        let mid_hp0 = mid_enemy.hp;
        let mut out = CombatOutcomes::default();
        let mut bash_targets = [close_enemy, mid_enemy];
        resolve_player_attack_release(
            &mut p,
            AttackKind::ShieldBash(ShieldId::SpikedBoneShield),
            &mut bash_targets,
            &mut projs, &mut fbs, &mut fps, &mut parts, &mut bosses, None, false, &mut out,
        );
        assert!(bash_targets[0].hp < close_hp0, "Shield bash must hit close-range enemy at 1.5m");
        assert!((bash_targets[1].hp - mid_hp0).abs() < 0.01, "Shield bash must NOT hit mid-range enemy at 2.6m");

        // 2. At 4.2m: Straight Sword MISSES, while Crypt Spear HITS with long thrust reach!
        let mut far_sword = Enemy::spawn("FarHuskSword", EnemyArchetype::HollowHusk, ZoneId::AshenSanctuary, Vec3::new(0.0, 0.0, 4.2), false);
        let mut far_spear = Enemy::spawn("FarHuskSpear", EnemyArchetype::HollowHusk, ZoneId::AshenSanctuary, Vec3::new(0.0, 0.0, 4.2), false);
        let far_hp0 = far_sword.hp;
        p.primary_weapon = WeaponId::ForgottenBlade;
        resolve_player_attack_release(
            &mut p,
            AttackKind::Light(0),
            std::slice::from_mut(&mut far_sword),
            &mut projs, &mut fbs, &mut fps, &mut parts, &mut bosses, None, false, &mut out,
        );
        assert!((far_sword.hp - far_hp0).abs() < 0.01, "Straight sword should miss at 4.2m");

        p.primary_weapon = WeaponId::CryptSpear;
        resolve_player_attack_release(
            &mut p,
            AttackKind::Light(0),
            std::slice::from_mut(&mut far_spear),
            &mut projs, &mut fbs, &mut fps, &mut parts, &mut bosses, None, false, &mut out,
        );
        assert!(far_spear.hp < far_hp0, "Crypt Spear must hit at 4.2m long thrust range");
    }

    #[test]
    fn unarmed_bare_fists_zero_weight_punch_hits_close_and_hides_weapon_mesh() {
        let mut save = SaveData::default();
        save.primary_weapon = WeaponId::ForgottenBlade;
        save.str_stat = 20;
        save.dex = 14;
        let mut p = Player::from_save(&save);
        let armed_load = p.current_equip_load();
        let armed_mesh = crate::engine::mesh::build_player_mesh(&p.build_pose(), p.weapon_mesh_kind());

        p.right_hand_unarmed = true;
        let unarmed_load = p.current_equip_load();
        assert!(unarmed_load < armed_load, "Unequipping weapon must reduce equip load");
        assert_eq!(p.active_right_hand_label(), "Bare Fists");

        let unarmed_mesh = crate::engine::mesh::build_player_mesh(&p.build_pose(), p.weapon_mesh_kind());
        assert!(unarmed_mesh.len() < armed_mesh.len(), "Unarmed pose must omit right-hand weapon mesh");

        p.pos = Vec3::ZERO;
        p.yaw = 0.0;
        p.zone = ZoneId::AshenSanctuary;
        p.try_start_attack(false).expect("unarmed light punch");
        let close_e = Enemy::spawn("CloseFist", EnemyArchetype::HollowHusk, ZoneId::AshenSanctuary, Vec3::new(0.0, 0.0, 1.3), false);
        let far_e = Enemy::spawn("FarFist", EnemyArchetype::HollowHusk, ZoneId::AshenSanctuary, Vec3::new(0.0, 0.0, 2.8), false);
        let hp0 = close_e.hp;
        let mut projs = Vec::new();
        let mut fbs = Vec::new();
        let mut fps = Vec::new();
        let mut parts = ParticleSystem3D::new();
        let mut bosses = [false; crate::game::save::BOSS_COUNT];
        let mut out = CombatOutcomes::default();
        let mut targets = [close_e, far_e];
        resolve_player_attack_release(
            &mut p,
            AttackKind::Light(0),
            &mut targets,
            &mut projs, &mut fbs, &mut fps, &mut parts, &mut bosses, None, false, &mut out,
        );
        assert!(targets[0].hp < hp0, "Bare fist punch must damage close enemy at 1.3m");
        assert!((targets[1].hp - hp0).abs() < 0.01, "Bare fist punch must not hit enemy at 2.8m");
    }

    #[test]
    fn two_handing_any_weapon_boosts_str_damage_poise_and_sets_2h_pose() {
        let mut save = SaveData::default();
        save.primary_weapon = WeaponId::ForgottenBlade;
        save.str_stat = 24;
        save.dex = 12;
        let mut p = Player::from_save(&save);
        let dmg_1h = p.active_weapon_damage_breakdown().total;
        assert!(!p.is_two_handing_weapon());
        assert!(!p.build_pose().force_two_handed);

        let msg = p.toggle_two_hand();
        assert!(msg.contains("Two-Handing"), "Toggle message should confirm Two-Handing: {msg}");
        assert!(p.is_two_handing_weapon());
        assert_eq!(p.effective_str(), 36, "Two-handing must grant 1.5x effective STR");
        let dmg_2h = p.active_weapon_damage_breakdown().total;
        assert!(dmg_2h > dmg_1h, "Two-handing must boost STR-scaled damage ({dmg_2h} > {dmg_1h})");

        let pose_2h = p.build_pose();
        assert!(pose_2h.force_two_handed, "2H pose must set force_two_handed");
        assert!(pose_2h.has_shield, "2H pose keeps the shield slung on the hip");
        assert_eq!(p.weapon_guard_stats(), WeaponId::ForgottenBlade.guard_stats().two_handed(), "2H guard blocks with the weapon");
    }

    #[test]
    fn first_person_ranged_aim_fires_along_3d_aim_vector_with_precision_bonus() {
        let mut save = SaveData::default();
        save.primary_weapon = WeaponId::HuntersShortbow;
        save.unlocked_weapons = vec![WeaponId::HuntersShortbow];
        save.dex = 18;
        let mut p = Player::from_save(&save);
        p.pos = Vec3::ZERO;
        p.yaw = 0.0;
        p.zone = ZoneId::AshenSanctuary;

        let mut enemies = Vec::new();
        let mut fbs = Vec::new();
        let mut fps = Vec::new();
        let mut parts = ParticleSystem3D::new();
        let mut bosses = [false; crate::game::save::BOSS_COUNT];
        let mut out = CombatOutcomes::default();

        // Hip-fire shot (no FP aim)
        let mut hip_projs = Vec::new();
        resolve_player_attack_release(
            &mut p,
            AttackKind::Light(0),
            &mut enemies,
            &mut hip_projs, &mut fbs, &mut fps, &mut parts, &mut bosses, None, false, &mut out,
        );
        assert_eq!(hip_projs.len(), 1);

        // First-Person aimed shot looking upward at an angle
        let aim_vec = Vec3::new(0.2, 0.45, 0.87).normalize();
        p.is_aiming_ranged = true;
        p.aim_dir = Some(aim_vec);
        let mut aimed_projs = Vec::new();
        resolve_player_attack_release(
            &mut p,
            AttackKind::Light(0),
            &mut enemies,
            &mut aimed_projs, &mut fbs, &mut fps, &mut parts, &mut bosses, None, false, &mut out,
        );
        assert_eq!(aimed_projs.len(), 1);
        let dir_dot = aimed_projs[0].vel.normalize().dot(aim_vec);
        assert!(dir_dot > 0.995, "FP aimed projectile must fire along exact 3D camera aim_dir (dot={dir_dot})");
        assert!(
            aimed_projs[0].damage > hip_projs[0].damage * 1.15,
            "FP aimed shot must deal +20% precision damage"
        );
        assert!(
            aimed_projs[0].vel.length() > hip_projs[0].vel.length() * 1.15,
            "FP aimed shot must fly faster with precision bonus"
        );
    }
}
