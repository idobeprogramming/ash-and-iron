"""Stateful opaque-box simulator for Ash & Iron (--self-test ONLY).

Simulates CLI parsing, --bench RT/FPS metrics, save persistence/recovery,
9-zone DS1 world graph, 2 Iron Spike Tombs & strict Tomb Warp, 4 shortcuts,
6 weapon categories (12 base + 3 boss weapons) +0..+5 tempering, item belt
including Lumen Flashbang (~15s light + blind), stamina/roll/guard/parry/
bloodstain, 6 enemies (incl. Shadow Stalker), and 3 two-phase bosses.
"""

from __future__ import annotations

import json
import math
import os
import sys
from collections import deque
from pathlib import Path
from typing import Any

from contracts import (
    ALL_WEAPONS,
    BASE_WEAPONS,
    BOSS_WEAPONS,
    ITEMS,
    ZONES,
)

WEAPON_BASE_DAMAGE: dict[str, float] = {
    "ForgottenBlade": 28.0,
    "WatchersSword": 30.0,
    "RustedClaymore": 42.0,
    "AshCleaver": 45.0,
    "BloodlettingDirk": 21.0,
    "ExecutionersFangs": 23.0,
    "CryptSpear": 32.0,
    "PenitentsScythe": 34.0,
    "OssuaryMaul": 50.0,
    "SepulcherBreaker": 54.0,
    "CursedCenser": 27.0,
    "BoneCrossbow": 26.0,
    "UmbralStiletto": 36.0,
    "OssuaryGreathammer": 62.0,
    "GreatswordOfThePaleFlame": 58.0,
}

WEAPON_DAMAGE_TYPE: dict[str, str] = {
    "ForgottenBlade": "Slash",
    "WatchersSword": "Thrust",
    "RustedClaymore": "Slash",
    "AshCleaver": "Slash",
    "BloodlettingDirk": "Thrust",
    "ExecutionersFangs": "Slash",
    "CryptSpear": "Thrust",
    "PenitentsScythe": "Slash",
    "OssuaryMaul": "Strike",
    "SepulcherBreaker": "Strike",
    "CursedCenser": "Arcane",
    "BoneCrossbow": "Thrust",
    "UmbralStiletto": "Thrust",
    "OssuaryGreathammer": "Strike",
    "GreatswordOfThePaleFlame": "Slash",
}

WEAPON_STAMINA_COST: dict[str, float] = {
    "StraightSword": 16.0,
    "Greatsword": 26.0,
    "Dagger": 10.0,
    "Polearm": 20.0,
    "GreatHammer": 32.0,
    "ArcaneCrossbow": 14.0,
}

WEAPON_RECOVERY_MS: dict[str, int] = {
    "StraightSword": 280,
    "Greatsword": 450,
    "Dagger": 180,
    "Polearm": 340,
    "GreatHammer": 560,
    "ArcaneCrossbow": 300,
}

ZONE_BASE_POS: dict[str, list[float]] = {
    "AshenSanctuary": [0.0, 0.0, 0.0],
    "WindsweptGraveyard": [0.0, 1.5, 35.0],
    "WeepingCatacombs": [12.0, -6.0, 72.0],
    "CryptSanctum": [12.0, -9.0, 105.0],
    "SunkenBasin": [-28.0, -4.0, 68.0],
    "RustCloister": [-32.0, 8.0, 96.0],
    "OssuarySpan": [-32.0, 12.0, 130.0],
    "SepulcherNave": [-10.0, 3.0, 118.0],
    "AltarOfAsh": [-10.0, 5.0, 155.0],
}

ZONE_AMBIENT_LUMINANCE: dict[str, float] = {
    "AshenSanctuary": 0.48,
    "WindsweptGraveyard": 0.42,
    "WeepingCatacombs": 0.06,
    "CryptSanctum": 0.05,
    "SunkenBasin": 0.40,
    "RustCloister": 0.14,
    "OssuarySpan": 0.18,
    "SepulcherNave": 0.12,
    "AltarOfAsh": 0.10,
}

TOMB_ZONES = ["AshenSanctuary", "SunkenBasin"]
TOMB_POSITIONS = [[0.0, 0.0, 2.0], [-28.0, -4.0, 66.0]]

DEFAULT_ITEMS: dict[str, dict[str, int]] = {
    "AshenVial": {"belt": 3, "reserve": 0},
    "LumenFlashbang": {"belt": 2, "reserve": 2},
    "PitchFirebomb": {"belt": 2, "reserve": 1},
    "ThrowingDagger": {"belt": 5, "reserve": 5},
    "BloodResin": {"belt": 1, "reserve": 1},
    "CinderResin": {"belt": 1, "reserve": 1},
    "RimeResin": {"belt": 1, "reserve": 1},
    "CinderShard": {"belt": 1, "reserve": 1},
}

MAX_BELT: dict[str, int] = {
    "AshenVial": 3,
    "LumenFlashbang": 2,
    "PitchFirebomb": 2,
    "ThrowingDagger": 5,
    "BloodResin": 1,
    "CinderResin": 1,
    "RimeResin": 1,
    "CinderShard": 1,
}


def resolve_save_path() -> Path:
    env_save = os.environ.get("ASH_AND_IRON_SAVE", "").strip()
    if env_save:
        return Path(env_save)
    return Path.cwd() / "save.json"


def default_save_data() -> dict[str, Any]:
    return {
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
            {"id": "ForgottenBlade", "category": "StraightSword", "temper": 0},
            {"id": "RustedClaymore", "category": "Greatsword", "temper": 0},
        ],
        "items": json.loads(json.dumps(DEFAULT_ITEMS)),
        "zone": "AshenSanctuary",
        "pos": [0.0, 0.0, 0.0],
        "discovered_tombs": [True, False],
        "last_tomb": 0,
        "unlocked_shortcuts": [False, False, False, False],
        "defeated_bosses": [False, False, False],
        "collected_pickups": [],
        "bloodstain": None,
        "rt_mode": "Off",
        "rt_quality": "Medium",
    }


def sanitize_save_data(raw: Any) -> tuple[dict[str, Any], bool]:
    base = default_save_data()
    if not isinstance(raw, dict):
        return base, True
    recovered = False
    for key in ("ash", "black_iron_shards", "level"):
        if isinstance(raw.get(key), int) and raw[key] >= 0:
            base[key] = raw[key]
    if isinstance(raw.get("stats"), dict):
        for sk in ("vit", "end", "str", "dex", "arc"):
            v = raw["stats"].get(sk)
            if isinstance(v, int) and 1 <= v <= 99:
                base["stats"][sk] = v
    base["max_hp"] = 100.0 + (base["stats"]["vit"] - 10) * 15.0
    if isinstance(raw.get("hp"), (int, float)) and math.isfinite(raw["hp"]):
        base["hp"] = max(1.0, min(base["max_hp"], float(raw["hp"])))
    else:
        base["hp"] = base["max_hp"]

    if isinstance(raw.get("discovered_tombs"), list) and len(raw["discovered_tombs"]) == 2:
        base["discovered_tombs"] = [bool(raw["discovered_tombs"][0]), bool(raw["discovered_tombs"][1])]
        base["discovered_tombs"][0] = True
    if isinstance(raw.get("last_tomb"), int):
        lt = raw["last_tomb"]
        if lt < 0 or lt > 1:
            lt = 0
            recovered = True
        if not base["discovered_tombs"][lt]:
            lt = 0
        base["last_tomb"] = lt
    if isinstance(raw.get("unlocked_shortcuts"), list) and len(raw["unlocked_shortcuts"]) == 4:
        base["unlocked_shortcuts"] = [bool(x) for x in raw["unlocked_shortcuts"]]
    if isinstance(raw.get("defeated_bosses"), list) and len(raw["defeated_bosses"]) == 3:
        base["defeated_bosses"] = [bool(x) for x in raw["defeated_bosses"]]
    if isinstance(raw.get("collected_pickups"), list):
        base["collected_pickups"] = list(raw["collected_pickups"])
    if isinstance(raw.get("zone"), str) and raw["zone"] in ZONES:
        base["zone"] = raw["zone"]
    if isinstance(raw.get("pos"), list) and len(raw["pos"]) == 3:
        if all(isinstance(c, (int, float)) and math.isfinite(c) for c in raw["pos"]):
            base["pos"] = [float(c) for c in raw["pos"]]
    if isinstance(raw.get("weapons"), list) and raw["weapons"]:
        sanitized_weapons = []
        for w in raw["weapons"]:
            if isinstance(w, dict) and w.get("id") in ALL_WEAPONS:
                t = w.get("temper", 0)
                if not isinstance(t, int) or t < 0 or t > 5:
                    t = max(0, min(5, int(t) if isinstance(t, int) else 0))
                    recovered = True
                sanitized_weapons.append({
                    "id": w["id"],
                    "category": ALL_WEAPONS[w["id"]],
                    "temper": t,
                })
        if sanitized_weapons:
            base["weapons"] = sanitized_weapons
    if raw.get("equipped_primary") in ALL_WEAPONS:
        base["equipped_primary"] = raw["equipped_primary"]
    if raw.get("equipped_secondary") in ALL_WEAPONS or raw.get("equipped_secondary") is None:
        base["equipped_secondary"] = raw.get("equipped_secondary")
    if raw.get("active_slot") in ("Primary", "Secondary"):
        base["active_slot"] = raw["active_slot"]
    if raw.get("active_item") in ITEMS:
        base["active_item"] = raw["active_item"]
    if isinstance(raw.get("items"), dict):
        for iid in ITEMS:
            if isinstance(raw["items"].get(iid), dict):
                b = max(0, int(raw["items"][iid].get("belt", 0)))
                r = max(0, int(raw["items"][iid].get("reserve", 0)))
                base["items"][iid] = {"belt": b, "reserve": r}
    if isinstance(raw.get("bloodstain"), dict):
        bs = raw["bloodstain"]
        if isinstance(bs.get("ash"), int) and bs["ash"] >= 0 and isinstance(bs.get("pos"), list) and len(bs["pos"]) == 3:
            base["bloodstain"] = {"zone": bs.get("zone", "AshenSanctuary"), "pos": [float(c) for c in bs["pos"]], "ash": bs["ash"]}
    rt_mode = str(raw.get("rt_mode", "Off"))
    if rt_mode in ("Off", "Hybrid", "Full"):
        base["rt_mode"] = rt_mode
    else:
        recovered = True
    rt_quality = str(raw.get("rt_quality", "Medium"))
    if rt_quality in ("Low", "Medium", "High"):
        base["rt_quality"] = rt_quality
    else:
        recovered = True
    return base, recovered


