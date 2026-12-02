from __future__ import annotations

import json
import logging
import os
import re
from pathlib import Path


from _lesson_jobs import paths
from _lesson_jobs.config import (
    resolve_default_playlist,
    resolve_playlist_rules,
)

_LOG = logging.getLogger("lesson_jobs")


def _sync_asset_docs(izumi_dirs: list[str], background_dirs: list[str]) -> dict:
    """Updates the <!-- ASSET_THEMES_START -->...<!-- ASSET_THEMES_END --> block in the soan-bai-video SKILL.md.

    Called only by the explicit sync action (`POST /assets/sync-docs` or the `sync-asset-docs` command), never by
    a GET. If either list is empty (asset folders missing, e.g. a fresh clone without the IMEJI junctions), the
    block is left as it is and a warning is returned, so a machine without the assets cannot wipe the list."""
    skill_md = paths.REPO / ".claude" / "skills" / "soan-bai-video" / "SKILL.md"
    result = {"path": str(skill_md), "updated": False, "warnings": []}
    if not skill_md.is_file():
        result["warnings"].append(f"không thấy {skill_md}")
        return result
    text = skill_md.read_text(encoding="utf-8")
    start_tag, end_tag = "<!-- ASSET_THEMES_START -->", "<!-- ASSET_THEMES_END -->"
    if start_tag not in text or end_tag not in text:
        result["warnings"].append(f"{skill_md.name} không có block {start_tag} ... {end_tag}")
        return result
    missing = [name for name, dirs in (("apps/intro/public/izumi-vn", izumi_dirs),
                                       ("apps/intro/public/backgrounds", background_dirs)) if not dirs]
    if missing:
        result["warnings"].append(
            "không tìm thấy thư mục con trong " + ", ".join(f"`{m}`" for m in missing)
            + ": giữ nguyên block ASSET_THEMES (máy này thiếu asset hoặc chưa tạo Junction sang IMEJI)")
        return result
    iz_list = ", ".join(f"`{d}`" for d in izumi_dirs)
    bg_list = ", ".join(f"`{d}`" for d in background_dirs)
    iz_ex, bg_ex = izumi_dirs[0], background_dirs[0]
    block = (
        f"{start_tag}\n"
        f"  - `apps/intro/public/izumi-vn/`: {iz_list}. Khi viết `visuals.json` / `intro.json` / `outro.json` ghi đủ đường dẫn con, ví dụ `izumi-vn/{iz_ex}/O01_E01_G01.png`.\n"
        f"  - `apps/intro/public/backgrounds/`: {bg_list}. Khi gắn `background` ghi đủ đường dẫn con, ví dụ `backgrounds/{bg_ex}/<tên_ảnh>`.\n"
        f"{end_tag}"
    )
    updated = re.sub(rf"{re.escape(start_tag)}.*?{re.escape(end_tag)}", lambda _m: block, text, flags=re.DOTALL)
    if updated != text:
        skill_md.write_text(updated, encoding="utf-8")
        result["updated"] = True
    return result


IMEJI_LICENSE_BLOCK = """――― Giấy phép và ghi công ―――
- Nhạc nền: Track nhạc không lời từ kho BGM chính thức OpenCut IMEJI (Google Lyria).
- Âm thanh hiệu ứng (chuông chương, tiếng chuyển cảnh, SFX): Giấy phép CC0 1.0 (phạm vi công cộng), tạo riêng cho dự án.
- Mã nguồn dự án: Giấy phép MIT (xem file LICENSE trong repo).
- Nhân vật cô Izumi, hình minh họa và sprite: thuộc về tác giả dự án; không sử dụng lại khi chưa được phép."""


def _strip_ruby(text: str) -> str:
    return re.sub(r"\{[^}]+\}", "", str(text or "")).strip()


