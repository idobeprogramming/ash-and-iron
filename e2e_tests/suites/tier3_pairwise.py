"""Tier 3 Cross-Feature Pairwise Integration Tests (20 tests: T3-01..T3-20)."""

from __future__ import annotations

import math

from harness import AshAndIronTestCase, SCRIPTS_DIR


class TestTier3PairwiseCombinations(AshAndIronTestCase):
    tier = 3
    method_features: dict[str, tuple[str, ...]] = {
        "test_t3_01_f2_f7_f14_flashbang_hybrid_rt_syrith_exposure": ("F2", "F7", "F14"),
        "test_t3_02_f7_f6_f14_cinder_resin_firebomb_malakor_crack": ("F7", "F6", "F14"),
        "test_t3_03_f12_f7_f14_vaelor_parry_riposte_rime_flashbang": ("F12", "F7", "F14"),
        "test_t3_04_f11_f9_f12_shortcuts_warp_bloodstain_reclaim": ("F11", "F9", "F12"),
        "test_t3_05_f14_f2_f3_pale_flame_full_rt_ignition_wave": ("F14", "F2", "F3"),
        "test_t3_06_f4_f7_f6_first_person_lock_on_ranged_attacks": ("F4", "F7", "F6"),
        "test_t3_07_f6_f8_f15_f14_temper_save_reload_damage_increase": ("F6", "F8", "F15", "F14"),
        "test_t3_08_f5_f12_f14_buffered_dodge_through_syrith_lunge": ("F5", "F12", "F14"),
        "test_t3_09_f7_f13_f2_flashbang_shadow_stalker_hybrid_rt": ("F7", "F13", "F2"),
        "test_t3_10_f10_f11_f8_seamless_walk_unlock_shortcut1_and_rest_tomb1": ("F10", "F11", "F8"),
        "test_t3_11_f8_f13_f14_rest_at_tomb2_respawns_mobs_not_boss_or_shortcut": ("F8", "F13", "F14"),
        "test_t3_12_f4_f10_f3_orbit_camera_on_catacomb_stairs_near_wall": ("F4", "F10", "F3"),
        "test_t3_13_f6_f12_f13_bloodletting_dirk_blood_resin_backstab_knight": ("F6", "F12", "F13"),
        "test_t3_14_f14_f6_f12_umbral_stiletto_shadowstep_lunge_evades_swing": ("F14", "F6", "F12"),
        "test_t3_15_f14_f12_f13_ossuary_greathammer_earthshatter_breaks_knight_guard": ("F14", "F12", "F13"),
        "test_t3_16_f1_f2_f15_rt_settings_saved_and_restored_without_flags": ("F1", "F2", "F15"),
        "test_t3_17_f1_f15_f9_reset_save_reblocks_tomb_warp": ("F1", "F15", "F9"),
        "test_t3_18_f7_f12_f10_ashen_vial_and_guard_on_ossuary_span": ("F7", "F12", "F10"),
        "test_t3_19_f5_f4_f13_lock_on_switch_across_mixed_enemy_group": ("F5", "F4", "F13"),
        "test_t3_20_f11_f14_f15_syrith_drop_shortcut2_persist_across_reload": ("F11", "F14", "F15"),
    }

    def test_t3_01_f2_f7_f14_flashbang_hybrid_rt_syrith_exposure(self) -> None:
        unlit = self.session.run_steps(
            "t3_01_unlit",
            [
                {"action": "NewGame"},
                {"action": "NavigateToZone", "zone": "WeepingCatacombs"},
                {"action": "ApproachLandmark", "target": "CryptSanctumFogGate"},
                {"action": "Press", "button": "A"},
                {"action": "Press", "button": "RB"},
            ],
            reset_save=True,
            extra_args=["--rt-mode", "hybrid", "--rt-quality", "high"],
        )
        syrith_unlit = next(e for e in unlit["world"]["enemies"] if e["kind"] == "Syrith")
        dmg_unlit = syrith_unlit["max_hp"] - syrith_unlit["hp"]
        self.assertGreater(dmg_unlit, 0.0)

        st = self.session.run_steps(
            "t3_01",
            [
                {"action": "NewGame"},
                {"action": "NavigateToZone", "zone": "WeepingCatacombs"},
                {"action": "ApproachLandmark", "target": "CryptSanctumFogGate"},
                {"action": "Press", "button": "A"},
                {"action": "SelectMenuOption", "label": "SelectItem", "arg": "LumenFlashbang"},
                {"action": "Press", "button": "X"},
                {"action": "Press", "button": "RB"},
            ],
            reset_save=True,
            extra_args=["--rt-mode", "hybrid", "--rt-quality", "high"],
        )
        self.assertGreater(st["world"]["flash_light_intensity"], 0.0)
        self.assertGreater(st["rendering"]["last_rt_stats"]["shadow_rays"], 0)
        syrith = next(e for e in st["world"]["enemies"] if e["kind"] == "Syrith")
        self.assertTrue(syrith["illuminated"])
        self.assertLess(syrith["hp"], syrith["max_hp"])
        dmg_lit = syrith["max_hp"] - syrith["hp"]
        self.assertGreater(dmg_lit, dmg_unlit)

    def test_t3_02_f7_f6_f14_cinder_resin_firebomb_malakor_crack(self) -> None:
        _, st = self.session.run_script_file(SCRIPTS_DIR / "malakor_armor_crack.json")
        self.assertTrue(st["world"]["boss_armor_cracked"])
        self.assertTrue(st["world"]["defeated_bosses"][1])

    def test_t3_03_f12_f7_f14_vaelor_parry_riposte_rime_flashbang(self) -> None:
        _, st = self.session.run_script_file(SCRIPTS_DIR / "vaelor_parry_riposte.json")
        self.assertGreaterEqual(st["player"]["parries_landed"], 1)
        self.assertGreaterEqual(st["player"]["ripostes_landed"], 1)
        self.assertTrue(st["world"]["defeated_bosses"][2])
        owned = {w["id"] for w in st["inventory"]["weapons"]}
        self.assertIn("GreatswordOfThePaleFlame", owned)

    def test_t3_04_f11_f9_f12_shortcuts_warp_bloodstain_reclaim(self) -> None:
        dead = self.session.run_steps(
            "t3_04_prep",
            [
                {"action": "NewGame"},
                {"action": "SelectMenuOption", "label": "SelectItem", "arg": "CinderShard"},
                {"action": "Press", "button": "X"},
                {"action": "NavigateToZone", "zone": "WeepingCatacombs"},
                {"action": "ApproachLandmark", "target": "OneWayIronDoor_CatacombsSide"},
                {"action": "Press", "button": "A"},
                {"action": "ApproachLandmark", "target": "PortcullisLever"},
                {"action": "Press", "button": "A"},
                {"action": "NavigateToZone", "zone": "SunkenBasin"},
                {"action": "ApproachLandmark", "target": "SunkenBasinTomb"},
                {"action": "Press", "button": "A"},
                {"action": "Wait", "duration_ms": 80},
                {"action": "SelectMenuOption", "label": "Emerge"},
                {"action": "NavigateToZone", "zone": "RustCloister"},
            ]
            + [
                step
                for _ in range(3)
                for step in (
                    {"action": "WaitForEnemyAttack", "enemy": "BlackIronKnight", "attack_kind": "slam", "lead_ms": 32},
                    {"action": "Wait", "duration_ms": 48},
                )
            ],
            reset_save=True,
        )
        self.assertEqual(dead["app_state"], "Dead")
        self.assertEqual(dead["player"]["ash"], 0)
        pre_death_ash = dead["player"]["bloodstain"]["ash"]
        self.assertGreater(pre_death_ash, 0)
        reclaimed = self.session.run_steps(
            "t3_04_warp_reclaim",
            [
                {"action": "Press", "button": "A"},
                {"action": "ApproachLandmark", "target": "SunkenBasinTomb"},
                {"action": "Press", "button": "A"},
                {"action": "Wait", "duration_ms": 80},
                {"action": "ConfirmTombWarp", "tomb_index": 0},
                {"action": "ConfirmTombWarp", "tomb_index": 2},
                {"action": "SelectMenuOption", "label": "Emerge"},
                {"action": "NavigateToZone", "zone": "RustCloister"},
                {"action": "ApproachLandmark", "target": "Bloodstain"},
                {"action": "Press", "button": "A"},
            ],
            reset_save=False,
        )
        self.assertEqual(reclaimed["world"]["unlocked_shortcuts"][:2], [True, True])
        self.assertEqual(reclaimed["player"]["ash"], pre_death_ash)
        self.assertFalse(reclaimed["player"]["bloodstain_active"])

    def test_t3_05_f14_f2_f3_pale_flame_full_rt_ignition_wave(self) -> None:
        self.session.run_script_file(SCRIPTS_DIR / "vaelor_parry_riposte.json")
        st = self.session.run_steps(
            "t3_05",
            [
                {"action": "ContinueGame"},
                {"action": "SelectMenuOption", "label": "EquipWeapon", "arg": "GreatswordOfThePaleFlame"},
                {"action": "NavigateToZone", "zone": "WeepingCatacombs"},
                {"action": "Press", "button": "LT"},
            ],
            reset_save=False,
            extra_args=["--rt-mode", "full", "--rt-quality", "high"],
        )
        rt = st["rendering"]["last_rt_stats"]
        self.assertGreater(rt["primary_rays"], 0)
        self.assertGreater(rt["shadow_rays"], 0)
        self.assertGreater(rt["reflection_rays"], 0)
        self.assertGreater(st["rendering"]["active_particles"], 0)

    def test_t3_06_f4_f7_f6_first_person_lock_on_ranged_attacks(self) -> None:
        st = self.session.run_steps(
            "t3_06",
            [
                {"action": "NewGame"},
                {"action": "SelectMenuOption", "label": "EquipWeapon", "arg": "BoneCrossbow"},
                {"action": "NavigateToZone", "zone": "WindsweptGraveyard"},
                {"action": "Press", "button": "DPadUp"},
                {"action": "Press", "button": "R3"},
                {"action": "SelectMenuOption", "label": "SelectItem", "arg": "ThrowingDagger"},
                {"action": "Press", "button": "X"},
                {"action": "Press", "button": "RB"},
            ],
            reset_save=True,
        )
        self.assertEqual(st["player"]["camera_mode"], "FirstPerson")
        self.assertTrue(st["player"]["locked_on"])
        self.assertTrue(any("projectile" in ev.lower() for ev in st["events"]))

    def test_t3_07_f6_f8_f15_f14_temper_save_reload_damage_increase(self) -> None:
        base_hit = self.session.run_steps(
            "t3_07_base",
            [
                {"action": "NewGame"},
                {"action": "SelectMenuOption", "label": "EquipWeapon", "arg": "CryptSpear"},
                {"action": "NavigateToZone", "zone": "CryptSanctum"},
                {"action": "Press", "button": "RB"},
            ],
            reset_save=True,
        )
        syrith_base = next(e for e in base_hit["world"]["enemies"] if e["kind"] == "Syrith")
        dmg_0 = syrith_base["max_hp"] - syrith_base["hp"]
        self.assertGreater(dmg_0, 0.0)

        self.session.run_steps(
            "t3_07_temper",
            [
                {"action": "NewGame"},
                {"action": "SelectMenuOption", "label": "EquipWeapon", "arg": "CryptSpear"},
                {"action": "SelectMenuOption", "label": "SelectItem", "arg": "CinderShard"},
                {"action": "Press", "button": "X"},
                {"action": "NavigateToZone", "zone": "WindsweptGraveyard"},
                {"action": "ApproachLandmark", "target": "HollowHusk"},
                {"action": "Press", "button": "RT"},
                {"action": "Wait", "duration_ms": 900},
                {"action": "Press", "button": "RT"},
                {"action": "Wait", "duration_ms": 900},
                {"action": "Press", "button": "RT"},
                {"action": "Wait", "duration_ms": 900},
                {"action": "Press", "button": "RT"},
                {"action": "NavigateToZone", "zone": "AshenSanctuary"},
                {"action": "ApproachLandmark", "target": "SanctuaryTomb"},
                {"action": "Press", "button": "A"},
                {"action": "Wait", "duration_ms": 80},
                {"action": "SelectMenuOption", "label": "Temper Armament", "arg": "CryptSpear"},
                {"action": "SelectMenuOption", "label": "Temper Armament", "arg": "CryptSpear"},
                {"action": "SelectMenuOption", "label": "Emerge"},
            ],
            reset_save=True,
        )
        reloaded = self.session.run_steps(
            "t3_07_reloaded",
            [
                {"action": "ContinueGame"},
                {"action": "NavigateToZone", "zone": "CryptSanctum"},
                {"action": "Press", "button": "RB"},
            ],
            reset_save=False,
        )
        spear = next(w for w in reloaded["inventory"]["weapons"] if w["id"] == "CryptSpear")
        self.assertEqual(spear["temper"], 2)
        syrith_t2 = next(e for e in reloaded["world"]["enemies"] if e["kind"] == "Syrith")
        dmg_2 = syrith_t2["max_hp"] - syrith_t2["hp"]
        self.assertGreater(dmg_2, dmg_0)

    def test_t3_08_f5_f12_f14_buffered_dodge_through_syrith_lunge(self) -> None:
        st = self.session.run_steps(
            "t3_08",
            [
                {"action": "NewGame"},
                {"action": "NavigateToZone", "zone": "CryptSanctum"},
                {"action": "Press", "button": "RB"},
                {"action": "WaitForAttackRecovery", "remaining_ms": 96},
                {"action": "WaitForEnemyAttack", "enemy": "Syrith", "attack_kind": "melee", "lead_ms": 140},
                {"action": "Press", "button": "B"},
                {"action": "Wait", "duration_ms": 200},
            ],
            reset_save=True,
        )
        self.assertEqual(st["player"]["dodges_triggered"], 1)
        self.assertEqual(st["player"]["hp"], st["player"]["max_hp"])

    def test_t3_09_f7_f13_f2_flashbang_shadow_stalker_hybrid_rt(self) -> None:
        st = self.session.run_steps(
            "t3_09",
            [
                {"action": "NewGame"},
                {"action": "Press", "button": "DPadRight"},
                {"action": "NavigateToZone", "zone": "WeepingCatacombs"},
                {"action": "SelectMenuOption", "label": "SelectItem", "arg": "LumenFlashbang"},
                {"action": "Press", "button": "X"},
                {"action": "ApproachLandmark", "target": "ShadowStalker"},
                {"action": "Press", "button": "R3"},
                {"action": "Press", "button": "RT"},
                {"action": "Wait", "duration_ms": 900},
                {"action": "Press", "button": "RT"},
                {"action": "Wait", "duration_ms": 900},
                {"action": "Press", "button": "RT"},
                {"action": "Wait", "duration_ms": 900},
                {"action": "Press", "button": "RT"},
                {"action": "Wait", "duration_ms": 900},
                {"action": "Press", "button": "RT"},
                {"action": "Wait", "duration_ms": 900},
                {"action": "Press", "button": "RT"},
            ],
            reset_save=True,
            extra_args=["--rt-mode", "hybrid", "--rt-quality", "medium"],
        )
        self.assertGreater(st["rendering"]["last_rt_stats"]["shadow_rays"], 0)
        stalker = next(e for e in st["world"]["enemies"] if e["kind"] == "ShadowStalker")
        self.assertFalse(stalker["alive"])

    def test_t3_10_f10_f11_f8_seamless_walk_unlock_shortcut1_and_rest_tomb1(self) -> None:
        st = self.session.run_steps(
            "t3_10",
            [
                {"action": "NewGame"},
                {"action": "NavigateToZone", "zone": "WindsweptGraveyard"},
                {"action": "NavigateToZone", "zone": "WeepingCatacombs"},
                {"action": "ApproachLandmark", "target": "OneWayIronDoor_CatacombsSide"},
                {"action": "Press", "button": "A"},
                {"action": "NavigateToZone", "zone": "AshenSanctuary"},
                {"action": "ApproachLandmark", "target": "SanctuaryTomb"},
                {"action": "Press", "button": "A"},
                {"action": "Wait", "duration_ms": 80},
            ],
            reset_save=True,
        )
        self.assertTrue(st["world"]["unlocked_shortcuts"][0])
        self.assertEqual(st["app_state"], "SpikeTombMenu")

    def test_t3_11_f8_f13_f14_rest_at_tomb2_respawns_mobs_not_boss_or_shortcut(self) -> None:
        self.session.run_script_file(SCRIPTS_DIR / "syrith_flashbang_fight.json")
        st = self.session.run_steps(
            "t3_11",
            [
                {"action": "NavigateToZone", "zone": "WeepingCatacombs"},
                {"action": "ApproachLandmark", "target": "OneWayIronDoor_CatacombsSide"},
                {"action": "Press", "button": "A"},
                {"action": "NavigateToZone", "zone": "WindsweptGraveyard"},
                {"action": "ApproachLandmark", "target": "HollowHusk"},
                {"action": "Press", "button": "RT"},
                {"action": "Wait", "duration_ms": 600},
                {"action": "Press", "button": "RT"},
                {"action": "NavigateToZone", "zone": "SunkenBasin"},
                {"action": "ApproachLandmark", "target": "SunkenBasinTomb"},
                {"action": "Press", "button": "A"},
                {"action": "Wait", "duration_ms": 80},
            ],
            reset_save=False,
        )
        husk = next(e for e in st["world"]["enemies"] if e["id"] == "HollowHusk_01")
        self.assertTrue(husk["alive"])
        self.assertTrue(st["world"]["defeated_bosses"][0])
        self.assertTrue(st["world"]["unlocked_shortcuts"][0])

    def test_t3_12_f4_f10_f3_orbit_camera_on_catacomb_stairs_near_wall(self) -> None:
        st = self.session.run_steps(
            "t3_12",
            [
                {"action": "NewGame"},
                {"action": "NavigateToZone", "zone": "WeepingCatacombs"},
                {"action": "ApproachLandmark", "target": "Stairs"},
                {"action": "Move", "x": 0.0, "y": 1.0, "duration_ms": 160},
                {"action": "ApproachLandmark", "target": "Wall"},
                {"action": "Look", "yaw": 0.7, "pitch": 0.2, "duration_ms": 120},
            ],
            reset_save=True,
        )
        self.assertLess(st["player"]["camera_dist_clamped"], st["player"]["camera_nominal_dist"])
        self.assertTrue(st["rendering"]["hud_snapshot_ascii"].strip())

    def test_t3_13_f6_f12_f13_bloodletting_dirk_blood_resin_backstab_knight(self) -> None:
        st = self.session.run_steps(
            "t3_13",
            [
                {"action": "NewGame"},
                {"action": "SelectMenuOption", "label": "EquipWeapon", "arg": "BloodlettingDirk"},
                {"action": "SelectMenuOption", "label": "SelectItem", "arg": "BloodResin"},
                {"action": "Press", "button": "X"},
                {"action": "NavigateToZone", "zone": "RustCloister"},
                {"action": "ApproachLandmark", "target": "BlackIronKnight"},
                {"action": "MoveRelative", "direction": "behind_target", "distance": 1.0},
                {"action": "Press", "button": "RB"},
            ],
            reset_save=True,
        )
        self.assertEqual(st["player"]["backstabs_landed"], 1)
        knight = next(e for e in st["world"]["enemies"] if e["id"] == "BlackIronKnight_01")
        self.assertIn("Bleed", knight["status"])

    def test_t3_14_f14_f6_f12_umbral_stiletto_shadowstep_lunge_evades_swing(self) -> None:
        self.session.run_script_file(SCRIPTS_DIR / "syrith_flashbang_fight.json")
        st = self.session.run_steps(
            "t3_14",
            [
                {"action": "SelectMenuOption", "label": "EquipWeapon", "arg": "UmbralStiletto"},
                {"action": "NavigateToZone", "zone": "WindsweptGraveyard"},
                {"action": "ApproachLandmark", "target": "HollowHusk"},
                {"action": "WaitForEnemyAttack", "enemy": "HollowHusk", "attack_kind": "melee", "lead_ms": 96},
                {"action": "Press", "button": "LT"},
                {"action": "Wait", "duration_ms": 160},
            ],
            reset_save=False,
        )
        self.assertEqual(st["player"]["hp"], st["player"]["max_hp"])
        self.assertTrue(any("Shadowstep Lunge" in ev for ev in st["events"]))

    def test_t3_15_f14_f12_f13_ossuary_greathammer_earthshatter_breaks_knight_guard(self) -> None:
        self.session.run_script_file(SCRIPTS_DIR / "malakor_armor_crack.json")
        st = self.session.run_steps(
            "t3_15",
            [
                {"action": "SelectMenuOption", "label": "EquipWeapon", "arg": "OssuaryGreathammer"},
                {"action": "NavigateToZone", "zone": "RustCloister"},
                {"action": "ApproachLandmark", "target": "BlackIronKnight"},
                {"action": "Press", "button": "LT"},
            ],
            reset_save=False,
        )
        self.assertTrue(any("Earthshatter Slam" in ev for ev in st["events"]))
        knight = next(e for e in st["world"]["enemies"] if e["id"] == "BlackIronKnight_01")
        self.assertIn("Burn", knight["status"])
        self.assertFalse(knight["guarding"])
        self.assertTrue(knight["staggered"])
        self.assertTrue(any("guard broken" in ev.lower() for ev in st["events"]))

    def test_t3_16_f1_f2_f15_rt_settings_saved_and_restored_without_flags(self) -> None:
        self.session.run_steps(
            "t3_16_set",
            [
                {"action": "NewGame"},
                {"action": "Press", "button": "Start"},
                {"action": "SelectMenuOption", "label": "SetRtMode", "arg": "Hybrid"},
                {"action": "SelectMenuOption", "label": "SetRtQuality", "arg": "High"},
                {"action": "SelectMenuOption", "label": "Close"},
            ],
            reset_save=True,
            extra_args=["--rt-mode", "off"],
        )
        _, reloaded = self.session.run_script_file(SCRIPTS_DIR / "wait_5ticks.json")
        self.assertEqual(reloaded["rendering"]["rt_mode"], "Hybrid")
        self.assertEqual(reloaded["rendering"]["rt_quality"], "High")

    def test_t3_17_f1_f15_f9_reset_save_reblocks_tomb_warp(self) -> None:
        self.session.run_steps(
            "t3_17_discover",
            [
                {"action": "NewGame"},
                {"action": "NavigateToZone", "zone": "SunkenBasin"},
                {"action": "ApproachLandmark", "target": "SunkenBasinTomb"},
                {"action": "Press", "button": "A"},
            ],
            reset_save=True,
        )
        self.session.reset_save()
        st = self.session.run_steps(
            "t3_17_warp_blocked",
            [
                {"action": "NewGame"},
                {"action": "ApproachLandmark", "target": "SanctuaryTomb"},
                {"action": "Press", "button": "A"},
                {"action": "Wait", "duration_ms": 80},
                {"action": "ConfirmTombWarp", "tomb_index": 1},
            ],
            reset_save=False,
        )
        self.assertEqual(st["world"]["discovered_tombs"], [True] + [False] * 15)
        self.assertEqual(st["world"]["tomb_warp_result"], "RejectedUndiscovered")

    def test_t3_18_f7_f12_f10_ashen_vial_and_guard_on_ossuary_span(self) -> None:
        st = self.session.run_steps(
            "t3_18",
            [
                {"action": "NewGame"},
                {"action": "NavigateToZone", "zone": "OssuarySpan"},
                {"action": "WaitForEnemyAttack", "enemy": "Malakor", "attack_kind": "melee", "lead_ms": 48},
                {"action": "Wait", "duration_ms": 64},
                {"action": "SelectMenuOption", "label": "SelectItem", "arg": "AshenVial"},
                {"action": "Press", "button": "X"},
                {"action": "WaitForEnemyAttack", "enemy": "Malakor", "attack_kind": "melee", "lead_ms": 80},
                {"action": "Hold", "button": "LB", "duration_ms": 140},
            ],
            reset_save=True,
        )
        self.assertGreater(st["player"]["hp"], 0.0)
        self.assertTrue(all(math.isfinite(c) for c in st["player"]["pos"]))

    def test_t3_19_f5_f4_f13_lock_on_switch_across_mixed_enemy_group(self) -> None:
        base_steps = [
            {"action": "NewGame"},
            {"action": "NavigateToZone", "zone": "WindsweptGraveyard"},
            {"action": "Press", "button": "R3"},
        ]
        s1 = self.session.run_steps("t3_19_a", base_steps, reset_save=True)
        t1 = s1["player"]["locked_target"]
        s2 = self.session.run_steps(
            "t3_19_b",
            base_steps + [{"action": "Look", "yaw": 1.0, "pitch": 0.0, "duration_ms": 48}],
            reset_save=True,
        )
        t2 = s2["player"]["locked_target"]
        s3 = self.session.run_steps(
            "t3_19_c",
            base_steps
            + [
                {"action": "Look", "yaw": 1.0, "pitch": 0.0, "duration_ms": 48},
                {"action": "Look", "yaw": 1.0, "pitch": 0.0, "duration_ms": 48},
            ],
            reset_save=True,
        )
        t3 = s3["player"]["locked_target"]
        self.assertEqual(len({t1, t2, t3}), 3)

    def test_t3_20_f11_f14_f15_syrith_drop_shortcut2_persist_across_reload(self) -> None:
        self.session.run_script_file(SCRIPTS_DIR / "syrith_flashbang_fight.json")
        self.session.run_steps(
            "t3_20_shortcut2",
            [
                {"action": "NavigateToZone", "zone": "WeepingCatacombs"},
                {"action": "ApproachLandmark", "target": "PortcullisLever"},
                {"action": "Press", "button": "A"},
            ],
            reset_save=False,
        )
        _, reloaded = self.session.run_script_file(SCRIPTS_DIR / "wait_5ticks.json")
        self.assertTrue(reloaded["world"]["defeated_bosses"][0])
        self.assertTrue(reloaded["world"]["unlocked_shortcuts"][1])
        owned = {w["id"] for w in reloaded["inventory"]["weapons"]}
        self.assertIn("UmbralStiletto", owned)
