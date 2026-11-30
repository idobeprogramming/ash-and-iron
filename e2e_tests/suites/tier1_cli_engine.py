"""Tier 1 Feature Coverage Tests for F1 (CLI), F2 (Ray Tracing), F3 (3D Rendering), F4 (Camera), F5 (Input)."""

from __future__ import annotations

import math

from contracts import assert_english_only
from harness import AshAndIronTestCase, SCRIPTS_DIR


class TestTier1F1CliLifecycle(AshAndIronTestCase):
    tier = 1
    feature = "F1"

    def test_t1_f1_01_help_displays_full_cli_spec(self) -> None:
        res = self.session.run_cli(["--help"])
        self.assertEqual(res.returncode, 0, res.stderr)
        assert_english_only(res.stdout, "--help")
        for flag in (
            "--max-fps",
            "--rt-mode",
            "--rt-quality",
            "--bench",
            "--headless",
            "--script",
            "--dump-state",
            "--reset-save",
            "--help",
        ):
            self.assertIn(flag, res.stdout)

    def test_t1_f1_02_max_fps_caps_frame_rate(self) -> None:
        _, bench = self.session.run_bench(rt_mode="off", rt_quality="low", frames=20, max_fps=60)
        self.assertGreater(bench["fps"], 0.0)
        self.assertLessEqual(bench["fps"], 69.0)

    def test_t1_f1_03_unlocked_fps_default_and_zero_cap(self) -> None:
        _, bench = self.session.run_bench(rt_mode="off", rt_quality="low", frames=30, max_fps=0)
        self.assertGreater(bench["fps"], 0.0)
        self.assertGreater(bench["avg_frame_ms"], 0.0)

    def test_t1_f1_04_reset_save_restores_clean_defaults(self) -> None:
        self.session.run_steps(
            "pre_progress",
            [
                {"action": "NewGame"},
                {"action": "NavigateToZone", "zone": "SunkenBasin"},
                {"action": "ApproachLandmark", "target": "SunkenBasinTomb"},
                {"action": "Press", "button": "A"},
                {"action": "Wait", "duration_ms": 100},
            ],
            reset_save=True,
        )
        res = self.session.reset_save()
        self.assertEqual(res.returncode, 0, res.stderr)
        _, state = self.session.run_script_file(SCRIPTS_DIR / "wait_5ticks.json")
        self.assertEqual(state["world"]["discovered_tombs"], [True, False])
        self.assertEqual(state["world"]["unlocked_shortcuts"], [False, False, False, False])
        self.assertEqual(state["world"]["defeated_bosses"], [False, False, False])

    def test_t1_f1_05_headless_script_and_json_dump(self) -> None:
        res, state = self.session.run_script_file(SCRIPTS_DIR / "wait_5ticks.json")
        self.assertEqual(res.returncode, 0)
        self.assertEqual(state["schema_version"], 1)
        self.assertNotIn("\x1b[?1049h", res.stdout)
        self.assertEqual(state["app_state"], "Playing")

    def test_t1_f1_06_flag_ordering_independence(self) -> None:
        script = SCRIPTS_DIR / "wait_5ticks.json"
        res_a = self.session.run_cli(
            ["--dump-state", "--rt-mode", "hybrid", "--headless", "--script", str(script)]
        )
        res_b = self.session.run_cli(
            ["--headless", "--script", str(script), "--rt-mode", "hybrid", "--dump-state"]
        )
        self.assertEqual(res_a.returncode, 0, res_a.stderr)
        self.assertEqual(res_b.returncode, 0, res_b.stderr)
        data_a = res_a.json_stdout()
        data_b = res_b.json_stdout()
        self.assertEqual(data_a["rendering"]["rt_mode"], data_b["rendering"]["rt_mode"])
        self.assertEqual(data_a["player"]["zone"], data_b["player"]["zone"])