def generate_standard_description(
    title: str,
    visuals_path: Path | None,
    is_short: bool,
    parent_youtube_url: str | None = None,
) -> str:
    """Generates an IMEJI-compliant YouTube/Facebook description from visuals.json when .description.txt is missing."""
    grammar_title, pattern_text = "", ""
    examples: list[tuple[str, str]] = []
    if visuals_path and visuals_path.is_file():
        try:
            data = json.loads(visuals_path.read_text(encoding="utf-8"))
            for scene in data.get("scenes") or []:
                tpl = scene.get("template")
                if tpl == "grammar" and not pattern_text:
                    grammar_title = str(scene.get("title") or "").strip()
                    res = scene.get("result")
                    if isinstance(res, dict):
                        pattern_text = _strip_ruby(res.get("text") or "")
                    elif isinstance(res, str):
                        pattern_text = _strip_ruby(res)
                if tpl == "examples" and not examples:
                    for it in (scene.get("items") or [])[:3]:
                        jp = _strip_ruby(it.get("text") or "")
                        vi = str(it.get("translation") or "").strip()
                        if jp:
                            examples.append((jp, vi))
        except (OSError, ValueError):
            pass

    clean_title = (title or "").strip() or "Bài giảng tiếng Nhật OpenCut IMEJI"
    if is_short:
        intro = f"Cùng cô giáo Izumi học nhanh mẫu ngữ pháp 「{pattern_text}」" if pattern_text else f"Cùng cô giáo Izumi học nhanh: {clean_title}"
        if grammar_title:
            intro += f" ({grammar_title})"
        intro += ":"
        lines = [clean_title, "", intro]
        for jp, vi in examples[:3]:
            lines.append(f"- {jp}" + (f" ({vi})" if vi else ""))
        if not examples:
            lines.append("- Luyện nghe và đọc to theo cô Izumi để nhớ mẫu câu ngay trong 1 phút!")
        if parent_youtube_url:
            lines += ["", f"👉 Xem bài giảng đầy đủ tại đây: {parent_youtube_url}"]
        lines += [
            "",
            "Dự án: dạy tiếng Nhật bằng tiếng Nhật cho người Việt (OpenCut IMEJI).",
            "",
            IMEJI_LICENSE_BLOCK,
        ]
        return "\n".join(lines).strip() + "\n"

    summary = f"mẫu ngữ pháp 「{pattern_text}」" + (f" ({grammar_title})" if grammar_title else "") if pattern_text else clean_title
    lines = [
        clean_title,
        "",
        "Xin chào các bạn, mình là cô giáo Izumi.",
        f"Trong bài này, chúng ta sẽ cùng học {summary} qua các đoạn hội thoại ngắn và bài luyện tập.",
        "",
        "Video được giảng hoàn toàn bằng tiếng Nhật, có phụ đề và lời dịch tiếng Việt, để các bạn vừa nghe vừa hiểu dần cách người Nhật nói.",
        "",
        "Cách học hiệu quả:",
        "- Đọc to theo cô sau mỗi câu, đừng chỉ nghe thầm.",
        "- Dừng video khi có phần luyện tập và tự trả lời trước khi xem đáp án.",
        "- Ôn lại mẫu câu và ví dụ sau khi xem xong bài giảng.",
        "",
        "Dự án: dạy tiếng Nhật bằng tiếng Nhật cho người Việt (OpenCut IMEJI).",
        "Nếu bạn thấy bài học hữu ích, hãy đăng ký kênh để xem các bài tiếp theo nhé.",
        "",
        "――― Những việc không nên làm ―――",
        "- Không bỏ qua phần luyện tập và phần đọc theo; đây là phần giúp bạn phản xạ nhanh nhất.",
        "- Không tải lại, cắt ghép, đăng lại hoặc bán lại video dưới bất kỳ hình thức nào khi chưa được phép.",
        "- Không dùng nội dung bài giảng cho mục đích thương mại hoặc đăng lên kênh khác dưới tên của mình.",
        "- Không sao chép hình ảnh, nhân vật cô Izumi hoặc nhạc nền ra khỏi bối cảnh bài học.",
        "",
        IMEJI_LICENSE_BLOCK,
    ]
    return "\n".join(lines).strip() + "\n"


