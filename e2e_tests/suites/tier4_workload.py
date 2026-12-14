"""Tier 4 Real-World End-User Application Scenarios (7 full workload tests: T4-01..T4-07)."""

from __future__ import annotations

import math

from contracts import WEAPON_CATEGORIES, assert_english_only
from harness import AshAndIronTestCase, SCRIPTS_DIR


class TestTier4WorkloadScenarios(AshAndIronTestCase):
    tier = 4
    method_features: dict[str, tuple[str, ...]] = {
        "test_t4_01_complete_mainline_playthrough_new_game_to_victory": (
            "F1", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12", "F13", "F14", "F15",
        ),
        "test_t4_02_full_ray_tracing_and_unlocked_fps_benchmark_suite": ("F1", "F2", "F3"),
        "test_t4_03_death_bloodstain_recovery_and_spike_tomb_loop": ("F8", "F12", "F13"),
        "test_t4_04_arsenal_mastery_resins_and_plus5_tempering_run": ("F6", "F7", "F8", "F14", "F15"),
        "test_t4_05_keyboard_only_accessibility_and_camera_exploration": ("F3", "F4", "F5", "F15"),
        "test_t4_06_multi_session_save_persistence_and_corrupt_recovery": ("F1", "F15"),
        "test_t4_07_ds1_circular_world_shortcut_chain_traversal": ("F10", "F11"),
    }

    def test_t4_01_complete_mainline_playthrough_new_game_to_victory(self) -> None:
        self.session.reset_save()
        # 1-3: Emerge Tomb #1 -> Graveyard -> Catacombs -> Flashbang Shadow Stalker -> Syrith -> Shortcut 1 & 2
        s1 = self.session.run_steps(
            "t4_01_act1",
            [
                {"action": "NewGame"},
                {"action": "Press", "button": "DPadRight"},
                {"action": "NavigateToZone", "zone": "WindsweptGraveyard"},
                {"action": "ApproachLandmark", "target": "Pickup_Graveyard_01"},
                {"action": "Press", "button": "A"},
                {"action": "NavigateToZone", "zone": "WeepingCatacombs"},
                {"action": "SelectMenuOption", "label": "SelectItem", "arg": "LumenFlashbang"},
                {"action": "Press", "button": "X"},
                {"action": "ApproachLandmark", "target": "ShadowStalker"},
                {"action": "Press", "button": "RT"},
                {"action": "Wait", "duration_ms": 600},
                {"action": "Press", "button": "RT"},
                {"action": "Wait", "duration_ms": 2500},
                {"action": "ApproachLandmark", "target": "CryptSanctumFogGate"},
                {"action": "Press", "button": "A"},
                {"action": "SelectMenuOption", "label": "SelectItem", "arg": "LumenFlashbang"},
                {"action": "Press", "button": "X"},
                {"action": "LockOnNearest"},
                {"action": "Press", "button": "RT"},
                {"action": "Press", "button": "RT"},
                {"action": "Wait", "duration_ms": 2000},
                {"action": "Press", "button": "RT"},
                {"action": "Press", "button": "RT"},
                {"action": "Wait", "duration_ms": 2000},
                {"action": "Press", "button": "RT"},
                {"action": "NavigateToZone", "zone": "WeepingCatacombs"},
                {"action": "ApproachLandmark", "target": "OneWayIronDoor_CatacombsSide"},
                {"action": "Press", "button": "A"},
                {"action": "ApproachLandmark", "target": "PortcullisLever"},
                {"action": "Press", "button": "A"},
                {"action": "NavigateToZone", "zone": "SunkenBasin"},
                {"action": "ApproachLandmark", "target": "SunkenBasinTomb"},
                {"action": "Press", "button": "A"},
                {"action": "Wait", "duration_ms": 80},
                {"action": "ConfirmTombWarp", "tomb_index": 0},
                {"action": "SelectMenuOption", "label": "Ascend", "arg": "STR"},
                {"action": "SelectMenuOption", "label": "Temper Armament", "arg": "RustedClaymore"},
                {"action": "ConfirmTombWarp", "tomb_index": 2},
                {"action": "SelectMenuOption", "label": "Emerge"},
            ],
            reset_save=False,
        )
        self.assertEqual(s1["world"]["discovered_tombs"], [True, False, True] + [False] * 13)
        self.assertTrue(s1["world"]["defeated_bosses"][0])

        # 6-7: Rust Cloister -> Shortcut 3 -> Malakor -> Sepulcher Nave -> Shortcut 4 -> Vaelor -> Victory
        s2 = self.session.run_steps(
            "t4_01_act2",
            [
                {"action": "NavigateToZone", "zone": "RustCloister"},
                {"action": "ApproachLandmark", "target": "IronDrawbridge"},
                {"action": "Press", "button": "A"},
                {"action": "ApproachLandmark", "target": "OssuarySpanFogGate"},
                {"action": "Press", "button": "A"},
                {"action": "SelectMenuOption", "label": "SelectItem", "arg": "CinderResin"},
                {"action": "Press", "button": "X"},
                {"action": "SelectMenuOption", "label": "SelectItem", "arg": "PitchFirebomb"},
                {"action": "Press", "button": "X"},
                {"action": "LockOnNearest"},
                {"action": "Press", "button": "RT"},
                {"action": "Press", "button": "RT"},
                {"action": "Wait", "duration_ms": 2000},
                {"action": "Press", "button": "RT"},
                {"action": "Press", "button": "RT"},
                {"action": "Wait", "duration_ms": 2000},
                {"action": "Press", "button": "RT"},
                {"action": "Wait", "duration_ms": 2000},
                {"action": "NavigateToZone", "zone": "SepulcherNave"},
                {"action": "ApproachLandmark", "target": "SanctuaryCageLift"},
                {"action": "Press", "button": "A"},
                {"action": "ApproachLandmark", "target": "AltarOfAshFogGate"},
                {"action": "Press", "button": "A"},
                {"action": "SelectMenuOption", "label": "SelectItem", "arg": "RimeResin"},
                {"action": "Press", "button": "X"},
                {"action": "LockOnNearest"},
                {"action": "WaitForEnemyAttack", "enemy": "Vaelor", "attack_kind": "horizontal", "lead_ms": 120},
                {"action": "Press", "button": "LT"},
                {"action": "Press", "button": "RB"},
                {"action": "Wait", "duration_ms": 3000},
                {"action": "Press", "button": "RT"},
                {"action": "Press", "button": "RT"},
                {"action": "WaitForEnemyAttack", "enemy": "Vaelor", "attack_kind": "darkness_cast", "lead_ms": 200},
                {"action": "SelectMenuOption", "label": "SelectItem", "arg": "LumenFlashbang"},
                {"action": "Press", "button": "X"},
                {"action": "Wait", "duration_ms": 3000},
                {"action": "Press", "button": "RT"},
                {"action": "Press", "button": "RT"},
                {"action": "Wait", "duration_ms": 3000},
                {"action": "Press", "button": "RT"},
                {"action": "Press", "button": "RT"},
                {"action": "Wait", "duration_ms": 3000},
                {"action": "Press", "button": "RT"},
                {"action": "Press", "button": "RT"},
            ],
            reset_save=False,
        )
        self.assertEqual(s2["world"]["discovered_tombs"], [True, False, True] + [False] * 13)
        self.assertEqual(s2["world"]["unlocked_shortcuts"][:4], [True, True, True, True])
        self.assertEqual(s2["world"]["defeated_bosses"][:3], [True, True, True])
        owned = {w["id"] for w in s2["inventory"]["weapons"]}
        self.assertTrue(
            {"UmbralStiletto", "OssuaryGreathammer", "GreatswordOfThePaleFlame"}.issubset(owned)
        )
        self.assertEqual(s2["app_state"], "Victory")
        assert_english_only(s2["rendering"]["hud_snapshot_ascii"], "victory hud")

    def test_t4_02_full_ray_tracing_and_unlocked_fps_benchmark_suite(self) -> None:
        for mode in ("off", "hybrid", "full"):
            for qual in ("low", "medium", "high"):
                _, b = self.session.run_bench(rt_mode=mode, rt_quality=qual, frames=10, max_fps=0)
                if mode == "off":
                    self.assertEqual(b["primary_rays"] + b["shadow_rays"] + b["reflection_rays"] + b["ao_rays"], 0)
                elif mode == "hybrid":
                    self.assertEqual(b["primary_rays"], 0)
                    self.assertGreater(b["shadow_rays"], 0)
                else:
                    self.assertGreater(b["primary_rays"], 0)
                    self.assertGreater(b["shadow_rays"], 0)
        _, capped = self.session.run_bench(rt_mode="off", rt_quality="low", frames=15, max_fps=60)
        self.assertLessEqual(capped["fps"], 69.0)

    def test_t4_03_death_bloodstain_recovery_and_spike_tomb_loop(self) -> None:
        pre_death = self.session.run_steps(
            "t4_03_prep",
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
                {"action": "NavigateToZone", "zone": "SunkenBasin"},
                {"action": "ApproachLandmark", "target": "SunkenBasinTomb"},
                {"action": "Press", "button": "A"},
                {"action": "Wait", "duration_ms": 80},
                {"action": "SelectMenuOption", "label": "Emerge"},
            ],
            reset_save=True,
        )
        ash_earned = pre_death["player"]["ash"]
        self.assertGreater(ash_earned, 0)

        dead = self.session.run_steps(
            "t4_03_die",
            [{"action": "NavigateToZone", "zone": "RustCloister"}]
            + [
                step
                for _ in range(3)
                for step in (
                    {"action": "WaitForEnemyAttack", "enemy": "BlackIronKnight", "attack_kind": "slam", "lead_ms": 32},
                    {"action": "Wait", "duration_ms": 48},
                )
            ],
            reset_save=False,
        )
        self.assertEqual(dead["app_state"], "Dead")
        self.assertEqual(dead["player"]["ash"], 0)
        self.assertEqual(dead["player"]["bloodstain"]["ash"], ash_earned)

        reclaimed = self.session.run_steps(
            "t4_03_reclaim",
            [
                {"action": "Press", "button": "A"},
                {"action": "NavigateToZone", "zone": "RustCloister"},
                {"action": "ApproachLandmark", "target": "Bloodstain"},
                {"action": "Press", "button": "A"},
                {"action": "NavigateToZone", "zone": "SunkenBasin"},
                {"action": "ApproachLandmark", "target": "SunkenBasinTomb"},
                {"action": "Press", "button": "A"},
                {"action": "Wait", "duration_ms": 80},
            ],
            reset_save=False,
        )
        self.assertEqual(reclaimed["world"]["last_tomb"], 2)
        self.assertEqual(reclaimed["player"]["ash"], ash_earned)
        self.assertEqual(reclaimed["player"]["hp"], reclaimed["player"]["max_hp"])

    def test_t4_04_arsenal_mastery_resins_and_plus5_tempering_run(self) -> None:
        self.session.run_script_file(SCRIPTS_DIR / "syrith_flashbang_fight.json")
        # Exercise 1 weapon from each of the 6 categories, temper ForgottenBlade to +5, test +6 reject, apply resins & reload
        steps = [
            {"action": "SelectMenuOption", "label": "EquipWeapon", "arg": "ForgottenBlade"},
            {"action": "Press", "button": "RB"},
            {"action": "SelectMenuOption", "label": "EquipWeapon", "arg": "RustedClaymore"},
            {"action": "Press", "button": "RB"},
            {"action": "SelectMenuOption", "label": "EquipWeapon", "arg": "BloodlettingDirk"},
            {"action": "Press", "button": "RB"},
            {"action": "SelectMenuOption", "label": "EquipWeapon", "arg": "CryptSpear"},
            {"action": "Press", "button": "RB"},
            {"action": "SelectMenuOption", "label": "EquipWeapon", "arg": "OssuaryMaul"},
            {"action": "Press", "button": "RB"},
            {"action": "SelectMenuOption", "label": "EquipWeapon", "arg": "BoneCrossbow"},
            {"action": "Press", "button": "RB"},
            {"action": "Wait", "duration_ms": 2500},
            {"action": "NavigateToZone", "zone": "WindsweptGraveyard"},
            {"action": "ApproachLandmark", "target": "HollowHusk"},
            {"action": "SelectMenuOption", "label": "EquipWeapon", "arg": "RustedClaymore"},
            {"action": "Press", "button": "RT"},
            {"action": "Wait", "duration_ms": 900},
            {"action": "Press", "button": "RT"},
            {"action": "Wait", "duration_ms": 900},
            {"action": "Press", "button": "RT"},
            {"action": "Wait", "duration_ms": 1500},
            {"action": "SelectMenuOption", "label": "SelectItem", "arg": "CinderShard"},
            {"action": "Press", "button": "X"},
            {"action": "NavigateToZone", "zone": "AshenSanctuary"},
            {"action": "ApproachLandmark", "target": "SanctuaryTomb"},
            {"action": "Press", "button": "A"},
            {"action": "Wait", "duration_ms": 80},
        ]
        for _ in range(6):
            steps.append({"action": "SelectMenuOption", "label": "Temper Armament", "arg": "ForgottenBlade"})
        steps.extend([
            {"action": "SelectMenuOption", "label": "Emerge"},
            {"action": "SelectMenuOption", "label": "EquipWeapon", "arg": "UmbralStiletto"},
            {"action": "SelectMenuOption", "label": "SelectItem", "arg": "BloodResin"},
            {"action": "Press", "button": "X"},
            {"action": "SelectMenuOption", "label": "SelectItem", "arg": "CinderResin"},
            {"action": "Press", "button": "X"},
            {"action": "SelectMenuOption", "label": "SelectItem", "arg": "RimeResin"},
            {"action": "Press", "button": "X"},
            {"action": "Press", "button": "LT"},
        ])
        self.session.run_steps("t4_04_arsenal", steps, reset_save=False)
        _, reloaded = self.session.run_script_file(SCRIPTS_DIR / "wait_5ticks.json")
        cats = {w["category"] for w in reloaded["inventory"]["weapons"]}
        self.assertEqual(cats, set(WEAPON_CATEGORIES))
        blade = next(w for w in reloaded["inventory"]["weapons"] if w["id"] == "ForgottenBlade")
        self.assertEqual(blade["temper"], 5)

    def test_t4_05_keyboard_only_accessibility_and_camera_exploration(self) -> None:
        st = self.session.run_steps(
            "t4_05_keyboard",
            [
                {"action": "NewGame"},
                {"action": "KeyHold", "key": "W", "duration_ms": 160},
                {"action": "KeyPress", "key": "F"},
                {"action": "NavigateToZone", "zone": "WindsweptGraveyard"},
                {"action": "KeyPress", "key": "R"},
                {"action": "KeyPress", "key": "J"},
                {"action": "Wait", "duration_ms": 400},
                {"action": "KeyPress", "key": "Space"},
                {"action": "Wait", "duration_ms": 400},
                {"action": "KeyPress", "key": "Q"},
                {"action": "NavigateToZone", "zone": "AshenSanctuary"},
                {"action": "ApproachLandmark", "target": "SanctuaryTomb"},
                {"action": "KeyPress", "key": "E"},
                {"action": "Wait", "duration_ms": 80},
                {"action": "SelectMenuOption", "label": "Emerge"},
                {"action": "KeyPress", "key": "Esc"},
                {"action": "SelectMenuOption", "label": "SetRtMode", "arg": "Hybrid"},
                {"action": "KeyPress", "key": "Esc"},
            ],
            reset_save=True,
        )
        self.assertEqual(st["player"]["input_device"], "Keyboard")
        self.assertEqual(st["player"]["camera_mode"], "FirstPerson")
        self.assertEqual(st["rendering"]["rt_mode"], "Hybrid")
        self.assertIn("[J]", st["rendering"]["hud_snapshot_ascii"])

    def test_t4_06_multi_session_save_persistence_and_corrupt_recovery(self) -> None:
        self.session.run_script_file(SCRIPTS_DIR / "syrith_flashbang_fight.json")
        self.session.run_steps(
            "t4_06_save",
            [
                {"action": "NavigateToZone", "zone": "WeepingCatacombs"},
                {"action": "ApproachLandmark", "target": "OneWayIronDoor_CatacombsSide"},
                {"action": "Press", "button": "A"},
                {"action": "NavigateToZone", "zone": "SunkenBasin"},
                {"action": "ApproachLandmark", "target": "SunkenBasinTomb"},
                {"action": "Press", "button": "A"},
            ],
            reset_save=False,
        )
        _, resumed = self.session.run_script_file(SCRIPTS_DIR / "wait_5ticks.json")
        self.assertEqual(resumed["world"]["discovered_tombs"], [True, False, True] + [False] * 13)
        self.assertTrue(resumed["world"]["unlocked_shortcuts"][0])
        self.assertTrue(resumed["world"]["defeated_bosses"][0])

        self.session.save_path.write_text("{truncated_json", encoding="utf-8")
        _, recovered = self.session.run_script_file(SCRIPTS_DIR / "wait_5ticks.json")
        self.assertEqual(recovered["world"]["discovered_tombs"], [True] + [False] * 15)

        res = self.session.reset_save()
        self.assertEqual(res.returncode, 0)

    def test_t4_07_ds1_circular_world_shortcut_chain_traversal(self) -> None:
        # Unlock shortcuts 1, 3, 4 first, then walk one uninterrupted circular loop
        st = self.session.run_steps(
            "t4_07_circle",
            [
                {"action": "NewGame"},
                {"action": "NavigateToZone", "zone": "WeepingCatacombs"},
                {"action": "ApproachLandmark", "target": "OneWayIronDoor_CatacombsSide"},
                {"action": "Press", "button": "A"},
                {"action": "NavigateToZone", "zone": "RustCloister"},
                {"action": "ApproachLandmark", "target": "IronDrawbridge"},
                {"action": "Press", "button": "A"},
                {"action": "NavigateToZone", "zone": "SepulcherNave"},
                {"action": "ApproachLandmark", "target": "SanctuaryCageLift"},
                {"action": "Press", "button": "A"},
                # Uninterrupted circular traversal touching all zones
                {"action": "NavigateToZone", "zone": "AshenSanctuary"},
                {"action": "NavigateToZone", "zone": "WindsweptGraveyard"},
                {"action": "NavigateToZone", "zone": "WeepingCatacombs"},
                {"action": "NavigateToZone", "zone": "AshenSanctuary"},
                {"action": "NavigateToZone", "zone": "SepulcherNave"},
                {"action": "NavigateToZone", "zone": "SunkenBasin"},
                {"action": "NavigateToZone", "zone": "RustCloister"},
                {"action": "NavigateToZone", "zone": "WindsweptGraveyard"},
                {"action": "NavigateToZone", "zone": "AshenSanctuary"},
            ],
            reset_save=True,
        )
        self.assertEqual(st["app_state"], "Playing")
        self.assertEqual(st["player"]["zone"], "AshenSanctuary")
        self.assertTrue(all(math.isfinite(c) for c in st["player"]["pos"]))
