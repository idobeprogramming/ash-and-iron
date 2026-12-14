"""Opaque-box domain constants and JSON contract validators for Ash & Iron E2E."""

from __future__ import annotations

import math
import re
from typing import Any

FEATURES: tuple[str, ...] = tuple(f"F{i}" for i in range(1, 16))

ZONES: tuple[str, ...] = (
    "AshenSanctuary",
    "WindsweptGraveyard",
    "WeepingCatacombs",
    "CryptSanctum",
    "SunkenBasin",
    "RustCloister",
    "OssuarySpan",
    "SepulcherNave",
    "AltarOfAsh",
    "TorchProcessional",
    "FrostpeakOverlook",
    "BlightedHollow",
    "SunkenVaults",
    "FrostfangAbyss",
    "CinderTrench",
    "GrandViaduct",
    "CalderaCastle",
    "AbyssalGaol",
    "CalderaThrone",
    "AshenvaleTown",
    "WhisperingWoods",
    "MirewatchHamlet",
    "IronhearthCamp",
    "RootboundBarrow",
    "SunkenAqueduct",
    "ClockworkSpire",
    "BelfryApex",
    "CanopyHollow",
    "BlackironMines",
    "SunkenCathedral",
    "AureliaSanctum",
    "AshenUnderdark",
)

OPEN_AREAS: tuple[str, ...] = (
    "AshenSanctuary",
    "FrostpeakOverlook",
    "WindsweptGraveyard",
    "SunkenBasin",
    "GrandViaduct",
    "AshenvaleTown",
    "WhisperingWoods",
    "MirewatchHamlet",
    "IronhearthCamp",
)

DUNGEONS: tuple[str, ...] = (
    "WeepingCatacombs",
    "RustCloister",
    "SepulcherNave",
    "BlightedHollow",
    "SunkenVaults",
    "FrostfangAbyss",
    "CinderTrench",
    "CalderaCastle",
    "AbyssalGaol",
    "RootboundBarrow",
    "SunkenAqueduct",
    "ClockworkSpire",
    "BelfryApex",
    "CanopyHollow",
    "BlackironMines",
    "SunkenCathedral",
    "AureliaSanctum",
    "AshenUnderdark",
)

TOMBS: tuple[str, ...] = (
    "SanctuaryTomb",
    "FrostpeakTomb",
    "SunkenBasinTomb",
    "BelfryTomb",
    "FrostfangTomb",
    "ViaductTomb",
    "CalderaTomb",
    "ArchiveTomb",
    "AshenvaleTavernTomb",
    "MirewatchTavernTomb",
    "IronhearthTavernTomb",
    "SunkenAqueductTomb",
    "ClockworkBelfryTomb",
    "BlackironSmelterTomb",
    "SunkenCloisterTomb",
    "UnderdarkMonolithTomb",
)

SHORTCUTS: tuple[str, ...] = (
    "OneWayIronDoor",
    "PortcullisLever",
    "IronDrawbridge",
    "SanctuaryCageLift",
    "CatacombsAbyssGate",
    "BlightedHollowLift",
    "CalderaMineLift",
    "VolcanoInnerGate",
    "GaolViaductGate",
    "AshenvaleWellLift",
    "RootboundCellarHatch",
    "CatacombDrainSluice",
    "CanopyRootTunnel",
    "GlacialRootLift",
    "BlackironMineLift",
    "ClockworkSkyCageLift",
    "QuarryBastionGate",
    "DeepPantheonLift",
)

WEAPON_CATEGORIES: tuple[str, ...] = (
    "StraightSword",
    "Greatsword",
    "Dagger",
    "Polearm",
    "GreatHammer",
    "ArcaneCrossbow",
)

BASE_WEAPONS: dict[str, str] = {
    "ForgottenBlade": "StraightSword",
    "WatchersSword": "StraightSword",
    "RustedClaymore": "Greatsword",
    "AshCleaver": "Greatsword",
    "BloodlettingDirk": "Dagger",
    "ExecutionersFangs": "Dagger",
    "CryptSpear": "Polearm",
    "PenitentsScythe": "Polearm",
    "OssuaryMaul": "GreatHammer",
    "SepulcherBreaker": "GreatHammer",
    "CursedCenser": "ArcaneCrossbow",
    "BoneCrossbow": "ArcaneCrossbow",
}

