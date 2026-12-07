#!/usr/bin/env python3
"""Unit tests for .github/scripts/check_rubric_guard.py."""

import unittest

import check_rubric_guard as guard


class RubricGuardTests(unittest.TestCase):
    def test_feature_only_pr_passes(self) -> None:
        ok, _ = guard.evaluate_changed_files(
            ["crates/izumi-cli/src/main.rs", "README.md"]
        )
        self.assertTrue(ok)

    def test_dedicated_rubric_pr_with_docs_passes(self) -> None:
        ok, _ = guard.evaluate_changed_files(
            [
                "crates/izumi-gate/rubrics/japanese_lesson_v2.toml",
                "crates/izumi-gate/rubrics/anchors/japanese_lesson_v2/a1.webp",
                "README.md",
                "docs/QUALITY.md",
            ]
        )
        self.assertTrue(ok)

    def test_mixed_feature_and_rubric_pr_blocked_without_label(self) -> None:
        ok, msg = guard.evaluate_changed_files(
            [
                "crates/izumi-pipeline/src/orchestrator.rs",
                "crates/izumi-gate/rubrics/japanese_lesson_v1.toml",
                "README.md",
            ]
        )
        self.assertFalse(ok)
        self.assertIn("BLOCKED", msg)

    def test_mixed_pr_passes_with_rubric_approved_label(self) -> None:
        ok, _ = guard.evaluate_changed_files(
            [
                "crates/izumi-pipeline/src/orchestrator.rs",
                "crates/izumi-gate/rubrics/japanese_lesson_v1.toml",
            ],
            pr_labels=["rubric-approved"],
        )
        self.assertTrue(ok)

    def test_golden_lessons_mixed_with_code_blocked(self) -> None:
        ok, _ = guard.evaluate_changed_files(
            [
                "tests/golden_lessons/biz-mail-ch4-2.json",
                "crates/izumi-gate/src/scorecard.rs",
            ]
        )
        self.assertFalse(ok)

    def test_ci_script_mixed_with_rubric_blocked_anti_bypass(self) -> None:
        ok, _ = guard.evaluate_changed_files(
            [
                ".github/scripts/check_rubric_guard.py",
                "crates/izumi-gate/rubrics/japanese_lesson_v1.toml",
            ]
        )
        self.assertFalse(ok)


if __name__ == "__main__":
    unittest.main()