def _suggest_video_title(mp4: Path, stem: str, is_short: bool) -> str:
    desc_path = mp4.with_name(f"{stem}.description.txt")
    if desc_path.is_file():
        try:
            first = next((ln.strip() for ln in desc_path.read_text(encoding="utf-8").splitlines() if ln.strip()), "")
            if first:
                return first[:100]
        except OSError:
            pass
    vis_path = mp4.with_name(f"{stem}.visuals.json")
    if vis_path.is_file():
        try:
            data = json.loads(vis_path.read_text(encoding="utf-8"))
            for sc in data.get("scenes") or []:
                if sc.get("template") == "grammar":
                    res = sc.get("result")
                    pat = _strip_ruby(res.get("text") if isinstance(res, dict) else res)
                    if pat:
                        return f"{pat} #Shorts" if is_short else f"{stem}: {pat}"
        except (OSError, ValueError):
            pass
    return f"{stem} #Shorts" if is_short else stem


def _rel_repo(p: Path | None) -> str:
    if not p or not p.exists():
        return ""
    try:
        return p.relative_to(paths.REPO).as_posix()
    except ValueError:
        return str(p)


def _match_playlist_rule(folder: str, stem: str) -> tuple[str, str]:
    low = f"{folder} {stem}".lower()
    for rule in resolve_playlist_rules():
        tokens = [t.strip().lower() for t in str(rule.get("pattern") or "").split(",") if t.strip()]
        if tokens and any(tok in low for tok in tokens):
            return str(rule.get("playlist") or "").strip(), str(rule.get("tags") or "").strip()
    return resolve_default_playlist(), ""


def _suggest_playlist(folder: str, stem: str) -> str:
    playlist, _ = _match_playlist_rule(folder, stem)
    return playlist


def _suggest_tags(folder: str, stem: str, is_short: bool = False) -> str:
    _, matched_tags = _match_playlist_rule(folder, stem)
    base = matched_tags or "日本語,JLPT"
    parts = [t.strip() for t in base.split(",") if t.strip()]
    if is_short and "shorts" not in {p.lower() for p in parts}:
        parts.append("Shorts")
    return ",".join(parts)


def _inject_parent_link_text(text: str, parent_url: str) -> str:
    """Inserts the full lesson YouTube link before 'Dự án:' (or appends at end) if not already present."""
    if not parent_url or parent_url in text:
        return text
    marker = "Dự án:"
    link_line = f"👉 Xem bài giảng đầy đủ tại đây: {parent_url}\n\n"
    if marker in text:
        return text.replace(marker, link_line + marker, 1)
    return text.rstrip() + "\n\n" + link_line.rstrip() + "\n"