BOSS_WEAPONS: dict[str, str] = {
    "UmbralStiletto": "Dagger",
    "OssuaryGreathammer": "GreatHammer",
    "GreatswordOfThePaleFlame": "Greatsword",
    "CalderaTwinEdge": "Greatsword",
}

EXTRA_WEAPONS: dict[str, str] = {
    "ParryingMisericorde": "Dagger",
    "GlacialIcepick": "Dagger",
    "ObsidianKris": "Dagger",
    "ThornedBloodWhip": "Whip",
    "CinderFlameWhip": "Whip",
    "PaleAbyssalLash": "Whip",
    "HuntersShortbow": "RangedBow",
    "RepeatingCrossbow": "ArcaneCrossbow",
    "FrostpeakLongbow": "RangedBow",
    "BlackIronGreatbow": "RangedBow",
    "VolcanicSiegeArbalest": "ArcaneCrossbow",
    "SawCleaver": "StraightSword",
    "TombstoneHammer": "StraightSword",
    "BurialScythe": "Polearm",
    "ThreadedIronCane": "Whip",
}

ALL_WEAPONS: dict[str, str] = {**BASE_WEAPONS, **BOSS_WEAPONS, **EXTRA_WEAPONS}

WEAPON_DISPLAY_NAMES: dict[str, str] = {
    "ForgottenBlade": "Forgotten Blade",
    "WatchersSword": "Watcher's Sword",
    "RustedClaymore": "Rusted Claymore",
    "AshCleaver": "Ash Cleaver",
    "BloodlettingDirk": "Bloodletting Dirk",
    "ExecutionersFangs": "Executioner's Fangs",
    "CryptSpear": "Crypt Spear",
    "PenitentsScythe": "Penitent's Scythe",
    "OssuaryMaul": "Ossuary Maul",
    "SepulcherBreaker": "Sepulcher Breaker",
    "CursedCenser": "Cursed Censer",
    "BoneCrossbow": "Bone Crossbow",
    "UmbralStiletto": "Umbral Stiletto",
    "OssuaryGreathammer": "Ossuary Greathammer",
    "GreatswordOfThePaleFlame": "Greatsword of the Pale Flame",
    "ParryingMisericorde": "Parrying Misericorde",
    "GlacialIcepick": "Glacial Icepick",
    "ObsidianKris": "Obsidian Kris",
    "ThornedBloodWhip": "Thorned Blood Whip",
    "CinderFlameWhip": "Cinder Flame Whip",
    "PaleAbyssalLash": "Pale Abyssal Lash",
    "HuntersShortbow": "Hunter's Shortbow",
    "RepeatingCrossbow": "Repeating Crossbow",
    "FrostpeakLongbow": "Frostpeak Longbow",
    "BlackIronGreatbow": "Black Iron Greatbow",
    "VolcanicSiegeArbalest": "Volcanic Siege Arbalest",
    "SawCleaver": "Saw Cleaver",
    "TombstoneHammer": "Tombstone Hammer",
    "BurialScythe": "Burial Scythe",
    "CalderaTwinEdge": "Caldera Twin-Edge",
    "ThreadedIronCane": "Threaded Iron Cane",
}

ITEMS: tuple[str, ...] = (
    "AshenVial",
    "LumenFlashbang",
    "PitchFirebomb",
    "ThrowingDagger",
    "BloodResin",
    "CinderResin",
    "RimeResin",
    "CinderShard",
    "AshenManaPhial",
)

STANDARD_ENEMIES: tuple[str, ...] = (
    "HollowHusk",
    "AshHound",
    "BoneCrossbowman",
    "BloodFlagellant",
    "BlackIronKnight",
    "ShadowStalker",
    "RootboundWraith",
    "PlagueAcolyte",
    "ClockworkSentinel",
    "CanopySporeling",
    "ForgeGolem",
    "FrostRevenant",
    "CathedralCantor",
    "AbyssalStarborn",
)

BOSSES: tuple[str, ...] = ("Syrith", "Malakor", "Vaelor", "Ignis", "Ferrum", "Aurelia")

APP_STATES: tuple[str, ...] = (
    "Title",
    "ProfileSelect",
    "CharacterCreation",
    "Playing",
    "SpikeTombAnim",
    "SpikeTombMenu",
    "Inventory",
    "NpcDialogue",
    "Dead",
    "Victory",
)

