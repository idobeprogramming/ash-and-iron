"""Tier 2 Negative, Boundary, Clamping & Error-Handling Tests across F1-F15 (77 tests)."""

from __future__ import annotations

import json
import math

from contracts import assert_english_only
from harness import AshAndIronTestCase, SCRIPTS_DIR


class TestTier2F1CliBoundaries(AshAndIronTestCase):
    tier = 2
    feature = "F1"

    def test_t2_f1_01_unknown_cli_flag_fails_cleanly(self) -> None:
        res = self.session.run_cli(["--unknown-option"])
        self.assertNotEqual(res.returncode, 0)
        assert_english_only(res.stderr, "stderr")
        self.assertNotIn("panicked", res.stderr.lower())

    def test_t2_f1_02_negative_and_non_numeric_max_fps_rejected(self) -> None:
        for bad in ("-10", "abc"):
            res = self.session.run_cli(["--bench", "--max-fps", bad])
            self.assertNotEqual(res.returncode, 0)
            assert_english_only(res.stderr, "stderr")
            self.assertNotIn("panicked", res.stderr.lower())

    def test_t2_f1_03_dangling_flag_missing_value_rejected(self) -> None:
        for flag in ("--script", "--max-fps"):
            res = self.session.run_cli([flag])
            self.assertNotEqual(res.returncode, 0)
            assert_english_only(res.stderr, "stderr")

    def test_t2_f1_04_missing_script_file_path_rejected(self) -> None:
        res = self.session.run_cli(
            ["--headless", "--script", str(self.session.root / "does_not_exist.json"), "--dump-state"]
        )
        self.assertNotEqual(res.returncode, 0)
        assert_english_only(res.stderr, "stderr")

    def test_t2_f1_05_malformed_script_file_rejected(self) -> None:
        bad_script = self.session.root / "corrupt_script.json"
        bad_script.write_text("{broken_json:::", encoding="utf-8")
        res = self.session.run_cli(["--headless", "--script", str(bad_script), "--dump-state"])
        self.assertNotEqual(res.returncode, 0)
        assert_english_only(res.stderr, "stderr")

    def test_t2_f1_06_reset_save_idempotence(self) -> None:
        r1 = self.session.reset_save()
        r2 = self.session.reset_save()
        self.assertEqual(r1.returncode, 0, r1.stderr)
        self.assertEqual(r2.returncode, 0, r2.stderr)
        _, state = self.session.run_script_file(SCRIPTS_DIR / "wait_5ticks.json")
        self.assertEqual(state["world"]["discovered_tombs"], [True] + [False] * 15)


class TestTier2F2RayTracingBoundaries(AshAndIronTestCase):
    tier = 2
    feature = "F2"

    def test_t2_f2_01_invalid_rt_mode_rejected(self) -> None:
        res = self.session.run_cli(["--bench", "--rt-mode", "path_traced"])
        self.assertNotEqual(res.returncode, 0)
        assert_english_only(res.stderr, "stderr")

    def test_t2_f2_02_invalid_rt_quality_rejected(self) -> None:
        res = self.session.run_cli(["--bench", "--rt-quality", "ultra"])
        self.assertNotEqual(res.returncode, 0)
        assert_english_only(res.stderr, "stderr")

    def test_t2_f2_03_zero_and_negative_frames_rejected(self) -> None:
        for frames in ("0", "-5"):
            res = self.session.run_cli(["--bench", "--frames", frames])
            self.assertNotEqual(res.returncode, 0)
            self.assertNotIn("NaN", res.stdout)

    def test_t2_f2_04_non_integer_frames_rejected(self) -> None:
        res = self.session.run_cli(["--bench", "--frames", "many"])
        self.assertNotEqual(res.returncode, 0)
        assert_english_only(res.stderr, "stderr")

    def test_t2_f2_05_empty_vs_uppercase_rt_mode_handling(self) -> None:
        empty_res = self.session.run_cli(["--bench", "--rt-mode", ""])
        self.assertNotEqual(empty_res.returncode, 0)
        upper_res = self.session.run_cli(["--bench", "--rt-mode", "HYBRID", "--frames", "5"])
        self.assertIn(upper_res.returncode, (0, 2))
        self.assertNotIn("panicked", upper_res.stderr.lower())

    def test_t2_f2_06_single_frame_bench_boundary(self) -> None:
        _, bench = self.session.run_bench(rt_mode="full", rt_quality="high", frames=1)
        self.assertEqual(bench["frames"], 1)
        self.assertGreater(bench["fps"], 0.0)
        self.assertGreater(bench["avg_frame_ms"], 0.0)
        self.assertGreater(bench["primary_rays"], 0)


class TestTier2F3RenderingBoundaries(AshAndIronTestCase):
    tier = 2
    feature = "F3"

    def test_t2_f3_01_extreme_tiny_viewport_0x0_and_1x1(self) -> None:
        for cols, rows in ((0, 0), (1, 1)):
            st = self.session.run_steps(
                f"tiny_{cols}x{rows}",
                [{"action": "NewGame"}, {"action": "ResizeViewport", "cols": cols, "rows": rows}],
                reset_save=True,
            )
            self.assertEqual(st["rendering"]["viewport_cols"], cols)
            self.assertEqual(st["rendering"]["viewport_rows"], rows)

    def test_t2_f3_02_extreme_large_viewport_300x120(self) -> None:
        st = self.session.run_steps(
            "large_300x120",
            [{"action": "NewGame"}, {"action": "ResizeViewport", "cols": 300, "rows": 120}],
            reset_save=True,
            extra_args=["--rt-mode", "hybrid", "--rt-quality", "low"],
        )
        self.assertEqual(st["rendering"]["viewport_cols"], 300)
        self.assertEqual(st["rendering"]["viewport_rows"], 120)
        self.assertGreater(st["rendering"]["drawn_triangles"], 0)

    def test_t2_f3_03_near_plane_wall_clipping_no_nan(self) -> None:
        st = self.session.run_steps(
            "near_plane",
            [
                {"action": "NewGame"},
                {"action": "ApproachLandmark", "target": "Wall"},
                {"action": "Move", "x": 0.0, "y": 1.0, "duration_ms": 160},
            ],
            reset_save=True,
        )
        for coord in st["player"]["pos"]:
            self.assertTrue(math.isfinite(coord))

    def test_t2_f3_04_particle_and_decal_pool_saturation(self) -> None:
        steps = [{"action": "NewGame"}]
        for _ in range(15):
            steps.append({"action": "Press", "button": "RB"})
            steps.append({"action": "Wait", "duration_ms": 320})
        steps.append({"action": "SelectMenuOption", "label": "SelectItem", "arg": "LumenFlashbang"})
        steps.append({"action": "Press", "button": "X"})
        st = self.session.run_steps("particle_cap", steps, reset_save=True)
        self.assertLessEqual(st["rendering"]["active_particles"], 512)
        self.assertLessEqual(st["rendering"]["active_decals"], 128)

    def test_t2_f3_05_minimal_20x8_hud_clamps_without_panic(self) -> None:
        st = self.session.run_steps(
            "hud_20x8",
            [{"action": "NewGame"}, {"action": "ResizeViewport", "cols": 20, "rows": 8}],
            reset_save=True,
        )
        lines = st["rendering"]["hud_snapshot_ascii"].splitlines()
        self.assertLessEqual(len(lines), 8)
        for line in lines:
            self.assertLessEqual(len(line), 20)