class TestTier1F2RayTracing(AshAndIronTestCase):
    tier = 1
    feature = "F2"

    def test_t1_f2_01_bench_off_mode_emits_zero_rays(self) -> None:
        _, bench = self.session.run_bench(rt_mode="off", rt_quality="medium", frames=20)
        self.assertEqual(bench["primary_rays"], 0)
        self.assertEqual(bench["shadow_rays"], 0)
        self.assertEqual(bench["reflection_rays"], 0)
        self.assertEqual(bench["ao_rays"], 0)
        self.assertEqual(bench["rt_ms"], 0.0)
        self.assertGreater(bench["fps"], 0.0)

    def test_t1_f2_02_bench_hybrid_traces_secondary_rays(self) -> None:
        _, bench = self.session.run_bench(rt_mode="hybrid", rt_quality="medium", frames=20)
        self.assertEqual(bench["primary_rays"], 0)
        self.assertGreater(bench["shadow_rays"], 0)
        self.assertGreater(bench["reflection_rays"] + bench["ao_rays"], 0)
        self.assertGreater(bench["rt_ms"], 0.0)
        self.assertGreater(bench["fps"], 0.0)

    def test_t1_f2_03_bench_full_traces_primary_and_secondary_rays(self) -> None:
        _, bench = self.session.run_bench(rt_mode="full", rt_quality="medium", frames=15)
        self.assertGreater(bench["primary_rays"], 0)
        self.assertGreater(bench["shadow_rays"], 0)
        self.assertGreater(bench["rt_ms"], 0.0)
        self.assertGreater(bench["fps"], 0.0)
        self.assertGreater(bench["avg_frame_ms"], 0.0)

    def test_t1_f2_04_rt_quality_tiers_scale_ray_work(self) -> None:
        _, low = self.session.run_bench(rt_mode="hybrid", rt_quality="low", frames=15)
        _, med = self.session.run_bench(rt_mode="hybrid", rt_quality="medium", frames=15)
        _, high = self.session.run_bench(rt_mode="hybrid", rt_quality="high", frames=15)
        tot_low = low["shadow_rays"] + low["reflection_rays"] + low["ao_rays"]
        tot_med = med["shadow_rays"] + med["reflection_rays"] + med["ao_rays"]
        tot_high = high["shadow_rays"] + high["reflection_rays"] + high["ao_rays"]
        self.assertGreaterEqual(tot_med, tot_low)
        self.assertGreaterEqual(tot_high, tot_med)
        self.assertGreater(tot_high, tot_low)

    def test_t1_f2_05_bench_exercises_dynamic_flashbang_occlusion(self) -> None:
        _, bench = self.session.run_bench(rt_mode="hybrid", rt_quality="high", frames=20)
        self.assertTrue(bench["flashbang_active"])
        self.assertGreater(bench["shadow_rays"], 0)

    def test_t1_f2_06_headless_propagates_rt_mode_and_quality(self) -> None:
        _, state = self.session.run_script_file(
            SCRIPTS_DIR / "wait_5ticks.json",
            extra_args=["--rt-mode", "full", "--rt-quality", "low"],
        )
        self.assertEqual(state["rendering"]["rt_mode"], "Full")
        self.assertEqual(state["rendering"]["rt_quality"], "Low")
        self.assertGreater(state["rendering"]["last_rt_stats"]["primary_rays"], 0)


class TestTier1F3Rendering(AshAndIronTestCase):
    tier = 1
    feature = "F3"

    def test_t1_f3_01_valid_3d_viewport_and_drawn_triangles(self) -> None:
        _, state = self.session.run_script_file(SCRIPTS_DIR / "render_probe.json")
        ren = state["rendering"]
        self.assertGreater(ren["viewport_cols"], 0)
        self.assertGreater(ren["viewport_rows"], 0)
        self.assertGreater(ren["drawn_triangles"], 0)

    def test_t1_f3_02_outdoor_moon_sky_vs_indoor_dark_dungeon(self) -> None:
        out_state = self.session.run_steps(
            "outdoor_light",
            [{"action": "NewGame"}, {"action": "Wait", "duration_ms": 64}],
            reset_save=True,
        )
        in_state = self.session.run_steps(
            "indoor_dark",
            [{"action": "NavigateToZone", "zone": "WeepingCatacombs"}],
            reset_save=False,
        )
        self.assertGreater(
            out_state["world"]["ambient_luminance"],
            in_state["world"]["ambient_luminance"],
        )

    def test_t1_f3_03_edge_aware_ascii_shader_non_blank(self) -> None:
        _, state = self.session.run_script_file(
            SCRIPTS_DIR / "render_probe.json", extra_args=["--rt-mode", "off"]
        )
        snap = state["rendering"]["hud_snapshot_ascii"]
        self.assertTrue(snap.strip())
        self.assertGreater(len(set(snap)), 8)

    def test_t1_f3_04_3d_particles_and_decals_emitted(self) -> None:
        _, state = self.session.run_script_file(SCRIPTS_DIR / "render_probe.json")
        self.assertGreater(state["rendering"]["active_particles"], 0)
        self.assertGreater(state["rendering"]["active_decals"], 0)

    def test_t1_f3_05_non_tty_headless_suppresses_raw_ansi(self) -> None:
        res, _ = self.session.run_script_file(SCRIPTS_DIR / "wait_5ticks.json")
        self.assertNotIn("\x1b[?1049h", res.stdout)
        self.assertNotIn("\x1b[?2026h", res.stdout)

    def test_t1_f3_06_rt_reflections_active_in_hybrid_and_full_modes(self) -> None:
        _, hybrid = self.session.run_script_file(
            SCRIPTS_DIR / "render_probe.json",
            extra_args=["--rt-mode", "hybrid", "--rt-quality", "medium"],
        )
        _, full = self.session.run_script_file(
            SCRIPTS_DIR / "render_probe.json",
            extra_args=["--rt-mode", "full", "--rt-quality", "medium"],
        )
        self.assertGreater(hybrid["rendering"]["last_rt_stats"]["reflection_rays"], 0)
        self.assertGreater(full["rendering"]["last_rt_stats"]["reflection_rays"], 0)