RT_MODES: tuple[str, ...] = ("Off", "Hybrid", "Full")
RT_QUALITIES: tuple[str, ...] = ("Low", "Medium", "High")
CAMERA_MODES: tuple[str, ...] = ("ThirdPerson", "FirstPerson")

GAMEPAD_BUTTONS: tuple[str, ...] = (
    "A",
    "B",
    "X",
    "Y",
    "LB",
    "RB",
    "LT",
    "RT",
    "R3",
    "DPadUp",
    "DPadDown",
    "DPadLeft",
    "DPadRight",
    "Start",
)

KEYBOARD_KEYS: tuple[str, ...] = (
    "W",
    "A",
    "S",
    "D",
    "J",
    "K",
    "Space",
    "E",
    "F",
    "Q",
    "R",
    "Tab",
    "Esc",
    "Enter",
    "Up",
    "Down",
    "Left",
    "Right",
)

SCRIPT_ACTIONS: tuple[str, ...] = (
    "NewGame",
    "ContinueGame",
    "Press",
    "Hold",
    "Release",
    "SimultaneousPress",
    "Move",
    "Look",
    "KeyPress",
    "KeyHold",
    "Wait",
    "NavigateToZone",
    "ApproachLandmark",
    "MoveRelative",
    "LockOnNearest",
    "SelectMenuOption",
    "ConfirmTombWarp",
    "ResizeViewport",
    "WaitForEnemyAttack",
    "WaitForAttackRecovery",
)

FORBIDDEN_NON_ENGLISH_TOKENS: tuple[str, ...] = (
    "tombe",
    "épée",
    "epee",
    "attaquer",
    "sauvegarde",
    "bouclier",
    "raccourci",
    "lumière",
    "lumiere",
    "brouillard",
    "donjon",
    "personnage",
    "niveau",
    "endurance",
    "utiliser",
    "charger",
    "quitter",
    "retour",
    "téléporter",
    "teleporter",
    "frapper",
    "victoire",
    "jeu",
    "arme",
    "objets",
    "ennemi",
    "mortuaire",
    "ouvre",
    "côté",
    "cote",
    "vous",
    "êtes",
    "etes",
    "mort",
    "pas",
    "fermé",
    "ferme",
    "ouvert",
    "aucun",
    "aucune",
    "dans",
    "avec",
)

_FORBIDDEN_RE = re.compile(
    r"\b(" + "|".join(re.escape(w) for w in FORBIDDEN_NON_ENGLISH_TOKENS) + r")\b",
    re.IGNORECASE,
)

_FRENCH_DIACRITICS_RE = re.compile(r"[àâäçéèêëîïôöùûüÿœæÀÂÄÇÉÈÊËÎÏÔÖÙÛÜŸŒÆ]")


def assert_english_only(text: str, context: str = "output") -> None:
    """Raise AssertionError if any forbidden non-English/French token or diacritic appears."""
    diacritic_match = _FRENCH_DIACRITICS_RE.search(text)
    if diacritic_match:
        raise AssertionError(
            f"Non-English French character '{diacritic_match.group(0)}' found in {context}: {text!r}"
        )
    match = _FORBIDDEN_RE.search(text)
    if match:
        raise AssertionError(
            f"Non-English token '{match.group(0)}' found in {context}: {text!r}"
        )


def _assert_finite(value: Any, name: str) -> None:
    if not isinstance(value, (int, float)) or isinstance(value, bool):
        raise AssertionError(f"Expected numeric '{name}', got {type(value).__name__}: {value!r}")
    if not math.isfinite(float(value)):
        raise AssertionError(f"Non-finite number in '{name}': {value!r}")


