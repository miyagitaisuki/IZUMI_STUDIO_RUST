#!/usr/bin/env python3
"""Kiểm toán, làm sạch đốm/viền và cách ly (soft-delete) sprite chất lượng thấp cho IZUMI Studio.

Chế độ mặc định là chỉ đọc (`--mode audit`). Các chế độ ghi (`clean`, `quarantine`, `all`)
mặc định chạy ở chế độ mô phỏng (dry-run) cho tới khi truyền cờ `--apply`.

Ví dụ sử dụng:
    # 1. Quét báo cáo toàn bộ sprite (chỉ đọc)
    python -m imeji.audit_sprites

    # 2. Xem trước những file sẽ được làm sạch / cách ly (dry-run)
    python -m imeji.audit_sprites --mode all

    # 3. Thực thi làm sạch nhóm FIXABLE và cách ly nhóm REPLACE (có backup, chặn file đang tham chiếu & junction)
    python -m imeji.audit_sprites --mode all --apply

    # 4. Khôi phục toàn bộ file đã cách ly từ manifest
    python -m imeji.audit_sprites --restore .local/sprite_audit/_quarantine/quarantine_manifest.json --apply
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import shutil
import sys
from dataclasses import asdict, dataclass
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

from PIL import Image, UnidentifiedImageError

from .postprocess import (
    decontaminate_edges,
    despeckle_alpha,
    measure_sprite_artifacts,
)

REPO_ROOT = Path(__file__).resolve().parents[3]

DEFAULT_SPRITE_ROOTS = (
    "apps/opencut/apps/intro/public/avatars",
    "apps/opencut/apps/intro/public/cast",
    "apps/opencut/apps/intro/public/izumi-vn",
    "apps/opencut/apps/intro/public/fumi-vn",
    "apps/opencut/apps/intro/public/hana-vn",
    "apps/opencut/apps/intro/izumi-vn/assets/sprites",
)

SUPPORTED_EXTS = {".png", ".webp"}
SKIP_DIR_NAMES = {"source", "demo", "_quarantine", "_backup", "rejected", "__pycache__"}

# Hardcoded avatar icon references in Remotion (BasicScenes.tsx:523, Short.tsx:181)
HARDCODED_REMOTION_REFS: dict[str, list[str]] = {
    "apps/opencut/apps/intro/public/avatars/chars/fumi.png": [
        "BasicScenes.tsx:SpeakerAvatar",
        "Short.tsx:AVATARS",
    ],
    "apps/opencut/apps/intro/public/avatars/chars/hana.png": [
        "BasicScenes.tsx:SpeakerAvatar",
        "Short.tsx:AVATARS",
    ],
}


@dataclass(frozen=True)
class AuditThresholds:
    min_dim: int = 512
    avatar_icon_min_dim: int = 128
    min_opaque_ratio: float = 0.01
    max_opaque_ratio: float = 0.96
    max_stray_islands: int = 0
    max_white_fringe: float = 0.008
    severe_white_fringe: float = 0.015
    max_low_alpha: float = 0.015
    severe_low_alpha: float = 0.030


def _is_symlink_or_junction(path: Path) -> bool:
    """Detect whether path is a symlink or Windows NTFS junction/reparse point."""
    try:
        if path.is_symlink():
            return True
        if hasattr(os.path, "isjunction") and os.path.isjunction(path):
            return True
        if os.name == "nt":
            import stat

            st = os.lstat(path)
            reparse_flag = getattr(stat, "FILE_ATTRIBUTE_REPARSE_POINT", 0x0400)
            if getattr(st, "st_file_attributes", 0) & reparse_flag:
                return True
    except OSError:
        return False
    return False


def _has_link_ancestor(path: Path, stop_at: Path) -> bool:
    """Return True if path itself or any directory between stop_at and path is a symlink/junction."""
    cur = Path(os.path.abspath(str(path)))
    stop_norm = os.path.normcase(os.path.abspath(str(stop_at)))
    while True:
        if _is_symlink_or_junction(cur):
            return True
        if os.path.normcase(os.path.abspath(str(cur))) == stop_norm:
            break
        parent = cur.parent
        if parent == cur:
            break
        cur = parent
    return False


def _iter_sprite_files(roots: list[Path]) -> list[Path]:
    seen: set[str] = set()
    files: list[Path] = []
    for root in roots:
        if not root.exists():
            continue
        if root.is_file():
            if root.suffix.lower() in SUPPORTED_EXTS:
                abs_p = os.path.abspath(str(root))
                key = os.path.normcase(abs_p)
                if key not in seen:
                    seen.add(key)
                    files.append(Path(abs_p))
            continue
        for p in sorted(root.rglob("*")):
            if not p.is_file() or p.suffix.lower() not in SUPPORTED_EXTS:
                continue
            rel_parts = {part.lower() for part in p.relative_to(root).parts[:-1]}
            if rel_parts & SKIP_DIR_NAMES:
                continue
            abs_p = os.path.abspath(str(p))
            key = os.path.normcase(abs_p)
            if key not in seen:
                seen.add(key)
                files.append(Path(abs_p))
    return files


def _safe_relpath(path: Path, base: Path) -> str:
    """Compute a collision-free POSIX relative path without following symlinks/junctions outside base."""
    abs_path = Path(os.path.abspath(str(path)))
    abs_base = Path(os.path.abspath(str(base)))
    try:
        return abs_path.relative_to(abs_base).as_posix()
    except ValueError:
        parent_str = os.path.abspath(str(abs_path.parent))
        digest = hashlib.sha1(parent_str.encode("utf-8")).hexdigest()[:8]
        parent_name = abs_path.parent.name or "root"
        return f"_external/{digest}_{parent_name}/{abs_path.name}"


def _guess_character(relpath: str) -> str:
    low = relpath.lower()
    for name in ("izumi", "fumi", "hana", "nagi"):
        if name in low:
            return name
    return "unknown"


def _detect_asset_profile(path: Path, relpath: str) -> str:
    """Distinguish small circular avatar icons (e.g. avatars/chars/*) from full/waist-up VN sprites."""
    parts = {part.lower() for part in Path(relpath).parts[:-1]} | {path.parent.name.lower()}
    if "chars" in parts:
        return "avatar_icon"
    return "vn_sprite"


def _find_references(path: Path, relpath: str) -> list[str]:
    """Detect active references in sibling avatar.json or hardcoded Remotion components."""
    refs: list[str] = []
    if relpath in HARDCODED_REMOTION_REFS:
        refs.extend(HARDCODED_REMOTION_REFS[relpath])
    if relpath.startswith("apps/opencut/apps/intro/public/avatars/chibi-dialogue/"):
        refs.append("BasicScenes.tsx:SpeakerAvatar(sticker)")

    avatar_json = path.parent / "avatar.json"
    if avatar_json.is_file():
        try:
            data = json.loads(avatar_json.read_text(encoding="utf-8"))
            poses = data.get("poses")
            if isinstance(poses, dict):
                matched_poses = [k for k, v in poses.items() if isinstance(v, str) and Path(v).name == path.name]
                if matched_poses:
                    refs.append(f"avatar.json:{','.join(sorted(matched_poses))}")
        except (OSError, ValueError):
            pass
    return refs


def classify_sprite(
    path: Path,
    *,
    repo_root: Path = REPO_ROOT,
    thresholds: AuditThresholds = AuditThresholds(),
) -> dict[str, Any]:
    """Audit a single sprite file and classify it into PASS, FIXABLE, or REPLACE."""
    rel = _safe_relpath(path, repo_root)
    profile = _detect_asset_profile(path, rel)
    referenced_by = _find_references(path, rel)
    is_linked = _has_link_ancestor(path, repo_root)

    base_record: dict[str, Any] = {
        "path": os.path.abspath(str(path)),
        "relpath": rel,
        "profile": profile,
        "character": _guess_character(rel),
        "stem": path.stem,
        "bytes": path.stat().st_size if path.exists() else 0,
        "referenced_by": referenced_by,
        "is_symlink_or_junction": is_linked,
    }

    try:
        with Image.open(path) as img:
            img.load()
            metrics = measure_sprite_artifacts(img)
    except (OSError, UnidentifiedImageError, ValueError, Image.DecompressionBombError) as exc:
        return {
            **base_record,
            "bucket": "REPLACE",
            "reasons": [f"unreadable_image: {exc}"],
            "metrics": None,
        }

    w = int(metrics["width"])
    h = int(metrics["height"])
    opaque_ratio = float(metrics["opaque_ratio"])
    stray = int(metrics["stray_islands"])
    fringe = float(metrics["white_fringe_ratio"])
    low_a = float(metrics["low_alpha_ratio"])

    min_dim_req = thresholds.avatar_icon_min_dim if profile == "avatar_icon" else thresholds.min_dim
    max_opaque_req = 1.0 if profile == "avatar_icon" else thresholds.max_opaque_ratio

    replace_reasons: list[str] = []
    fixable_reasons: list[str] = []

    if opaque_ratio < thresholds.min_opaque_ratio:
        replace_reasons.append(f"empty_or_near_empty: opaque_ratio={opaque_ratio:.4f}")
    if opaque_ratio > max_opaque_req:
        replace_reasons.append(f"bg_not_removed_opaque_too_high: opaque_ratio={opaque_ratio:.4f} > {max_opaque_req}")
    if min(w, h) < min_dim_req:
        replace_reasons.append(f"low_resolution: {w}x{h} < {min_dim_req}px ({profile})")

    if fringe > thresholds.severe_white_fringe:
        replace_reasons.append(f"severe_white_fringe: {fringe:.5f} > {thresholds.severe_white_fringe}")
    elif fringe > thresholds.max_white_fringe:
        fixable_reasons.append(f"moderate_white_fringe: {fringe:.5f} > {thresholds.max_white_fringe}")

    if low_a > thresholds.severe_low_alpha:
        replace_reasons.append(f"severe_low_alpha_halo: {low_a:.5f} > {thresholds.severe_low_alpha}")
    elif low_a > thresholds.max_low_alpha:
        fixable_reasons.append(f"moderate_low_alpha_dust: {low_a:.5f} > {thresholds.max_low_alpha}")

    if stray > thresholds.max_stray_islands:
        fixable_reasons.append(f"stray_alpha_islands: {stray}")

    if replace_reasons:
        bucket = "REPLACE"
        reasons = replace_reasons + fixable_reasons
    elif fixable_reasons:
        bucket = "FIXABLE"
        reasons = fixable_reasons
    else:
        bucket = "PASS"
        reasons = []

    return {
        **base_record,
        "bucket": bucket,
        "reasons": reasons,
        "metrics": metrics,
    }


def clean_sprite_file(
    path: Path,
    *,
    backup_dir: Path,
    repo_root: Path = REPO_ROOT,
    apply: bool = False,
    despill_green: bool = False,
) -> dict[str, Any]:
    """Auto-clean a FIXABLE sprite (despeckle -> decontaminate -> despeckle) with backup and fail-closed guards."""
    rel = _safe_relpath(path, repo_root)
    backup_path = backup_dir / Path(rel)
    if not apply:
        return {
            "action": "dry_run_clean",
            "relpath": rel,
            "backup_path": str(backup_path),
            "applied": False,
        }

    try:
        with Image.open(path) as img:
            img.load()
            before = measure_sprite_artifacts(img)
            cleaned = despeckle_alpha(img)
            cleaned = decontaminate_edges(cleaned, trim_halo_px=1, despill_green=despill_green)
            cleaned = despeckle_alpha(cleaned)
            after = measure_sprite_artifacts(cleaned)
    except (OSError, UnidentifiedImageError, ValueError, Image.DecompressionBombError) as exc:
        return {
            "action": "error_io",
            "relpath": rel,
            "applied": False,
            "error": str(exc),
        }

    # Fail-closed guards: never overwrite if empty, heavily eroded, regressed, or zero improvement
    if after["opaque_pixels"] == 0:
        return {
            "action": "skipped_empty_after_clean",
            "relpath": rel,
            "applied": False,
            "before": before,
            "after": after,
        }
    if after["opaque_pixels"] < int(before["opaque_pixels"] * 0.75):
        return {
            "action": "skipped_over_eroded",
            "relpath": rel,
            "applied": False,
            "before": before,
            "after": after,
        }
    if (
        after["stray_islands"] > before["stray_islands"]
        or after["white_fringe_pixels"] > before["white_fringe_pixels"]
        or after["low_alpha_pixels"] > before["low_alpha_pixels"]
    ):
        return {
            "action": "skipped_regression_detected",
            "relpath": rel,
            "applied": False,
            "before": before,
            "after": after,
        }
    improved = (
        after["stray_islands"] < before["stray_islands"]
        or after["white_fringe_pixels"] < before["white_fringe_pixels"]
        or after["low_alpha_pixels"] < before["low_alpha_pixels"]
        or after["white_fringe_ratio"] < before["white_fringe_ratio"] - 1e-5
        or after["low_alpha_ratio"] < before["low_alpha_ratio"] - 1e-5
    )
    if not improved:
        return {
            "action": "skipped_no_improvement",
            "relpath": rel,
            "applied": False,
            "before": before,
            "after": after,
        }

    try:
        backup_path.parent.mkdir(parents=True, exist_ok=True)
        if not backup_path.exists():
            shutil.copy2(path, backup_path)

        fmt = "WEBP" if path.suffix.lower() == ".webp" else "PNG"
        save_kwargs: dict[str, Any] = {"lossless": True} if fmt == "WEBP" else {}
        tmp_out = path.with_name(f".{path.name}.tmp_clean")
        try:
            cleaned.save(tmp_out, format=fmt, **save_kwargs)
            tmp_out.replace(path)
        finally:
            if tmp_out.exists():
                tmp_out.unlink()
    except OSError as exc:
        return {
            "action": "error_io",
            "relpath": rel,
            "applied": False,
            "error": str(exc),
        }

    return {
        "action": "cleaned",
        "relpath": rel,
        "backup_path": str(backup_path),
        "applied": True,
        "before": before,
        "after": after,
    }


def _unique_quarantine_dst(dst: Path) -> Path:
    if not dst.exists():
        return dst
    ts = datetime.now(timezone.utc).strftime("%Y%m%d%H%M%S")
    cand = dst.with_name(f"{dst.stem}_{ts}{dst.suffix}")
    idx = 1
    while cand.exists():
        cand = dst.with_name(f"{dst.stem}_{ts}_{idx}{dst.suffix}")
        idx += 1
    return cand


def quarantine_sprites(
    records: list[dict[str, Any]],
    *,
    quarantine_dir: Path,
    repo_root: Path = REPO_ROOT,
    apply: bool = False,
    force_referenced: bool = False,
) -> dict[str, Any]:
    """Reversibly move REPLACE sprites into quarantine_dir and append to quarantine_manifest.json.

    Blocks moving actively referenced sprites (avatar.json / Remotion hardcoded) or symlink/junction
    targets unless `force_referenced=True`.
    """
    entries: list[dict[str, Any]] = []
    skipped_referenced: list[dict[str, Any]] = []
    moved_entries: list[dict[str, Any]] = []
    manifest_path = quarantine_dir / "quarantine_manifest.json"

    try:
        for rec in records:
            if rec["bucket"] != "REPLACE":
                continue
            refs = rec.get("referenced_by") or []
            is_linked = bool(rec.get("is_symlink_or_junction"))
            if (refs or is_linked) and not force_referenced:
                skipped_referenced.append(
                    {
                        "relpath": rec["relpath"],
                        "referenced_by": refs,
                        "is_symlink_or_junction": is_linked,
                    }
                )
                continue

            src = Path(rec["path"])
            rel = rec["relpath"]
            dst = _unique_quarantine_dst(quarantine_dir / Path(rel))
            entry: dict[str, Any] = {
                "src": str(src),
                "dst": str(dst),
                "relpath": rel,
                "character": rec["character"],
                "reasons": rec["reasons"],
                "moved": False,
            }
            if apply and src.exists():
                try:
                    dst.parent.mkdir(parents=True, exist_ok=True)
                    shutil.move(str(src), str(dst))
                    entry["moved"] = True
                    moved_entries.append(entry)
                except OSError as exc:
                    entry["error"] = str(exc)
            entries.append(entry)
    finally:
        # Always persist manifest for any file already moved, merging with prior runs
        if apply and moved_entries:
            quarantine_dir.mkdir(parents=True, exist_ok=True)
            existing_items: list[dict[str, Any]] = []
            if manifest_path.is_file():
                try:
                    prev = json.loads(manifest_path.read_text(encoding="utf-8"))
                    if isinstance(prev.get("items"), list):
                        existing_items = prev["items"]
                except (OSError, ValueError):
                    existing_items = []
            merged_items = existing_items + moved_entries
            manifest = {
                "updated_at": datetime.now(timezone.utc).isoformat(),
                "repo_root": str(repo_root),
                "applied": True,
                "count": len(merged_items),
                "items": merged_items,
            }
            manifest_path.write_text(json.dumps(manifest, indent=2, ensure_ascii=False), encoding="utf-8")

    return {
        "manifest_path": str(manifest_path),
        "count": len(entries),
        "moved_count": len(moved_entries),
        "skipped_referenced": skipped_referenced,
        "applied": apply,
        "items": entries,
    }


def restore_from_manifest(
    manifest_path: Path,
    *,
    apply: bool = False,
    overwrite: bool = False,
) -> dict[str, Any]:
    """Restore quarantined sprites back to their original paths using quarantine_manifest.json."""
    if not manifest_path.is_file():
        raise FileNotFoundError(f"Quarantine manifest not found: {manifest_path}")
    data = json.loads(manifest_path.read_text(encoding="utf-8"))
    items = data.get("items", [])
    restored = 0
    missing = 0
    skipped_existing = 0
    for item in items:
        src = Path(item["src"])
        dst = Path(item["dst"])
        if not dst.exists():
            missing += 1
            continue
        if src.exists() and not overwrite:
            skipped_existing += 1
            continue
        if apply:
            src.parent.mkdir(parents=True, exist_ok=True)
            shutil.move(str(dst), str(src))
        restored += 1
    return {
        "manifest_path": str(manifest_path),
        "applied": apply,
        "overwrite": overwrite,
        "restored": restored,
        "skipped_existing": skipped_existing,
        "missing": missing,
    }


def render_markdown_report(records: list[dict[str, Any]], summary: dict[str, Any]) -> str:
    lines = [
        "# Báo cáo Kiểm toán Sprite (IZUMI Studio)",
        "",
        f"- Thời gian: `{summary['generated_at']}`",
        f"- Tổng số sprite đã quét: **{summary['total']}**",
        f"- **PASS** (đạt chuẩn): **{summary['pass']}**",
        f"- **FIXABLE** (lỗi nhẹ, tự làm sạch được): **{summary['fixable']}**",
        f"- **REPLACE** (chất lượng thấp / viền nặng, nên thay thế): **{summary['replace']}**",
        "",
        "| Trạng thái | Profile | Đường dẫn | Kích thước | Đốm rời | Viền trắng | Alpha yếu | Tham chiếu | Lý do |",
        "|---|---|---|---|---:|---:|---:|---|---|",
    ]
    order = {"REPLACE": 0, "FIXABLE": 1, "PASS": 2}
    for rec in sorted(records, key=lambda r: (order.get(r["bucket"], 9), r["relpath"])):
        m = rec.get("metrics") or {}
        size = f"{m.get('width', '?')}x{m.get('height', '?')}"
        stray = m.get("stray_islands", "-")
        fringe = f"{m['white_fringe_ratio']:.4f}" if "white_fringe_ratio" in m else "-"
        low_a = f"{m['low_alpha_ratio']:.4f}" if "low_alpha_ratio" in m else "-"
        refs = ", ".join(rec.get("referenced_by") or []) or "-"
        reasons = "; ".join(rec.get("reasons") or ["OK"])
        lines.append(
            f"| {rec['bucket']} | {rec.get('profile', 'vn_sprite')} | `{rec['relpath']}` | {size} | {stray} | {fringe} | {low_a} | {refs} | {reasons} |"
        )
    return "\n".join(lines) + "\n"


def run_audit(
    roots: list[Path],
    *,
    mode: str = "audit",
    apply: bool = False,
    out_dir: Path,
    repo_root: Path = REPO_ROOT,
    thresholds: AuditThresholds = AuditThresholds(),
    despill_green: bool = False,
    force_referenced: bool = False,
) -> dict[str, Any]:
    files = _iter_sprite_files(roots)
    records = [classify_sprite(p, repo_root=repo_root, thresholds=thresholds) for p in files]

    counts = {"PASS": 0, "FIXABLE": 0, "REPLACE": 0}
    for r in records:
        counts[r["bucket"]] = counts.get(r["bucket"], 0) + 1

    clean_results: list[dict[str, Any]] = []
    if mode in ("clean", "all"):
        backup_dir = out_dir / "_backup"
        for r in records:
            if r["bucket"] == "FIXABLE":
                if r.get("is_symlink_or_junction") and not force_referenced:
                    clean_results.append(
                        {
                            "action": "skipped_symlink_or_junction",
                            "relpath": r["relpath"],
                            "applied": False,
                        }
                    )
                    continue
                clean_results.append(
                    clean_sprite_file(
                        Path(r["path"]),
                        backup_dir=backup_dir,
                        repo_root=repo_root,
                        apply=apply,
                        despill_green=despill_green,
                    )
                )

    quarantine_result: dict[str, Any] | None = None
    if mode in ("quarantine", "all"):
        quarantine_result = quarantine_sprites(
            records,
            quarantine_dir=out_dir / "_quarantine",
            repo_root=repo_root,
            apply=apply,
            force_referenced=force_referenced,
        )

    summary = {
        "generated_at": datetime.now(timezone.utc).isoformat(),
        "mode": mode,
        "apply": apply,
        "total": len(records),
        "pass": counts["PASS"],
        "fixable": counts["FIXABLE"],
        "replace": counts["REPLACE"],
        "thresholds": asdict(thresholds),
    }

    out_dir.mkdir(parents=True, exist_ok=True)
    report_json = out_dir / "sprite_audit_report.json"
    report_md = out_dir / "sprite_audit_report.md"
    replace_queue = out_dir / "replace_queue.json"

    payload = {
        "summary": summary,
        "records": records,
        "clean_results": clean_results,
        "quarantine_result": quarantine_result,
    }
    report_json.write_text(json.dumps(payload, indent=2, ensure_ascii=False), encoding="utf-8")
    report_md.write_text(render_markdown_report(records, summary), encoding="utf-8")

    queue_items = [
        {
            "relpath": r["relpath"],
            "profile": r["profile"],
            "character": r["character"],
            "stem": r["stem"],
            "referenced_by": r["referenced_by"],
            "reasons": r["reasons"],
        }
        for r in records
        if r["bucket"] == "REPLACE"
    ]
    replace_queue.write_text(json.dumps(queue_items, indent=2, ensure_ascii=False), encoding="utf-8")

    return {
        "summary": summary,
        "report_json": str(report_json),
        "report_md": str(report_md),
        "replace_queue": str(replace_queue),
        "clean_results": clean_results,
        "quarantine_result": quarantine_result,
    }


def main(argv: list[str] | None = None) -> int:
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8", errors="replace")

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--roots",
        nargs="*",
        default=None,
        help="Danh sách thư mục hoặc file sprite cần kiểm toán (mặc định quét các thư mục avatar/sprite chuẩn).",
    )
    parser.add_argument(
        "--mode",
        choices=("audit", "clean", "quarantine", "all"),
        default="audit",
        help="Chế độ chạy: audit (chỉ đọc), clean (làm sạch FIXABLE), quarantine (cách ly REPLACE), all.",
    )
    parser.add_argument(
        "--apply",
        action="store_true",
        help="Thực sự ghi file / di chuyển file (nếu bỏ qua, các chế độ ghi chỉ chạy dry-run).",
    )
    parser.add_argument(
        "--out-dir",
        default=str(REPO_ROOT / ".local" / "sprite_audit"),
        help="Thư mục xuất báo cáo, backup và quarantine (mặc định nằm trong .local/ đã gitignore).",
    )
    parser.add_argument(
        "--restore",
        default=None,
        help="Đường dẫn tới quarantine_manifest.json để khôi phục sprite đã cách ly.",
    )
    parser.add_argument(
        "--force",
        action="store_true",
        help="Khi --restore: cho phép ghi đè nếu file đích đã tồn tại.",
    )
    parser.add_argument(
        "--force-referenced",
        action="store_true",
        help="Khi quarantine: cho phép di chuyển cả file đang được tham chiếu hoặc nằm qua symlink/junction.",
    )
    parser.add_argument(
        "--despill-green",
        action="store_true",
        help="Bật khử ám xanh lá ở viền khi --mode clean (dành cho sprite vừa tách nền xanh).",
    )
    parser.add_argument("--min-dim", type=int, default=512)
    args = parser.parse_args(argv)

    if args.restore:
        res = restore_from_manifest(Path(args.restore), apply=args.apply, overwrite=args.force)
        print(json.dumps(res, indent=2, ensure_ascii=False))
        return 0

    if args.roots:
        roots = [Path(r) for r in args.roots]
    else:
        roots = [REPO_ROOT / rel for rel in DEFAULT_SPRITE_ROOTS]

    thresholds = AuditThresholds(min_dim=args.min_dim)
    result = run_audit(
        roots,
        mode=args.mode,
        apply=args.apply,
        out_dir=Path(args.out_dir),
        repo_root=REPO_ROOT,
        thresholds=thresholds,
        despill_green=args.despill_green,
        force_referenced=args.force_referenced,
    )
    s = result["summary"]
    print(
        f"[audit_sprites] total={s['total']} PASS={s['pass']} FIXABLE={s['fixable']} REPLACE={s['replace']} "
        f"(mode={s['mode']}, apply={s['apply']})"
    )
    q = result.get("quarantine_result")
    if q and q.get("skipped_referenced"):
        print(
            f"[audit_sprites] skipped {len(q['skipped_referenced'])} referenced/linked REPLACE files "
            "(dùng --force-referenced để ép di chuyển)"
        )
    print(f"[audit_sprites] report: {result['report_md']}")
    print(f"[audit_sprites] replace_queue: {result['replace_queue']}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