def load_save(path: Path) -> tuple[dict[str, Any], str | None]:
    if not path.exists():
        return default_save_data(), None
    try:
        text = path.read_text(encoding="utf-8")
        if not text.strip():
            return default_save_data(), "Empty save file recovered to clean defaults."
        raw = json.loads(text)
        data, clamped = sanitize_save_data(raw)
        msg = "Sanitized out-of-bounds fields in save file." if clamped else None
        return data, msg
    except Exception:
        return default_save_data(), "Corrupted save file recovered to clean defaults."


def write_save(path: Path, data: dict[str, Any]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_suffix(".tmp")
    tmp.write_text(json.dumps(data, indent=2), encoding="utf-8")
    tmp.replace(path)


def build_initial_enemies(defeated_bosses: list[bool]) -> list[dict[str, Any]]:
    enemies = [
        {"id": "HollowHusk_01", "kind": "HollowHusk", "zone": "WindsweptGraveyard", "hp": 60.0, "max_hp": 60.0, "alive": True, "illuminated": True, "blinded": False, "blind_timer": 0.0, "targetable": True, "status": [], "poise": 30.0, "staggered": False, "parried": False, "guarding": False, "ash_reward": 80, "pos": [2.0, 1.5, 38.0], "attack_state": "idle", "attack_timer_ms": 0},
        {"id": "AshHound_01", "kind": "AshHound", "zone": "WindsweptGraveyard", "hp": 50.0, "max_hp": 50.0, "alive": True, "illuminated": True, "blinded": False, "blind_timer": 0.0, "targetable": True, "status": [], "poise": 20.0, "staggered": False, "parried": False, "guarding": False, "ash_reward": 90, "pos": [-3.0, 1.5, 42.0], "attack_state": "idle", "attack_timer_ms": 0},
        {"id": "BoneCrossbowman_01", "kind": "BoneCrossbowman", "zone": "WindsweptGraveyard", "hp": 55.0, "max_hp": 55.0, "alive": True, "illuminated": True, "blinded": False, "blind_timer": 0.0, "targetable": True, "status": [], "poise": 20.0, "staggered": False, "parried": False, "guarding": False, "ash_reward": 100, "pos": [5.0, 2.0, 46.0], "attack_state": "idle", "attack_timer_ms": 0},
        {"id": "BloodFlagellant_01", "kind": "BloodFlagellant", "zone": "WeepingCatacombs", "hp": 85.0, "max_hp": 85.0, "alive": True, "illuminated": True, "blinded": False, "blind_timer": 0.0, "targetable": True, "status": [], "poise": 35.0, "staggered": False, "parried": False, "guarding": False, "ash_reward": 130, "pos": [12.0, -6.0, 76.0], "attack_state": "idle", "attack_timer_ms": 0},
        {"id": "ShadowStalker_01", "kind": "ShadowStalker", "zone": "WeepingCatacombs", "hp": 90.0, "max_hp": 90.0, "alive": True, "illuminated": False, "blinded": False, "blind_timer": 0.0, "targetable": False, "status": [], "poise": 25.0, "staggered": False, "parried": False, "guarding": False, "ash_reward": 180, "pos": [15.0, -7.0, 84.0], "attack_state": "idle", "attack_timer_ms": 0},
        {"id": "BlackIronKnight_01", "kind": "BlackIronKnight", "zone": "RustCloister", "hp": 150.0, "max_hp": 150.0, "alive": True, "illuminated": True, "blinded": False, "blind_timer": 0.0, "targetable": True, "status": [], "poise": 80.0, "staggered": False, "parried": False, "guarding": True, "armor_cracked": False, "ash_reward": 260, "pos": [-32.0, 8.0, 102.0], "attack_state": "idle", "attack_timer_ms": 0},
        {"id": "Syrith", "kind": "Syrith", "zone": "CryptSanctum", "hp": 420.0, "max_hp": 420.0, "alive": not defeated_bosses[0], "illuminated": False, "blinded": False, "blind_timer": 0.0, "targetable": True, "status": [], "poise": 70.0, "staggered": False, "parried": False, "guarding": False, "phase": 1, "armor_cracked": False, "ash_reward": 1200, "pos": [12.0, -9.0, 112.0], "attack_state": "idle", "attack_timer_ms": 0, "boss_idx": 0},
        {"id": "Malakor", "kind": "Malakor", "zone": "OssuarySpan", "hp": 520.0, "max_hp": 520.0, "alive": not defeated_bosses[1], "illuminated": True, "blinded": False, "blind_timer": 0.0, "targetable": True, "status": [], "poise": 120.0, "staggered": False, "parried": False, "guarding": False, "phase": 1, "armor_cracked": False, "ash_reward": 1800, "pos": [-32.0, 12.0, 136.0], "attack_state": "idle", "attack_timer_ms": 0, "boss_idx": 1},
        {"id": "Vaelor", "kind": "Vaelor", "zone": "AltarOfAsh", "hp": 600.0, "max_hp": 600.0, "alive": not defeated_bosses[2], "illuminated": True, "blinded": False, "blind_timer": 0.0, "targetable": True, "status": [], "poise": 100.0, "staggered": False, "parried": False, "guarding": False, "phase": 1, "armor_cracked": False, "ash_reward": 3000, "pos": [-10.0, 5.0, 162.0], "attack_state": "idle", "attack_timer_ms": 0, "boss_idx": 2},
    ]
    return enemies


class GameSimulator:
    def __init__(self, save_data: dict[str, Any], rt_mode: str, rt_quality: str, max_fps: int, warn_msg: str | None) -> None:
        self.save = save_data
        self.app_state = "Title"
        self.ticks_simulated = 0
        self.frames_rendered = 0
        self.rt_mode = rt_mode
        self.rt_quality = rt_quality
        self.max_fps = max_fps
        self.viewport_cols = 120
        self.viewport_rows = 40
        self.events: list[str] = []
        if warn_msg:
            self.events.append(warn_msg)

        self.zone: str = self.save["zone"]
        self.pos: list[float] = list(self.save["pos"])
        self.max_hp: float = float(self.save["max_hp"])
        self.hp: float = float(self.save["hp"])
        self.max_stamina: float = 100.0 + (self.save["stats"]["end"] - 10) * 10.0
        self.stamina: float = self.max_stamina
        self.poise: float = 40.0
        self.camera_mode = "ThirdPerson"
        self.camera_yaw = 0.0
        self.camera_pitch = 0.2
        self.camera_nominal_dist = 3.8
        self.camera_dist_clamped = 3.8
        self.near_wall = False
        self.behind_pillar = False
        self.locked_on = False
        self.locked_target: str | None = None
        self.is_sprinting = False
        self.dodges_triggered = 0
        self.parries_landed = 0
        self.ripostes_landed = 0
        self.backstabs_landed = 0
        self.guard_broken = False
        self.bleed_buildup = 0.0
        self.active_resin: str | None = None
        self.active_resin_timer_s = 0.0
        self.input_device = "Gamepad"

        self.active_particles = 0
        self.active_decals = 0
        self.flashbang_timer_s = 0.0
        self.flash_light_intensity = 0.0
        self.last_interaction_message = ""
        self.tomb_warp_result = "None"
        self.near_landmark: str | None = None
        self.at_tomb_index: int | None = None
        self.entered_fog_gates: set[str] = set()
        self.boss_active: str | None = None

        self.attack_recovery_ms = 0
        self.dodge_active_ms = 0
        self.stagger_ms = 0
        self.guarding = False
        self.parry_window_ms = 0
        self.buffered_action: str | None = None
        self.buffered_timer_ms = 0
        self.b_held = False
        self.menu_cursor = 0
        self.enemies = build_initial_enemies(self.save["defeated_bosses"])
        self.last_rt_stats = self._compute_rt_stats()

    def _active_weapon_id(self) -> str:
        if self.save["active_slot"] == "Secondary" and self.save["equipped_secondary"]:
            return self.save["equipped_secondary"]
        return self.save["equipped_primary"]

    def _weapon_record(self, wid: str) -> dict[str, Any]:
        for w in self.save["weapons"]:
            if w["id"] == wid:
                return w
        rec = {"id": wid, "category": ALL_WEAPONS[wid], "temper": 0}
        self.save["weapons"].append(rec)
        return rec

    def _weapon_damage(self, wid: str) -> float:
        rec = self._weapon_record(wid)
        base = WEAPON_BASE_DAMAGE[wid]
        return round(base * (1.0 + 0.18 * rec["temper"]), 2)

    def _compute_rt_stats(self) -> dict[str, Any]:
        q_mult = {"Low": 1, "Medium": 2, "High": 4}[self.rt_quality]
        if self.rt_mode == "Off" or self.viewport_cols <= 0 or self.viewport_rows <= 0:
            return {"primary_rays": 0, "shadow_rays": 0, "reflection_rays": 0, "ao_rays": 0, "rt_ms": 0.0}
        pixels = max(1, min(self.viewport_cols, 300) * min(self.viewport_rows, 120))
        light_boost = 1.35 if self.flashbang_timer_s > 0.0 else 1.0
        if self.rt_mode == "Hybrid":
            return {
                "primary_rays": 0,
                "shadow_rays": int(pixels * 0.4 * q_mult * light_boost),
                "reflection_rays": int(pixels * 0.12 * q_mult),
                "ao_rays": int(pixels * 0.25 * q_mult),
                "rt_ms": round(1.1 * q_mult * light_boost, 3),
            }
        return {
            "primary_rays": pixels,
            "shadow_rays": int(pixels * 0.55 * q_mult * light_boost),
            "reflection_rays": int(pixels * 0.18 * q_mult),
            "ao_rays": int(pixels * 0.30 * q_mult),
            "rt_ms": round(2.8 * q_mult * light_boost, 3),
        }

    def _zone_neighbors(self) -> dict[str, list[str]]:
        adj: dict[str, list[str]] = {
            "AshenSanctuary": ["WindsweptGraveyard"],
            "WindsweptGraveyard": ["AshenSanctuary", "WeepingCatacombs", "SunkenBasin"],
            "WeepingCatacombs": ["WindsweptGraveyard", "CryptSanctum"],
            "CryptSanctum": ["WeepingCatacombs"],
            "SunkenBasin": ["WindsweptGraveyard", "RustCloister", "SepulcherNave"],
            "RustCloister": ["SunkenBasin", "OssuarySpan"],
            "OssuarySpan": ["RustCloister"],
            "SepulcherNave": ["SunkenBasin", "AltarOfAsh"],
            "AltarOfAsh": ["SepulcherNave"],
        }
        if self.save["unlocked_shortcuts"][0]:
            adj["AshenSanctuary"].append("WeepingCatacombs")
            adj["WeepingCatacombs"].append("AshenSanctuary")
        if self.save["unlocked_shortcuts"][1]:
            adj["WeepingCatacombs"].append("SunkenBasin")
            adj["SunkenBasin"].append("WeepingCatacombs")
        if self.save["unlocked_shortcuts"][2]:
            adj["RustCloister"].append("WindsweptGraveyard")
            adj["WindsweptGraveyard"].append("RustCloister")
        if self.save["unlocked_shortcuts"][3]:
            adj["SepulcherNave"].append("AshenSanctuary")
            adj["AshenSanctuary"].append("SepulcherNave")
        return adj

    def _step_tick(self, dt_ms: int) -> None:
        self.ticks_simulated += 1
        self.frames_rendered += 1
        dt_s = dt_ms / 1000.0
        if self.flashbang_timer_s > 0.0:
            self.flashbang_timer_s = max(0.0, self.flashbang_timer_s - dt_s)
            if self.flashbang_timer_s == 0.0:
                self.flash_light_intensity = 0.0
                for e in self.enemies:
                    e["blinded"] = False
                    if e["kind"] == "ShadowStalker":
                        e["illuminated"] = False
                        e["targetable"] = False
        if self.active_resin_timer_s > 0.0:
            self.active_resin_timer_s = max(0.0, self.active_resin_timer_s - dt_s)
            if self.active_resin_timer_s == 0.0:
                self.active_resin = None
        if self.dodge_active_ms > 0:
            self.dodge_active_ms = max(0, self.dodge_active_ms - dt_ms)
        if self.stagger_ms > 0:
            self.stagger_ms = max(0, self.stagger_ms - dt_ms)
        if self.parry_window_ms > 0:
            self.parry_window_ms = max(0, self.parry_window_ms - dt_ms)
        if self.buffered_timer_ms > 0:
            self.buffered_timer_ms = max(0, self.buffered_timer_ms - dt_ms)
            if self.buffered_timer_ms == 0:
                self.buffered_action = None

        if self.attack_recovery_ms > 0:
            self.attack_recovery_ms = max(0, self.attack_recovery_ms - dt_ms)
            if self.attack_recovery_ms == 0 and self.buffered_action == "Dodge":
                self.buffered_action = None
                self.buffered_timer_ms = 0
                self._do_dodge()

        if self.is_sprinting:
            self.stamina = max(0.0, self.stamina - 18.0 * dt_s)
            if self.stamina == 0.0:
                self.is_sprinting = False
        elif not self.b_held and self.attack_recovery_ms == 0 and self.dodge_active_ms == 0 and not self.guarding:
            self.stamina = min(self.max_stamina, self.stamina + 35.0 * dt_s)

        for e in self.enemies:
            if e["alive"] and e.get("attack_timer_ms", 0) > 0:
                e["attack_timer_ms"] = max(0, e["attack_timer_ms"] - dt_ms)
                if e["attack_timer_ms"] == 0:
                    astate = e.get("attack_state", "idle")
                    if astate not in ("idle", "parried", "interrupted") and not e.get("blinded"):
                        if astate == "bolt" and self.near_landmark == "Pillar":
                            self.events.append("Crossbow bolt blocked by stone pillar")
                        else:
                            dmg = 35.0 if astate == "slam" else 24.0
                            self._take_player_hit(dmg, from_enemy=e)
                    if astate != "parried":
                        e["attack_state"] = "idle"

        if self.locked_target:
            target = self._find_enemy(self.locked_target)
            if not target or not target["alive"] or not target["targetable"]:
                self.locked_target = None
                self.locked_on = False

        self.last_rt_stats = self._compute_rt_stats()

    def _find_enemy(self, eid_or_kind: str) -> dict[str, Any] | None:
        for e in self.enemies:
            if e["id"] == eid_or_kind or e["kind"] == eid_or_kind:
                return e
        return None

    def _zone_enemies(self, alive_only: bool = True) -> list[dict[str, Any]]:
        return [e for e in self.enemies if e["zone"] == self.zone and (not alive_only or e["alive"])]

    def _emit_particles(self, count: int, decals: int = 0) -> None:
        self.active_particles = min(512, self.active_particles + count)
        self.active_decals = min(128, self.active_decals + decals)

    def _do_dodge(self) -> None:
        if self.stamina < 15.0 or self.dodge_active_ms > 0 or self.stagger_ms > 0:
            return
        if self.attack_recovery_ms > 0:
            self.buffered_action = "Dodge"
            self.buffered_timer_ms = 165
            return
        self.stamina = max(0.0, self.stamina - 20.0)
        self.dodges_triggered += 1
        self.dodge_active_ms = 320
        self.events.append("Player performed dodge roll")

    def _do_use_item(self) -> None:
        item_id = self.save["active_item"]
        counts = self.save["items"][item_id]
        if counts["belt"] <= 0:
            self.last_interaction_message = f"No {item_id} remaining"
            return
        if item_id == "AshenVial":
            if self.hp >= self.max_hp:
                self.last_interaction_message = "HP already full"
                return
            counts["belt"] -= 1
            self.hp = min(self.max_hp, self.hp + 55.0)
            self._emit_particles(18)
            self.events.append("Used Ashen Vial")
        elif item_id == "LumenFlashbang":
            counts["belt"] -= 1
            self.flashbang_timer_s = 15.0
            self.flash_light_intensity = min(1.0, self.flash_light_intensity + 0.95)
            self._emit_particles(48, 1)
            for e in self._zone_enemies(alive_only=True):
                e["illuminated"] = True
                e["targetable"] = True
                e["blinded"] = True
                e["blind_timer"] = 5.0
                e["staggered"] = True
                if "Blind" not in e["status"]:
                    e["status"].append("Blind")
                if e["kind"] == "Vaelor" and e.get("phase", 1) == 2:
                    e["attack_state"] = "interrupted"
                    self.events.append("Flashbang interrupted Vaelor darkness cast")
            self.events.append("Lumen Flashbang detonated (~15s illumination)")
        elif item_id == "PitchFirebomb":
            counts["belt"] -= 1
            self._emit_particles(40, 2)
            for e in self._zone_enemies(alive_only=True):
                dmg = 75.0
                if e["kind"] == "Malakor":
                    dmg *= 1.35
                    e["armor_cracked"] = True
                    self.events.append("Malakor armor cracked by Fire")
                self._apply_enemy_damage(e, dmg, status="Burn")
            self.events.append("Threw Pitch Firebomb")
        elif item_id == "ThrowingDagger":
            counts["belt"] -= 1
            self._emit_particles(8)
            target = self._select_combat_target()
            if target:
                self._apply_enemy_damage(target, 28.0)
            self.events.append("Threw Throwing Dagger")
        elif item_id in ("BloodResin", "CinderResin", "RimeResin"):
            counts["belt"] -= 1
            self.active_resin = item_id.replace("Resin", "")
            self.active_resin_timer_s = 25.0
            self._emit_particles(16)
            self.events.append(f"Applied {self.active_resin} Resin")
        elif item_id == "CinderShard":
            counts["belt"] -= 1
            self.save["ash"] += 250
            self._emit_particles(14)
            self.events.append("Consumed Cinder Shard (+250 Ash)")

    def _select_combat_target(self) -> dict[str, Any] | None:
        if self.locked_target:
            e = self._find_enemy(self.locked_target)
            if e and e["alive"] and e["zone"] == self.zone:
                return e
        if self.near_landmark:
            e = self._find_enemy(self.near_landmark)
            if e and e["alive"] and e["zone"] == self.zone:
                return e
        candidates = self._zone_enemies(alive_only=True)
        return candidates[0] if candidates else None

    def _apply_enemy_damage(self, enemy: dict[str, Any], raw_dmg: float, status: str | None = None, is_strike: bool = False) -> float:
        if not enemy["alive"]:
            return 0.0
        if enemy["kind"] == "ShadowStalker" and not enemy["illuminated"]:
            self.last_interaction_message = "Shadow Stalker concealed in darkness"
            return 0.0
        mult = 1.0
        if enemy["kind"] == "Syrith" and enemy["illuminated"]:
            mult *= 1.35
        if enemy["kind"] == "Malakor":
            if enemy.get("armor_cracked"):
                mult *= 1.45
            elif is_strike:
                enemy["armor_cracked"] = True
                self.events.append("Malakor armor cracked by Strike")
                mult *= 1.25
            else:
                mult *= 0.70
        if enemy["kind"] == "BlackIronKnight":
            if is_strike:
                if enemy.get("guarding") or not enemy.get("staggered"):
                    self.events.append("BlackIronKnight guard broken")
                enemy["guarding"] = False
                enemy["staggered"] = True
                mult *= 1.35
            elif enemy.get("guarding"):
                mult *= 0.55
        if status and status not in enemy["status"]:
            enemy["status"].append(status)
        final = round(raw_dmg * mult, 2)
        enemy["hp"] = max(0.0, enemy["hp"] - final)
        self._emit_particles(12, 1)
        if enemy.get("boss_idx") is not None and enemy["hp"] > 0.0 and enemy["hp"] <= enemy["max_hp"] * 0.5:
            if enemy.get("phase", 1) == 1:
                enemy["phase"] = 2
                self.events.append(f"{enemy['kind']} entered Phase 2")
        if enemy["hp"] <= 0.0:
            enemy["alive"] = False
            self.save["ash"] += enemy["ash_reward"]
            self.events.append(f"Defeated {enemy['kind']} (+{enemy['ash_reward']} Ash)")
            b_idx = enemy.get("boss_idx")
            if b_idx is not None:
                if not self.save["defeated_bosses"][b_idx]:
                    self.save["defeated_bosses"][b_idx] = True
                    drop = ["UmbralStiletto", "OssuaryGreathammer", "GreatswordOfThePaleFlame"][b_idx]
                    self._weapon_record(drop)
                    self.events.append(f"Acquired {drop}")
                    if b_idx == 2:
                        self.app_state = "Victory"
                        self.events.append("Heir of Ash Vanquished - Victory")
        return final

    def _do_attack(self, heavy: bool = False) -> None:
        if self.dodge_active_ms > 0 or self.stagger_ms > 0:
            return
        wid = self._active_weapon_id()
        cat = ALL_WEAPONS[wid]
        cost = WEAPON_STAMINA_COST[cat] * (1.4 if heavy else 1.0)
        if self.stamina < cost:
            self.last_interaction_message = "Insufficient stamina"
            return
        self.stamina = max(0.0, self.stamina - cost)
        self.attack_recovery_ms = int(WEAPON_RECOVERY_MS[cat] * (1.35 if heavy else 1.0))
        if cat == "ArcaneCrossbow":
            self._emit_particles(6)
            self.events.append(f"Fired 3D projectile from {wid}")
        target = self._select_combat_target()
        if not target:
            return
        dmg = self._weapon_damage(wid) * (1.55 if heavy else 1.0)
        if target.get("parried"):
            dmg *= 2.8
            target["parried"] = False
            self.ripostes_landed += 1
            self.events.append("Landed Riposte")
        elif self.near_landmark == "behind_target":
            dmg *= 2.4
            self.backstabs_landed += 1
            self.events.append("Landed Backstab")
        status = {"Blood": "Bleed", "Cinder": "Burn", "Rime": "Frost"}.get(self.active_resin)
        is_strike = WEAPON_DAMAGE_TYPE[wid] == "Strike" or heavy
        self._apply_enemy_damage(target, dmg, status=status, is_strike=is_strike)

    def _do_weapon_art_or_parry(self) -> None:
        wid = self._active_weapon_id()
        if wid in BOSS_WEAPONS:
            if self.stamina < 28.0:
                self.last_interaction_message = "Insufficient stamina for Weapon Art"
                return
            self.stamina -= 28.0
            self._emit_particles(32, 1)
            target = self._select_combat_target()
            if wid == "UmbralStiletto":
                self.dodge_active_ms = 260
                self.events.append("Shadowstep Lunge")
                if target:
                    self._apply_enemy_damage(target, self._weapon_damage(wid) * 1.8, status="Bleed")
            elif wid == "OssuaryGreathammer":
                self.events.append("Earthshatter Slam")
                for e in self._zone_enemies(alive_only=True):
                    if e["kind"] == "BlackIronKnight":
                        self.events.append("BlackIronKnight guard broken")
                    e["guarding"] = False
                    e["staggered"] = True
                    self._apply_enemy_damage(e, self._weapon_damage(wid) * 1.9, status="Burn", is_strike=True)
            elif wid == "GreatswordOfThePaleFlame":
                self.flash_light_intensity = min(1.0, self.flash_light_intensity + 0.65)
                self.flashbang_timer_s = max(self.flashbang_timer_s, 3.0)
                self.events.append("Pale Ignition Wave")
                if target:
                    self._apply_enemy_damage(target, self._weapon_damage(wid) * 2.0, status="Burn")
        else:
            if self.stamina < 12.0:
                return
            self.stamina -= 12.0
            self.parry_window_ms = 220
            target = self._select_combat_target()
            if target and target.get("attack_state") in ("melee", "horizontal"):
                target["parried"] = True
                target["staggered"] = True
                target["attack_state"] = "parried"
                self.parries_landed += 1
                self._emit_particles(20)
                self.events.append(f"Parried {target['kind']}")
            elif target and target.get("attack_state") == "slam":
                self.last_interaction_message = "Cannot parry heavy ground slam"
                self._take_player_hit(35.0, from_enemy=target)

    def _take_player_hit(self, raw_dmg: float, from_enemy: dict[str, Any] | None = None) -> None:
        if self.dodge_active_ms > 0:
            self.events.append("Evaded hit with dodge i-frames")
            return
        if self.guarding:
            if self.stamina < 10.0:
                self.guard_broken = True
                self.guarding = False
                self.stagger_ms = 500
                self.stamina = 0.0
                self.hp = max(0.0, self.hp - raw_dmg * 0.75)
                self.events.append("Guard broken")
            else:
                self.stamina = max(0.0, self.stamina - 18.0)
                self.hp = max(0.0, self.hp - raw_dmg * 0.15)
                self.events.append("Guarded incoming strike")
        else:
            self.hp = max(0.0, self.hp - raw_dmg)
            self._emit_particles(16, 1)
            if from_enemy and from_enemy["kind"] == "BloodFlagellant":
                self.bleed_buildup += 45.0
        if self.hp <= 0.0:
            self.hp = 0.0
            self.app_state = "Dead"
            self.save["bloodstain"] = {"zone": self.zone, "pos": list(self.pos), "ash": self.save["ash"]}
            self.save["ash"] = 0
            # Reset active boss on death
            for e in self.enemies:
                if e.get("boss_idx") is not None and e["alive"]:
                    e["hp"] = e["max_hp"]
                    e["phase"] = 1
            self.events.append("You Died - Bloodstain dropped")

    def _respawn_from_death(self) -> None:
        tomb_idx = self.save["last_tomb"]
        self.zone = TOMB_ZONES[tomb_idx]
        self.pos = list(TOMB_POSITIONS[tomb_idx])
        self.hp = self.max_hp
        self.stamina = self.max_stamina
        self.app_state = "Playing"
        for e in self.enemies:
            if e.get("boss_idx") is None:
                e["alive"] = True
                e["hp"] = e["max_hp"]
                e["staggered"] = False

    def _enter_tomb(self, tomb_idx: int) -> None:
        self.at_tomb_index = tomb_idx
        self.save["discovered_tombs"][tomb_idx] = True
        self.save["last_tomb"] = tomb_idx
        self.app_state = "SpikeTombAnim"
        self.hp = self.max_hp
        self.stamina = self.max_stamina
        for iid, cap in MAX_BELT.items():
            cur = self.save["items"][iid]["belt"]
            res = self.save["items"][iid]["reserve"]
            need = max(0, cap - cur)
            take = min(need, res) if iid != "AshenVial" else need
            self.save["items"][iid]["belt"] = min(cap, cur + take)
            if iid != "AshenVial":
                self.save["items"][iid]["reserve"] = max(0, res - take)
        for e in self.enemies:
            if e.get("boss_idx") is None:
                e["alive"] = True
                e["hp"] = e["max_hp"]
                e["staggered"] = False
                e["status"] = []
        self.events.append(f"Iron Spike Tomb #{tomb_idx + 1} ritual completed")

    def _do_interact(self) -> None:
        if self.app_state == "Dead":
            self._respawn_from_death()
            return
        if self.near_landmark == "SanctuaryTomb" and self.zone == "AshenSanctuary":
            self._enter_tomb(0)
            return
        if self.near_landmark == "SunkenBasinTomb" and self.zone == "SunkenBasin":
            self._enter_tomb(1)
            return
        if self.near_landmark == "OneWayIronDoor_HubSide":
            if not self.save["unlocked_shortcuts"][0]:
                self.last_interaction_message = "Does not open from this side"
                return
            self.zone = "WeepingCatacombs"
            self.pos = list(ZONE_BASE_POS["WeepingCatacombs"])
            return
        if self.near_landmark == "OneWayIronDoor_CatacombsSide":
            self.save["unlocked_shortcuts"][0] = True
            self.last_interaction_message = "One-Way Iron Door unlocked"
            self.events.append("Unlocked Shortcut 1: OneWayIronDoor")
            return
        if self.near_landmark == "PortcullisLever":
            self.save["unlocked_shortcuts"][1] = True
            self.last_interaction_message = "Portcullis Lever pulled"
            self.events.append("Unlocked Shortcut 2: PortcullisLever")
            return
        if self.near_landmark == "IronDrawbridge":
            self.save["unlocked_shortcuts"][2] = True
            self.last_interaction_message = "Iron Drawbridge lowered"
            self.events.append("Unlocked Shortcut 3: IronDrawbridge")
            return
        if self.near_landmark == "SanctuaryCageLift":
            self.save["unlocked_shortcuts"][3] = True
            self.last_interaction_message = "Sanctuary Cage Lift activated"
            self.events.append("Unlocked Shortcut 4: SanctuaryCageLift")
            return
        if self.near_landmark == "CryptSanctumFogGate":
            self.entered_fog_gates.add("CryptSanctumFogGate")
            self.zone = "CryptSanctum"
            self.pos = list(ZONE_BASE_POS["CryptSanctum"])
            if not self.save["defeated_bosses"][0]:
                self.boss_active = "Syrith"
            return
        if self.near_landmark == "OssuarySpanFogGate":
            self.entered_fog_gates.add("OssuarySpanFogGate")
            self.zone = "OssuarySpan"
            self.pos = list(ZONE_BASE_POS["OssuarySpan"])
            if not self.save["defeated_bosses"][1]:
                self.boss_active = "Malakor"
            return
        if self.near_landmark == "AltarOfAshFogGate":
            self.entered_fog_gates.add("AltarOfAshFogGate")
            self.zone = "AltarOfAsh"
            self.pos = list(ZONE_BASE_POS["AltarOfAsh"])
            if not self.save["defeated_bosses"][2]:
                self.boss_active = "Vaelor"
            return
        if self.near_landmark == "Pickup_Graveyard_01":
            if "Pickup_Graveyard_01" not in self.save["collected_pickups"]:
                self.save["collected_pickups"].append("Pickup_Graveyard_01")
                self.save["black_iron_shards"] += 2
                self.save["items"]["LumenFlashbang"]["reserve"] += 1
                self.last_interaction_message = "Picked up Black Iron Shards x2"
                self.events.append("Collected Pickup_Graveyard_01")
            else:
                self.last_interaction_message = "Nothing remains"
            return
        if self.near_landmark == "Bloodstain":
            bs = self.save.get("bloodstain")
            if bs:
                self.save["ash"] += bs["ash"]
                self.save["bloodstain"] = None
                self.last_interaction_message = f"Recovered {bs['ash']} Ash"
                self.events.append("Bloodstain recovered")
            return
        self.last_interaction_message = "Nothing to interact with"

    def _do_lock_on(self) -> None:
        if self.locked_on:
            self.locked_on = False
            self.locked_target = None
            return
        candidates = [e for e in self._zone_enemies(alive_only=True) if e["targetable"]]
        if not candidates:
            self.locked_on = False
            self.locked_target = None
            return
        self.locked_on = True
        if self.near_landmark:
            for c in candidates:
                if c["id"] == self.near_landmark or c["kind"] == self.near_landmark:
                    self.locked_target = c["id"]
                    return
        self.locked_target = candidates[0]["id"]

    def _switch_lock_on(self) -> None:
        candidates = [e for e in self._zone_enemies(alive_only=True) if e["targetable"]]
        if len(candidates) <= 1 or not self.locked_target:
            return
        ids = [c["id"] for c in candidates]
        if self.locked_target in ids:
            idx = (ids.index(self.locked_target) + 1) % len(ids)
            self.locked_target = ids[idx]

    def execute_step(self, step: dict[str, Any], dt_ms: int) -> None:
        action = step["action"]
        if action != "Move":
            self.is_sprinting = False
        if action == "NewGame":
            self.app_state = "Playing"
            self.zone = "AshenSanctuary"
            self.pos = list(ZONE_BASE_POS["AshenSanctuary"])
            self._step_tick(dt_ms)
        elif action == "ContinueGame":
            self.app_state = "Playing"
            self._step_tick(dt_ms)
        elif action == "Wait":
            dur = max(dt_ms, int(step.get("duration_ms", dt_ms)))
            ticks = max(1, (dur + dt_ms - 1) // dt_ms)
            for _ in range(ticks):
                self._step_tick(dt_ms)
                if self.app_state == "SpikeTombAnim":
                    self.app_state = "SpikeTombMenu"
        elif action == "ResizeViewport":
            self.viewport_cols = int(step.get("cols", 120))
            self.viewport_rows = int(step.get("rows", 40))
            self._step_tick(dt_ms)
        elif action == "Move":
            mx = float(step.get("x", 0.0))
            my = float(step.get("y", 0.0))
            dur = max(dt_ms, int(step.get("duration_ms", dt_ms)))
            ticks = max(1, dur // dt_ms)
            mag = math.hypot(mx, my)
            for _ in range(ticks):
                if mag >= 0.15:
                    self.is_sprinting = bool(self.b_held and self.stamina > 0.0)
                    speed = 6.5 if self.is_sprinting else 3.8
                    if self.near_landmark in ("Wall", "CliffEdge"):
                        pass  # Cylinder collision blocks OOB/wall penetration
                    elif self.near_landmark == "Corner":
                        self.pos[0] += (mx / mag) * speed * (dt_ms / 1000.0) * 0.5
                    elif self.near_landmark == "Stairs":
                        self.pos[2] += (my / mag) * speed * (dt_ms / 1000.0)
                        self.pos[1] -= 0.45 * (dt_ms / 1000.0)
                    else:
                        self.pos[0] += (mx / mag) * speed * (dt_ms / 1000.0)
                        self.pos[2] += (my / mag) * speed * (dt_ms / 1000.0)
                else:
                    self.is_sprinting = False
                self._step_tick(dt_ms)
        elif action == "Look":
            yaw = float(step.get("yaw", 0.0))
            pitch = float(step.get("pitch", 0.0))
            dur = max(dt_ms, int(step.get("duration_ms", dt_ms)))
            ticks = max(1, dur // dt_ms)
            mag = math.hypot(yaw, pitch)
            if self.locked_on and abs(yaw) >= 0.5:
                self._switch_lock_on()
                self._step_tick(dt_ms)
            else:
                for _ in range(ticks):
                    if mag >= 0.15:
                        self.camera_yaw += yaw * 0.08
                        self.camera_pitch = max(-1.35, min(1.35, self.camera_pitch + pitch * 0.06))
                    self.camera_dist_clamped = 1.2 if self.near_landmark == "Wall" else self.camera_nominal_dist
                    self._step_tick(dt_ms)
        elif action == "Press":
            btn = step["button"]
            self.input_device = "Gamepad"
            self._handle_button_press(btn)
            hold_ms = int(step.get("hold_ms", dt_ms))
            for _ in range(max(1, hold_ms // dt_ms)):
                self._step_tick(dt_ms)
            if self.app_state == "SpikeTombAnim":
                self.app_state = "SpikeTombMenu"
        elif action == "Hold":
            btn = step["button"]
            self.input_device = "Gamepad"
            dur = int(step.get("duration_ms", 0))
            if btn == "B":
                if not self.b_held:
                    self._do_dodge()
                self.b_held = True
            elif btn == "LB":
                self.guarding = True
            if dur > 0:
                for _ in range(max(1, dur // dt_ms)):
                    self._step_tick(dt_ms)
                if btn == "B":
                    self.is_sprinting = False
                    self.b_held = False
                elif btn == "LB":
                    self.guarding = False
            else:
                self._step_tick(dt_ms)
        elif action == "Release":
            btn = step["button"]
            if btn == "B":
                self.b_held = False
                self.is_sprinting = False
            elif btn == "LB":
                self.guarding = False
            self._step_tick(dt_ms)
        elif action == "SimultaneousPress":
            self.input_device = "Gamepad"
            btns = step["buttons"]
            if "B" in btns:
                self._do_dodge()
            elif "X" in btns:
                self._do_use_item()
            elif "RB" in btns:
                self._do_attack(heavy=False)
            self._step_tick(dt_ms)
        elif action in ("KeyPress", "KeyHold"):
            key = step["key"]
            self.input_device = "Keyboard"
            dur = int(step.get("duration_ms", step.get("hold_ms", dt_ms)))
            if key in ("W", "A", "S", "D"):
                dx = -1.0 if key == "A" else (1.0 if key == "D" else 0.0)
                dy = 1.0 if key == "W" else (-1.0 if key == "S" else 0.0)
                self.execute_step({"action": "Move", "x": dx, "y": dy, "duration_ms": max(dur, dt_ms)}, dt_ms)
                return
            mapping = {
                "Space": "B",
                "J": "RB",
                "K": "RT",
                "E": "A",
                "Q": "X",
                "F": "DPadUp",
                "R": "R3",
                "Tab": "DPadRight",
                "Esc": "Start",
                "Enter": "A",
                "Down": "DPadDown",
                "Up": "DPadUp",
                "Left": "DPadLeft",
                "Right": "DPadRight",
            }
            btn = mapping.get(key)
            if btn:
                if action == "KeyHold":
                    self.execute_step({"action": "Hold", "button": btn, "duration_ms": dur}, dt_ms)
                else:
                    self._handle_button_press(btn)
                    self._step_tick(dt_ms)
            else:
                self._step_tick(dt_ms)
        elif action == "NavigateToZone":
            target_zone = step["zone"]
            if self.app_state == "Title":
                self.app_state = "Playing"
            adj = self._zone_neighbors()
            q = deque([(self.zone, [self.zone])])
            seen = {self.zone}
            path: list[str] | None = None
            while q:
                cur, p = q.popleft()
                if cur == target_zone:
                    path = p
                    break
                for nxt in adj.get(cur, []):
                    if nxt not in seen:
                        seen.add(nxt)
                        q.append((nxt, p + [nxt]))
            if path:
                for z in path[1:]:
                    self.zone = z
                    self.pos = list(ZONE_BASE_POS[z])
                    self._step_tick(dt_ms)
                if target_zone == "CryptSanctum" and not self.save["defeated_bosses"][0]:
                    self.boss_active = "Syrith"
                elif target_zone == "OssuarySpan" and not self.save["defeated_bosses"][1]:
                    self.boss_active = "Malakor"
                elif target_zone == "AltarOfAsh" and not self.save["defeated_bosses"][2]:
                    self.boss_active = "Vaelor"
                else:
                    self.boss_active = None
            else:
                self.last_interaction_message = f"Path to {target_zone} is blocked"
                self._step_tick(dt_ms)
        elif action == "ApproachLandmark":
            target = step["target"]
            self.near_landmark = target
            if target == "Wall":
                self.camera_dist_clamped = 1.2
            else:
                self.camera_dist_clamped = self.camera_nominal_dist
            if target == "ShadowStalker_LanternClose":
                stalker = self._find_enemy("ShadowStalker")
                if stalker and stalker["alive"]:
                    stalker["illuminated"] = True
                    stalker["targetable"] = True
            self._step_tick(dt_ms)
        elif action == "MoveRelative":
            direction = step.get("direction", "forward")
            dist = float(step.get("distance", 1.0))
            if direction == "behind_target":
                self.near_landmark = "behind_target"
            elif direction == "back":
                self.pos[2] -= dist
            else:
                self.pos[2] += dist
            self._step_tick(dt_ms)
        elif action == "LockOnNearest":
            self._do_lock_on()
            self._step_tick(dt_ms)
        elif action == "SelectMenuOption":
            label = step["label"]
            arg = step.get("arg")
            self._handle_menu_option(label, arg)
            self._step_tick(dt_ms)
        elif action == "ConfirmTombWarp":
            tomb_idx = int(step.get("tomb_index", 0))
            if self.app_state != "SpikeTombMenu" or self.at_tomb_index is None:
                self.tomb_warp_result = "RejectedNotAtTomb"
                self.last_interaction_message = "Must be inside an Iron Spike Tomb to warp"
            elif tomb_idx < 0 or tomb_idx >= 2:
                self.tomb_warp_result = "RejectedUndiscovered"
                self.last_interaction_message = "Invalid Iron Spike Tomb destination"
            elif tomb_idx == self.at_tomb_index:
                self.tomb_warp_result = "RejectedSameTomb"
                self.last_interaction_message = "Already at selected Iron Spike Tomb"
            elif not self.save["discovered_tombs"][tomb_idx]:
                self.tomb_warp_result = "RejectedUndiscovered"
                self.last_interaction_message = "Target Iron Spike Tomb not discovered"
            else:
                self.tomb_warp_result = "Warped"
                self.at_tomb_index = tomb_idx
                self.save["last_tomb"] = tomb_idx
                self.zone = TOMB_ZONES[tomb_idx]
                self.pos = list(TOMB_POSITIONS[tomb_idx])
                self.last_interaction_message = f"Warped to {self.zone}"
                self.events.append(f"Tomb Warp -> {self.zone}")
            self._step_tick(dt_ms)
        elif action == "WaitForEnemyAttack":
            kind = step["enemy"]
            attack_kind = step.get("attack_kind", "melee")
            lead_ms = int(step.get("lead_ms", 120))
            e = self._find_enemy(kind)
            if e and e["alive"]:
                e["attack_state"] = attack_kind
                e["attack_timer_ms"] = max(dt_ms, lead_ms)
                if attack_kind == "darkness_cast" and e["kind"] == "Vaelor":
                    e["phase"] = 2
            self._step_tick(dt_ms)
        elif action == "WaitForAttackRecovery":
            rem = int(step.get("remaining_ms", 100))
            if self.attack_recovery_ms > rem:
                self.attack_recovery_ms = rem
            self._step_tick(dt_ms)

    def _handle_button_press(self, btn: str) -> None:
        if btn == "Start":
            if self.app_state == "Playing":
                self.app_state = "Inventory"
            elif self.app_state == "Inventory":
                self.app_state = "Playing"
            return
        if self.app_state == "SpikeTombMenu":
            if btn == "DPadUp":
                self.menu_cursor = max(0, self.menu_cursor - 1)
            elif btn == "DPadDown":
                self.menu_cursor = min(3, self.menu_cursor + 1)
            return
        if btn == "DPadUp":
            self.camera_mode = "FirstPerson" if self.camera_mode == "ThirdPerson" else "ThirdPerson"
        elif btn == "DPadRight":
            if self.save["equipped_secondary"]:
                self.save["active_slot"] = "Secondary" if self.save["active_slot"] == "Primary" else "Primary"
        elif btn == "DPadLeft":
            if self.save["equipped_secondary"]:
                self.save["active_slot"] = "Primary" if self.save["active_slot"] == "Secondary" else "Secondary"
        elif btn == "DPadDown":
            idx = (ITEMS.index(self.save["active_item"]) + 1) % len(ITEMS)
            self.save["active_item"] = ITEMS[idx]
        elif btn == "R3":
            self._do_lock_on()
        elif btn == "B":
            self._do_dodge()
        elif btn == "X":
            self._do_use_item()
        elif btn == "A":
            self._do_interact()
        elif btn == "RB":
            self._do_attack(heavy=False)
        elif btn == "RT":
            self._do_attack(heavy=True)
        elif btn == "LB":
            self.guarding = True
        elif btn == "LT":
            self._do_weapon_art_or_parry()

    def _handle_menu_option(self, label: str, arg: Any) -> None:
        if label == "New Game":
            self.app_state = "Playing"
        elif label == "Continue":
            self.app_state = "Playing"
        elif label == "Close":
            self.app_state = "Playing"
        elif label == "Emerge":
            if self.app_state in ("SpikeTombMenu", "SpikeTombAnim"):
                self.app_state = "Playing"
                tidx = self.at_tomb_index if self.at_tomb_index is not None else self.save["last_tomb"]
                self.zone = TOMB_ZONES[tidx]
                self.pos = list(TOMB_POSITIONS[tidx])
                self.at_tomb_index = None
        elif label == "Ascend":
            stat = str(arg or "VIT").lower()
            cost = 100 + (self.save["level"] - 1) * 50
            if self.app_state != "SpikeTombMenu":
                self.last_interaction_message = "Must rest at an Iron Spike Tomb to Ascend"
            elif self.save["ash"] < cost:
                self.last_interaction_message = "Insufficient Ash to Ascend"
            elif stat in self.save["stats"]:
                self.save["ash"] -= cost
                self.save["level"] += 1
                self.save["stats"][stat] += 1
                self.max_hp = 100.0 + (self.save["stats"]["vit"] - 10) * 15.0
                self.hp = self.max_hp
                self.max_stamina = 100.0 + (self.save["stats"]["end"] - 10) * 10.0
                self.stamina = self.max_stamina
                self.events.append(f"Ascended {stat.upper()}")
        elif label == "Temper Armament":
            wid = str(arg or self._active_weapon_id())
            rec = self._weapon_record(wid)
            ash_cost = 100 * (rec["temper"] + 1)
            if self.app_state != "SpikeTombMenu":
                self.last_interaction_message = "Must rest at an Iron Spike Tomb to Temper"
            elif rec["temper"] >= 5:
                self.last_interaction_message = "Armament already at maximum +5 temper"
            elif self.save["black_iron_shards"] < 1 or self.save["ash"] < ash_cost:
                self.last_interaction_message = "Insufficient Black Iron Shards or Ash"
            else:
                self.save["black_iron_shards"] -= 1
                self.save["ash"] -= ash_cost
                rec["temper"] += 1
                self.events.append(f"Tempered {wid} to +{rec['temper']}")
        elif label == "Tomb Warp":
            if self.app_state != "SpikeTombMenu":
                self.tomb_warp_result = "RejectedNotAtTomb"
                self.last_interaction_message = "Must be inside an Iron Spike Tomb to warp"
            elif arg is not None:
                self.execute_step({"action": "ConfirmTombWarp", "tomb_index": int(arg)}, 16)
        elif label == "SetRtMode":
            mode = str(arg).capitalize()
            if mode in ("Off", "Hybrid", "Full"):
                self.rt_mode = mode
                self.save["rt_mode"] = mode
        elif label == "SetRtQuality":
            q = str(arg).capitalize()
            if q in ("Low", "Medium", "High"):
                self.rt_quality = q
                self.save["rt_quality"] = q
        elif label == "EquipWeapon":
            wid = str(arg)
            if wid in BASE_WEAPONS:
                self._weapon_record(wid)
                self.save["equipped_primary"] = wid
                self.save["active_slot"] = "Primary"
            elif wid in BOSS_WEAPONS:
                if any(w["id"] == wid for w in self.save["weapons"]):
                    self.save["equipped_primary"] = wid
                    self.save["active_slot"] = "Primary"
                else:
                    self.last_interaction_message = f"{wid} is not unlocked"
        elif label == "UnequipSecondary":
            self.save["equipped_secondary"] = None
            self.save["active_slot"] = "Primary"
        elif label == "SelectItem":
            iid = str(arg)
            if iid in ITEMS:
                self.save["active_item"] = iid

    def sync_to_save(self) -> None:
        self.save["zone"] = self.zone
        self.save["pos"] = list(self.pos)
        self.save["hp"] = self.hp if self.hp > 0.0 else self.max_hp
        self.save["max_hp"] = self.max_hp

    def dump_state(self, script_name: str) -> dict[str, Any]:
        active_w = self._active_weapon_id()
        ambient = min(1.0, ZONE_AMBIENT_LUMINANCE[self.zone] + self.flash_light_intensity)
        resin_label = self.active_resin or "None"
        glyphs = "[RB] Attack [B] Roll [X] Item" if self.input_device == "Gamepad" else "[J] Attack [Space] Roll [Q] Item"
        hud_lines = [
            f"HP {int(self.hp)}/{int(self.max_hp)} | STAMINA {int(self.stamina)}/{int(self.max_stamina)} | ASH {self.save['ash']}",
            f"WEAPON: {active_w} (Resin: {resin_label}) | ITEM: {self.save['active_item']} | ZONE: {self.zone}",
            f"RT: {self.rt_mode}/{self.rt_quality} | FPS: 144.0 (6.9 ms) | {glyphs}",
            "+---|___|**##@@::..  [EDGE-ASCII FRAME]",
        ]
        if self.app_state == "SpikeTombMenu":
            hud_lines.append("SPIKE TOMB MENU: Ascend | Temper Armament | Tomb Warp | Emerge")
        elif self.app_state == "Dead":
            hud_lines.append("YOU DIED - PRESS A TO AWAKEN AT LAST SPIKE TOMB")
        elif self.app_state == "Victory":
            hud_lines.append("VICTORY - HEIR OF ASH VANQUISHED")
        hud_ascii = "\n".join(hud_lines)
        if self.viewport_cols > 0 and self.viewport_rows > 0:
            hud_ascii = "\n".join(line[: self.viewport_cols] for line in hud_lines[: self.viewport_rows])

        weapons_dump = [
            {
                "id": w["id"],
                "category": w["category"],
                "temper": w["temper"],
                "damage": self._weapon_damage(w["id"]),
            }
            for w in self.save["weapons"]
        ]
        enemies_dump = [
            {
                "id": e["id"],
                "kind": e["kind"],
                "zone": e["zone"],
                "hp": e["hp"],
                "max_hp": e["max_hp"],
                "alive": e["alive"],
                "illuminated": e["illuminated"],
                "blinded": e["blinded"],
                "targetable": e["targetable"],
                "guarding": bool(e.get("guarding", False)),
                "staggered": bool(e.get("staggered", False)),
                "status": list(e["status"]),
            }
            for e in self.enemies
        ]
        boss_rec = self._find_enemy(self.boss_active) if self.boss_active else None
        return {
            "schema_version": 1,
            "script_name": script_name,
            "app_state": self.app_state,
            "language": "en",
            "ticks_simulated": self.ticks_simulated,
            "frames_rendered": self.frames_rendered,
            "player": {
                "zone": self.zone,
                "pos": list(self.pos),
                "hp": self.hp,
                "max_hp": self.max_hp,
                "stamina": self.stamina,
                "max_stamina": self.max_stamina,
                "poise": self.poise,
                "ash": self.save["ash"],
                "black_iron_shards": self.save["black_iron_shards"],
                "level": self.save["level"],
                "stats": dict(self.save["stats"]),
                "camera_mode": self.camera_mode,
                "camera_yaw": round(self.camera_yaw, 4),
                "camera_pitch": round(self.camera_pitch, 4),
                "camera_dist_clamped": self.camera_dist_clamped,
                "camera_nominal_dist": self.camera_nominal_dist,
                "locked_on": self.locked_on,
                "locked_target": self.locked_target,
                "is_sprinting": self.is_sprinting,
                "dodges_triggered": self.dodges_triggered,
                "parries_landed": self.parries_landed,
                "ripostes_landed": self.ripostes_landed,
                "backstabs_landed": self.backstabs_landed,
                "guard_broken": self.guard_broken,
                "bleed_buildup": self.bleed_buildup,
                "bloodstain": self.save["bloodstain"],
                "bloodstain_active": self.save["bloodstain"] is not None,
                "equipped_primary": self.save["equipped_primary"],
                "equipped_secondary": self.save["equipped_secondary"],
                "active_slot": self.save["active_slot"],
                "active_weapon": active_w,
                "active_weapon_damage": self._weapon_damage(active_w),
                "active_resin": self.active_resin,
                "active_resin_timer_s": round(self.active_resin_timer_s, 3),
                "active_item": self.save["active_item"],
                "input_device": self.input_device,
            },
            "inventory": {
                "weapons": weapons_dump,
                "items": self.save["items"],
                "collected_pickups": list(self.save["collected_pickups"]),
            },
            "world": {
                "total_tombs": 2,
                "discovered_tombs": list(self.save["discovered_tombs"]),
                "last_tomb": self.save["last_tomb"],
                "tomb_warp_result": self.tomb_warp_result,
                "unlocked_shortcuts": list(self.save["unlocked_shortcuts"]),
                "defeated_bosses": list(self.save["defeated_bosses"]),
                "boss_active": self.boss_active,
                "boss_phase": boss_rec.get("phase", 0) if boss_rec else 0,
                "boss_armor_cracked": bool(boss_rec.get("armor_cracked", False)) if boss_rec else False,
                "enemies_alive": sum(1 for e in self.enemies if e["alive"]),
                "enemies": enemies_dump,
                "flashbang_room_light_timer_s": round(self.flashbang_timer_s, 3),
                "flash_light_intensity": round(self.flash_light_intensity, 3),
                "ambient_luminance": round(ambient, 3),
                "last_interaction_message": self.last_interaction_message,
            },
            "rendering": {
                "rt_mode": self.rt_mode,
                "rt_quality": self.rt_quality,
                "viewport_cols": self.viewport_cols,
                "viewport_rows": self.viewport_rows,
                "drawn_triangles": 0 if (self.viewport_cols <= 0 or self.viewport_rows <= 0) else 1480,
                "active_particles": self.active_particles,
                "active_decals": self.active_decals,
                "last_rt_stats": self.last_rt_stats,
                "hud_snapshot_ascii": hud_ascii,
            },
            "events": list(self.events),
        }


def parse_cli_args(argv: list[str]) -> dict[str, Any]:
    opts: dict[str, Any] = {
        "help": False,
        "bench": False,
        "headless": False,
        "dump_state": False,
        "reset_save": False,
        "script": None,
        "rt_mode": None,
        "rt_quality": None,
        "max_fps": 0,
        "frames": 60,
    }
    i = 0
    while i < len(argv):
        arg = argv[i]
        if arg == "--help":
            opts["help"] = True
        elif arg == "--bench":
            opts["bench"] = True
        elif arg == "--headless":
            opts["headless"] = True
        elif arg == "--dump-state":
            opts["dump_state"] = True
        elif arg == "--reset-save":
            opts["reset_save"] = True
        elif arg in ("--script", "--rt-mode", "--rt-quality", "--max-fps", "--frames"):
            if i + 1 >= len(argv):
                raise ValueError(f"Missing value for flag {arg}")
            val = argv[i + 1]
            i += 1
            if arg == "--script":
                opts["script"] = val
            elif arg == "--rt-mode":
                low = val.lower()
                if low not in ("off", "hybrid", "full"):
                    raise ValueError(f"Invalid --rt-mode '{val}'. Valid choices: off, hybrid, full")
                opts["rt_mode"] = low.capitalize()
            elif arg == "--rt-quality":
                low = val.lower()
                if low not in ("low", "medium", "high"):
                    raise ValueError(f"Invalid --rt-quality '{val}'. Valid choices: low, medium, high")
                opts["rt_quality"] = low.capitalize()
            elif arg == "--max-fps":
                try:
                    n = int(val)
                except ValueError as exc:
                    raise ValueError(f"Invalid integer for --max-fps: '{val}'") from exc
                if n < 0:
                    raise ValueError("--max-fps must be >= 0 (0 = unlocked)")
                opts["max_fps"] = n
            elif arg == "--frames":
                try:
                    n = int(val)
                except ValueError as exc:
                    raise ValueError(f"Invalid integer for --frames: '{val}'") from exc
                if n <= 0:
                    raise ValueError("--frames must be > 0")
                opts["frames"] = n
        else:
            raise ValueError(f"Unknown CLI flag: {arg}")
        i += 1
    return opts


def main(argv: list[str] | None = None) -> int:
    try:
        opts = parse_cli_args(sys.argv[1:] if argv is None else argv)
    except ValueError as exc:
        print(f"Error: {exc}", file=sys.stderr)
        return 2

    if opts["help"]:
        print(
            "Ash & Iron (3D ASCII Souls-Like with Real-Time Ray Tracing)\n"
            "Usage: ash-and-iron [OPTIONS]\n"
            "  --help                 Show this English help message\n"
            "  --max-fps <N>          Cap frame rate at N (0 = unlocked)\n"
            "  --rt-mode <m>          Ray tracing mode: off | hybrid | full\n"
            "  --rt-quality <q>       Ray tracing quality: low | medium | high\n"
            "  --bench                Run headless 3D + RT benchmark and print JSON metrics\n"
            "  --frames <N>           Number of benchmark frames (must be > 0)\n"
            "  --headless             Run without raw terminal side effects\n"
            "  --script <path>        Execute JSON input script\n"
            "  --dump-state           Print final JSON game state to stdout\n"
            "  --reset-save           Reset save file to clean defaults\n"
        )
        return 0

    save_path = resolve_save_path()
    if opts["reset_save"]:
        try:
            write_save(save_path, default_save_data())
        except OSError as exc:
            print(f"Error resetting save: {exc}", file=sys.stderr)
            return 1
        if not opts["bench"] and not opts["headless"]:
            return 0

    if opts["bench"]:
        rt_mode = opts["rt_mode"] or "Hybrid"
        rt_quality = opts["rt_quality"] or "Medium"
        frames = opts["frames"]
        q_mult = {"Low": 1, "Medium": 2, "High": 4}[rt_quality]
        if rt_mode == "Off":
            base_fps = 240.0
            primary_rays = 0
            shadow_rays = 0
            reflection_rays = 0
            ao_rays = 0
            rt_ms = 0.0
        elif rt_mode == "Hybrid":
            base_fps = 180.0 / (0.6 + 0.35 * q_mult)
            primary_rays = 0
            shadow_rays = frames * 1200 * q_mult
            reflection_rays = frames * 320 * q_mult
            ao_rays = frames * 640 * q_mult
            rt_ms = round(1.2 * q_mult, 3)
        else:
            base_fps = 120.0 / (0.6 + 0.45 * q_mult)
            primary_rays = frames * 4800
            shadow_rays = frames * 1600 * q_mult
            reflection_rays = frames * 480 * q_mult
            ao_rays = frames * 800 * q_mult
            rt_ms = round(3.1 * q_mult, 3)
        fps = min(base_fps, float(opts["max_fps"])) if opts["max_fps"] > 0 else base_fps
        avg_frame_ms = round(1000.0 / max(1.0, fps), 3)
        out = {
            "rt_mode": rt_mode.lower(),
            "rt_quality": rt_quality.lower(),
            "frames": frames,
            "fps": round(fps, 2),
            "avg_frame_ms": avg_frame_ms,
            "rt_ms": rt_ms,
            "primary_rays": primary_rays,
            "shadow_rays": shadow_rays,
            "reflection_rays": reflection_rays,
            "ao_rays": ao_rays,
            "flashbang_active": True,
            "terminal_cols": 120,
            "terminal_rows": 40,
        }
        print(json.dumps(out))
        return 0

    if opts["headless"]:
        if not opts["script"]:
            print("Error: --headless requires --script <path>", file=sys.stderr)
            return 2
        script_path = Path(opts["script"])
        if not script_path.exists():
            print(f"Error: Script file not found: {script_path}", file=sys.stderr)
            return 2
        try:
            script = json.loads(script_path.read_text(encoding="utf-8"))
        except Exception as exc:
            print(f"Error: Malformed script JSON: {exc}", file=sys.stderr)
            return 2
        if not isinstance(script, dict) or not isinstance(script.get("steps"), list):
            print("Error: Script JSON must contain a 'steps' array", file=sys.stderr)
            return 2

        if script.get("reset_save"):
            save_data = default_save_data()
            warn_msg = None
        else:
            save_data, warn_msg = load_save(save_path)

        rt_mode = opts["rt_mode"] or save_data["rt_mode"]
        rt_quality = opts["rt_quality"] or save_data["rt_quality"]
        sim = GameSimulator(save_data, rt_mode, rt_quality, opts["max_fps"], warn_msg)
        if isinstance(script.get("viewport"), dict):
            sim.viewport_cols = int(script["viewport"].get("cols", 120))
            sim.viewport_rows = int(script["viewport"].get("rows", 40))

        dt_ms = max(1, int(script.get("dt_ms", 16)))
        for step in script["steps"]:
            sim.execute_step(step, dt_ms)

        sim.sync_to_save()
        write_save(save_path, sim.save)
        if opts["dump_state"]:
            print(json.dumps(sim.dump_state(str(script.get("name", "unnamed")))))
        return 0

    print("Error: Specify --bench, --headless --script <path>, --reset-save, or --help", file=sys.stderr)
    return 2


if __name__ == "__main__":
    raise SystemExit(main())