def validate_bench_json(data: dict[str, Any]) -> None:
    """Validate `--bench` JSON schema and numeric finiteness."""
    required = (
        "rt_mode",
        "rt_quality",
        "frames",
        "fps",
        "avg_frame_ms",
        "rt_ms",
        "primary_rays",
        "shadow_rays",
        "reflection_rays",
        "ao_rays",
        "flashbang_active",
        "terminal_cols",
        "terminal_rows",
    )
    for key in required:
        if key not in data:
            raise AssertionError(f"Missing required --bench key: {key}")

    if str(data["rt_mode"]).lower() not in ("off", "hybrid", "full"):
        raise AssertionError(f"Invalid rt_mode in --bench: {data['rt_mode']!r}")
    if str(data["rt_quality"]).lower() not in ("low", "medium", "high"):
        raise AssertionError(f"Invalid rt_quality in --bench: {data['rt_quality']!r}")

    for num_key in (
        "frames",
        "fps",
        "avg_frame_ms",
        "rt_ms",
        "primary_rays",
        "shadow_rays",
        "reflection_rays",
        "ao_rays",
        "terminal_cols",
        "terminal_rows",
    ):
        _assert_finite(data[num_key], f"bench.{num_key}")
        if float(data[num_key]) < 0.0:
            raise AssertionError(f"Negative value in bench.{num_key}: {data[num_key]}")

    if not isinstance(data["flashbang_active"], bool):
        raise AssertionError("bench.flashbang_active must be bool")


def validate_dump_state(data: dict[str, Any]) -> None:
    """Validate `--dump-state` JSON schema, finiteness, and English-only UI."""
    top_required = (
        "schema_version",
        "script_name",
        "app_state",
        "language",
        "ticks_simulated",
        "frames_rendered",
        "player",
        "inventory",
        "world",
        "rendering",
        "events",
    )
    for key in top_required:
        if key not in data:
            raise AssertionError(f"Missing required --dump-state key: {key}")

    if data["app_state"] not in APP_STATES:
        raise AssertionError(f"Invalid app_state: {data['app_state']!r}")
    if data["language"] != "en":
        raise AssertionError(f"Expected language=='en', got {data['language']!r}")

    player = data["player"]
    for pkey in (
        "zone",
        "pos",
        "hp",
        "max_hp",
        "stamina",
        "max_stamina",
        "poise",
        "ash",
        "black_iron_shards",
        "level",
        "stats",
        "camera_mode",
        "camera_yaw",
        "camera_pitch",
        "camera_dist_clamped",
        "camera_nominal_dist",
        "locked_on",
        "locked_target",
        "is_sprinting",
        "dodges_triggered",
        "parries_landed",
        "ripostes_landed",
        "backstabs_landed",
        "guard_broken",
        "bleed_buildup",
        "bloodstain",
        "bloodstain_active",
        "equipped_primary",
        "equipped_secondary",
        "active_slot",
        "active_weapon",
        "active_weapon_damage",
        "active_resin",
        "active_resin_timer_s",
        "active_item",
        "input_device",
    ):
        if pkey not in player:
            raise AssertionError(f"Missing player.{pkey}")

    if player["zone"] not in ZONES:
        raise AssertionError(f"Invalid player.zone: {player['zone']!r}")
    if player["camera_mode"] not in CAMERA_MODES:
        raise AssertionError(f"Invalid player.camera_mode: {player['camera_mode']!r}")
    if not isinstance(player["pos"], list) or len(player["pos"]) != 3:
        raise AssertionError(f"Invalid player.pos: {player['pos']!r}")
    for i, coord in enumerate(player["pos"]):
        _assert_finite(coord, f"player.pos[{i}]")
    for nkey in ("hp", "max_hp", "stamina", "max_stamina", "poise", "camera_yaw", "camera_pitch", "camera_dist_clamped", "active_weapon_damage"):
        _assert_finite(player[nkey], f"player.{nkey}")
    if player["hp"] < 0.0 or player["hp"] > player["max_hp"] + 1e-6:
        raise AssertionError(f"player.hp out of [0, max_hp]: {player['hp']} / {player['max_hp']}")
    if player["stamina"] < 0.0 or player["stamina"] > player["max_stamina"] + 1e-6:
        raise AssertionError(f"player.stamina out of [0, max_stamina]: {player['stamina']} / {player['max_stamina']}")
    if player["ash"] < 0 or player["black_iron_shards"] < 0:
        raise AssertionError("Negative currency/shards in player state")

    inv = data["inventory"]
    if "weapons" not in inv or "items" not in inv or "collected_pickups" not in inv:
        raise AssertionError("Missing inventory fields")
    for item_id, counts in inv["items"].items():
        if counts["belt"] < 0 or counts["reserve"] < 0:
            raise AssertionError(f"Negative item count for {item_id}: {counts}")

    world = data["world"]
    for wkey in (
        "total_tombs",
        "discovered_tombs",
        "last_tomb",
        "tomb_warp_result",
        "unlocked_shortcuts",
        "defeated_bosses",
        "enemies",
        "flashbang_room_light_timer_s",
        "flash_light_intensity",
        "ambient_luminance",
        "last_interaction_message",
    ):
        if wkey not in world:
            raise AssertionError(f"Missing world.{wkey}")
    if world["total_tombs"] != 16 or len(world["discovered_tombs"]) != 16:
        raise AssertionError(f"Expected 16 Spike Tombs, got {world['total_tombs']} / {len(world['discovered_tombs'])}")
    if len(world["unlocked_shortcuts"]) != 18:
        raise AssertionError(f"Expected 18 shortcuts, got {len(world['unlocked_shortcuts'])}")
    if len(world["defeated_bosses"]) != 6:
        raise AssertionError(f"Expected 6 bosses, got {len(world['defeated_bosses'])}")
    _assert_finite(world["flashbang_room_light_timer_s"], "world.flashbang_room_light_timer_s")
    _assert_finite(world["flash_light_intensity"], "world.flash_light_intensity")
    _assert_finite(world["ambient_luminance"], "world.ambient_luminance")
    for enemy in world["enemies"]:
        for bkey in ("alive", "illuminated", "blinded", "targetable", "guarding", "staggered"):
            if bkey not in enemy or not isinstance(enemy[bkey], bool):
                raise AssertionError(f"Enemy {enemy.get('id')} missing boolean '{bkey}'")

    rendering = data["rendering"]
    for rkey in (
        "rt_mode",
        "rt_quality",
        "viewport_cols",
        "viewport_rows",
        "drawn_triangles",
        "active_particles",
        "active_decals",
        "last_rt_stats",
        "hud_snapshot_ascii",
    ):
        if rkey not in rendering:
            raise AssertionError(f"Missing rendering.{rkey}")
    if rendering["rt_mode"] not in RT_MODES:
        raise AssertionError(f"Invalid rendering.rt_mode: {rendering['rt_mode']!r}")
    if rendering["rt_quality"] not in RT_QUALITIES:
        raise AssertionError(f"Invalid rendering.rt_quality: {rendering['rt_quality']!r}")
    for skey in ("primary_rays", "shadow_rays", "reflection_rays", "ao_rays", "rt_ms"):
        _assert_finite(rendering["last_rt_stats"][skey], f"rendering.last_rt_stats.{skey}")

    assert_english_only(world["last_interaction_message"], "world.last_interaction_message")
    assert_english_only(rendering["hud_snapshot_ascii"], "rendering.hud_snapshot_ascii")
    for ev in data["events"]:
        assert_english_only(str(ev), "events")


