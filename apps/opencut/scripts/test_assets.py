"""Nothing half-wired: run by `.githooks/pre-commit` and GitHub Actions. Stdlib only.

1. Every component in `apps/intro/src/styles/*/{effects,transitions,scenes}.tsx` is either imported by code
   outside `styles/` or listed (with a reason) in `apps/intro/src/styles/chua-dung.json`.
2. Director documents may name a listed (unusable) component only on a line saying "chưa dùng được".
3. Every overlay kind is declared in all places and actually drawn.
"""
from __future__ import annotations

import json
from pathlib import Path
import re
import sys
import unittest

REPO = Path(__file__).resolve().parent.parent
if str(REPO) not in sys.path:
    sys.path.insert(0, str(REPO))

from scripts.vislib.guardrails import OVERLAY_KINDS  # noqa: E402
from scripts.vislib.presets import OVERLAY  # noqa: E402

SRC = REPO / "apps/intro/src"
STYLES = SRC / "styles"
UNUSED = STYLES / "chua-dung.json"
DIRECTOR_DOCS = (REPO / "pipeline/templates/y-tuong.md", REPO.parent.parent / "docs/KICH-BAN-Y-TUONG-VIDEO.md")
MARK = "chưa dùng được"
# Folders cloned before 2026-11-27, still waiting to be wired. Experiments now live in workspace/style_clones/.
OLD_STYLES = {"atri_pv", "genshin_citlali", "genshin_teyvat_style", "genshin_vodyanitsa"}


def read(path: Path) -> str:
    return path.read_text(encoding="utf-8")


def components() -> set[str]:
    found: set[str] = set()
    for name in ("effects", "transitions", "scenes"):
        for path in STYLES.glob(f"*/{name}.tsx"):
            found |= set(re.findall(r"^export (?:const|function) ([A-Z][a-z]\w*)", read(path), re.M))
    return found


def imported_outside_styles() -> set[str]:
    used: set[str] = set()
    for path in SRC.rglob("*.ts*"):
        if STYLES in path.parents or ".test." in path.name:
            continue
        for names in re.findall(r"import\s*\{([^}]*)\}\s*from\s*[\"'][^\"']*styles/[^\"']*[\"']", read(path)):
            used |= {n.strip().split(" as ")[0] for n in names.split(",") if n.strip()}
    return used


class AssetsAreWired(unittest.TestCase):
    def test_every_style_component_is_used_or_listed_as_unused(self):
        listed = json.loads(read(UNUSED))
        exported, used = components(), imported_outside_styles()
        self.assertEqual(sorted(exported - used - set(listed)), [],
                         f"component mới chưa đấu nối: nối vào lesson + vislib + CATALOG.md, hoặc ghi lý do vào {UNUSED.name}")
        self.assertEqual(sorted(set(listed) & used), [], f"đã đấu nối rồi: xoá khỏi {UNUSED.name}")
        self.assertEqual(sorted(set(listed) - exported), [], f"không còn tồn tại: xoá khỏi {UNUSED.name}")
        self.assertEqual([k for k, why in listed.items() if not str(why).strip()], [], "thiếu lý do")

    def test_a_new_style_folder_is_wired_when_it_arrives(self):
        used = imported_outside_styles()
        idle = [d.name for d in STYLES.iterdir() if d.is_dir() and d.name not in OLD_STYLES
                and not any(re.search(rf"export (?:const|function) {n}\b", read(f)) for f in d.glob("*.tsx") for n in used)]
        self.assertEqual(idle, [], "style mới chưa được lesson gọi: để thử nghiệm trong workspace/style_clones/")

    def test_director_docs_do_not_offer_unusable_components(self):
        listed = json.loads(read(UNUSED))
        bad = [f"{doc.name}:{i}: {name}"
               for doc in DIRECTOR_DOCS
               for i, line in enumerate(read(doc).splitlines(), 1) if MARK not in line
               for name in listed if re.search(rf"\b{name}\b", line)]
        self.assertEqual(bad, [], f"tài liệu director nhắc thứ không dùng được mà không ghi \"{MARK}\"")

    def test_every_overlay_is_declared_everywhere_and_drawn(self):
        def quoted(path: Path, pattern: str) -> set[str]:
            return set(re.findall(r'"(\w+)"', re.search(pattern, read(path), re.S).group(1)))

        kinds = set(OVERLAY_KINDS)
        lesson = SRC / "lesson"
        self.assertEqual(quoted(lesson / "validate.ts", r"const OVERLAY_KINDS = \[(.*?)\];"), kinds, "validate.ts")
        self.assertEqual(quoted(lesson / "types.ts", r"export type OverlaySpec = \{\s*kind:(.*?);"), kinds, "types.ts")
        drawn = set(re.findall(r'overlay\.kind === "(\w+)"', read(lesson / "scenes.tsx")))
        self.assertEqual(sorted(kinds - drawn), [], "scenes.tsx không vẽ")
        catalog = read(REPO / "scripts/vislib/CATALOG.md")
        self.assertEqual(sorted(k for k in kinds if k not in catalog and f"OVERLAY.{k.upper()}" not in catalog), [],
                         "CATALOG.md thiếu")
        preset_kinds = {v["kind"] for k, v in vars(OVERLAY).items() if k.isupper()}
        self.assertEqual(sorted(preset_kinds - kinds), [], "presets.OVERLAY có kind lạ")


    def test_phase0_no_frozen_imeji_fallbacks_and_unified_skill_intact(self):
        legacy_pat = re.compile(r"D:\\+AI\\+IMEJI", re.I)
        for rel in (
            "promo/upscale.py",
            "scripts/imeji_v2.py",
            "scripts/opencut_ptc.py",
            "scripts/vislib/guardrails.py",
        ):
            self.assertIsNone(
                legacy_pat.search(read(REPO / rel)),
                f"{rel} vẫn còn tham chiếu cứng tới đường dẫn đóng băng D:\\AI\\IMEJI",
            )
        skill_root = REPO / ".claude/skills/soan-bai-video"
        for expected in (
            "SKILL.md",
            "references/tach-vai-video.md",
            "references/clone-style.md",
            "references/blueprint_schema.json",
            "scripts/fetch_and_extract.py",
        ):
            self.assertTrue((skill_root / expected).is_file(), f"Thiếu tệp skill hợp nhất: {expected}")


if __name__ == "__main__":
    unittest.main()