class TestTier1F4Camera(AshAndIronTestCase):
    tier = 1
    feature = "F4"

    def test_t1_f4_01_default_camera_is_third_person(self) -> None:
        _, state = self.session.run_script_file(SCRIPTS_DIR / "wait_5ticks.json")
        self.assertEqual(state["player"]["camera_mode"], "ThirdPerson")

    def test_t1_f4_02_dpad_up_toggles_first_and_third_person(self) -> None:
        s1 = self.session.run_steps(
            "cam_1st",
            [{"action": "NewGame"}, {"action": "Press", "button": "DPadUp"}],
            reset_save=True,
        )
        self.assertEqual(s1["player"]["camera_mode"], "FirstPerson")
        s2 = self.session.run_steps(
            "cam_3rd",
            [
                {"action": "NewGame"},
                {"action": "Press", "button": "DPadUp"},
                {"action": "Press", "button": "DPadUp"},
            ],
            reset_save=True,
        )
        self.assertEqual(s2["player"]["camera_mode"], "ThirdPerson")

    def test_t1_f4_03_right_stick_orbits_yaw_pitch_without_moving_player(self) -> None:
        before = self.session.run_steps("cam_before", [{"action": "NewGame"}], reset_save=True)
        after = self.session.run_steps(
            "cam_orbit",
            [{"action": "Look", "yaw": 0.8, "pitch": 0.3, "duration_ms": 160}],
            reset_save=False,
        )
        self.assertNotAlmostEqual(
            before["player"]["camera_yaw"], after["player"]["camera_yaw"], places=3
        )
        self.assertNotAlmostEqual(
            before["player"]["camera_pitch"], after["player"]["camera_pitch"], places=3
        )
        self.assertEqual(before["player"]["pos"], after["player"]["pos"])

    def test_t1_f4_04_r3_engages_and_disengages_lock_on(self) -> None:
        locked = self.session.run_steps(
            "lock_on",
            [
                {"action": "NewGame"},
                {"action": "NavigateToZone", "zone": "WindsweptGraveyard"},
                {"action": "Press", "button": "R3"},
            ],
            reset_save=True,
        )
        self.assertTrue(locked["player"]["locked_on"])
        self.assertIsNotNone(locked["player"]["locked_target"])

        unlocked = self.session.run_steps(
            "lock_off",
            [
                {"action": "NewGame"},
                {"action": "NavigateToZone", "zone": "WindsweptGraveyard"},
                {"action": "Press", "button": "R3"},
                {"action": "Press", "button": "R3"},
            ],
            reset_save=True,
        )
        self.assertFalse(unlocked["player"]["locked_on"])
        self.assertIsNone(unlocked["player"]["locked_target"])

    def test_t1_f4_05_right_stick_switches_lock_on_target(self) -> None:
        s1 = self.session.run_steps(
            "lock_target_1",
            [
                {"action": "NewGame"},
                {"action": "NavigateToZone", "zone": "WindsweptGraveyard"},
                {"action": "Press", "button": "R3"},
            ],
            reset_save=True,
        )
        first_target = s1["player"]["locked_target"]
        s2 = self.session.run_steps(
            "switch_target",
            [
                {"action": "NewGame"},
                {"action": "NavigateToZone", "zone": "WindsweptGraveyard"},
                {"action": "Press", "button": "R3"},
                {"action": "Look", "yaw": 1.0, "pitch": 0.0, "duration_ms": 48},
            ],
            reset_save=True,
        )
        second_target = s2["player"]["locked_target"]
        self.assertIsNotNone(first_target)
        self.assertIsNotNone(second_target)
        self.assertNotEqual(first_target, second_target)

    def test_t1_f4_06_spring_arm_raycast_prevents_wall_clipping(self) -> None:
        state = self.session.run_steps(
            "spring_arm",
            [
                {"action": "NewGame"},
                {"action": "ApproachLandmark", "target": "Wall"},
                {"action": "Look", "yaw": 0.4, "pitch": 0.0, "duration_ms": 80},
            ],
            reset_save=True,
        )
        self.assertLess(
            state["player"]["camera_dist_clamped"],
            state["player"]["camera_nominal_dist"],
        )


