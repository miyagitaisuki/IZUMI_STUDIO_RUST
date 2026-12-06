#!/usr/bin/env python3
"""Unit tests for .github/scripts/check_rust_arch.py."""

from __future__ import annotations

import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import check_rust_arch as cra  # noqa: E402


def _make_metadata(edges: dict[str, list[tuple[str, str | None]]]) -> dict:
    return {
        "packages": [
            {
                "name": name,
                "dependencies": [{"name": dep, "kind": kind} for dep, kind in deps],
            }
            for name, deps in edges.items()
        ]
    }


class TestCheckRustArch(unittest.TestCase):
    def test_valid_workspace_passes(self) -> None:
        meta = _make_metadata(
            {
                "izumi-gate": [],
                "izumi-db": [],
                "izumi-media": [],
                "izumi-sync": [],
                "izumi-hub": [("izumi-db", None)],
                "izumi-mcp": [("izumi-db", None), ("izumi-gate", None)],
                "izumi-pipeline": [("izumi-gate", None), ("izumi-hub", None), ("izumi-db", None)],
                "izumi-cli": [("izumi-pipeline", None), ("izumi-gate", None)],
            }
        )
        self.assertEqual(cra.check_architecture(meta), [])

    def test_gate_depending_on_hub_is_blocked(self) -> None:
        meta = _make_metadata(
            {
                "izumi-gate": [("izumi-hub", None)],
                "izumi-hub": [],
            }
        )
        violations = cra.check_architecture(meta)
        self.assertEqual(len(violations), 1)
        self.assertIn("LAYER_VIOLATION", violations[0])
        self.assertIn("izumi-gate", violations[0])
        self.assertIn("izumi-hub", violations[0])

    def test_dev_dependency_is_ignored(self) -> None:
        meta = _make_metadata(
            {
                "izumi-gate": [("izumi-hub", "dev")],
                "izumi-hub": [],
            }
        )
        self.assertEqual(cra.check_architecture(meta), [])

    def test_cycle_is_detected(self) -> None:
        meta = _make_metadata(
            {
                "izumi-hub": [("izumi-pipeline", None)],
                "izumi-pipeline": [("izumi-hub", None)],
            }
        )
        violations = cra.check_architecture(meta)
        self.assertTrue(any("CYCLE_DETECTED" in v for v in violations))

    def test_opencut_crates_are_registered_and_may_depend_on_each_other(self) -> None:
        meta = _make_metadata(
            {
                "opencut-media": [],
                "opencut-project": [],
                "opencut-render": [("opencut-media", None), ("opencut-project", None)],
                "opencut-cli": [
                    ("opencut-media", None),
                    ("opencut-project", None),
                    ("opencut-render", None),
                ],
            }
        )
        self.assertEqual(cra.check_architecture(meta), [])

    def test_opencut_crate_depending_on_izumi_is_blocked(self) -> None:
        meta = _make_metadata(
            {
                "opencut-media": [("izumi-db", None)],
                "izumi-db": [],
            }
        )
        violations = cra.check_architecture(meta)
        self.assertEqual(len(violations), 1)
        self.assertIn("LAYER_VIOLATION", violations[0])
        self.assertIn("opencut-media", violations[0])

    def test_unregistered_crate_is_flagged(self) -> None:
        meta = _make_metadata({"opencut-new": []})
        violations = cra.check_architecture(meta)
        self.assertEqual(len(violations), 1)
        self.assertIn("UNREGISTERED_CRATE", violations[0])

    def test_cli_entry_with_json_file(self) -> None:
        meta = _make_metadata({"izumi-gate": [], "izumi-db": []})
        with tempfile.TemporaryDirectory() as tmp:
            p = Path(tmp) / "meta.json"
            p.write_text(json.dumps(meta), encoding="utf-8")
            self.assertEqual(cra.main(["--metadata-json", str(p)]), 0)


if __name__ == "__main__":
    unittest.main()
