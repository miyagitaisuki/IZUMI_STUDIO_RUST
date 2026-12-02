"""CLI entry point for `python -m scripts.vislib` (`init` and `check`)."""
import argparse
import json
import os
import re
import sys

from .guardrails import check_script_lines, validate_visuals
from .presets import OUTFITS, WHO
from .profiles import LEVEL_NAMES, PROFILE_NAMES, PROFILES, build_project_profile, save_project_yaml

_TEMPLATE = '''"""Visuals builder for `{name}` (generated via `python -m scripts.vislib init`)."""
import os
import sys

sys.path.insert(0, os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..")))
from scripts.vislib import *  # noqa: E402, F401, F403

L = Lesson(__file__, outfit={outfit!r}, warn_script=True)

L.intro(
    title={title!r},
    subtitle={subtitle!r},
    text="TODO: Câu hook mở đầu gây tò mò (0-6s).",
    translation="TODO: Bản dịch tiếng Việt cho câu mở đầu.",
    save=True,
)

L.outro(
    title="Hẹn gặp lại!",
    subtitle="Nhớ ôn bài nhé",
    text="今日{{きょう}}の授業{{じゅぎょう}}はこれで終{{お}}わりです。またね。",
    translation="Bài học hôm nay đến đây là hết. Hẹn gặp lại các bạn nhé!",
    save=True,
)

scenes = [
    # L.vn(0, 2, L.default_bg, "explaining.png"),
]

if __name__ == "__main__":
    L.save(scenes, strict=True)
'''


def _parse_script_file(path):
    lines = []
    with open(path, encoding="utf-8") as f:
        for raw in f:
            m = re.match(r"^\[([0-9])\] (.*?) // (.*)$", raw.rstrip("\n"))
            if m:
                lines.append({"who": WHO.get(m.group(1), m.group(1)), "text": m.group(2), "vi": m.group(3)})
    return lines


def cmd_init(args):
    lesson_dir = os.path.join(args.lessons_dir, args.name)
    os.makedirs(lesson_dir, exist_ok=True)
    target = os.path.join(lesson_dir, "make_visuals.py")
    if os.path.exists(target) and not args.force:
        print(f"[vislib] Da ton tai: {target} (dung --force de ghi de)", file=sys.stderr)
        return 1
    profile_name = args.profile
    outfit = args.outfit or PROFILES[profile_name]["default_outfit"]
    subtitle = args.subtitle or f"{args.level} {PROFILES[profile_name]['default_subtitle']}"
    content = _TEMPLATE.format(
        name=args.name,
        outfit=outfit,
        title=args.title or args.name,
        subtitle=subtitle,
    )
    with open(target, "w", encoding="utf-8") as f:
        f.write(content)

    profile_data = build_project_profile(
        args.name,
        profile=profile_name,
        level=args.level,
        style=args.style,
        outfit=outfit,
        title=args.title or args.name,
    )
    yaml_path = save_project_yaml(os.path.join(lesson_dir, "project.yaml"), profile_data)
    print(f"[vislib] Da tao khung bai hoc: {target} (+ {yaml_path})")
    return 0


def cmd_check(args):
    target = args.target
    script_path = None
    visuals_path = None
    if os.path.isdir(target):
        name = os.path.basename(os.path.abspath(target))
        cand_script = os.path.join(target, f"{name}.script.vi.txt")
        vis_name = f"{name}.visuals_9x16.json" if getattr(args, "short", False) else f"{name}.visuals.json"
        cand_vis = os.path.join(target, vis_name)
        if os.path.exists(cand_script):
            script_path = cand_script
        if os.path.exists(cand_vis):
            visuals_path = cand_vis
    elif target.endswith(".txt"):
        script_path = target
    else:
        visuals_path = target

    cue_count = args.cues
    total_errors = 0
    if script_path:
        parsed = _parse_script_file(script_path)
        if cue_count is None:
            cue_count = len(parsed)
        issues = check_script_lines(parsed)
        for _, _, _, _, msg in issues:
            print(f"[script warn] {msg}", file=sys.stderr)
        print(f"[vislib check-script] {script_path}: {len(parsed)} cues, {len(issues)} warning(s)")

    if visuals_path:
        with open(visuals_path, encoding="utf-8") as f:
            data = json.load(f)
        errors, warnings = validate_visuals(data, cue_count=cue_count)
        for w in warnings:
            print(f"[warn] {w}", file=sys.stderr)
        for e in errors:
            print(f"[error] {e}", file=sys.stderr)
        print(f"[vislib check] {visuals_path}: {len(errors)} error(s), {len(warnings)} warning(s)")
        total_errors += len(errors)

    if not script_path and not visuals_path:
        print(f"[vislib check] Khong tim thay file script hoac visuals trong: {target}", file=sys.stderr)
        return 1
    return 1 if total_errors else 0


def cmd_assets(_args):
    from .asset_index import markdown

    sys.stdout.reconfigure(encoding="utf-8")
    print(markdown())
    return 0


def main(argv=None):
    parser = argparse.ArgumentParser(prog="python -m scripts.vislib")
    sub = parser.add_subparsers(dest="cmd", required=True)

    p_init = sub.add_parser("init", help="Tao khung lessons/<name>/make_visuals.py va project.yaml")
    p_init.add_argument("name", help="Ten thu muc bai hoc")
    p_init.add_argument("--profile", default="grammar", choices=PROFILE_NAMES, help="Dang bai (business_email, keigo, grammar, exam_drill)")
    p_init.add_argument("--level", default="N5", choices=LEVEL_NAMES, help="Cap do JLPT (N5..N1)")
    p_init.add_argument("--style", default=None, help="Ten style recipe (vd: fast_kenji_style)")
    p_init.add_argument("--outfit", default=None, choices=OUTFITS)
    p_init.add_argument("--title", default="")
    p_init.add_argument("--subtitle", default="")
    p_init.add_argument("--lessons-dir", default="lessons")
    p_init.add_argument("--force", action="store_true")
    p_init.set_defaults(func=cmd_init)

    p_assets = sub.add_parser("assets", help="Liet ke asset dang co (anh, video, nhan vat, nhac, 3D)")
    p_assets.set_defaults(func=cmd_assets)

    p_chk = sub.add_parser("check", help="Kiem tra script (.txt), .visuals.json hoac ca thu muc bai hoc")
    p_chk.add_argument("target", help="Duong dan thu muc lessons/<name>, file .visuals.json, hoac .script.vi.txt")
    p_chk.add_argument("--cues", type=int, default=None)
    p_chk.add_argument("--short", action="store_true", help="Kiem tra file 9:16 (<name>.visuals_9x16.json) khi target la thu muc")
    p_chk.set_defaults(func=cmd_check)

    args = parser.parse_args(argv)
    return args.func(args)


if __name__ == "__main__":
    raise SystemExit(main())