class TestTier1F5InputHandling(AshAndIronTestCase):
    tier = 1
    feature = "F5"

    def test_t1_f5_01_keyboard_fallback_drives_full_actions(self) -> None:
        state = self.session.run_steps(
            "kbd_fallback",
            [
                {"action": "NewGame"},
                {"action": "KeyHold", "key": "W", "duration_ms": 160},
                {"action": "KeyPress", "key": "Space"},
                {"action": "Wait", "duration_ms": 400},
                {"action": "KeyPress", "key": "J"},
                {"action": "KeyPress", "key": "Q"},
                {"action": "KeyPress", "key": "F"},
            ],
            reset_save=True,
        )
        self.assertEqual(state["player"]["input_device"], "Keyboard")
        self.assertGreater(state["player"]["dodges_triggered"], 0)
        self.assertEqual(state["player"]["camera_mode"], "FirstPerson")
        self.assertGreater(math.hypot(state["player"]["pos"][0], state["player"]["pos"][2]), 0.0)

    def test_t1_f5_02_gamepad_inputs_drive_action_set(self) -> None:
        state = self.session.run_steps(
            "gamepad_actions",
            [
                {"action": "NewGame"},
                {"action": "Move", "x": 0.0, "y": 1.0, "duration_ms": 160},
                {"action": "Press", "button": "RB"},
                {"action": "Wait", "duration_ms": 400},
                {"action": "Press", "button": "B"},
            ],
            reset_save=True,
        )
        self.assertEqual(state["player"]["input_device"], "Gamepad")
        self.assertEqual(state["player"]["dodges_triggered"], 1)

    def test_t1_f5_03_single_b_tap_triggers_exactly_one_dodge(self) -> None:
        state = self.session.run_steps(
            "single_dodge",
            [
                {"action": "NewGame"},
                {"action": "Press", "button": "B", "hold_ms": 16},
                {"action": "Wait", "duration_ms": 960},
            ],
            reset_save=True,
        )
        self.assertEqual(state["player"]["dodges_triggered"], 1)

    def test_t1_f5_04_holding_b_while_moving_triggers_sprint(self) -> None:
        stationary = self.session.run_steps(
            "hold_b_stationary",
            [
                {"action": "NewGame"},
                {"action": "Hold", "button": "B", "duration_ms": 400},
            ],
            reset_save=True,
        )
        self.assertFalse(stationary["player"]["is_sprinting"])
        self.assertEqual(stationary["player"]["dodges_triggered"], 1)

        state = self.session.run_steps(
            "hold_b_sprint",
            [
                {"action": "NewGame"},
                {"action": "Hold", "button": "B", "duration_ms": 0},
                {"action": "Move", "x": 0.0, "y": 1.0, "duration_ms": 400},
            ],
            reset_save=True,
        )
        self.assertTrue(state["player"]["is_sprinting"])
        self.assertEqual(state["player"]["dodges_triggered"], 1)
        self.assertLess(state["player"]["stamina"], state["player"]["max_stamina"])
        self.assertGreater(state["player"]["pos"][2], 0.0)

    def test_t1_f5_05_165ms_input_buffer_queues_dodge_after_attack(self) -> None:
        state = self.session.run_steps(
            "input_buffer",
            [
                {"action": "NewGame"},
                {"action": "Press", "button": "RB"},
                {"action": "WaitForAttackRecovery", "remaining_ms": 100},
                {"action": "Press", "button": "B"},
                {"action": "Wait", "duration_ms": 160},
            ],
            reset_save=True,
        )
        self.assertEqual(state["player"]["dodges_triggered"], 1)
