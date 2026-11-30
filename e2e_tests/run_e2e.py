#!/usr/bin/env python3
"""Canonical opaque-box E2E test runner for Ash & Iron."""

from __future__ import annotations

import argparse
import json
import os
import sys
import tempfile
import time
import unittest
from pathlib import Path

E2E_DIR = Path(__file__).resolve().parent
if str(E2E_DIR) not in sys.path:
    sys.path.insert(0, str(E2E_DIR))

from contracts import FEATURES, validate_script_json  # noqa: E402
from harness import (  # noqa: E402
    SCRIPTS_DIR,
    resolve_binary_path,
    set_cli_bin_override,
    set_default_timeout,
)
from suites import collect_filtered_suite, validate_coverage_matrix  # noqa: E402


def _validate_script_fixtures() -> int:
    count = 0
    for path in sorted(SCRIPTS_DIR.glob("*.json")):
        data = json.loads(path.read_text(encoding="utf-8"))
        validate_script_json(data)
        count += 1
    return count


def _build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description="Ash & Iron Opaque-Box E2E Test Suite Runner (Tiers 1-4)"
    )
    parser.add_argument(
        "--bin",
        dest="bin_path",
        default=None,
        help="Path to ash-and-iron executable (overrides ASH_AND_IRON_BIN and default release exe)",
    )
    parser.add_argument(
        "--tier",
        type=int,
        choices=(1, 2, 3, 4),
        default=None,
        help="Run only tests from the specified tier (1, 2, 3, or 4)",
    )
    parser.add_argument(
        "--feature",
        choices=FEATURES,
        default=None,
        help="Filter tests by feature area (F1..F15)",
    )
    parser.add_argument(
        "--dry-run",
        action="store_true",
        help="Validate suite registry, Tier 1-4 counts, and JSON script fixtures without spawning binary",
    )
    parser.add_argument(
        "--self-test",
        action="store_true",
        help="Execute the E2E suite against mock_ash_and_iron.py via a temporary .cmd shim",
    )
    parser.add_argument(
        "--timeout",
        type=float,
        default=30.0,
        help="Per-subprocess timeout in seconds (default: 30)",
    )
    parser.add_argument(
        "--json-report",
        default=None,
        help="Optional output path to write a JSON test execution report",
    )
    parser.add_argument(
        "-v",
        "--verbose",
        action="store_true",
        help="Verbose unittest output",
    )
    return parser


def _write_json_report(path_str: str | None, report: dict[str, object]) -> None:
    if not path_str:
        return
    out_path = Path(path_str)
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(json.dumps(report, indent=2), encoding="utf-8")


def main(argv: list[str] | None = None) -> int:
    parser = _build_parser()
    args = parser.parse_args(argv)
    set_default_timeout(args.timeout)

    suite, meta = collect_filtered_suite(tier=args.tier, feature=args.feature)
    validate_coverage_matrix(meta)
    fixtures_ok = _validate_script_fixtures()

    if args.dry_run:
        tc = meta["tier_counts"]
        print(
            f"[DRY-RUN] Ash & Iron E2E Suite verified: "
            f"{meta['total_registered']} tests registered "
            f"(Tier 1: {tc[1]}, Tier 2: {tc[2]}, Tier 3: {tc[3]}, Tier 4: {tc[4]}), "
            f"{fixtures_ok} script fixtures valid, "
            f"{meta['selected_count']} selected."
        )
        _write_json_report(
            args.json_report,
            {"mode": "dry-run", "fixtures_validated": fixtures_ok, **meta},
        )
        return 0

    if args.self_test:
        mock_script = E2E_DIR / "mock_ash_and_iron.py"
        if not mock_script.exists():
            print(f"Error: Mock simulator missing at {mock_script}", file=sys.stderr)
            return 2
        with tempfile.TemporaryDirectory(prefix="ash_iron_selftest_") as shim_dir:
            shim_path = Path(shim_dir) / "ash-and-iron.cmd"
            shim_path.write_text(
                f'@echo off\r\n"{sys.executable}" -B "{mock_script}" %*\r\n',
                encoding="utf-8",
            )
            old_env = os.environ.get("ASH_AND_IRON_BIN")
            os.environ["ASH_AND_IRON_BIN"] = str(shim_path)
            set_cli_bin_override(str(shim_path))
            try:
                return _execute_suite(suite, meta, args, mode="self-test", bin_path=shim_path)
            finally:
                set_cli_bin_override(None)
                if old_env is None:
                    os.environ.pop("ASH_AND_IRON_BIN", None)
                else:
                    os.environ["ASH_AND_IRON_BIN"] = old_env

    set_cli_bin_override(args.bin_path)
    resolved_bin = resolve_binary_path()
    if not resolved_bin.exists():
        print(
            f"Error (fail-closed): Ash & Iron binary not found at '{resolved_bin}'.\n"
            f"Build with `cargo build --release`, pass `--bin <path>`, set `ASH_AND_IRON_BIN`, "
            f"or use `--dry-run` / `--self-test`.",
            file=sys.stderr,
        )
        return 2

    return _execute_suite(suite, meta, args, mode="live", bin_path=resolved_bin)


def _execute_suite(
    suite: unittest.TestSuite,
    meta: dict[str, object],
    args: argparse.Namespace,
    *,
    mode: str,
    bin_path: Path,
) -> int:
    start = time.perf_counter()
    verbosity = 2 if args.verbose else 1
    runner = unittest.TextTestRunner(verbosity=verbosity, stream=sys.stdout)
    result = runner.run(suite)
    elapsed_s = round(time.perf_counter() - start, 3)

    report = {
        "mode": mode,
        "binary": str(bin_path),
        "elapsed_s": elapsed_s,
        "tests_run": result.testsRun,
        "failures": len(result.failures),
        "errors": len(result.errors),
        "skipped": len(result.skipped),
        "passed": result.testsRun - len(result.failures) - len(result.errors),
        "ok": result.wasSuccessful(),
        **meta,
    }
    _write_json_report(args.json_report, report)
    print(
        f"[{mode.upper()}] Ran {result.testsRun} tests in {elapsed_s:.2f}s — "
        f"passed={report['passed']}, failures={report['failures']}, errors={report['errors']}"
    )
    return 0 if result.wasSuccessful() else 1


if __name__ == "__main__":
    raise SystemExit(main())