class TestTier2F4CameraBoundaries(AshAndIronTestCase):
    tier = 2
    feature = "F4"

    def test_t2_f4_01_lock_on_with_zero_enemies_stays_unlocked(self) -> None:
        st = self.session.run_steps(
            "lock_empty",
            [{"action": "NewGame"}, {"action": "Press", "button": "R3"}],
            reset_save=True,
        )
        self.assertFalse(st["player"]["locked_on"])
        self.assertIsNone(st["player"]["locked_target"])

    def test_t2_f4_02_locked_on_enemy_dies_clears_lock_immediately(self) -> None:
        st = self.session.run_steps(
            "lock_dies",
            [
                {"action": "NewGame"},
                {"action": "Press", "button": "DPadRight"},
                {"action": "NavigateToZone", "zone": "WindsweptGraveyard"},
                {"action": "ApproachLandmark", "target": "AshHound"},
                {"action": "Press", "button": "R3"},
                {"action": "Press", "button": "RT"},
                {"action": "Wait", "duration_ms": 600},
                {"action": "Press", "button": "RT"},
            ],
            reset_save=True,
        )
        self.assertFalse(st["player"]["locked_on"])
        self.assertIsNone(st["player"]["locked_target"])

    def test_t2_f4_03_extreme_camera_pitch_clamping(self) -> None:
        up = self.session.run_steps(
            "pitch_up",
            [{"action": "NewGame"}, {"action": "Look", "yaw": 0.0, "pitch": 1.0, "duration_ms": 1920}],
            reset_save=True,
        )
        self.assertLess(abs(up["player"]["camera_pitch"]), math.pi / 2.0)
        down = self.session.run_steps(
            "pitch_down",
            [{"action": "Look", "yaw": 0.0, "pitch": -1.0, "duration_ms": 3840}],
            reset_save=False,
        )
        self.assertLess(abs(down["player"]["camera_pitch"]), math.pi / 2.0)

    def test_t2_f4_04_lock_on_switch_with_single_enemy_stays_locked(self) -> None:
        st = self.session.run_steps(
            "single_enemy_lock",
            [
                {"action": "NewGame"},
                {"action": "NavigateToZone", "zone": "OssuarySpan"},
                {"action": "Press", "button": "R3"},
                {"action": "Look", "yaw": 1.0, "pitch": 0.0, "duration_ms": 48},
            ],
            reset_save=True,
        )
        self.assertTrue(st["player"]["locked_on"])
        self.assertEqual(st["player"]["locked_target"], "Malakor")

    def test_t2_f4_05_rapid_camera_toggle_spam_while_locked_on(self) -> None:
        steps = [
            {"action": "NewGame"},
            {"action": "NavigateToZone", "zone": "RustCloister"},
            {"action": "Press", "button": "R3"},
        ] + [{"action": "Press", "button": "DPadUp"} for _ in range(10)]
        st = self.session.run_steps("toggle_spam", steps, reset_save=True)
        self.assertTrue(st["player"]["locked_on"])
        self.assertEqual(st["player"]["camera_mode"], "ThirdPerson")


class TestTier2F5InputBoundaries(AshAndIronTestCase):
    tier = 2
    feature = "F5"

    def test_t2_f5_01_holding_b_does_not_retrigger_dodge(self) -> None:
        st = self.session.run_steps(
            "hold_b_no_double",
            [
                {"action": "NewGame"},
                {"action": "Hold", "button": "B", "duration_ms": 800},
                {"action": "Wait", "duration_ms": 160},
            ],
            reset_save=True,
        )
        self.assertEqual(st["player"]["dodges_triggered"], 1)

    def test_t2_f5_02_sub_deadzone_analog_stick_produces_zero_drift(self) -> None:
        init = self.session.run_steps("deadzone_init", [{"action": "NewGame"}], reset_save=True)
        st = self.session.run_steps(
            "deadzone",
            [
                {"action": "NewGame"},
                {"action": "Move", "x": 0.05, "y": -0.04, "duration_ms": 320},
                {"action": "Look", "yaw": 0.05, "pitch": 0.05, "duration_ms": 320},
            ],
            reset_save=True,
        )
        self.assertEqual(st["player"]["pos"], init["player"]["pos"])
        self.assertEqual(st["player"]["camera_yaw"], 0.0)

    def test_t2_f5_03_expired_input_buffer_over_165ms_does_not_fire(self) -> None:
        st = self.session.run_steps(
            "expired_buffer",
            [
                {"action": "NewGame"},
                {"action": "Press", "button": "DPadRight"},
                {"action": "Press", "button": "RT"},
                {"action": "WaitForAttackRecovery", "remaining_ms": 250},
                {"action": "Press", "button": "B"},
                {"action": "Wait", "duration_ms": 300},
            ],
            reset_save=True,
        )
        self.assertEqual(st["player"]["dodges_triggered"], 0)

    def test_t2_f5_04_simultaneous_conflicting_buttons_resolve_cleanly(self) -> None:
        st = self.session.run_steps(
            "simultaneous_btns",
            [
                {"action": "NewGame"},
                {"action": "SimultaneousPress", "buttons": ["RB", "B", "X"]},
            ],
            reset_save=True,
        )
        self.assertEqual(st["player"]["dodges_triggered"], 1)
        self.assertEqual(st["inventory"]["items"]["AshenVial"]["belt"], 3)

    def test_t2_f5_05_haptics_trigger_safely_without_physical_gamepad(self) -> None:
        st = self.session.run_steps(
            "headless_haptics",
            [
                {"action": "NewGame"},
                {"action": "SelectMenuOption", "label": "SelectItem", "arg": "LumenFlashbang"},
                {"action": "Press", "button": "X"},
                {"action": "ApproachLandmark", "target": "SanctuaryTomb"},
                {"action": "Press", "button": "A"},
            ],
            reset_save=True,
        )
        self.assertEqual(st["app_state"], "SpikeTombMenu")


