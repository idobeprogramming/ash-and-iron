"""Suite registry and Tier 1-4 / Feature F1-F15 metadata & coverage verification."""

from __future__ import annotations

import unittest
from collections import Counter

from contracts import FEATURES
from suites import (
    tier1_cli_engine,
    tier1_combat_ui,
    tier1_rpg_world,
    tier2_negative_boundary,
    tier3_pairwise,
    tier4_workload,
)

SUITE_MODULES = (
    tier1_cli_engine,
    tier1_rpg_world,
    tier1_combat_ui,
    tier2_negative_boundary,
    tier3_pairwise,
    tier4_workload,
)


def _iter_test_cases(loader: unittest.TestLoader) -> list[unittest.TestCase]:
    cases: list[unittest.TestCase] = []
    for mod in SUITE_MODULES:
        mod_suite = loader.loadTestsFromModule(mod)
        for cls_suite in mod_suite:
            for tc in cls_suite:
                cases.append(tc)
    return cases


def collect_filtered_suite(
    tier: int | None = None,
    feature: str | None = None,
) -> tuple[unittest.TestSuite, dict[str, object]]:
    """Build a unittest.TestSuite filtered by tier/feature and return full registry metadata."""
    loader = unittest.TestLoader()
    all_cases = _iter_test_cases(loader)

    tier_counts: Counter[int] = Counter()
    t1_feature_counts: Counter[str] = Counter()
    t2_feature_counts: Counter[str] = Counter()

    filtered = unittest.TestSuite()
    for tc in all_cases:
        tc_tier = getattr(tc, "tier", None)
        tc_feature = getattr(tc, "feature", None)
        method_features_map = getattr(tc, "method_features", None)
        if isinstance(method_features_map, dict):
            tc_features = method_features_map.get(tc._testMethodName, ())
        else:
            tc_features = getattr(tc, "features", ())
        if tc_tier is not None:
            tier_counts[tc_tier] += 1
            if tc_tier == 1 and tc_feature:
                t1_feature_counts[tc_feature] += 1
            elif tc_tier == 2 and tc_feature:
                t2_feature_counts[tc_feature] += 1

        if tier is not None and tc_tier != tier:
            continue
        if feature is not None:
            f_norm = feature.upper()
            if tc_feature != f_norm and f_norm not in tc_features:
                continue
        filtered.addTest(tc)

    meta: dict[str, object] = {
        "total_registered": len(all_cases),
        "tier_counts": {t: tier_counts[t] for t in (1, 2, 3, 4)},
        "tier1_by_feature": {f: t1_feature_counts[f] for f in FEATURES},
        "tier2_by_feature": {f: t2_feature_counts[f] for f in FEATURES},
        "selected_count": filtered.countTestCases(),
    }
    return filtered, meta


def validate_coverage_matrix(meta: dict[str, object]) -> None:
    """Assert exact Tier 1-4 counts and >= 5 per F1-F15 in Tier 1 & Tier 2."""
    tc = meta["tier_counts"]
    t1_f = meta["tier1_by_feature"]
    t2_f = meta["tier2_by_feature"]
    assert isinstance(tc, dict) and isinstance(t1_f, dict) and isinstance(t2_f, dict)

    if tc[1] != 82:
        raise AssertionError(f"Expected 82 Tier 1 tests, got {tc[1]}")
    if tc[2] != 77:
        raise AssertionError(f"Expected 77 Tier 2 tests, got {tc[2]}")
    if tc[3] != 20:
        raise AssertionError(f"Expected 20 Tier 3 tests, got {tc[3]}")
    if tc[4] != 7:
        raise AssertionError(f"Expected 7 Tier 4 tests, got {tc[4]}")
    if meta["total_registered"] != 186:
        raise AssertionError(f"Expected 186 total tests, got {meta['total_registered']}")

    for feat in FEATURES:
        if t1_f[feat] < 5:
            raise AssertionError(f"Tier 1 coverage for {feat} < 5: {t1_f[feat]}")
        if t2_f[feat] < 5:
            raise AssertionError(f"Tier 2 coverage for {feat} < 5: {t2_f[feat]}")
