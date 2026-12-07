#!/usr/bin/env python3
"""Anti-cheating CI guard for Izumi Quality Engine.

Blocks pull requests that modify protected rubric or golden files
(`crates/izumi-gate/rubrics/`, `tests/golden_lessons/`) alongside feature or
production code, unless the PR explicitly carries the `rubric-approved` label.
Dedicated rubric/docs-only PRs pass without needing the label.
"""

from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
from typing import Iterable

PROTECTED_PREFIXES = (
    "crates/izumi-gate/rubrics/",
    "tests/golden_lessons/",
)

# Files allowed to accompany a dedicated rubric/anchor PR without triggering the mixed-PR block.
COMPANION_EXACT = {
    "README.md",
    "AGENTS.md",
    "CLAUDE.md",
}

COMPANION_PREFIXES = (
    "docs/",
)

APPROVAL_LABEL = "rubric-approved"


def is_protected(path: str) -> bool:
    norm = path.replace("\\", "/").lstrip("./")
    return any(norm.startswith(prefix) for prefix in PROTECTED_PREFIXES)


def is_allowed_companion(path: str) -> bool:
    norm = path.replace("\\", "/").lstrip("./")
    if norm in COMPANION_EXACT:
        return True
    return any(norm.startswith(prefix) for prefix in COMPANION_PREFIXES)


def evaluate_changed_files(
    changed_files: Iterable[str],
    pr_labels: Iterable[str] = (),
) -> tuple[bool, str]:
    """Returns (passed, message) for the given PR changed file list and labels."""
    files = [f.replace("\\", "/").lstrip("./") for f in changed_files if f.strip()]
    protected = [f for f in files if is_protected(f)]
    if not protected:
        return True, "rubric-guard: no protected rubric/golden files modified."

    labels = {lbl.strip().lower() for lbl in pr_labels if lbl.strip()}
    if APPROVAL_LABEL in labels:
        return (
            True,
            f"rubric-guard: protected files modified with '{APPROVAL_LABEL}' label ({len(protected)} file(s)).",
        )

    mixed_code = [f for f in files if not is_protected(f) and not is_allowed_companion(f)]
    if not mixed_code:
        return (
            True,
            f"rubric-guard: dedicated rubric/golden PR ({len(protected)} protected file(s)).",
        )

    msg = (
        "rubric-guard BLOCKED: PR modifies protected rubric/golden files alongside "
        "production/feature code without the 'rubric-approved' label.\n"
        f"  Protected files ({len(protected)}): {', '.join(protected[:5])}\n"
        f"  Feature/code files ({len(mixed_code)}): {', '.join(mixed_code[:5])}\n"
        "Split rubric updates into a dedicated PR or ask the maintainer to add the "
        "'rubric-approved' label."
    )
    return False, msg


def load_pr_labels_from_event(event_path: str | None) -> list[str]:
    if not event_path or not os.path.isfile(event_path):
        return []
    with open(event_path, encoding="utf-8") as fh:
        data = json.load(fh)
    raw = data.get("pull_request", {}).get("labels", [])
    return [item.get("name", "") for item in raw if isinstance(item, dict)]


def git_changed_files(base_ref: str) -> list[str]:
    out = subprocess.check_output(
        ["git", "diff", "--name-only", f"origin/{base_ref}...HEAD"],
        text=True,
    )
    return [line.strip() for line in out.splitlines() if line.strip()]


def main() -> int:
    parser = argparse.ArgumentParser(description="Check Izumi Quality Engine rubric guard.")
    parser.add_argument("--base", default=os.environ.get("BASE", "main"))
    parser.add_argument("--event-path", default=os.environ.get("GITHUB_EVENT_PATH"))
    args = parser.parse_args()

    changed = git_changed_files(args.base)
    labels = load_pr_labels_from_event(args.event_path)
    passed, message = evaluate_changed_files(changed, labels)
    if passed:
        print(message)
        return 0
    print(f"::error::{message}", file=sys.stderr)
    return 1


if __name__ == "__main__":
    raise SystemExit(main())
