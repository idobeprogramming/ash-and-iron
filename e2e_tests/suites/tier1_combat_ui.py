"""Tier 1 Feature Coverage Tests for F12 (Player Combat), F13 (Bestiary), F14 (Bosses & Weapon Arts), F15 (English UI & Save)."""

from __future__ import annotations

from contracts import assert_english_only
from harness import AshAndIronTestCase, SCRIPTS_DIR


class TestTier1F12PlayerController(AshAndIronTestCase):
    tier = 1
    feature = "F12"

    def test_t1_f12_01_dodge_roll_iframes_evade_enemy_strike(self) -> None:
        state = self.session.run_steps(
            "roll_evade",
            [
                {"action": "NewGame"},
                {"action": "NavigateToZone", "zone": "WindsweptGraveyard"},
                {"action": "WaitForEnemyAttack", "enemy": "HollowHusk", "attack_kind": "melee", "lead_ms": 96},
                {"action": "Press", "button": "B"},
                {"action": "Wait", "duration_ms": 160},
            ],
            reset_save=True,
        )
        self.assertEqual(state["player"]["hp"], state["player"]["max_hp"])
        self.assertEqual(state["player"]["dodges_triggered"], 1)
        self.assertLess(state["player"]["stamina"], state["player"]["max_stamina"])

    def test_t1_f12_02_guard_mitigates_incoming_physical_damage(self) -> None:
        unguarded = self.session.run_steps(
            "unguarded_hit",
            [
                {"action": "NewGame"},
                {"action": "NavigateToZone", "zone": "WindsweptGraveyard"},
                {"action": "WaitForEnemyAttack", "enemy": "HollowHusk", "attack_kind": "melee", "lead_ms": 48},
                {"action": "Wait", "duration_ms": 80},
            ],
            reset_save=True,
        )
        guarded = self.session.run_steps(
            "guarded_hit",
            [
                {"action": "NewGame"},
                {"action": "NavigateToZone", "zone": "WindsweptGraveyard"},
                {"action": "WaitForEnemyAttack", "enemy": "HollowHusk", "attack_kind": "melee", "lead_ms": 80},
                {"action": "Hold", "button": "LB", "duration_ms": 160},
            ],
            reset_save=True,
        )
        self.assertGreater(guarded["player"]["hp"], unguarded["player"]["hp"])
        self.assertLess(guarded["player"]["stamina"], guarded["player"]["max_stamina"])

    def test_t1_f12_03_parry_and_riposte_on_melee_swing(self) -> None:
        state = self.session.run_steps(
            "parry_riposte",
            [
                {"action": "NewGame"},
                {"action": "NavigateToZone", "zone": "WindsweptGraveyard"},
                {"action": "ApproachLandmark", "target": "HollowHusk"},
                {"action": "WaitForEnemyAttack", "enemy": "HollowHusk", "attack_kind": "melee", "lead_ms": 120},
                {"action": "Press", "button": "LT"},
                {"action": "Press", "button": "RB"},
            ],
            reset_save=True,
        )
        self.assertEqual(state["player"]["parries_landed"], 1)
        self.assertEqual(state["player"]["ripostes_landed"], 1)

    def test_t1_f12_04_death_drops_bloodstain_and_recovers_ash(self) -> None:
        pre_death = self.session.run_steps(
            "pre_death_ash",
            [
                {"action": "NewGame"},
                {"action": "SelectMenuOption", "label": "SelectItem", "arg": "CinderShard"},
                {"action": "Press", "button": "X"},
            ],
            reset_save=True,
        )
        ash_pre_death = pre_death["player"]["ash"]
        self.assertGreater(ash_pre_death, 0)

        dead = self.session.run_steps(
            "die_with_ash",
            [
                {"action": "NavigateToZone", "zone": "WindsweptGraveyard"},
                {"action": "WaitForEnemyAttack", "enemy": "HollowHusk", "attack_kind": "melee", "lead_ms": 32},
                {"action": "Wait", "duration_ms": 48},
                {"action": "WaitForEnemyAttack", "enemy": "HollowHusk", "attack_kind": "melee", "lead_ms": 32},
                {"action": "Wait", "duration_ms": 48},
                {"action": "WaitForEnemyAttack", "enemy": "HollowHusk", "attack_kind": "melee", "lead_ms": 32},
                {"action": "Wait", "duration_ms": 48},
                {"action": "WaitForEnemyAttack", "enemy": "HollowHusk", "attack_kind": "melee", "lead_ms": 32},
                {"action": "Wait", "duration_ms": 48},
                {"action": "WaitForEnemyAttack", "enemy": "HollowHusk", "attack_kind": "melee", "lead_ms": 32},
                {"action": "Wait", "duration_ms": 48},
            ],
            reset_save=False,
        )
        self.assertEqual(dead["app_state"], "Dead")
        self.assertEqual(dead["player"]["ash"], 0)
        self.assertTrue(dead["player"]["bloodstain_active"])
        self.assertEqual(dead["player"]["bloodstain"]["ash"], ash_pre_death)

        reclaimed = self.session.run_steps(
            "reclaim_stain",
            [
                {"action": "Press", "button": "A"},
                {"action": "NavigateToZone", "zone": "WindsweptGraveyard"},
                {"action": "ApproachLandmark", "target": "Bloodstain"},
                {"action": "Press", "button": "A"},
            ],
            reset_save=False,
        )
        self.assertEqual(reclaimed["player"]["ash"], ash_pre_death)
        self.assertFalse(reclaimed["player"]["bloodstain_active"])

    def test_t1_f12_05_stamina_regenerates_idle_and_backstab_works(self) -> None:
        state = self.session.run_steps(
            "regen_and_backstab",
            [
                {"action": "NewGame"},
                {"action": "Press", "button": "B"},
                {"action": "Wait", "duration_ms": 1200},
                {"action": "NavigateToZone", "zone": "WindsweptGraveyard"},
                {"action": "ApproachLandmark", "target": "HollowHusk"},
                {"action": "MoveRelative", "direction": "behind_target", "distance": 1.0},
                {"action": "Press", "button": "RB"},
                {"action": "ApproachLandmark", "target": "HollowHusk"},
                {"action": "Press", "button": "DPadRight"},
                {"action": "Wait", "duration_ms": 800},
                {"action": "Press", "button": "RT"},
                {"action": "Wait", "duration_ms": 800},
                {"action": "Press", "button": "RT"},
            ],
            reset_save=True,
        )
        self.assertEqual(state["player"]["backstabs_landed"], 1)
        husk = next(e for e in state["world"]["enemies"] if e["id"] == "HollowHusk_01")
        self.assertFalse(husk["alive"])


