"""Test harness, binary resolution, isolated save sessions, and subprocess helpers."""

from __future__ import annotations

import json
import os
import subprocess
import tempfile
import unittest
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from contracts import validate_bench_json, validate_dump_state, validate_script_json

PROJECT_ROOT = Path(r"x:\programmation\ash-and-iron")
DEFAULT_BIN_PATH = PROJECT_ROOT / "target" / "release" / "ash-and-iron.exe"
SCRIPTS_DIR = Path(__file__).resolve().parent / "scripts"

# Global override set by run_e2e.py (--bin or --self-test); otherwise uses ASH_AND_IRON_BIN / default.
_CLI_BIN_OVERRIDE: str | None = None
_DEFAULT_TIMEOUT_S: float = 30.0


def set_cli_bin_override(bin_path: str | None) -> None:
    global _CLI_BIN_OVERRIDE
    _CLI_BIN_OVERRIDE = bin_path


def set_default_timeout(timeout_s: float) -> None:
    global _DEFAULT_TIMEOUT_S
    _DEFAULT_TIMEOUT_S = float(timeout_s)


def resolve_binary_path() -> Path:
    """Resolve target binary strictly in order: --bin > ASH_AND_IRON_BIN > default release exe."""
    if _CLI_BIN_OVERRIDE:
        return Path(_CLI_BIN_OVERRIDE)
    env_bin = os.environ.get("ASH_AND_IRON_BIN", "").strip()
    if env_bin:
        return Path(env_bin)
    return DEFAULT_BIN_PATH


@dataclass
class RunResult:
    returncode: int
    stdout: str
    stderr: str
    args: list[str]

    def json_stdout(self) -> dict[str, Any]:
        return json.loads(self.stdout)


class IsolatedSession:
    """Isolated temporary directory per test/multi-process session with automatic cleanup."""

    def __init__(self, bin_path: Path | None = None, timeout_s: float | None = None) -> None:
        self._tmpdir = tempfile.TemporaryDirectory(prefix="ash_iron_e2e_")
        self.root = Path(self._tmpdir.name)
        self.save_path = self.root / "save.json"
        self.bin_path = bin_path or resolve_binary_path()
        self.timeout_s = timeout_s if timeout_s is not None else _DEFAULT_TIMEOUT_S
        self._script_seq = 0

    def close(self) -> None:
        self._tmpdir.cleanup()

    def __enter__(self) -> "IsolatedSession":
        return self

    def __exit__(self, exc_type: Any, exc_val: Any, exc_tb: Any) -> None:
        self.close()

    def _env(self) -> dict[str, str]:
        env = os.environ.copy()
        env["ASH_AND_IRON_SAVE"] = str(self.save_path)
        return env

    def run_cli(self, args: list[str], timeout_s: float | None = None) -> RunResult:
        cmd = [str(self.bin_path), *args]
        proc = subprocess.run(
            cmd,
            cwd=str(self.root),
            env=self._env(),
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            timeout=timeout_s if timeout_s is not None else self.timeout_s,
        )
        return RunResult(
            returncode=proc.returncode,
            stdout=proc.stdout,
            stderr=proc.stderr,
            args=cmd,
        )

    def reset_save(self) -> RunResult:
        return self.run_cli(["--reset-save"])

    def run_bench(
        self,
        rt_mode: str = "hybrid",
        rt_quality: str = "medium",
        frames: int = 15,
        max_fps: int | None = None,
        extra_args: list[str] | None = None,
    ) -> tuple[RunResult, dict[str, Any]]:
        args = ["--bench", "--rt-mode", rt_mode, "--rt-quality", rt_quality, "--frames", str(frames)]
        if max_fps is not None:
            args.extend(["--max-fps", str(max_fps)])
        if extra_args:
            args.extend(extra_args)
        res = self.run_cli(args)
        if res.returncode != 0:
            raise AssertionError(
                f"--bench failed (rc={res.returncode}): args={args}\nstdout={res.stdout}\nstderr={res.stderr}"
            )
        data = res.json_stdout()
        validate_bench_json(data)
        return res, data

    def write_script(
        self,
        name: str,
        steps: list[dict[str, Any]],
        *,
        dt_ms: int = 16,
        reset_save: bool = False,
        viewport: dict[str, int] | None = None,
    ) -> Path:
        self._script_seq += 1
        payload: dict[str, Any] = {
            "schema_version": 1,
            "name": name,
            "dt_ms": dt_ms,
            "reset_save": reset_save,
            "steps": steps,
        }
        if viewport is not None:
            payload["viewport"] = viewport
        validate_script_json(payload)
        path = self.root / f"script_{self._script_seq:03d}_{name}.json"
        path.write_text(json.dumps(payload, indent=2), encoding="utf-8")
        return path

    def run_script_file(
        self,
        script_path: Path | str,
        *,
        extra_args: list[str] | None = None,
        validate_output: bool = True,
    ) -> tuple[RunResult, dict[str, Any]]:
        args = ["--headless", "--script", str(script_path), "--dump-state"]
        if extra_args:
            args.extend(extra_args)
        res = self.run_cli(args)
        if res.returncode != 0:
            raise AssertionError(
                f"Headless script failed (rc={res.returncode}): {script_path}\n"
                f"stdout={res.stdout}\nstderr={res.stderr}"
            )
        if "\x1b[?1049h" in res.stdout or "\x1b[?1049l" in res.stdout:
            raise AssertionError("Headless mode leaked ANSI alternate-screen escape sequence to stdout")
        data = res.json_stdout()
        if validate_output:
            validate_dump_state(data)
        return res, data

    def run_steps(
        self,
        name: str,
        steps: list[dict[str, Any]],
        *,
        dt_ms: int = 16,
        reset_save: bool = False,
        viewport: dict[str, int] | None = None,
        extra_args: list[str] | None = None,
    ) -> dict[str, Any]:
        script_path = self.write_script(
            name, steps, dt_ms=dt_ms, reset_save=reset_save, viewport=viewport
        )
        _, state = self.run_script_file(script_path, extra_args=extra_args)
        return state


class AshAndIronTestCase(unittest.TestCase):
    """Base TestCase providing an isolated per-test session with guaranteed cleanup."""

    session: IsolatedSession

    def setUp(self) -> None:
        self.session = IsolatedSession()
        self.addCleanup(self.session.close)
