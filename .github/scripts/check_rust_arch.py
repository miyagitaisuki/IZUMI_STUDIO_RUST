#!/usr/bin/env python3
"""Rust workspace architecture layer checker (Chặng 0 · Mục 0.7).

Reads `cargo metadata --no-deps --format-version 1` (or an explicit JSON file
for offline testing) and enforces strict crate layering rules + cycle checks:
  - Leaf crates (izumi-gate, izumi-db, izumi-media) must not depend on
    orchestration/service crates (izumi-hub, izumi-pipeline, izumi-cli, ...).
  - izumi-hub and izumi-sync must not depend on izumi-pipeline or izumi-cli.
  - izumi-pipeline must not depend on izumi-cli.
  - No circular workspace dependencies.

Zero external dependencies (Python 3.10+ stdlib).
"""

from __future__ import annotations

import argparse
import json
import subprocess
import sys
from pathlib import Path
from typing import Any

# Allowed internal workspace dependencies per crate.
# Any internal workspace dependency NOT in this set is flagged as an architecture violation.
ALLOWED_INTERNAL_DEPS: dict[str, set[str]] = {
    "izumi-gate": set(),
    "izumi-db": set(),
    "izumi-media": set(),
    "izumi-sync": set(),
    "izumi-vislib": set(),
    "izumi-hub": {"izumi-db"},
    "izumi-mcp": {"izumi-db", "izumi-gate", "izumi-hub", "izumi-media"},
    # opencut-render chỉ là phụ thuộc tùy chọn (feature native-render, Mục 5.2).
    "izumi-pipeline": {"izumi-db", "izumi-gate", "izumi-hub", "izumi-media", "izumi-sync", "izumi-vislib", "opencut-render"},
    "izumi-cli": {
        "izumi-db",
        "izumi-gate",
        "izumi-hub",
        "izumi-mcp",
        "izumi-media",
        "izumi-pipeline",
        "izumi-sync",
        "izumi-vislib",
    },
    # OpenCut (Chặng 5 · 5.1): media/project là lá; render dùng media + project; CLI được dùng cả ba.
    # Không crate opencut-* nào được phụ thuộc izumi-* (tập cho phép không chứa izumi-*).
    "opencut-media": set(),
    "opencut-project": set(),
    "opencut-render": {"opencut-media", "opencut-project"},
    "opencut-cli": {"opencut-media", "opencut-project", "opencut-render"},
}


def load_cargo_metadata(manifest_path: Path | None = None) -> dict[str, Any]:
    """Invoke `cargo metadata --no-deps --format-version 1` and return parsed JSON."""
    cmd = ["cargo", "metadata", "--no-deps", "--format-version", "1"]
    if manifest_path is not None:
        cmd.extend(["--manifest-path", str(manifest_path)])
    res = subprocess.run(
        cmd,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        stdin=subprocess.DEVNULL,
        check=False,
    )
    if res.returncode != 0:
        err = res.stderr.decode("utf-8", errors="replace").strip()
        raise RuntimeError(f"cargo metadata failed (exit {res.returncode}): {err}")
    return json.loads(res.stdout.decode("utf-8"))


def extract_workspace_graph(metadata: dict[str, Any]) -> dict[str, set[str]]:
    """Build adjacency map of internal workspace crate dependencies (normal & build)."""
    packages = metadata.get("packages") or []
    workspace_names = {pkg["name"] for pkg in packages if "name" in pkg}
    graph: dict[str, set[str]] = {}

    for pkg in packages:
        name = pkg.get("name")
        if not name:
            continue
        deps: set[str] = set()
        for dep in pkg.get("dependencies") or []:
            dep_name = dep.get("name")
            dep_kind = dep.get("kind")  # None = normal, "build", "dev"
            if dep_name in workspace_names and dep_kind != "dev":
                deps.add(dep_name)
        graph[name] = deps
    return graph


def find_cycles(graph: dict[str, set[str]]) -> list[list[str]]:
    """Detect directed cycles in the workspace dependency graph."""
    visited: set[str] = set()
    in_stack: set[str] = set()
    stack: list[str] = []
    cycles: list[list[str]] = []

    def dfs(node: str) -> None:
        visited.add(node)
        in_stack.add(node)
        stack.append(node)
        for nxt in sorted(graph.get(node, set())):
            if nxt not in visited:
                dfs(nxt)
            elif nxt in in_stack:
                idx = stack.index(nxt)
                cycles.append(stack[idx:] + [nxt])
        stack.pop()
        in_stack.remove(node)

    for node in sorted(graph):
        if node not in visited:
            dfs(node)
    return cycles


def check_architecture(
    metadata: dict[str, Any],
    allowed_map: dict[str, set[str]] = ALLOWED_INTERNAL_DEPS,
) -> list[str]:
    """Validate crate dependency rules and return a list of violation messages."""
    graph = extract_workspace_graph(metadata)
    violations: list[str] = []

    for crate, deps in sorted(graph.items()):
        if crate not in allowed_map:
            # New crate not yet registered in architecture rules -> warn/fail explicitly
            violations.append(
                f"UNREGISTERED_CRATE: '{crate}' is not listed in ALLOWED_INTERNAL_DEPS. "
                "Register its allowed layer dependencies in .github/scripts/check_rust_arch.py."
            )
            continue
        allowed = allowed_map[crate]
        forbidden = sorted(deps - allowed)
        for dep in forbidden:
            violations.append(
                f"LAYER_VIOLATION: '{crate}' must NOT depend on '{dep}' "
                f"(allowed internal deps: {sorted(allowed) or 'none'})."
            )

    for cycle in find_cycles(graph):
        violations.append(f"CYCLE_DETECTED: {' -> '.join(cycle)}")

    return violations


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Enforce Rust workspace crate layering rules via cargo metadata."
    )
    parser.add_argument(
        "--metadata-json",
        type=Path,
        default=None,
        help="Read cargo metadata from a JSON file instead of invoking cargo",
    )
    parser.add_argument(
        "--manifest-path",
        type=Path,
        default=None,
        help="Optional path to workspace Cargo.toml",
    )
    args = parser.parse_args(argv)

    try:
        if args.metadata_json is not None:
            metadata = json.loads(args.metadata_json.read_text(encoding="utf-8-sig"))
        else:
            metadata = load_cargo_metadata(manifest_path=args.manifest_path)
    except (OSError, json.JSONDecodeError, RuntimeError) as exc:
        print(f"[check_rust_arch] ERROR: {exc}", file=sys.stderr)
        return 2

    violations = check_architecture(metadata)
    if violations:
        for v in violations:
            print(f"::error::{v}")
        print(f"Architecture check FAILED ({len(violations)} violation(s)).", file=sys.stderr)
        return 1

    graph = extract_workspace_graph(metadata)
    print(f"Architecture check PASSED ({len(graph)} workspace crate(s) verified).")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