class TestTier1F13StandardEnemies(AshAndIronTestCase):
    tier = 1
    feature = "F13"

    def test_t1_f13_01_hollow_husk_and_ash_hound_engage_and_drop_ash(self) -> None:
        after_husk = self.session.run_steps(
            "husk_kill",
            [
                {"action": "NewGame"},
                {"action": "Press", "button": "DPadRight"},
                {"action": "NavigateToZone", "zone": "WindsweptGraveyard"},
                {"action": "ApproachLandmark", "target": "HollowHusk"},
                {"action": "Press", "button": "RT"},
                {"action": "Wait", "duration_ms": 900},
                {"action": "Press", "button": "RT"},
                {"action": "Wait", "duration_ms": 900},
                {"action": "Press", "button": "RT"},
                {"action": "Wait", "duration_ms": 600},
            ],
            reset_save=True,
        )
        husk_1 = next(e for e in after_husk["world"]["enemies"] if e["id"] == "HollowHusk_01")
        self.assertFalse(husk_1["alive"])
        self.assertGreater(after_husk["player"]["ash"], 0)

        state = self.session.run_steps(
            "hound_kill",
            [
                {"action": "ApproachLandmark", "target": "AshHound"},
                {"action": "Press", "button": "RT"},
                {"action": "Wait", "duration_ms": 900},
                {"action": "Press", "button": "RT"},
            ],
            reset_save=False,
        )
        hound = next(e for e in state["world"]["enemies"] if e["id"] == "AshHound_01")
        self.assertFalse(hound["alive"])
        self.assertGreater(state["player"]["ash"], after_husk["player"]["ash"])

    def test_t1_f13_02_bone_crossbowman_fires_bolts_along_los(self) -> None:
        state = self.session.run_steps(
            "crossbowman_los",
            [
                {"action": "NewGame"},
                {"action": "NavigateToZone", "zone": "WindsweptGraveyard"},
                {"action": "WaitForEnemyAttack", "enemy": "BoneCrossbowman", "attack_kind": "bolt", "lead_ms": 48},
                {"action": "Wait", "duration_ms": 80},
            ],
            reset_save=True,
        )
        self.assertLess(state["player"]["hp"], state["player"]["max_hp"])

    def test_t1_f13_03_blood_flagellant_bleed_and_black_iron_knight_strike_crack(self) -> None:
        bleed = self.session.run_steps(
            "flagellant_bleed",
            [
                {"action": "NewGame"},
                {"action": "NavigateToZone", "zone": "WeepingCatacombs"},
                {"action": "WaitForEnemyAttack", "enemy": "BloodFlagellant", "attack_kind": "melee", "lead_ms": 48},
                {"action": "Wait", "duration_ms": 80},
            ],
            reset_save=True,
        )
        self.assertGreater(bleed["player"]["bleed_buildup"], 0.0)

        knight_cracked = self.session.run_steps(
            "knight_strike",
            [
                {"action": "NewGame"},
                {"action": "SelectMenuOption", "label": "EquipWeapon", "arg": "OssuaryMaul"},
                {"action": "NavigateToZone", "zone": "RustCloister"},
                {"action": "ApproachLandmark", "target": "BlackIronKnight"},
                {"action": "Press", "button": "RB"},
            ],
            reset_save=True,
        )
        knight = next(e for e in knight_cracked["world"]["enemies"] if e["id"] == "BlackIronKnight_01")
        self.assertLess(knight["hp"], knight["max_hp"])
        self.assertFalse(knight["guarding"])
        self.assertTrue(knight["staggered"])
        self.assertTrue(any("guard broken" in ev.lower() for ev in knight_cracked["events"]))

    def test_t1_f13_04_shadow_stalker_concealed_in_darkness_vs_close_lantern(self) -> None:
        dark = self.session.run_steps(
            "stalker_dark",
            [
                {"action": "NewGame"},
                {"action": "NavigateToZone", "zone": "WeepingCatacombs"},
                {"action": "ApproachLandmark", "target": "ShadowStalker"},
            ],
            reset_save=True,
        )
        s_dark = next(e for e in dark["world"]["enemies"] if e["kind"] == "ShadowStalker")
        self.assertFalse(s_dark["illuminated"])
        self.assertFalse(s_dark["targetable"])

        close = self.session.run_steps(
            "stalker_close",
            [{"action": "ApproachLandmark", "target": "ShadowStalker_LanternClose"}],
            reset_save=False,
        )
        s_close = next(e for e in close["world"]["enemies"] if e["kind"] == "ShadowStalker")
        self.assertTrue(s_close["illuminated"])
        self.assertTrue(s_close["targetable"])

    def test_t1_f13_05_lumen_flashbang_exposes_and_staggers_shadow_stalker(self) -> None:
        state = self.session.run_steps(
            "stalker_flashbang",
            [
                {"action": "NewGame"},
                {"action": "Press", "button": "DPadRight"},
                {"action": "NavigateToZone", "zone": "WeepingCatacombs"},
                {"action": "SelectMenuOption", "label": "SelectItem", "arg": "LumenFlashbang"},
                {"action": "Press", "button": "X"},
                {"action": "ApproachLandmark", "target": "ShadowStalker"},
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
        )
        stalker = next(e for e in state["world"]["enemies"] if e["kind"] == "ShadowStalker")
        self.assertTrue(stalker["illuminated"])
        self.assertFalse(stalker["alive"])


class TestTier1F14BossesAndWeaponArts(AshAndIronTestCase):
    tier = 1
    feature = "F14"

    def test_t1_f14_01_syrith_flashbang_weakness_phase2_and_umbral_stiletto_drop(self) -> None:
        _, state = self.session.run_script_file(SCRIPTS_DIR / "syrith_flashbang_fight.json")
        self.assertTrue(state["world"]["defeated_bosses"][0])
        owned = {w["id"] for w in state["inventory"]["weapons"]}
        self.assertIn("UmbralStiletto", owned)

    def test_t1_f14_02_malakor_fire_strike_armor_crack_and_ossuary_greathammer_drop(self) -> None:
        _, state = self.session.run_script_file(SCRIPTS_DIR / "malakor_armor_crack.json")
        self.assertTrue(state["world"]["defeated_bosses"][1])
        self.assertTrue(state["world"]["boss_armor_cracked"])
        owned = {w["id"] for w in state["inventory"]["weapons"]}
        self.assertIn("OssuaryGreathammer", owned)

    def test_t1_f14_03_vaelor_parry_flashbang_interrupt_and_pale_flame_victory(self) -> None:
        _, state = self.session.run_script_file(SCRIPTS_DIR / "vaelor_parry_riposte.json")
        self.assertTrue(state["world"]["defeated_bosses"][2])
        self.assertGreaterEqual(state["player"]["parries_landed"], 1)
        self.assertGreaterEqual(state["player"]["ripostes_landed"], 1)
        self.assertTrue(
            any("interrupted vaelor" in ev.lower() for ev in state["events"]),
            state["events"],
        )
        owned = {w["id"] for w in state["inventory"]["weapons"]}
        self.assertIn("GreatswordOfThePaleFlame", owned)
        self.assertEqual(state["app_state"], "Victory")

    def test_t1_f14_04_umbral_stiletto_weapon_art_shadowstep_lunge(self) -> None:
        self.session.run_script_file(SCRIPTS_DIR / "syrith_flashbang_fight.json")
        state = self.session.run_steps(
            "art_umbral",
            [
                {"action": "SelectMenuOption", "label": "EquipWeapon", "arg": "UmbralStiletto"},
                {"action": "NavigateToZone", "zone": "WindsweptGraveyard"},
                {"action": "ApproachLandmark", "target": "HollowHusk"},
                {"action": "Press", "button": "LT"},
            ],
            reset_save=False,
        )
        self.assertTrue(any("Shadowstep Lunge" in ev for ev in state["events"]))
        husk = next(e for e in state["world"]["enemies"] if e["id"] == "HollowHusk_01")
        self.assertIn("Bleed", husk["status"])

    def test_t1_f14_05_ossuary_greathammer_weapon_art_earthshatter_slam(self) -> None:
        self.session.run_script_file(SCRIPTS_DIR / "malakor_armor_crack.json")
        state = self.session.run_steps(
            "art_ossuary",
            [
                {"action": "SelectMenuOption", "label": "EquipWeapon", "arg": "OssuaryGreathammer"},
                {"action": "NavigateToZone", "zone": "RustCloister"},
                {"action": "ApproachLandmark", "target": "BlackIronKnight"},
                {"action": "Press", "button": "LT"},
            ],
            reset_save=False,
        )
        self.assertTrue(any("Earthshatter Slam" in ev for ev in state["events"]))
        knight = next(e for e in state["world"]["enemies"] if e["id"] == "BlackIronKnight_01")
        self.assertIn("Burn", knight["status"])

    def test_t1_f14_06_pale_flame_weapon_art_pale_ignition_wave_and_3d_light(self) -> None:
        self.session.run_script_file(SCRIPTS_DIR / "vaelor_parry_riposte.json")
        state = self.session.run_steps(
            "art_pale_flame",
            [
                {"action": "ContinueGame"},
                {"action": "SelectMenuOption", "label": "EquipWeapon", "arg": "GreatswordOfThePaleFlame"},
                {"action": "NavigateToZone", "zone": "WeepingCatacombs"},
                {"action": "Press", "button": "LT"},
            ],
            reset_save=False,
        )
        self.assertTrue(any("Pale Ignition Wave" in ev for ev in state["events"]))
        self.assertGreater(state["world"]["flash_light_intensity"], 0.0)


class TestTier1F15EnglishUiAndSave(AshAndIronTestCase):
    tier = 1
    feature = "F15"

    def test_t1_f15_01_100_percent_english_across_help_hud_and_menus(self) -> None:
        help_res = self.session.run_cli(["--help"])
        assert_english_only(help_res.stdout, "--help")
        _, tomb_state = self.session.run_script_file(SCRIPTS_DIR / "spike_tomb_ritual.json")
        assert_english_only(tomb_state["rendering"]["hud_snapshot_ascii"], "SpikeTombMenu HUD")
        self.assertEqual(tomb_state["language"], "en")

    def test_t1_f15_02_title_and_inventory_rt_settings_navigation(self) -> None:
        inv = self.session.run_steps(
            "open_inv",
            [
                {"action": "NewGame"},
                {"action": "Press", "button": "Start"},
                {"action": "SelectMenuOption", "label": "SetRtMode", "arg": "Hybrid"},
                {"action": "SelectMenuOption", "label": "SetRtQuality", "arg": "High"},
            ],
            reset_save=True,
        )
        self.assertEqual(inv["app_state"], "Inventory")
        self.assertEqual(inv["rendering"]["rt_mode"], "Hybrid")
        self.assertEqual(inv["rendering"]["rt_quality"], "High")

        closed = self.session.run_steps(
            "close_inv",
            [
                {"action": "NewGame"},
                {"action": "Press", "button": "Start"},
                {"action": "SelectMenuOption", "label": "SetRtMode", "arg": "Hybrid"},
                {"action": "Press", "button": "Start"},
            ],
            reset_save=True,
        )
        self.assertEqual(closed["app_state"], "Playing")

    def test_t1_f15_03_json_autosave_persists_full_progression_across_restart(self) -> None:
        self.session.run_script_file(SCRIPTS_DIR / "syrith_flashbang_fight.json")
        p1 = self.session.run_steps(
            "save_p1",
            [
                {"action": "NavigateToZone", "zone": "WeepingCatacombs"},
                {"action": "ApproachLandmark", "target": "OneWayIronDoor_CatacombsSide"},
                {"action": "Press", "button": "A"},
                {"action": "NavigateToZone", "zone": "SunkenBasin"},
                {"action": "ApproachLandmark", "target": "SunkenBasinTomb"},
                {"action": "Press", "button": "A"},
                {"action": "Wait", "duration_ms": 80},
                {"action": "SelectMenuOption", "label": "Temper Armament", "arg": "ForgottenBlade"},
                {"action": "SelectMenuOption", "label": "Emerge"},
            ],
            reset_save=False,
        )
        _, p2 = self.session.run_script_file(SCRIPTS_DIR / "wait_5ticks.json")
        self.assertEqual(p2["player"]["ash"], p1["player"]["ash"])
        self.assertEqual(p2["world"]["discovered_tombs"], [True, False, True] + [False] * 13)
        self.assertEqual(p2["world"]["unlocked_shortcuts"], p1["world"]["unlocked_shortcuts"])
        self.assertEqual(p2["world"]["defeated_bosses"], [True] + [False] * 5)
        w_p2 = next(w for w in p2["inventory"]["weapons"] if w["id"] == "ForgottenBlade")
        self.assertEqual(w_p2["temper"], 1)

    def test_t1_f15_04_hud_telemetry_and_dynamic_glyph_snapshot(self) -> None:
        state = self.session.run_steps(
            "hud_check",
            [
                {"action": "NewGame"},
                {"action": "SelectMenuOption", "label": "SelectItem", "arg": "CinderResin"},
                {"action": "Press", "button": "X"},
            ],
            reset_save=True,
            extra_args=["--rt-mode", "hybrid", "--rt-quality", "medium"],
        )
        hud = state["rendering"]["hud_snapshot_ascii"]
        self.assertIn("HP", hud)
        self.assertIn("STAMINA", hud)
        self.assertIn("ASH", hud)
        self.assertIn("Cinder", hud)
        self.assertIn("Hybrid", hud)
        self.assertIn("AshenSanctuary", hud)

    def test_t1_f15_05_save_reload_preserves_bloodstain_coords_and_ash(self) -> None:
        dead = self.session.run_steps(
            "die_save_stain",
            [
                {"action": "NewGame"},
                {"action": "SelectMenuOption", "label": "SelectItem", "arg": "CinderShard"},
                {"action": "Press", "button": "X"},
                {"action": "NavigateToZone", "zone": "WindsweptGraveyard"},
                {"action": "WaitForEnemyAttack", "enemy": "HollowHusk", "attack_kind": "melee", "lead_ms": 32},
                {"action": "Wait", "duration_ms": 48},
                {"action": "WaitForEnemyAttack", "enemy": "HollowHusk", "attack_kind": "melee", "lead_ms": 32},
                {"action": "Wait", "duration_ms": 48},
                {"action": "WaitForEnemyAttack", "enemy": "HollowHusk", "attack_kind": "melee", "lead_ms": 32},
                {"action": "Wait", "duration_ms": 48},
                {"action": "WaitForEnemyAttack", "enemy": "HollowHusk", "attack_kind": "melee", "lead_ms": 32},
                {"action": "Wait", "duration_ms": 48},
                {"action": "WaitForEnemyAttack", "enemy": "HollowHusk", "attack_kind": "melee", "lead_ms": 32},
                {"action": "Wait", "duration_ms": 48},
            ],
            reset_save=True,
        )
        self.assertTrue(dead["player"]["bloodstain_active"])
        _, reloaded = self.session.run_script_file(SCRIPTS_DIR / "wait_5ticks.json")
        self.assertTrue(reloaded["player"]["bloodstain_active"])
        self.assertEqual(reloaded["player"]["bloodstain"], dead["player"]["bloodstain"])

    def test_t1_f15_06_death_and_victory_banners_english_only(self) -> None:
        dead = self.session.run_steps(
            "dead_banner",
            [
                {"action": "NewGame"},
                {"action": "NavigateToZone", "zone": "WindsweptGraveyard"},
            ]
            + [
                step
                for _ in range(5)
                for step in (
                    {"action": "WaitForEnemyAttack", "enemy": "HollowHusk", "attack_kind": "melee", "lead_ms": 32},
                    {"action": "Wait", "duration_ms": 48},
                )
            ],
            reset_save=True,
        )
        self.assertEqual(dead["app_state"], "Dead")
        assert_english_only(dead["rendering"]["hud_snapshot_ascii"], "dead hud")
        for ev in dead["events"]:
            assert_english_only(ev, "dead events")
        self.assertTrue(
            "you died" in dead["rendering"]["hud_snapshot_ascii"].lower()
            or any("you died" in ev.lower() for ev in dead["events"])
        )

        _, victory = self.session.run_script_file(SCRIPTS_DIR / "vaelor_parry_riposte.json")
        self.assertEqual(victory["app_state"], "Victory")
        assert_english_only(victory["rendering"]["hud_snapshot_ascii"], "victory hud")
        for ev in victory["events"]:
            assert_english_only(ev, "victory events")
        self.assertTrue(any("victory" in ev.lower() for ev in victory["events"]))