class TestTier2F6WeaponBoundaries(AshAndIronTestCase):
    tier = 2
    feature = "F6"

    def test_t2_f6_01_tempering_blocked_at_plus5_max(self) -> None:
        # Earn Ash via Syrith + CinderShard + Husk so we can reach +5, then try +6
        self.session.run_script_file(SCRIPTS_DIR / "syrith_flashbang_fight.json")
        steps = [
            {"action": "NavigateToZone", "zone": "WindsweptGraveyard"},
            {"action": "ApproachLandmark", "target": "Pickup_Graveyard_01"},
            {"action": "Press", "button": "A"},
            {"action": "ApproachLandmark", "target": "HollowHusk"},
            {"action": "Press", "button": "RT"},
            {"action": "Wait", "duration_ms": 600},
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
        st = self.session.run_steps("temper_cap", steps, reset_save=False)
        w_rec = next(w for w in st["inventory"]["weapons"] if w["id"] == "ForgottenBlade")
        self.assertEqual(w_rec["temper"], 5)
        # Verify 6th temper is blocked by 4-tier smithing material requirement
        self.assertIn("insufficient", st["world"]["last_interaction_message"].lower())
        # Verify +10 MAX_TEMPER_LEVEL hard cap cannot be exceeded
        max_save = json.loads(self.session.save_path.read_text(encoding="utf-8"))
        max_save["temper_levels"][0] = 10
        max_save["ash"] = 50000
        max_save["pale_ash_slabs"] = 5
        self.session.save_path.write_text(json.dumps(max_save), encoding="utf-8")
        st_max = self.session.run_steps(
            "temper_max_10",
            [
                {"action": "ApproachLandmark", "target": "SanctuaryTomb"},
                {"action": "Press", "button": "A"},
                {"action": "Wait", "duration_ms": 80},
                {"action": "SelectMenuOption", "label": "Temper Armament", "arg": "ForgottenBlade"},
            ],
            reset_save=False,
        )
        w_max = next(w for w in st_max["inventory"]["weapons"] if w["id"] == "ForgottenBlade")
        self.assertEqual(w_max["temper"], 10)
        self.assertIn("maximum", st_max["world"]["last_interaction_message"].lower())

    def test_t2_f6_02_tempering_blocked_with_zero_ash(self) -> None:
        st = self.session.run_steps(
            "temper_no_ash",
            [
                {"action": "NewGame"},
                {"action": "ApproachLandmark", "target": "SanctuaryTomb"},
                {"action": "Press", "button": "A"},
                {"action": "Wait", "duration_ms": 80},
                {"action": "SelectMenuOption", "label": "Temper Armament", "arg": "ForgottenBlade"},
            ],
            reset_save=True,
        )
        w_rec = next(w for w in st["inventory"]["weapons"] if w["id"] == "ForgottenBlade")
        self.assertEqual(w_rec["temper"], 0)
        self.assertEqual(st["player"]["ash"], 0)

    def test_t2_f6_03_weapon_swap_with_empty_secondary_slot(self) -> None:
        st = self.session.run_steps(
            "empty_sec_swap",
            [
                {"action": "NewGame"},
                {"action": "SelectMenuOption", "label": "UnequipSecondary"},
                {"action": "Press", "button": "DPadRight"},
            ],
            reset_save=True,
        )
        self.assertEqual(st["player"]["active_slot"], "Primary")
        self.assertEqual(st["player"]["active_weapon"], "ForgottenBlade")

    def test_t2_f6_04_firing_crossbow_at_zero_stamina_blocked(self) -> None:
        st = self.session.run_steps(
            "xbow_no_stamina",
            [
                {"action": "NewGame"},
                {"action": "SelectMenuOption", "label": "EquipWeapon", "arg": "BoneCrossbow"},
                {"action": "Hold", "button": "B", "duration_ms": 0},
                {"action": "Move", "x": 0.0, "y": 1.0, "duration_ms": 6000},
                {"action": "Release", "button": "B"},
                {"action": "Press", "button": "RT"},
            ],
            reset_save=True,
        )
        self.assertFalse(any("projectile" in ev.lower() for ev in st["events"]))
        self.assertGreaterEqual(st["player"]["stamina"], 0.0)

    def test_t2_f6_05_attacking_mid_dodge_respects_action_lock(self) -> None:
        st = self.session.run_steps(
            "attack_mid_dodge",
            [
                {"action": "NewGame"},
                {"action": "Press", "button": "B", "hold_ms": 16},
                {"action": "Press", "button": "RB", "hold_ms": 16},
            ],
            reset_save=True,
        )
        self.assertEqual(st["player"]["dodges_triggered"], 1)


class TestTier2F7ItemBoundaries(AshAndIronTestCase):
    tier = 2
    feature = "F7"

    def test_t2_f7_01_using_depleted_items_does_not_underflow(self) -> None:
        st = self.session.run_steps(
            "deplete_items",
            [
                {"action": "NewGame"},
                {"action": "SelectMenuOption", "label": "SelectItem", "arg": "LumenFlashbang"},
                {"action": "Press", "button": "X"},
                {"action": "Press", "button": "X"},
                {"action": "Press", "button": "X"},
                {"action": "SelectMenuOption", "label": "SelectItem", "arg": "PitchFirebomb"},
                {"action": "Press", "button": "X"},
                {"action": "Press", "button": "X"},
                {"action": "Press", "button": "X"},
            ],
            reset_save=True,
        )
        self.assertEqual(st["inventory"]["items"]["LumenFlashbang"]["belt"], 0)
        self.assertEqual(st["inventory"]["items"]["PitchFirebomb"]["belt"], 0)

    def test_t2_f7_02_using_ashen_vial_at_full_hp_stays_capped(self) -> None:
        st = self.session.run_steps(
            "vial_full_hp",
            [
                {"action": "NewGame"},
                {"action": "SelectMenuOption", "label": "SelectItem", "arg": "AshenVial"},
                {"action": "Press", "button": "X"},
            ],
            reset_save=True,
        )
        self.assertEqual(st["player"]["hp"], st["player"]["max_hp"])
        self.assertEqual(st["inventory"]["items"]["AshenVial"]["belt"], 3)

    def test_t2_f7_03_overlapping_resins_cleanly_replaces_active_resin(self) -> None:
        st = self.session.run_steps(
            "overlap_resin",
            [
                {"action": "NewGame"},
                {"action": "SelectMenuOption", "label": "SelectItem", "arg": "BloodResin"},
                {"action": "Press", "button": "X"},
                {"action": "SelectMenuOption", "label": "SelectItem", "arg": "CinderResin"},
                {"action": "Press", "button": "X"},
            ],
            reset_save=True,
        )
        self.assertEqual(st["player"]["active_resin"], "Cinder")

    def test_t2_f7_04_throwing_flashbang_point_blank_into_wall_safe(self) -> None:
        st = self.session.run_steps(
            "wall_flashbang",
            [
                {"action": "NewGame"},
                {"action": "ApproachLandmark", "target": "Wall"},
                {"action": "SelectMenuOption", "label": "SelectItem", "arg": "LumenFlashbang"},
                {"action": "Press", "button": "X"},
            ],
            reset_save=True,
        )
        self.assertGreater(st["world"]["flash_light_intensity"], 0.0)
        self.assertTrue(all(math.isfinite(c) for c in st["player"]["pos"]))

    def test_t2_f7_05_back_to_back_flashbangs_clamp_intensity(self) -> None:
        st = self.session.run_steps(
            "double_flashbang",
            [
                {"action": "NewGame"},
                {"action": "SelectMenuOption", "label": "SelectItem", "arg": "LumenFlashbang"},
                {"action": "Press", "button": "X"},
                {"action": "Press", "button": "X"},
            ],
            reset_save=True,
        )
        self.assertLessEqual(st["world"]["flash_light_intensity"], 1.0)
        self.assertLessEqual(st["world"]["flashbang_room_light_timer_s"], 15.0)


class TestTier2F8SpikeTombBoundaries(AshAndIronTestCase):
    tier = 2
    feature = "F8"

    def test_t2_f8_01_interact_away_from_tomb_does_not_open_menu(self) -> None:
        st = self.session.run_steps(
            "a_open_field",
            [
                {"action": "NewGame"},
                {"action": "NavigateToZone", "zone": "WindsweptGraveyard"},
                {"action": "Press", "button": "A"},
            ],
            reset_save=True,
        )
        self.assertEqual(st["app_state"], "Playing")

    def test_t2_f8_02_ascend_with_zero_ash_rejected_cleanly(self) -> None:
        st = self.session.run_steps(
            "ascend_no_ash",
            [
                {"action": "NewGame"},
                {"action": "ApproachLandmark", "target": "SanctuaryTomb"},
                {"action": "Press", "button": "A"},
                {"action": "Wait", "duration_ms": 80},
                {"action": "SelectMenuOption", "label": "Ascend", "arg": "VIT"},
            ],
            reset_save=True,
        )
        self.assertEqual(st["player"]["stats"]["vit"], 10)
        self.assertEqual(st["player"]["ash"], 0)
        self.assertIn("insufficient", st["world"]["last_interaction_message"].lower())

    def test_t2_f8_03_respawn_honors_last_tomb_after_discovering_tomb2(self) -> None:
        respawned = self.session.run_steps(
            "die_after_tomb2",
            [
                {"action": "NewGame"},
                {"action": "NavigateToZone", "zone": "SunkenBasin"},
                {"action": "ApproachLandmark", "target": "SunkenBasinTomb"},
                {"action": "Press", "button": "A"},
                {"action": "Wait", "duration_ms": 80},
                {"action": "SelectMenuOption", "label": "Emerge"},
                {"action": "NavigateToZone", "zone": "RustCloister"},
                {"action": "WaitForEnemyAttack", "enemy": "BlackIronKnight", "attack_kind": "slam", "lead_ms": 32},
                {"action": "Wait", "duration_ms": 48},
                {"action": "WaitForEnemyAttack", "enemy": "BlackIronKnight", "attack_kind": "slam", "lead_ms": 32},
                {"action": "Wait", "duration_ms": 48},
                {"action": "WaitForEnemyAttack", "enemy": "BlackIronKnight", "attack_kind": "slam", "lead_ms": 32},
                {"action": "Wait", "duration_ms": 48},
                {"action": "Press", "button": "A"},
            ],
            reset_save=True,
        )
        self.assertTrue(any("you died" in ev.lower() for ev in respawned["events"]))
        self.assertEqual(respawned["app_state"], "Playing")
        self.assertEqual(respawned["player"]["zone"], "SunkenBasin")
        self.assertEqual(respawned["world"]["last_tomb"], 2)

    def test_t2_f8_04_resting_with_full_hp_and_vials_does_not_overflow(self) -> None:
        st = self.session.run_steps(
            "rest_full",
            [
                {"action": "NewGame"},
                {"action": "ApproachLandmark", "target": "SanctuaryTomb"},
                {"action": "Press", "button": "A"},
                {"action": "Wait", "duration_ms": 80},
            ],
            reset_save=True,
        )
        self.assertEqual(st["player"]["hp"], st["player"]["max_hp"])
        self.assertEqual(st["inventory"]["items"]["AshenVial"]["belt"], 3)

    def test_t2_f8_05_input_spam_during_spike_tomb_anim_no_softlock(self) -> None:
        st = self.session.run_steps(
            "anim_spam",
            [
                {"action": "NewGame"},
                {"action": "ApproachLandmark", "target": "SanctuaryTomb"},
                {"action": "Press", "button": "A"},
                {"action": "Press", "button": "B"},
                {"action": "Press", "button": "Start"},
                {"action": "Wait", "duration_ms": 80},
            ],
            reset_save=True,
        )
        self.assertIn(st["app_state"], ("SpikeTombMenu", "Playing"))


class TestTier2F9TombWarpBoundaries(AshAndIronTestCase):
    tier = 2
    feature = "F9"

    def test_t2_f9_01_tomb_warp_blocked_when_under_2_tombs_discovered(self) -> None:
        st = self.session.run_steps(
            "warp_blocked_undiscovered",
            [
                {"action": "NewGame"},
                {"action": "ApproachLandmark", "target": "SanctuaryTomb"},
                {"action": "Press", "button": "A"},
                {"action": "Wait", "duration_ms": 80},
                {"action": "ConfirmTombWarp", "tomb_index": 1},
            ],
            reset_save=True,
        )
        self.assertEqual(st["world"]["tomb_warp_result"], "RejectedUndiscovered")
        self.assertEqual(st["player"]["zone"], "AshenSanctuary")

    def test_t2_f9_02_warp_attempted_outside_any_spike_tomb_rejected(self) -> None:
        st = self.session.run_steps(
            "warp_outside",
            [
                {"action": "NewGame"},
                {"action": "NavigateToZone", "zone": "WeepingCatacombs"},
                {"action": "ConfirmTombWarp", "tomb_index": 0},
            ],
            reset_save=True,
        )
        self.assertEqual(st["world"]["tomb_warp_result"], "RejectedNotAtTomb")
        self.assertEqual(st["player"]["zone"], "WeepingCatacombs")

    def test_t2_f9_03_self_warp_same_tomb_rejected(self) -> None:
        st = self.session.run_steps(
            "self_warp",
            [
                {"action": "NewGame"},
                {"action": "ApproachLandmark", "target": "SanctuaryTomb"},
                {"action": "Press", "button": "A"},
                {"action": "Wait", "duration_ms": 80},
                {"action": "ConfirmTombWarp", "tomb_index": 0},
            ],
            reset_save=True,
        )
        self.assertEqual(st["world"]["tomb_warp_result"], "RejectedSameTomb")
        self.assertEqual(st["player"]["zone"], "AshenSanctuary")

    def test_t2_f9_04_out_of_bounds_tomb_index_rejected_safely(self) -> None:
        st = self.session.run_steps(
            "oob_warp",
            [
                {"action": "NewGame"},
                {"action": "ApproachLandmark", "target": "SanctuaryTomb"},
                {"action": "Press", "button": "A"},
                {"action": "Wait", "duration_ms": 80},
                {"action": "ConfirmTombWarp", "tomb_index": 99},
            ],
            reset_save=True,
        )
        self.assertEqual(st["world"]["tomb_warp_result"], "RejectedUndiscovered")

    def test_t2_f9_05_tomb_warp_preserves_shortcuts_and_boss_kills(self) -> None:
        self.session.run_script_file(SCRIPTS_DIR / "syrith_flashbang_fight.json")
        st = self.session.run_steps(
            "warp_preserves_world",
            [
                {"action": "NavigateToZone", "zone": "WeepingCatacombs"},
                {"action": "ApproachLandmark", "target": "OneWayIronDoor_CatacombsSide"},
                {"action": "Press", "button": "A"},
                {"action": "NavigateToZone", "zone": "SunkenBasin"},
                {"action": "ApproachLandmark", "target": "SunkenBasinTomb"},
                {"action": "Press", "button": "A"},
                {"action": "Wait", "duration_ms": 80},
                {"action": "ConfirmTombWarp", "tomb_index": 0},
            ],
            reset_save=False,
        )
        self.assertTrue(st["world"]["unlocked_shortcuts"][0])
        self.assertTrue(st["world"]["defeated_bosses"][0])


class TestTier2F10WorldBoundaries(AshAndIronTestCase):
    tier = 2
    feature = "F10"

    def test_t2_f10_01_solid_wall_and_abyss_cliff_collision(self) -> None:
        st = self.session.run_steps(
            "cliff_collision",
            [
                {"action": "NewGame"},
                {"action": "ApproachLandmark", "target": "CliffEdge"},
                {"action": "Move", "x": 0.0, "y": 1.0, "duration_ms": 480},
            ],
            reset_save=True,
        )
        self.assertEqual(st["player"]["pos"][1], 28.0)

    def test_t2_f10_02_rapid_zone_boundary_oscillation(self) -> None:
        steps = [{"action": "NewGame"}]
        for _ in range(5):
            steps.append({"action": "NavigateToZone", "zone": "WindsweptGraveyard"})
            steps.append({"action": "NavigateToZone", "zone": "AshenSanctuary"})
        st = self.session.run_steps("zone_osc", steps, reset_save=True)
        self.assertEqual(st["player"]["zone"], "AshenSanctuary")

    def test_t2_f10_03_re_interacting_with_collected_pickup_no_duplicate(self) -> None:
        pre = self.session.run_steps(
            "pre_pickup",
            [
                {"action": "NewGame"},
                {"action": "NavigateToZone", "zone": "WindsweptGraveyard"},
            ],
            reset_save=True,
        )
        base_shards = pre["player"]["black_iron_shards"]
        first = self.session.run_steps(
            "first_pickup",
            [
                {"action": "ApproachLandmark", "target": "Pickup_Graveyard_01"},
                {"action": "Press", "button": "A"},
            ],
            reset_save=False,
        )
        shards_after_first = first["player"]["black_iron_shards"]
        self.assertGreater(shards_after_first, base_shards)

        st = self.session.run_steps(
            "double_pickup",
            [
                {"action": "ApproachLandmark", "target": "Pickup_Graveyard_01"},
                {"action": "Press", "button": "A"},
            ],
            reset_save=False,
        )
        self.assertEqual(st["inventory"]["collected_pickups"].count("Pickup_Graveyard_01"), 1)
        self.assertEqual(st["player"]["black_iron_shards"], shards_after_first)

    def test_t2_f10_04_diagonal_sliding_into_concave_corner(self) -> None:
        st = self.session.run_steps(
            "corner_slide",
            [
                {"action": "NewGame"},
                {"action": "ApproachLandmark", "target": "Corner"},
                {"action": "Move", "x": 0.7, "y": 0.7, "duration_ms": 320},
            ],
            reset_save=True,
        )
        self.assertGreater(st["player"]["pos"][0], 0.0)

    def test_t2_f10_05_staircase_traversal_at_sprint_speed(self) -> None:
        st = self.session.run_steps(
            "stairs_sprint",
            [
                {"action": "NewGame"},
                {"action": "NavigateToZone", "zone": "WeepingCatacombs"},
                {"action": "ApproachLandmark", "target": "Stairs"},
                {"action": "Hold", "button": "B", "duration_ms": 0},
                {"action": "Move", "x": 0.0, "y": 1.0, "duration_ms": 320},
                {"action": "Release", "button": "B"},
            ],
            reset_save=True,
        )
        self.assertTrue(all(math.isfinite(c) for c in st["player"]["pos"]))


class TestTier2F11ShortcutBoundaries(AshAndIronTestCase):
    tier = 2
    feature = "F11"

    def test_t2_f11_01_shortcut_1_from_wrong_side_blocked(self) -> None:
        st = self.session.run_steps(
            "wrong_side_door",
            [
                {"action": "NewGame"},
                {"action": "ApproachLandmark", "target": "OneWayIronDoor_HubSide"},
                {"action": "Press", "button": "A"},
            ],
            reset_save=True,
        )
        self.assertFalse(st["world"]["unlocked_shortcuts"][0])
        self.assertIn("not open from this side", st["world"]["last_interaction_message"].lower())

    def test_t2_f11_02_walking_through_locked_door_does_not_cross_zone(self) -> None:
        st = self.session.run_steps(
            "locked_door_walk",
            [
                {"action": "NewGame"},
                {"action": "ApproachLandmark", "target": "OneWayIronDoor_HubSide"},
                {"action": "Move", "x": 0.0, "y": 1.0, "duration_ms": 320},
            ],
            reset_save=True,
        )
        self.assertEqual(st["player"]["zone"], "FrostpeakOverlook")

    def test_t2_f11_03_reactivating_unlocked_shortcut_is_idempotent(self) -> None:
        st = self.session.run_steps(
            "shortcut_idempotent",
            [
                {"action": "NewGame"},
                {"action": "NavigateToZone", "zone": "WeepingCatacombs"},
                {"action": "ApproachLandmark", "target": "PortcullisLever"},
                {"action": "Press", "button": "A"},
                {"action": "Press", "button": "A"},
            ],
            reset_save=True,
        )
        self.assertTrue(st["world"]["unlocked_shortcuts"][1])

    def test_t2_f11_04_recrossing_fog_gate_of_defeated_boss(self) -> None:
        self.session.run_script_file(SCRIPTS_DIR / "syrith_flashbang_fight.json")
        st = self.session.run_steps(
            "recross_syrith_fog",
            [
                {"action": "NavigateToZone", "zone": "WeepingCatacombs"},
                {"action": "ApproachLandmark", "target": "CryptSanctumFogGate"},
                {"action": "Press", "button": "A"},
            ],
            reset_save=False,
        )
        self.assertEqual(st["player"]["zone"], "CryptSanctum")
        self.assertTrue(st["world"]["defeated_bosses"][0])

    def test_t2_f11_05_walking_into_fog_gate_without_a_stays_outside(self) -> None:
        st = self.session.run_steps(
            "fog_without_a",
            [
                {"action": "NewGame"},
                {"action": "NavigateToZone", "zone": "WeepingCatacombs"},
                {"action": "ApproachLandmark", "target": "CryptSanctumFogGate"},
                {"action": "Move", "x": 0.0, "y": 1.0, "duration_ms": 320},
            ],
            reset_save=True,
        )
        self.assertEqual(st["player"]["zone"], "WeepingCatacombs")
        self.assertIsNone(st["world"]["boss_active"])


class TestTier2F12PlayerBoundaries(AshAndIronTestCase):
    tier = 2
    feature = "F12"

    def test_t2_f12_01_stamina_depletion_blocks_dodge_and_heavy_attack(self) -> None:
        st = self.session.run_steps(
            "zero_stamina_block",
            [
                # Drain stamina in the enemy-free Torch Processional: in the Graveyard the
                # Bone Crossbowman's leading shots hit a sprinting player and stagger the RT press.
                {"action": "NewGame"},
                {"action": "Hold", "button": "B", "duration_ms": 0},
                {"action": "Move", "x": 0.0, "y": 1.0, "duration_ms": 6000},
                {"action": "Release", "button": "B"},
                {"action": "Press", "button": "B"},
                {"action": "Press", "button": "RT"},
            ],
            reset_save=True,
        )
        self.assertEqual(st["player"]["dodges_triggered"], 1)
        self.assertGreaterEqual(st["player"]["stamina"], 0.0)
        self.assertIn("insufficient stamina", st["world"]["last_interaction_message"].lower())
        husk = next(e for e in st["world"]["enemies"] if e["id"] == "HollowHusk_01")
        self.assertEqual(husk["hp"], husk["max_hp"])

    def test_t2_f12_02_guard_break_at_low_stamina(self) -> None:
        st = self.session.run_steps(
            "guard_break",
            [
                {"action": "NewGame"},
                {"action": "NavigateToZone", "zone": "RustCloister"},
                {"action": "Hold", "button": "B", "duration_ms": 0},
                {"action": "Move", "x": 0.0, "y": 1.0, "duration_ms": 5400},
                {"action": "Release", "button": "B"},
                {"action": "WaitForEnemyAttack", "enemy": "BlackIronKnight", "attack_kind": "melee", "lead_ms": 64},
                {"action": "Hold", "button": "LB", "duration_ms": 120},
            ],
            reset_save=True,
        )
        self.assertTrue(st["player"]["guard_broken"])
        self.assertGreaterEqual(st["player"]["stamina"], 0.0)

    def test_t2_f12_03_second_death_overwrites_unclaimed_bloodstain(self) -> None:
        # Death 1 with CinderShard Ash
        d1 = self.session.run_steps(
            "death_1",
            [
                {"action": "NewGame"},
                {"action": "SelectMenuOption", "label": "SelectItem", "arg": "CinderShard"},
                {"action": "Press", "button": "X"},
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
        ash_death1 = d1["player"]["bloodstain"]["ash"]
        self.assertGreater(ash_death1, 0)

        # Respawn, earn Ash from HollowHusk, then die to AshHound before reclaiming
        earned = self.session.run_steps(
            "earn_before_death_2",
            [
                {"action": "Press", "button": "A"},
                {"action": "Press", "button": "DPadRight"},
                {"action": "NavigateToZone", "zone": "WindsweptGraveyard"},
                {"action": "ApproachLandmark", "target": "HollowHusk"},
                {"action": "Press", "button": "RT"},
                {"action": "Wait", "duration_ms": 900},
                {"action": "Press", "button": "RT"},
                {"action": "Wait", "duration_ms": 900},
                {"action": "Press", "button": "RT"},
            ],
            reset_save=False,
        )
        ash_death2 = earned["player"]["ash"]
        self.assertGreater(ash_death2, 0)

        d2 = self.session.run_steps(
            "death_2",
            [
                step
                for _ in range(5)
                for step in (
                    {"action": "WaitForEnemyAttack", "enemy": "AshHound", "attack_kind": "melee", "lead_ms": 32},
                    {"action": "Wait", "duration_ms": 48},
                )
            ],
            reset_save=False,
        )
        self.assertEqual(d2["app_state"], "Dead")
        self.assertEqual(d2["player"]["bloodstain"]["ash"], ash_death2)
        self.assertNotEqual(d2["player"]["bloodstain"]["ash"], ash_death1)

    def test_t2_f12_04_dying_with_zero_ash_safe(self) -> None:
        st = self.session.run_steps(
            "die_zero_ash",
            [{"action": "NewGame"}, {"action": "NavigateToZone", "zone": "WindsweptGraveyard"}]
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
        self.assertEqual(st["app_state"], "Dead")
        self.assertEqual(st["player"]["bloodstain"]["ash"], 0)

    def test_t2_f12_05_mistimed_parry_fails_cleanly(self) -> None:
        st = self.session.run_steps(
            "mistimed_parry",
            [
                {"action": "NewGame"},
                {"action": "NavigateToZone", "zone": "WindsweptGraveyard"},
                {"action": "ApproachLandmark", "target": "HollowHusk"},
                {"action": "Press", "button": "LT"},
                {"action": "Wait", "duration_ms": 400},
                {"action": "WaitForEnemyAttack", "enemy": "HollowHusk", "attack_kind": "melee", "lead_ms": 32},
                {"action": "Wait", "duration_ms": 64},
            ],
            reset_save=True,
        )
        self.assertEqual(st["player"]["parries_landed"], 0)
        self.assertLess(st["player"]["hp"], st["player"]["max_hp"])


class TestTier2F13EnemyBoundaries(AshAndIronTestCase):
    tier = 2
    feature = "F13"

    def test_t2_f13_01_shadow_stalker_resists_lock_and_damage_when_unlit(self) -> None:
        st = self.session.run_steps(
            "unlit_stalker",
            [
                {"action": "NewGame"},
                {"action": "NavigateToZone", "zone": "WeepingCatacombs"},
                {"action": "ApproachLandmark", "target": "ShadowStalker"},
                {"action": "Press", "button": "R3"},
                {"action": "Press", "button": "RB"},
            ],
            reset_save=True,
        )
        stalker = next(e for e in st["world"]["enemies"] if e["kind"] == "ShadowStalker")
        self.assertEqual(stalker["hp"], stalker["max_hp"])
        self.assertNotEqual(st["player"]["locked_target"], stalker["id"])

    def test_t2_f13_02_simultaneous_enemy_death_cancels_posthumous_hit(self) -> None:
        st = self.session.run_steps(
            "no_ghost_hit",
            [
                {"action": "NewGame"},
                {"action": "Press", "button": "DPadRight"},
                {"action": "NavigateToZone", "zone": "WindsweptGraveyard"},
                {"action": "ApproachLandmark", "target": "AshHound"},
                {"action": "Press", "button": "RB"},
                {"action": "Wait", "duration_ms": 700},
                {"action": "WaitForEnemyAttack", "enemy": "AshHound", "attack_kind": "melee", "lead_ms": 64},
                {"action": "Press", "button": "RT"},
                {"action": "Wait", "duration_ms": 200},
            ],
            reset_save=True,
        )
        hound = next(e for e in st["world"]["enemies"] if e["kind"] == "AshHound")
        self.assertFalse(hound["alive"])
        self.assertEqual(st["player"]["hp"], st["player"]["max_hp"])

    def test_t2_f13_03_bone_crossbowman_bolt_blocked_by_solid_pillar(self) -> None:
        st = self.session.run_steps(
            "pillar_los",
            [
                {"action": "NewGame"},
                {"action": "NavigateToZone", "zone": "WindsweptGraveyard"},
                {"action": "ApproachLandmark", "target": "Pillar"},
                {"action": "WaitForEnemyAttack", "enemy": "BoneCrossbowman", "attack_kind": "bolt", "lead_ms": 48},
                {"action": "Wait", "duration_ms": 80},
            ],
            reset_save=True,
        )
        self.assertEqual(st["player"]["hp"], st["player"]["max_hp"])

    def test_t2_f13_04_outrunning_enemy_leash_across_zones(self) -> None:
        st = self.session.run_steps(
            "leash_zone",
            [
                {"action": "NewGame"},
                {"action": "NavigateToZone", "zone": "WindsweptGraveyard"},
                {"action": "NavigateToZone", "zone": "AshenSanctuary"},
                {"action": "Wait", "duration_ms": 320},
            ],
            reset_save=True,
        )
        hound = next(e for e in st["world"]["enemies"] if e["kind"] == "AshHound")
        self.assertEqual(hound["zone"], "WindsweptGraveyard")
        self.assertEqual(st["player"]["hp"], st["player"]["max_hp"])

    def test_t2_f13_05_multi_enemy_simultaneous_hits_no_underflow(self) -> None:
        st = self.session.run_steps(
            "multi_hit",
            [
                {"action": "NewGame"},
                {"action": "NavigateToZone", "zone": "WindsweptGraveyard"},
                {"action": "WaitForEnemyAttack", "enemy": "HollowHusk", "attack_kind": "melee", "lead_ms": 32},
                {"action": "WaitForEnemyAttack", "enemy": "AshHound", "attack_kind": "melee", "lead_ms": 32},
                {"action": "Wait", "duration_ms": 80},
            ],
            reset_save=True,
        )
        self.assertGreaterEqual(st["player"]["hp"], 0.0)


class TestTier2F14BossBoundaries(AshAndIronTestCase):
    tier = 2
    feature = "F14"

    def test_t2_f14_01_fighting_syrith_without_flashbang_retains_veil(self) -> None:
        unlit = self.session.run_steps(
            "syrith_no_flash",
            [
                {"action": "NewGame"},
                {"action": "NavigateToZone", "zone": "WeepingCatacombs"},
                {"action": "ApproachLandmark", "target": "CryptSanctumFogGate"},
                {"action": "Press", "button": "A"},
                {"action": "Press", "button": "RB"},
            ],
            reset_save=True,
        )
        syrith_unlit = next(e for e in unlit["world"]["enemies"] if e["kind"] == "Syrith")
        self.assertFalse(syrith_unlit["illuminated"])
        dmg_unlit = syrith_unlit["max_hp"] - syrith_unlit["hp"]
        self.assertGreater(dmg_unlit, 0.0)

        lit = self.session.run_steps(
            "syrith_with_flash",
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
        )
        syrith_lit = next(e for e in lit["world"]["enemies"] if e["kind"] == "Syrith")
        self.assertTrue(syrith_lit["illuminated"])
        dmg_lit = syrith_lit["max_hp"] - syrith_lit["hp"]
        self.assertLess(dmg_unlit, dmg_lit)

    def test_t2_f14_02_defeated_boss_does_not_respawn_or_double_drop(self) -> None:
        self.session.run_script_file(SCRIPTS_DIR / "syrith_flashbang_fight.json")
        st = self.session.run_steps(
            "syrith_no_respawn",
            [
                {"action": "NavigateToZone", "zone": "AshenSanctuary"},
                {"action": "ApproachLandmark", "target": "SanctuaryTomb"},
                {"action": "Press", "button": "A"},
                {"action": "Wait", "duration_ms": 80},
                {"action": "SelectMenuOption", "label": "Emerge"},
                {"action": "NavigateToZone", "zone": "CryptSanctum"},
            ],
            reset_save=False,
        )
        self.assertTrue(st["world"]["defeated_bosses"][0])
        stilettos = [w for w in st["inventory"]["weapons"] if w["id"] == "UmbralStiletto"]
        self.assertEqual(len(stilettos), 1)

    def test_t2_f14_03_dying_inside_boss_arena_resets_boss_to_phase1(self) -> None:
        st = self.session.run_steps(
            "die_in_malakor",
            [
                {"action": "NewGame"},
                {"action": "Press", "button": "DPadRight"},
                {"action": "NavigateToZone", "zone": "RustCloister"},
                {"action": "ApproachLandmark", "target": "OssuarySpanFogGate"},
                {"action": "Press", "button": "A"},
                {"action": "Press", "button": "RT"},
                {"action": "Press", "button": "RT"},
            ]
            + [
                step
                for _ in range(4)
                for step in (
                    {"action": "WaitForEnemyAttack", "enemy": "Malakor", "attack_kind": "slam", "lead_ms": 32},
                    {"action": "Wait", "duration_ms": 48},
                )
            ],
            reset_save=True,
        )
        self.assertEqual(st["app_state"], "Dead")
        malakor = next(e for e in st["world"]["enemies"] if e["kind"] == "Malakor")
        self.assertEqual(malakor["hp"], malakor["max_hp"])

    def test_t2_f14_04_boss_weapon_art_blocked_at_zero_stamina(self) -> None:
        self.session.run_script_file(SCRIPTS_DIR / "syrith_flashbang_fight.json")
        st = self.session.run_steps(
            "art_no_stamina",
            [
                {"action": "SelectMenuOption", "label": "EquipWeapon", "arg": "UmbralStiletto"},
                {"action": "Hold", "button": "B", "duration_ms": 0},
                {"action": "Move", "x": 0.0, "y": 1.0, "duration_ms": 6000},
                {"action": "Release", "button": "B"},
                {"action": "Press", "button": "LT"},
            ],
            reset_save=False,
        )
        self.assertFalse(any("Shadowstep Lunge" in ev for ev in st["events"]))
        self.assertGreaterEqual(st["player"]["stamina"], 0.0)

    def test_t2_f14_05_attempting_to_parry_malakor_heavy_slam_fails(self) -> None:
        st = self.session.run_steps(
            "parry_unparryable",
            [
                {"action": "NewGame"},
                {"action": "NavigateToZone", "zone": "RustCloister"},
                {"action": "ApproachLandmark", "target": "OssuarySpanFogGate"},
                {"action": "Press", "button": "A"},
                {"action": "WaitForEnemyAttack", "enemy": "Malakor", "attack_kind": "slam", "lead_ms": 100},
                {"action": "Press", "button": "LT"},
            ],
            reset_save=True,
        )
        self.assertEqual(st["player"]["parries_landed"], 0)
        self.assertLess(st["player"]["hp"], st["player"]["max_hp"])


class TestTier2F15SaveAndUiBoundaries(AshAndIronTestCase):
    tier = 2
    feature = "F15"

    def test_t2_f15_01_corrupted_json_save_recovers_gracefully(self) -> None:
        self.session.save_path.write_text("{corrupt_json:::", encoding="utf-8")
        _, st = self.session.run_script_file(SCRIPTS_DIR / "wait_5ticks.json")
        self.assertEqual(st["world"]["discovered_tombs"], [True] + [False] * 15)
        self.assertEqual(st["player"]["level"], 1)

    def test_t2_f15_02_empty_zero_byte_save_recovers_gracefully(self) -> None:
        self.session.save_path.write_text("", encoding="utf-8")
        _, st = self.session.run_script_file(SCRIPTS_DIR / "wait_5ticks.json")
        self.assertEqual(st["world"]["discovered_tombs"], [True] + [False] * 15)

    def test_t2_f15_03_missing_save_file_initializes_defaults(self) -> None:
        if self.session.save_path.exists():
            self.session.save_path.unlink()
        _, st = self.session.run_script_file(SCRIPTS_DIR / "wait_5ticks.json")
        self.assertEqual(st["app_state"], "Playing")
        self.assertEqual(st["world"]["discovered_tombs"], [True] + [False] * 15)

    def test_t2_f15_04_out_of_bounds_save_indices_sanitized_safely(self) -> None:
        bad_save = {
            "schema_version": 1,
            "stats": {"vit": 10, "end": 10, "str": 10, "dex": 10, "arc": 10},
            "level": 1,
            "hp": 100.0,
            "max_hp": 100.0,
            "ash": 0,
            "black_iron_shards": 5,
            "equipped_primary": "ForgottenBlade",
            "equipped_secondary": "RustedClaymore",
            "active_slot": "Primary",
            "active_item": "AshenVial",
            "weapons": [
                {"id": "ForgottenBlade", "category": "StraightSword", "temper": 99},
                {"id": "RustedClaymore", "category": "Greatsword", "temper": 5},
            ],
            "items": {
                "AshenVial": {"belt": 3, "reserve": 0},
                "LumenFlashbang": {"belt": 2, "reserve": 2},
                "PitchFirebomb": {"belt": 2, "reserve": 1},
                "ThrowingDagger": {"belt": 5, "reserve": 5},
                "BloodResin": {"belt": 1, "reserve": 1},
                "CinderResin": {"belt": 1, "reserve": 1},
                "RimeResin": {"belt": 1, "reserve": 1},
                "CinderShard": {"belt": 1, "reserve": 1},
            },
            "zone": "AshenSanctuary",
            "pos": [0.0, 0.0, 0.0],
            "discovered_tombs": [True, False],
            "last_tomb": 99,
            "unlocked_shortcuts": [False, False, False, False],
            "defeated_bosses": [False, False, False],
            "collected_pickups": [],
            "bloodstain": None,
            "rt_mode": "BogusMode",
            "rt_quality": "UltraExtreme",
        }
        self.session.save_path.write_text(json.dumps(bad_save), encoding="utf-8")
        _, st = self.session.run_script_file(SCRIPTS_DIR / "wait_5ticks.json")
        self.assertEqual(st["world"]["last_tomb"], 0)
        blade = next(x for x in st["inventory"]["weapons"] if x["id"] == "ForgottenBlade")
        claymore = next(x for x in st["inventory"]["weapons"] if x["id"] == "RustedClaymore")
        self.assertEqual(blade["temper"], 10)
        self.assertEqual(claymore["temper"], 5)
        self.assertEqual(st["rendering"]["rt_mode"], "Off")
        self.assertEqual(st["rendering"]["rt_quality"], "Medium")

    def test_t2_f15_05_menu_cursor_clamp_at_boundaries(self) -> None:
        st = self.session.run_steps(
            "menu_clamp",
            [
                {"action": "NewGame"},
                {"action": "ApproachLandmark", "target": "SanctuaryTomb"},
                {"action": "Press", "button": "A"},
                {"action": "Wait", "duration_ms": 80},
                {"action": "Press", "button": "DPadUp"},
                {"action": "Press", "button": "DPadUp"},
                {"action": "Press", "button": "DPadDown"},
                {"action": "Press", "button": "DPadDown"},
                {"action": "Press", "button": "DPadDown"},
                {"action": "Press", "button": "DPadDown"},
                {"action": "Press", "button": "DPadDown"},
            ],
            reset_save=True,
        )
        self.assertEqual(st["app_state"], "SpikeTombMenu")