def validate_script_json(data: dict[str, Any]) -> None:
    """Validate an input script dict before execution or during --dry-run."""
    if not isinstance(data, dict):
        raise ValueError("Script root must be a JSON object")
    if data.get("schema_version") != 1:
        raise ValueError("Script schema_version must be 1")
    if not isinstance(data.get("name"), str) or not data["name"]:
        raise ValueError("Script must define a non-empty 'name'")
    steps = data.get("steps")
    if not isinstance(steps, list):
        raise ValueError("Script 'steps' must be a list")
    for idx, step in enumerate(steps):
        if not isinstance(step, dict) or "action" not in step:
            raise ValueError(f"Step {idx} missing 'action'")
        action = step["action"]
        if action not in SCRIPT_ACTIONS:
            raise ValueError(f"Step {idx} has unknown action {action!r}")
        if action in ("Press", "Hold", "Release"):
            if step.get("button") not in GAMEPAD_BUTTONS:
                raise ValueError(f"Step {idx} invalid button {step.get('button')!r}")
        elif action == "SimultaneousPress":
            btns = step.get("buttons", [])
            if not isinstance(btns, list) or not all(b in GAMEPAD_BUTTONS for b in btns):
                raise ValueError(f"Step {idx} invalid buttons {btns!r}")
        elif action in ("KeyPress", "KeyHold"):
            if step.get("key") not in KEYBOARD_KEYS:
                raise ValueError(f"Step {idx} invalid key {step.get('key')!r}")
        elif action == "NavigateToZone":
            if step.get("zone") not in ZONES:
                raise ValueError(f"Step {idx} invalid zone {step.get('zone')!r}")