def list_local_videos(root: Path = paths.LESSONS, jobs: list[dict] | None = None) -> list[dict]:
    """Lists rendered *.final.mp4 files under lessons/ (newest first) with queue/upload status & detected assets."""
    if not root.is_dir():
        return []
    uploaded_paths: set[str] = set()
    queued_paths: set[str] = set()
    for j in jobs or []:
        final = (j.get("outputs") or {}).get("final")
        if not final:
            continue
        norm = str(Path(final).resolve()).lower()
        if j.get("status") == "done" or (j.get("outputs") or {}).get("youtube"):
            uploaded_paths.add(norm)
        elif j.get("status") not in ("cancelled",):
            queued_paths.add(norm)
    found = []
    for mp4 in root.glob("*/*.final.mp4"):
        if mp4.parent.name.startswith("_"):
            continue
        stem = mp4.name[:-len(".final.mp4")]
        is_short = ".short" in stem.lower() or "-short" in stem.lower()
        desc_path = mp4.with_name(f"{stem}.description.txt")
        thumb_path = mp4.with_name(f"{stem}.thumb.png")
        cap_path = None
        if not is_short:
            for cand in (mp4.with_name(f"{stem}.srt"), mp4.with_name(f"{stem}.vtt")):
                if cand.exists():
                    cap_path = cand
                    break
            if not cap_path and (mp4.parent / "textts").is_dir():
                srts = sorted((mp4.parent / "textts").glob("*.srt"))
                if srts:
                    cap_path = srts[0]
        else:
            for cand in (mp4.with_name(f"{stem}.srt"), mp4.with_name(f"{stem}.vtt")):
                if cand.exists():
                    cap_path = cand
                    break
        qc_path = mp4.with_name(f"{stem}.qc-report.json")
        if not qc_path.exists():
            qc_path = mp4.parent / f"{mp4.parent.name}.qc-report.json"
        rel = _rel_repo(mp4)
        norm_mp4 = str(mp4.resolve()).lower()
        found.append({
            "path": rel,
            "name": stem,
            "suggested_title": _suggest_video_title(mp4, stem, is_short),
            "suggested_playlist": _suggest_playlist(mp4.parent.name, stem),
            "suggested_tags": _suggest_tags(mp4.parent.name, stem, is_short),
            "folder": mp4.parent.name,
            "format": "shorts" if is_short else "long",
            "has_description": desc_path.exists(),
            "description_path": _rel_repo(desc_path),
            "has_thumbnail": thumb_path.exists(),
            "thumbnail_path": _rel_repo(thumb_path),
            "has_captions": cap_path is not None,
            "captions_path": _rel_repo(cap_path),
            "has_qc": qc_path.exists(),
            "already_uploaded": norm_mp4 in uploaded_paths,
            "in_queue": norm_mp4 in queued_paths,
            "mtime": mp4.stat().st_mtime,
        })
    found.sort(key=lambda x: x["mtime"], reverse=True)
    return found[:120]


def scan_assets(sync_md: bool = False) -> dict:
    """Scans subfolders under apps/intro/public/izumi-vn, backgrounds, and assets/{video,audio}. Read-only unless
    sync_md=True, which also rewrites the ASSET_THEMES block in SKILL.md (the result then carries "doc_sync")."""
    pub = paths.REPO / "apps" / "intro" / "public"
    iz_root, bg_root = pub / "izumi-vn", pub / "backgrounds"
    if not bg_root.is_dir():
        # IMEJI_BG_DIR (Izumi sets it), else merged repo izumi-studio (services/imeji), else the old sibling D:\AI\IMEJI.
        rel = Path("raw") / "google_flow" / "background"
        cands = [os.environ.get("IMEJI_BG_DIR"), str(paths.REPO.parent.parent / "services" / "imeji" / rel),
                 str(paths.REPO.parent / "IMEJI" / rel)]
        imeji_bg = next((Path(c) for c in cands if c and Path(c).is_dir()), None)
        if imeji_bg is not None:
            bg_root = imeji_bg
    izumi_dirs = sorted(p.name for p in iz_root.iterdir() if p.is_dir()) if iz_root.is_dir() else []
    bg_dirs = sorted(p.name for p in bg_root.iterdir() if p.is_dir()) if bg_root.is_dir() else []
    vid_root = paths.REPO / "assets" / "video"
    hooks = sorted(p.relative_to(vid_root).as_posix() for p in (vid_root / "hooks").rglob("*.mp4")) if (vid_root / "hooks").is_dir() else []
    broll = sorted(p.relative_to(vid_root).as_posix() for p in (vid_root / "broll").rglob("*.mp4")) if (vid_root / "broll").is_dir() else []
    bgm_root = paths.REPO / "assets" / "audio" / "bgm"
    bgm_lyria = sorted(p.name for p in bgm_root.glob("lyria_*.mp3")) if bgm_root.is_dir() else []
    found = {"izumi": izumi_dirs, "backgrounds": bg_dirs, "hooks": hooks, "broll": broll, "bgm_lyria": bgm_lyria}
    if sync_md:
        found["doc_sync"] = _sync_asset_docs(izumi_dirs, bg_dirs)
    return found


