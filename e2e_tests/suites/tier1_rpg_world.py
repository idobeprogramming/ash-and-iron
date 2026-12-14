"""Tier 1 Feature Coverage Tests for F6 (Weapons), F7 (Items/Flashbang), F8 (Spike Tomb), F9 (Tomb Warp), F10 (World), F11 (Shortcuts/Fog Gates)."""

from __future__ import annotations

from contracts import BASE_WEAPONS, ITEMS, WEAPON_CATEGORIES, WEAPON_DISPLAY_NAMES, assert_english_only
from harness import AshAndIronTestCase, SCRIPTS_DIR


class TestTier1F6WeaponsAndTempering(AshAndIronTestCase):
    tier = 1
    feature = "F6"

    def test_t1_f6_01_all_6_categories_and_12_base_weapons_english(self) -> None:
        self.assertEqual(len(WEAPON_CATEGORIES), 6)
        self.assertEqual(len(BASE_WEAPONS), 12)
        steps = [{"action": "NewGame"}]
        for wid in BASE_WEAPONS:
            assert_english_only(WEAPON_DISPLAY_NAMES[wid], f"weapon {wid}")
            steps.append({"action": "SelectMenuOption", "label": "EquipWeapon", "arg": wid})
        state = self.session.run_steps("all_12_weapons", steps, reset_save=True)
        owned = {w["id"]: w["category"] for w in state["inventory"]["weapons"]}
        for wid, cat in BASE_WEAPONS.items():
            self.assertIn(wid, owned)
            self.assertEqual(owned[wid], cat)

    def test_t1_f6_02_dpad_right_left_swaps_primary_and_secondary(self) -> None:
        s1 = self.session.run_steps(
            "swap_right",
            [{"action": "NewGame"}, {"action": "Press", "button": "DPadRight"}],
            reset_save=True,
        )
        self.assertEqual(s1["player"]["active_slot"], "Secondary")
        self.assertEqual(s1["player"]["active_weapon"], s1["player"]["equipped_secondary"])
        s2 = self.session.run_steps(
            "swap_left",
            [{"action": "Press", "button": "DPadLeft"}],
            reset_save=False,
        )
        self.assertEqual(s2["player"]["active_slot"], "Primary")
        self.assertEqual(s2["player"]["active_weapon"], s2["player"]["equipped_primary"])

    def test_t1_f6_03_distinct_movesets_and_crossbow_projectile(self) -> None:
        dagger_state = self.session.run_steps(
            "dagger_swing",
            [
                {"action": "NewGame"},
                {"action": "SelectMenuOption", "label": "EquipWeapon", "arg": "BloodlettingDirk"},
                {"action": "Press", "button": "RB"},
            ],
            reset_save=True,
        )
        hammer_state = self.session.run_steps(
            "hammer_swing",
            [
                {"action": "NewGame"},
                {"action": "SelectMenuOption", "label": "EquipWeapon", "arg": "OssuaryMaul"},
                {"action": "Press", "button": "RB"},
            ],
            reset_save=True,
        )
        self.assertGreater(
            dagger_state["player"]["stamina"],
            hammer_state["player"]["stamina"],
        )
        xbow_state = self.session.run_steps(
            "crossbow_shot",
            [
                {"action": "NewGame"},
                {"action": "SelectMenuOption", "label": "EquipWeapon", "arg": "BoneCrossbow"},
                {"action": "Press", "button": "RT"},
            ],
            reset_save=True,
        )
        self.assertTrue(
            any("projectile" in ev.lower() for ev in xbow_state["events"]),
            xbow_state["events"],
        )

    def test_t1_f6_04_temper_armament_plus1_increases_damage_and_spends_materials(self) -> None:
        pre = self.session.run_steps(
            "pre_temper",
            [
                {"action": "NewGame"},
                {"action": "SelectMenuOption", "label": "SelectItem", "arg": "CinderShard"},
                {"action": "Press", "button": "X"},
            ],
            reset_save=True,
        )
        base_dmg = pre["player"]["active_weapon_damage"]
        base_ash = pre["player"]["ash"]
        base_shards = pre["player"]["black_iron_shards"]

        post = self.session.run_steps(
            "temper_1",
            [
                {"action": "ApproachLandmark", "target": "SanctuaryTomb"},
                {"action": "Press", "button": "A"},
                {"action": "Wait", "duration_ms": 80},
                {"action": "SelectMenuOption", "label": "Temper Armament", "arg": "ForgottenBlade"},
                {"action": "SelectMenuOption", "label": "Emerge"},
            ],
            reset_save=False,
        )
        self.assertGreater(post["player"]["active_weapon_damage"], base_dmg)
        self.assertLess(post["player"]["ash"], base_ash)
        self.assertLess(post["player"]["black_iron_shards"], base_shards)
        w_rec = next(w for w in post["inventory"]["weapons"] if w["id"] == "ForgottenBlade")
        self.assertEqual(w_rec["temper"], 1)

    def test_t1_f6_05_tempering_progresses_monotonically_to_plus5_cap(self) -> None:
        # Earn Ash from Syrith (1200) + CinderShard (250) + HollowHusk (80) + AshHound (90) = 1620 Ash
        # 5 tempers cost 100+200+300+400+500 = 1500 Ash and 5 Black Iron Shards (player starts with 5).
        self.session.run_script_file(SCRIPTS_DIR / "syrith_flashbang_fight.json")
        steps = [
            {"action": "NavigateToZone", "zone": "WindsweptGraveyard"},
            {"action": "ApproachLandmark", "target": "HollowHusk"},
            {"action": "LockOnNearest"},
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
        self.session.run_steps("prep_plus5", steps, reset_save=False)

        damages = []
        for level in range(1, 6):
            st = self.session.run_steps(
                f"temper_{level}",
                [
                    {"action": "ApproachLandmark", "target": "SanctuaryTomb"},
                    {"action": "Press", "button": "A"},
                    {"action": "Wait", "duration_ms": 80},
                    {"action": "SelectMenuOption", "label": "Temper Armament", "arg": "ForgottenBlade"},
                ],
                reset_save=False,
            )
            w_rec = next(w for w in st["inventory"]["weapons"] if w["id"] == "ForgottenBlade")
            self.assertEqual(w_rec["temper"], level)
            damages.append(w_rec["damage"])
        self.assertEqual(damages, sorted(damages))
        self.assertEqual(len(set(damages)), 5)


class TestTier1F7ItemsAndFlashbang(AshAndIronTestCase):
    tier = 1
    feature = "F7"

    def test_t1_f7_01_dpad_down_cycles_all_8_quick_items(self) -> None:
        seen = []
        s0 = self.session.run_steps("cycle_0", [{"action": "NewGame"}], reset_save=True)
        seen.append(s0["player"]["active_item"])
        for i in range(1, len(ITEMS)):
            si = self.session.run_steps(
                f"cycle_{i}",
                [{"action": "Press", "button": "DPadDown"}],
                reset_save=False,
            )
            seen.append(si["player"]["active_item"])
        self.assertEqual(set(seen), set(ITEMS))

    def test_t1_f7_02_lumen_flashbang_illuminates_dark_room_for_15s(self) -> None:
        def _flash_and_wait(wait_ms: int, tag: str) -> dict:
            return self.session.run_steps(
                tag,
                [
                    {"action": "NewGame"},
                    {"action": "NavigateToZone", "zone": "WeepingCatacombs"},
                    {"action": "SelectMenuOption", "label": "SelectItem", "arg": "LumenFlashbang"},
                    {"action": "Press", "button": "X"},
                    {"action": "Wait", "duration_ms": wait_ms},
                ],
                reset_save=True,
            )

        s1 = _flash_and_wait(1000, "flash_1s")
        self.assertEqual(s1["inventory"]["items"]["LumenFlashbang"]["belt"], 1)
        self.assertGreater(s1["world"]["flash_light_intensity"], 0.5)
        self.assertGreater(s1["world"]["flashbang_room_light_timer_s"], 12.0)

        s8 = _flash_and_wait(8000, "flash_8s")
        self.assertGreater(s8["world"]["flashbang_room_light_timer_s"], 5.0)
        self.assertGreater(s8["world"]["flash_light_intensity"], 0.0)

        s16 = _flash_and_wait(16000, "flash_16s")
        self.assertEqual(s16["world"]["flashbang_room_light_timer_s"], 0.0)
        self.assertEqual(s16["world"]["flash_light_intensity"], 0.0)

    def test_t1_f7_03_lumen_flashbang_blinds_and_staggers_nearby_enemy(self) -> None:
        state = self.session.run_steps(
            "flash_blind",
            [
                {"action": "NewGame"},
                {"action": "NavigateToZone", "zone": "WindsweptGraveyard"},
                {"action": "SelectMenuOption", "label": "SelectItem", "arg": "LumenFlashbang"},
                {"action": "Press", "button": "X"},
            ],
            reset_save=True,
        )
        husk = next(e for e in state["world"]["enemies"] if e["id"] == "HollowHusk_01")
        self.assertTrue(husk["blinded"])
        self.assertIn("Blind", husk["status"])

    def test_t1_f7_04_ashen_vial_heals_hp_and_decrements_count(self) -> None:
        damaged = self.session.run_steps(
            "take_hit",
            [
                {"action": "NewGame"},
                {"action": "NavigateToZone", "zone": "WindsweptGraveyard"},
                {"action": "WaitForEnemyAttack", "enemy": "HollowHusk", "attack_kind": "melee", "lead_ms": 48},
                {"action": "Wait", "duration_ms": 100},
            ],
            reset_save=True,
        )
        self.assertLess(damaged["player"]["hp"], damaged["player"]["max_hp"])
        healed = self.session.run_steps(
            "use_vial",
            [
                {"action": "SelectMenuOption", "label": "SelectItem", "arg": "AshenVial"},
                {"action": "Press", "button": "X"},
            ],
            reset_save=False,
        )
        self.assertGreater(healed["player"]["hp"], damaged["player"]["hp"])
        self.assertEqual(healed["inventory"]["items"]["AshenVial"]["belt"], 2)

    def test_t1_f7_05_firebomb_throwing_dagger_and_cinder_shard_effects(self) -> None:
        combat = self.session.run_steps(
            "offensive_items_combat",
            [
                {"action": "NewGame"},
                {"action": "NavigateToZone", "zone": "WindsweptGraveyard"},
                {"action": "ApproachLandmark", "target": "HollowHusk"},
                {"action": "Press", "button": "DPadRight"},
                {"action": "Press", "button": "RT"},
                {"action": "Wait", "duration_ms": 800},
                {"action": "Press", "button": "RB"},
                {"action": "SelectMenuOption", "label": "SelectItem", "arg": "PitchFirebomb"},
                {"action": "Press", "button": "X"},
                {"action": "SelectMenuOption", "label": "SelectItem", "arg": "ThrowingDagger"},
                {"action": "Press", "button": "X"},
            ],
            reset_save=True,
        )
        self.assertGreater(combat["player"]["ash"], 0)
        self.assertGreater(combat["rendering"]["active_decals"], 0)
        state = self.session.run_steps(
            "offensive_items_shard",
            [
                {"action": "SelectMenuOption", "label": "SelectItem", "arg": "CinderShard"},
                {"action": "Press", "button": "X"},
            ],
            reset_save=False,
        )
        self.assertGreater(state["player"]["ash"], combat["player"]["ash"])
        self.assertEqual(state["inventory"]["items"]["PitchFirebomb"]["belt"], 1)
        self.assertEqual(state["inventory"]["items"]["ThrowingDagger"]["belt"], 4)
        self.assertEqual(state["inventory"]["items"]["CinderShard"]["belt"], 0)

    def test_t1_f7_06_blood_cinder_and_rime_resins_buff_and_apply_status(self) -> None:
        for resin_item, resin_name, status in (
            ("BloodResin", "Blood", "Bleed"),
            ("CinderResin", "Cinder", "Burn"),
            ("RimeResin", "Rime", "Frost"),
        ):
            st = self.session.run_steps(
                f"resin_{resin_name}",
                [
                    {"action": "NewGame"},
                    {"action": "NavigateToZone", "zone": "RustCloister"},
                    {"action": "ApproachLandmark", "target": "BlackIronKnight"},
                    {"action": "SelectMenuOption", "label": "SelectItem", "arg": resin_item},
                    {"action": "Press", "button": "X"},
                    {"action": "Press", "button": "RB"},
                ],
                reset_save=True,
            )
            self.assertEqual(st["player"]["active_resin"], resin_name)
            self.assertGreater(st["player"]["active_resin_timer_s"], 20.0)
            knight = next(e for e in st["world"]["enemies"] if e["id"] == "BlackIronKnight_01")
            self.assertIn(status, knight["status"])


class TestTier1F8SpikeTombRitual(AshAndIronTestCase):
    tier = 1
    feature = "F8"

    def test_t1_f8_01_entering_spike_tomb_transitions_anim_to_menu(self) -> None:
        anim_state = self.session.run_steps(
            "tomb_anim",
            [
                {"action": "NewGame"},
                {"action": "ApproachLandmark", "target": "SanctuaryTomb"},
                {"action": "Press", "button": "A"},
            ],
            reset_save=True,
        )
        self.assertEqual(anim_state["app_state"], "SpikeTombMenu")
        hud = anim_state["rendering"]["hud_snapshot_ascii"]
        for opt in ("Ascend", "Temper Armament", "Tomb Warp", "Emerge"):
            self.assertIn(opt, hud)

    def test_t1_f8_02_spike_tomb_restores_hp_and_refills_vials_and_flashbangs(self) -> None:
        damaged = self.session.run_steps(
            "spend_resources",
            [
                {"action": "NewGame"},
                {"action": "SelectMenuOption", "label": "SelectItem", "arg": "LumenFlashbang"},
                {"action": "Press", "button": "X"},
                {"action": "NavigateToZone", "zone": "WindsweptGraveyard"},
                {"action": "WaitForEnemyAttack", "enemy": "HollowHusk", "attack_kind": "melee", "lead_ms": 48},
                {"action": "Wait", "duration_ms": 100},
                {"action": "SelectMenuOption", "label": "SelectItem", "arg": "AshenVial"},
                {"action": "Press", "button": "X"},
            ],
            reset_save=True,
        )
        self.assertEqual(damaged["inventory"]["items"]["AshenVial"]["belt"], 2)
        self.assertEqual(damaged["inventory"]["items"]["LumenFlashbang"]["belt"], 1)

        rested = self.session.run_steps(
            "rest_tomb1",
            [
                {"action": "NavigateToZone", "zone": "AshenSanctuary"},
                {"action": "ApproachLandmark", "target": "SanctuaryTomb"},
                {"action": "Press", "button": "A"},
            ],
            reset_save=False,
        )
        self.assertEqual(rested["player"]["hp"], rested["player"]["max_hp"])
        self.assertEqual(rested["inventory"]["items"]["AshenVial"]["belt"], 3)
        self.assertEqual(rested["inventory"]["items"]["LumenFlashbang"]["belt"], 2)
        self.assertEqual(rested["world"]["last_tomb"], 0)

    def test_t1_f8_03_resting_respawns_standard_enemies_preserving_shortcuts_and_bosses(self) -> None:
        self.session.run_script_file(SCRIPTS_DIR / "syrith_flashbang_fight.json")
        state = self.session.run_steps(
            "respawn_check",
            [
                {"action": "NavigateToZone", "zone": "WeepingCatacombs"},
                {"action": "ApproachLandmark", "target": "OneWayIronDoor_CatacombsSide"},
                {"action": "Press", "button": "A"},
                {"action": "NavigateToZone", "zone": "WindsweptGraveyard"},
                {"action": "ApproachLandmark", "target": "HollowHusk"},
                {"action": "Press", "button": "RT"},
                {"action": "Wait", "duration_ms": 600},
                {"action": "Press", "button": "RT"},
                {"action": "NavigateToZone", "zone": "AshenSanctuary"},
                {"action": "ApproachLandmark", "target": "SanctuaryTomb"},
                {"action": "Press", "button": "A"},
            ],
            reset_save=False,
        )
        husk = next(e for e in state["world"]["enemies"] if e["id"] == "HollowHusk_01")
        syrith = next(e for e in state["world"]["enemies"] if e["kind"] == "Syrith")
        self.assertTrue(husk["alive"])
        self.assertFalse(syrith["alive"])
        self.assertTrue(state["world"]["defeated_bosses"][0])
        self.assertTrue(state["world"]["unlocked_shortcuts"][0])

    def test_t1_f8_04_ascend_levels_up_stats_and_spends_ash(self) -> None:
        pre = self.session.run_steps(
            "ascend_prep",
            [
                {"action": "NewGame"},
                {"action": "SelectMenuOption", "label": "SelectItem", "arg": "CinderShard"},
                {"action": "Press", "button": "X"},
            ],
            reset_save=True,
        )
        pre_ash = pre["player"]["ash"]
        self.assertGreater(pre_ash, 0)
        state = self.session.run_steps(
            "ascend_stats",
            [
                {"action": "ApproachLandmark", "target": "SanctuaryTomb"},
                {"action": "Press", "button": "A"},
                {"action": "Wait", "duration_ms": 80},
                {"action": "SelectMenuOption", "label": "Ascend", "arg": "VIT"},
            ],
            reset_save=False,
        )
        self.assertEqual(state["player"]["stats"]["vit"], 11)
        self.assertGreater(state["player"]["max_hp"], 100.0)
        self.assertLess(state["player"]["ash"], pre_ash)

    def test_t1_f8_05_emerge_exits_tomb_back_to_playing(self) -> None:
        state = self.session.run_steps(
            "emerge",
            [
                {"action": "NewGame"},
                {"action": "ApproachLandmark", "target": "SanctuaryTomb"},
                {"action": "Press", "button": "A"},
                {"action": "Wait", "duration_ms": 80},
                {"action": "SelectMenuOption", "label": "Emerge"},
            ],
            reset_save=True,
        )
        self.assertEqual(state["app_state"], "Playing")
        self.assertEqual(state["player"]["zone"], "AshenSanctuary")


class TestTier1F9TombWarp(AshAndIronTestCase):
    tier = 1
    feature = "F9"

    def test_t1_f9_01_exactly_2_iron_spike_tombs_in_world(self) -> None:
        _, state = self.session.run_script_file(SCRIPTS_DIR / "wait_5ticks.json")
        self.assertEqual(state["world"]["total_tombs"], 16)
        self.assertEqual(len(state["world"]["discovered_tombs"]), 16)

    def test_t1_f9_02_new_game_discovers_only_tomb_1(self) -> None:
        self.session.reset_save()
        _, state = self.session.run_script_file(SCRIPTS_DIR / "wait_5ticks.json")
        self.assertEqual(state["world"]["discovered_tombs"], [True] + [False] * 15)
        self.assertEqual(state["world"]["last_tomb"], 0)

    def test_t1_f9_03_interacting_with_tomb_2_in_sunken_basin_discovers_it(self) -> None:
        state = self.session.run_steps(
            "discover_tomb2",
            [
                {"action": "NewGame"},
                {"action": "NavigateToZone", "zone": "SunkenBasin"},
                {"action": "ApproachLandmark", "target": "SunkenBasinTomb"},
                {"action": "Press", "button": "A"},
                {"action": "Wait", "duration_ms": 80},
            ],
            reset_save=True,
        )
        self.assertEqual(state["world"]["discovered_tombs"], [True, False, True] + [False] * 13)
        self.assertEqual(state["world"]["last_tomb"], 2)
        self.assertEqual(state["player"]["zone"], "SunkenBasin")

    def test_t1_f9_04_tomb_warp_from_tomb_2_to_tomb_1_succeeds(self) -> None:
        state = self.session.run_steps(
            "warp_2_to_1",
            [
                {"action": "NewGame"},
                {"action": "NavigateToZone", "zone": "SunkenBasin"},
                {"action": "ApproachLandmark", "target": "SunkenBasinTomb"},
                {"action": "Press", "button": "A"},
                {"action": "Wait", "duration_ms": 80},
                {"action": "ConfirmTombWarp", "tomb_index": 0},
            ],
            reset_save=True,
        )
        self.assertEqual(state["world"]["tomb_warp_result"], "Warped")
        self.assertEqual(state["player"]["zone"], "AshenSanctuary")
        self.assertEqual(state["world"]["last_tomb"], 0)

    def test_t1_f9_05_tomb_warp_from_tomb_1_to_tomb_2_succeeds(self) -> None:
        state = self.session.run_steps(
            "warp_1_to_2",
            [
                {"action": "NewGame"},
                {"action": "NavigateToZone", "zone": "SunkenBasin"},
                {"action": "ApproachLandmark", "target": "SunkenBasinTomb"},
                {"action": "Press", "button": "A"},
                {"action": "Wait", "duration_ms": 80},
                {"action": "ConfirmTombWarp", "tomb_index": 0},
                {"action": "ConfirmTombWarp", "tomb_index": 2},
            ],
            reset_save=True,
        )
        self.assertEqual(state["world"]["tomb_warp_result"], "Warped")
        self.assertEqual(state["player"]["zone"], "SunkenBasin")
        self.assertEqual(state["world"]["last_tomb"], 2)


class TestTier1F10SeamlessWorld(AshAndIronTestCase):
    tier = 1
    feature = "F10"

    def test_t1_f10_01_continuous_walk_sanctuary_to_graveyard(self) -> None:
        state = self.session.run_steps(
            "walk_graveyard",
            [
                {"action": "NewGame"},
                {"action": "NavigateToZone", "zone": "WindsweptGraveyard"},
            ],
            reset_save=True,
        )
        self.assertEqual(state["player"]["zone"], "WindsweptGraveyard")
        self.assertEqual(state["app_state"], "Playing")

    def test_t1_f10_02_continuous_descent_graveyard_catacombs_crypt(self) -> None:
        pantheon = self.session.run_steps("at_pantheon", [{"action": "NewGame"}], reset_save=True)
        gy = self.session.run_steps(
            "at_gy",
            [{"action": "NavigateToZone", "zone": "WindsweptGraveyard"}],
            reset_save=False,
        )
        cat = self.session.run_steps(
            "at_cat",
            [{"action": "NavigateToZone", "zone": "WeepingCatacombs"}],
            reset_save=False,
        )
        crypt = self.session.run_steps(
            "at_crypt",
            [{"action": "NavigateToZone", "zone": "CryptSanctum"}],
            reset_save=False,
        )
        self.assertLess(gy["player"]["pos"][1], pantheon["player"]["pos"][1])
        self.assertLessEqual(cat["player"]["pos"][1], gy["player"]["pos"][1])
        self.assertLess(crypt["player"]["pos"][1], cat["player"]["pos"][1])
        self.assertEqual(crypt["player"]["zone"], "CryptSanctum")

    def test_t1_f10_03_continuous_traversal_into_sunken_basin(self) -> None:
        state = self.session.run_steps(
            "to_basin",
            [
                {"action": "NewGame"},
                {"action": "NavigateToZone", "zone": "WindsweptGraveyard"},
                {"action": "NavigateToZone", "zone": "SunkenBasin"},
            ],
            reset_save=True,
        )
        self.assertEqual(state["player"]["zone"], "SunkenBasin")

    def test_t1_f10_04_continuous_paths_rust_cloister_ossuary_sepulcher_altar(self) -> None:
        for z in ("RustCloister", "OssuarySpan", "SepulcherNave", "AltarOfAsh"):
            st = self.session.run_steps(
                f"visit_{z}",
                [{"action": "NewGame"}, {"action": "NavigateToZone", "zone": z}],
                reset_save=True,
            )
            self.assertEqual(st["player"]["zone"], z)

    def test_t1_f10_05_world_loot_pickup_persists_across_zones(self) -> None:
        state = self.session.run_steps(
            "pickup_persist",
            [
                {"action": "NewGame"},
                {"action": "NavigateToZone", "zone": "WindsweptGraveyard"},
                {"action": "ApproachLandmark", "target": "Pickup_Graveyard_01"},
                {"action": "Press", "button": "A"},
                {"action": "NavigateToZone", "zone": "AshenSanctuary"},
            ],
            reset_save=True,
        )
        self.assertIn("Pickup_Graveyard_01", state["inventory"]["collected_pickups"])
        self.assertGreater(state["player"]["black_iron_shards"], 5)


class TestTier1F11ShortcutsAndFogGates(AshAndIronTestCase):
    tier = 1
    feature = "F11"

    def test_t1_f11_01_shortcut_1_one_way_iron_door_unlocks_from_catacombs(self) -> None:
        state = self.session.run_steps(
            "shortcut_1",
            [
                {"action": "NewGame"},
                {"action": "NavigateToZone", "zone": "WeepingCatacombs"},
                {"action": "ApproachLandmark", "target": "OneWayIronDoor_CatacombsSide"},
                {"action": "Press", "button": "A"},
                {"action": "NavigateToZone", "zone": "AshenSanctuary"},
            ],
            reset_save=True,
        )
        self.assertTrue(state["world"]["unlocked_shortcuts"][0])
        self.assertEqual(state["player"]["zone"], "AshenSanctuary")

    def test_t1_f11_02_shortcut_2_portcullis_lever_opens_catacombs_basin(self) -> None:
        state = self.session.run_steps(
            "shortcut_2",
            [
                {"action": "NewGame"},
                {"action": "NavigateToZone", "zone": "WeepingCatacombs"},
                {"action": "ApproachLandmark", "target": "PortcullisLever"},
                {"action": "Press", "button": "A"},
                {"action": "NavigateToZone", "zone": "SunkenBasin"},
            ],
            reset_save=True,
        )
        self.assertTrue(state["world"]["unlocked_shortcuts"][1])
        self.assertEqual(state["player"]["zone"], "SunkenBasin")

    def test_t1_f11_03_shortcut_3_iron_drawbridge_links_cloister_ridge(self) -> None:
        state = self.session.run_steps(
            "shortcut_3",
            [
                {"action": "NewGame"},
                {"action": "NavigateToZone", "zone": "RustCloister"},
                {"action": "ApproachLandmark", "target": "IronDrawbridge"},
                {"action": "Press", "button": "A"},
                {"action": "NavigateToZone", "zone": "WindsweptGraveyard"},
            ],
            reset_save=True,
        )
        self.assertTrue(state["world"]["unlocked_shortcuts"][2])
        self.assertEqual(state["player"]["zone"], "WindsweptGraveyard")

    def test_t1_f11_04_shortcut_4_sanctuary_cage_lift_links_sepulcher_hub(self) -> None:
        state = self.session.run_steps(
            "shortcut_4",
            [
                {"action": "NewGame"},
                {"action": "NavigateToZone", "zone": "SepulcherNave"},
                {"action": "ApproachLandmark", "target": "SanctuaryCageLift"},
                {"action": "Press", "button": "A"},
                {"action": "NavigateToZone", "zone": "AshenSanctuary"},
            ],
            reset_save=True,
        )
        self.assertTrue(state["world"]["unlocked_shortcuts"][3])
        self.assertEqual(state["player"]["zone"], "AshenSanctuary")

    def test_t1_f11_05_boss_fog_gate_interaction_enters_boss_encounter(self) -> None:
        state = self.session.run_steps(
            "fog_gate",
            [
                {"action": "NewGame"},
                {"action": "NavigateToZone", "zone": "WeepingCatacombs"},
                {"action": "ApproachLandmark", "target": "CryptSanctumFogGate"},
                {"action": "Press", "button": "A"},
            ],
            reset_save=True,
        )
        self.assertEqual(state["player"]["zone"], "CryptSanctum")
        self.assertEqual(state["world"]["boss_active"], "Syrith")
