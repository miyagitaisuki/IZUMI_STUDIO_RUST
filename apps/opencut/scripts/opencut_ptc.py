#!/usr/bin/env python3
"""PTC client: QBank -> textts -> OpenCut (standard library only).

Turns listening questions stored in QBank into a lesson video:

  1. read each question's `transcript` from the QBank REST API;
  2. send the joined script to textts (`POST /api/v1/dialogue`) for MP3 + SRT
     + timeline;
  3. `opencut import-textts` builds the project, then this script adds one
     `question` marker per question (`ref` = `qbank:<id>`);
  4. optionally `opencut render` (with `--render`).

Or, from a lesson script written and approved beforehand (`--script`, see the
`soan-bai-video` skill): `<name>.script.vi.txt` has one `[role] 日本語 // Tiếng Việt`
line per sentence and `## Title` lines for the chapters. `<name>.visuals.json`
next to it (or `--visuals`) gives the scenes; it is checked against the script
before anything is voiced.

Environment: QBANK_URL (default http://127.0.0.1:8765), TEXTTS_URL (default
http://127.0.0.1:8000), OPENCUT_BIN (default `opencut` on PATH, else
target/release|debug/opencut at the cargo workspace root).

Examples:
  python scripts/opencut_ptc.py check
  python scripts/opencut_ptc.py lesson --question 7323 --question 7514 \
      --out lessons/n2-nghe --render --burn-subtitles
  python scripts/opencut_ptc.py lesson --chapter 193 --limit 5 --out lessons/ch193
  python scripts/opencut_ptc.py lesson --script lessons/minna-05/minna-05.script.vi.txt \
      --out lessons/minna-05 --karaoke --mascot apps/intro/public/avatars/izumi --render
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import lesson_qc  # noqa: E402  same folder: reading dictionary, word candidates, engine check
from lesson_qc import _izumi  # noqa: E402  izumi_client, imported the same way lesson_qc does

REPO = Path(__file__).resolve().parent.parent
# Cargo workspace gốc (Chặng 5 · 5.1): target/ nằm ở gốc repo, không còn trong apps/opencut.
CARGO_ROOT = REPO.parents[1]
QBANK_URL = os.environ.get("QBANK_URL", "http://127.0.0.1:8765").rstrip("/")
TEXTTS_URL = (_izumi.env("TEXTTS_URL") or "http://127.0.0.1:8000").rstrip("/")
IMEJI_URL = os.environ.get("IMEJI_URL", "http://127.0.0.1:8001").rstrip("/")
IMEJI_EXE = Path(os.environ.get("IMEJI_EXE") or REPO.parent.parent / "services" / "imeji" / "dist" / "imeji.exe")
AIVIS_URL = os.environ.get("AIVIS_URL", "http://127.0.0.1:10101").rstrip("/")
# A kanji run that is not followed by furigana: textts has to guess its reading.
_KANJI_NO_RUBY = re.compile(r"(?<![一-鿿々])[一-鿿々]+(?![一-鿿々{])")
PAUSE_BETWEEN_QUESTIONS_MS = 1500

# Lines that carry speech: "[1] ...", "[0] ..." (narrator) or "1 ...".
_SPEECH = re.compile(r"^\s*\[?\d+\]?[\s　]*\S")
# QBank writes ruby as {漢字|かな}; textts wants 漢字{かな}.
_QBANK_RUBY = re.compile(r"\{([^{}|]+)\|([^{}|]+)\}")
# VoiceoverTracker bookmarks (`<bookmark mark="A"/>`) must be stripped before sending text to textts / AivisSpeech.
_BOOKMARK_TAG = re.compile(r"<bookmark\s+mark\s*=\s*['\"][^'\"]+['\"]\s*/?>")


class PtcError(RuntimeError):
    pass


class QuarantineError(PtcError):
    """The lesson needs a person (scenes still invalid): the job runner quarantines it (exit code 3)."""


def http_json(method: str, url: str, body: dict | None = None, timeout: int = 600):
    data = json.dumps(body).encode("utf-8") if body is not None else None
    request = urllib.request.Request(
        url, data=data, method=method, headers={"Content-Type": "application/json"}
    )
    try:
        with urllib.request.urlopen(request, timeout=timeout) as response:
            return json.loads(response.read().decode("utf-8"))
    except urllib.error.HTTPError as error:
        detail = error.read().decode("utf-8", "replace")[:400]
        raise PtcError(f"{method} {url} -> HTTP {error.code}: {detail}") from error
    except (urllib.error.URLError, OSError) as error:
        raise PtcError(f"cannot reach {url}: {error}") from error


def textts_call(name: str, method: str, path: str, body: dict | None = None, timeout: int = 600):
    """textts command `name` through the Izumi catalog (Izumi starts textts if it is off). No hub, no command in
    the catalog yet (textts never ran on this machine) or IZUMI_CLIENT=off: straight HTTP to TEXTTS_URL as before."""
    try:
        return _izumi.call_or(name, body, lambda: http_json(method, f"{TEXTTS_URL}{path}", body, timeout),
                              timeout=timeout)
    except _izumi.IzumiError as error:
        raise PtcError(f"{method} {TEXTTS_URL}{path} (via Izumi) -> {error}") from error


# ---- imeji ---------------------------------------------------------------


def imeji_ensure_running(timeout_s: float = 8.0) -> bool:
    """Deprecated (Phase 1B): imeji v1 (:8001) is closed; only starts if IMEJI_V1_ALLOW=1."""
    if os.environ.get("IMEJI_V1_ALLOW") != "1":
        return False
    try:
        http_json("GET", f"{IMEJI_URL}/v1/budget/status", timeout=2)
        return True
    except PtcError:
        pass
    if not IMEJI_EXE.exists():
        return False
    creation_flags = getattr(subprocess, "CREATE_NO_WINDOW", 0) | getattr(subprocess, "DETACHED_PROCESS", 0)
    subprocess.Popen(
        [str(IMEJI_EXE), "serve", "--no-browser", "--quiet"],
        cwd=str(IMEJI_EXE.parent.parent),
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        creationflags=creation_flags,
    )
    import time
    deadline = time.time() + timeout_s
    while time.time() < deadline:
        try:
            http_json("GET", f"{IMEJI_URL}/v1/budget/status", timeout=1)
            return True
        except PtcError:
            time.sleep(0.35)
    return False


def imeji_estimate(items: list[dict], tier: str = "batch_flash", bucket: str = "illustrations") -> dict:
    return http_json(
        "POST",
        f"{IMEJI_URL}/v1/assets/estimate",
        {"items": items, "tier": tier, "bucket": bucket, "request_source": "opencut"},
        timeout=30,
    )


def imeji_resolve(
    concept_id: str,
    *,
    style_preset: str = "minna_flat_v1",
    aspect_ratio: str = "16:9",
    policy: str = "reuse_or_queue",
    prompt_hint: str = "",
    allow_smart_crop: bool = True,
) -> dict:
    return http_json(
        "POST",
        f"{IMEJI_URL}/v1/assets/resolve",
        {
            "concept_id": concept_id,
            "prompt_hint": prompt_hint,
            "style_preset": style_preset,
            "aspect_ratio": aspect_ratio,
            "policy": policy,
            "bucket": "illustrations",
            "allow_smart_crop": allow_smart_crop,
        },
        timeout=30,
    )


def imeji_resolve_visuals(visuals_path: Path, policy: str = "cache_only") -> dict | None:
    """Resolve scene `concept_id` entries in visuals.json via imeji (0 VND cache-first)."""
    if not visuals_path.exists():
        return None
    imeji_ensure_running()
    try:
        data = json.loads(visuals_path.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return None
    scenes = data.get("scenes") or []
    targets = [s for s in scenes if s.get("concept_id") and not s.get("image")]
    if not targets:
        return None

    items = [
        {
            "concept_id": s["concept_id"],
            "style_preset": s.get("style_preset", "minna_flat_v1"),
            "aspect_ratio": s.get("aspect_ratio", "16:9"),
            "prompt_hint": s.get("prompt_hint", ""),
            "allow_smart_crop": True,
        }
        for s in targets
    ]
    est = imeji_estimate(items, tier="batch_flash", bucket="illustrations")
    resolved_count = 0
    for s in targets:
        try:
            res = imeji_resolve(
                s["concept_id"],
                style_preset=s.get("style_preset", "minna_flat_v1"),
                aspect_ratio=s.get("aspect_ratio", "16:9"),
                policy=policy,
                prompt_hint=s.get("prompt_hint", ""),
            )
            if res.get("status") == "resolved":
                paths = (res.get("asset") or {}).get("paths") or {}
                chosen = paths.get("webp") or paths.get("png")
                if chosen:
                    s["image"] = chosen
                    resolved_count += 1
        except PtcError:
            continue
    if resolved_count > 0:
        visuals_path.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    return {"estimate": est, "resolved": resolved_count, "total_targets": len(targets)}


# ---- QBank ---------------------------------------------------------------


def qbank_question(question_id: int) -> dict:
    return http_json("GET", f"{QBANK_URL}/api/questions/{int(question_id)}")


def qbank_chapter_questions(chapter_id: int, limit: int) -> list[dict]:
    items = http_json("GET", f"{QBANK_URL}/api/questions?limit=5000")
    items = items if isinstance(items, list) else items.get("items", [])
    found = [q for q in items if q.get("chapter_id") == chapter_id and q.get("transcript")]
    return found[:limit] if limit else found


def to_textts_ruby(text: str) -> str:
    return _QBANK_RUBY.sub(lambda m: f"{m.group(1)}{{{m.group(2)}}}", text)


_LEADING_ROLE = re.compile(r"^\s*\[?\d+\]?[\s　:：]*")


# QBank's Vietnamese often labels speakers ("Nam:", "Nữ:"); the subtitle needs only the words.
_SPEAKER_LABEL = re.compile(
    r"^\s*(Nam|Nữ|Người dẫn|Giáo viên|Học sinh|Thầy|Cô|Bố|Mẹ|Con|Anh|Chị)\s*\d*\s*[:：]\s*"
)


def _is_speech(line: str) -> bool:
    return bool(_SPEECH.match(line)) and not line.lstrip().startswith("[pause")


def _translations(question: dict, speech_lines: list[str]) -> list[str] | None:
    """One Vietnamese line per spoken line, or None when QBank's translation does not line up."""
    raw = [
        _SPEAKER_LABEL.sub("", _LEADING_ROLE.sub("", l)).strip()
        for l in (question.get("translation") or "").splitlines()
        if l.strip() and not l.lstrip().startswith("[pause")
    ]
    if not raw:
        return None
    if len(raw) != len(speech_lines):
        print(
            f"warning: question {question['id']}: {len(raw)} translation lines for "
            f"{len(speech_lines)} spoken lines; translation skipped",
            file=sys.stderr,
        )
        return None
    return raw


def build_script(questions: list[dict]) -> tuple[str, str, list[int]]:
    """The textts script, the same script with ` // translation` for OpenCut,
    and the speech-line index where each question starts."""
    plain: list[str] = []
    translated: list[str] = []
    starts: list[int] = []
    speech = 0
    for position, question in enumerate(questions):
        transcript = (question.get("transcript") or "").strip()
        if not transcript:
            raise PtcError(f"question {question['id']} has no transcript (not a listening question?)")
        if position:
            plain.append(f"[pause={PAUSE_BETWEEN_QUESTIONS_MS}]")
            translated.append(f"[pause={PAUSE_BETWEEN_QUESTIONS_MS}]")
        starts.append(speech)
        lines = [l.rstrip() for l in to_textts_ruby(transcript).splitlines() if l.strip()]
        spoken = [l for l in lines if _is_speech(l)]
        tr = _translations(question, spoken)
        index = 0
        for line in lines:
            plain.append(line)
            if _is_speech(line):
                translated.append(f"{line} // {tr[index]}" if tr else line)
                index += 1
                speech += 1
            else:
                translated.append(line)
    return "\n".join(plain) + "\n", "\n".join(translated) + "\n", starts


def parse_lesson_script(path: Path) -> tuple[str, str, list[tuple[str, int]]]:
    """A lesson script -> (script for textts, script with ` // translation` for OpenCut,
    chapters as (title, index of the first spoken line)). Both `## Title` and `# Chặng N: Title`
    (or `# N. Title` / `# Phần N: Title`) start a chapter at the next spoken line."""
    plain: list[str] = []
    translated: list[str] = []
    chapters: list[tuple[str, int]] = []
    speech = 0
    pending: str | None = None
    _single_hash_chapter = re.compile(r"^#\s*(?:Chặng|Phần|Chương|Bước|Section|Chapter|第\s*\d+|\d+[\.\):：])\b", re.IGNORECASE)
    for raw in path.read_text(encoding="utf-8").splitlines():
        line = raw.rstrip()
        stripped = line.strip()
        if not stripped:
            continue
        if stripped.startswith("##"):
            pending = stripped.lstrip("#").strip()
            continue
        if stripped.startswith("#"):
            if _single_hash_chapter.match(stripped):
                pending = stripped.lstrip("#").strip()
            continue
        if _is_speech(line):
            if pending is not None:
                chapters.append((pending, speech))
                pending = None
            spoken_part = _BOOKMARK_TAG.sub("", to_textts_ruby(line.split(" // ", 1)[0])).rstrip()
            plain.append(spoken_part)
            translated.append(_BOOKMARK_TAG.sub("", to_textts_ruby(line)))
            speech += 1
        else:  # [pause=...], [sfx=...], [bgm=...]
            plain.append(line)
            translated.append(line)
    if not speech:
        raise PtcError(f"{path}: no spoken lines")
    return "\n".join(plain) + "\n", "\n".join(translated) + "\n", chapters


def add_chapter_markers(project_path: Path, chapters: list[tuple[str, int]]) -> int:
    """One `chapter` marker per chapter, at its first spoken line's cue; the first one at 0:00 (YouTube needs it)."""
    project = json.loads(project_path.read_text(encoding="utf-8"))
    cues = project.get("subtitles", [])
    markers = project.setdefault("markers", [])
    if chapters:
        # Remove default 'intro' chapter marker at 0:00 so the first script chapter owns 0:00 cleanly
        markers[:] = [
            m for m in markers
            if not (m.get("kind") == "chapter" and float(m.get("time", -1)) == 0.0 and str(m.get("label", "")).lower() == "intro")
        ]
    for n, (title, first_line) in enumerate(chapters):
        if first_line >= len(cues):
            raise PtcError(f"chapter {title!r} starts at line {first_line}, but the project has {len(cues)} subtitles")
        markers.append({"time": 0.0 if n == 0 else round(cues[first_line]["start"], 3), "kind": "chapter", "label": title})
    markers.sort(key=lambda m: m["time"])
    project_path.write_text(json.dumps(project, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    return len(chapters)


def apply_chapters(script: Path, project_path: Path) -> int:
    """Puts the script's `##` chapters in a project that is already voiced (no new voice or render), and
    rewrites `<name>.markers.json` beside it, as `opencut render` does."""
    _, _, chapters = parse_lesson_script(script)
    project = json.loads(project_path.read_text(encoding="utf-8"))
    old_markers = project.get("markers", [])
    outro_markers = [
        m for m in old_markers
        if m.get("kind") == "chapter" and str(m.get("label", "")).lower() == "outro"
    ]
    project["markers"] = [m for m in old_markers if m.get("kind") != "chapter"] + outro_markers
    project_path.write_text(json.dumps(project, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    add_chapter_markers(project_path, chapters)
    project = json.loads(project_path.read_text(encoding="utf-8"))
    clips = [a for a in project.get("audio", []) if a.get("duration")]
    duration = max((a.get("start", 0) + a["duration"] for a in clips), default=0)
    out = project_path.with_name(re.sub(r"\.project\.json$|\.json$", "", project_path.name) + ".markers.json")
    out.write_text(json.dumps({"title": project.get("title", ""), "duration_seconds": duration, "markers": project["markers"]},
                              ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    return len(chapters)


def lesson_node(*args: str) -> subprocess.CompletedProcess:
    env = tool_env()
    node = env.get("OPENCUT_NODE") or shutil.which("node")
    if not node:
        raise PtcError("needs Node.js (node 22+ on PATH, or OPENCUT_NODE)")
    script = REPO / "apps" / "intro" / "scripts" / "lesson.ts"
    return subprocess.run([node, str(script), *args], cwd=script.parent.parent, env=env,
                          capture_output=True, text=True, encoding="utf-8", errors="replace")


def check_scenes(visuals: str, script: Path) -> list[str]:
    """`lesson check` of the scenes against the (unvoiced) script: returns its warnings; errors raise."""
    done = lesson_node("check", str(Path(visuals).resolve()), str(script.resolve()))
    text = (done.stdout + done.stderr).strip()
    if done.returncode != 0:
        raise PtcError("the scenes do not fit the script:\n" + text)
    return [l for l in text.splitlines() if l.startswith("warning")]


# ---- textts --------------------------------------------------------------


# Engine của bước tts: "python" (mặc định, gọi textts trực tiếp) hoặc "rust" (`izumi pipeline tts`, có cache).
# main() đặt hai biến này từ cờ --engine và --out trước khi dựng bài. Vòng QC vẫn chạy ở Python.
TTS_ENGINE = "python"
TTS_OUT_DIR: Path | None = None
TTS_RESULT_MARK = "IZUMI_TTS_RESULT "


def _resolve_tts_engine(cli_engine: str | None) -> str:
    """Chọn engine tts: ưu tiên cờ `--engine`, sau đó biến `IZUMI_TTS_ENGINE`, mặc định `python`."""
    if cli_engine:
        return cli_engine
    env_engine = os.environ.get("IZUMI_TTS_ENGINE", "").strip().lower()
    if not env_engine:
        return "python"
    if env_engine in ("python", "rust"):
        return env_engine
    raise PtcError(f"IZUMI_TTS_ENGINE không hợp lệ: {env_engine!r} (chỉ nhận 'python' hoặc 'rust')")


def _rust_dialogue(body: dict, filename: str) -> dict:
    """Tổng hợp qua bản Rust (`izumi pipeline tts`): Rust lấy từ điển, kiểm cache, gọi textts một lần, tải file.
    Trả về cùng dạng như `textts_call`, với `files` trỏ tới file đã nằm trong thư mục bài."""
    if TTS_OUT_DIR is None:
        raise PtcError("engine rust cần thư mục bài (TTS_OUT_DIR chưa được đặt)")
    TTS_OUT_DIR.mkdir(parents=True, exist_ok=True)
    request_path = TTS_OUT_DIR / f"{filename}.tts-request.json"
    request_path.write_text(json.dumps(body, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    binary = (
        (os.environ.get("IZUMI_RUST_BIN") or "").strip()
        or (os.environ.get("IZUMI_BIN") or "").strip()
        or "izumi"
    )
    cmd = [binary, "pipeline", "tts", "--body", str(request_path), "--out-dir", str(TTS_OUT_DIR),
           "--name", filename, "--textts-url", TEXTTS_URL]
    try:
        proc = subprocess.run(cmd, cwd=REPO, capture_output=True, text=True, encoding="utf-8", errors="replace",
                              check=False)
    except FileNotFoundError as error:
        raise PtcError(f"không tìm thấy '{binary}' cho --engine rust (đặt IZUMI_RUST_BIN)") from error
    if proc.stderr:
        sys.stderr.write(proc.stderr)
    marks = [line for line in proc.stdout.splitlines() if line.startswith(TTS_RESULT_MARK)]
    if proc.returncode != 0 or not marks:
        raise PtcError(f"textts (engine rust) lỗi, exit {proc.returncode}: {proc.stderr.strip()[-400:]}")
    result = json.loads(marks[-1][len(TTS_RESULT_MARK):])
    if not result.get("ok"):
        raise PtcError(f"textts refused the script: {result}")
    return result


def textts_dialogue(title: str, filename: str, script: str, roles: dict | None = None, level: str | None = None, speed: float = 1.0) -> dict:
    body = {
        "title": title,
        "filename": filename,
        "script": script,
        "options": {"srt": True, "slow": False, "worksheet": False, "format": "mp3"},
    }
    if roles:
        body["roles"] = roles
    if level and speed == 0:  # only slow down by JLPT level when --speed 0 is explicitly passed
        body["options"]["level"] = level
    else:
        body["timing"] = {"same_speaker_gap_ms": 1300, "turn_gap_ms": 1800}
    if TTS_ENGINE == "rust":
        result = _rust_dialogue(body, filename)
    else:
        try:
            result = textts_call("textts.generate_dialogue", "POST", "/api/v1/dialogue", body)
        except PtcError as error:
            if "HTTP 500" in str(error):
                ffmpeg_dir = tool_env().get("OPENCUT_FFMPEG_DIR")
                hint = (f"; restart textts with {ffmpeg_dir} on PATH" if ffmpeg_dir
                        else "; restart textts with an ffmpeg binary on PATH (see `opencut env`)")
                raise PtcError(f"textts failed to build audio (HTTP 500): it most likely cannot find ffmpeg{hint}") from error
            raise
    if not result.get("ok"):
        raise PtcError(f"textts refused the script: {result}")
    return result


def textts_outputs(result: dict, dest: Path) -> tuple[Path, Path, Path]:
    """The audio, subtitles and timeline textts made. Uses the file when this machine has it (textts on
    the host); otherwise downloads it from textts' /files/ URL into `dest`, so the pipeline also runs in a
    container, where textts' folder path does not exist."""
    files = result.get("files", {})
    dest.mkdir(parents=True, exist_ok=True)
    found: list[Path] = []
    for key, ext in (("audio", ".mp3"), ("srt", ".srt"), ("timeline_json", ".timeline.json")):
        local = Path(files[key]) if files.get(key) else Path(result["folder"]) / f"{result['filename']}{ext}"
        if local.exists():
            found.append(local)
            continue
        url = files.get(f"{key}_url")
        if not url:
            raise PtcError(f"textts did not write {local}, and gave no download URL for it")
        # textts reports http://127.0.0.1:8000/files/...; fetch it from the TEXTTS_URL this run uses instead.
        target = dest / local.name
        request_url = TEXTTS_URL + urllib.parse.urlparse(url).path
        try:
            with urllib.request.urlopen(request_url, timeout=120) as response:
                target.write_bytes(response.read())
        except (urllib.error.URLError, OSError) as error:
            raise PtcError(f"cannot download {request_url}: {error}") from error
        found.append(target)
    return found[0], found[1], found[2]


def textts_check_audio(script: str, roles: dict | None, threshold: float) -> dict:
    """textts listens back to every line and scores it against the script (`results[]` with ok/score/heard)."""
    body: dict = {"script": script, "engine": "aivis", "threshold": threshold}
    if roles:
        body["roles"] = roles
    for attempt in range(3):
        try:
            return textts_call("textts.check_audio", "POST", "/api/v1/check-audio", body, timeout=900)
        except PtcError as error:
            msg = str(error)
            if attempt < 2 and "HTTP 500" in msg and ("WinError 2" in msg or ".part.wav" in msg):
                time.sleep(1)
                continue
            raise
    raise AssertionError("unreachable")


def _line_key(line: str, roles: dict | None, level: str | None, threshold: float, readings: dict[str, str]) -> str:
    """Cache key of one line's listen-back result. The readings count only when they occur in the line:
    teaching a reading changes the lines that contain its word, not the whole lesson."""
    relevant = {k: v for k, v in sorted(readings.items()) if k in line}
    raw = json.dumps([line, roles, level, threshold, relevant], ensure_ascii=False, sort_keys=True)
    return hashlib.sha1(raw.encode("utf-8")).hexdigest()


def textts_check_cached(script: str, roles: dict | None, level: str | None, threshold: float, cache_path: Path) -> dict:
    """The listen-back check (textts `check-audio`) with a per-line cache in cache_path: only the spoken lines
    whose key is new are sent to textts; the rest reuse their earlier result. The result has the same shape
    as textts_check_audio(script, ...)."""
    lines = [l.rstrip() for l in script.splitlines() if _is_speech(l)]
    readings = lesson_qc.textts_readings(TEXTTS_URL)
    keys = [_line_key(l, roles, level, threshold, readings) for l in lines]
    cache: dict = json.loads(cache_path.read_text(encoding="utf-8")) if cache_path.exists() else {}
    missing = [i for i, k in enumerate(keys) if k not in cache]
    if missing:
        fresh = textts_check_audio("\n".join(lines[i] for i in missing) + "\n", roles, threshold)
        found = fresh.get("results", [])
        if len(found) == len(missing):
            for i, r in zip(missing, found):
                cache[keys[i]] = r
        else:  # textts counted the lines differently: check the whole script and keep what it says
            full = textts_check_audio(script, roles, threshold).get("results", [])
            if len(full) != len(lines):
                raise PtcError(f"textts checked {len(full)} lines, the script has {len(lines)}")
            for k, r in zip(keys, full):
                cache[k] = r
    cache_path.parent.mkdir(parents=True, exist_ok=True)
    tmp = cache_path.with_suffix(".tmp")
    tmp.write_text(json.dumps({k: cache[k] for k in keys}, ensure_ascii=False, indent=1), encoding="utf-8")
    tmp.replace(cache_path)
    results = [cache[k] for k in keys]
    suspicious = [r for r in results if not r.get("ok")]
    return {"ok": not suspicious, "checked": len(results), "results": results, "suspicious": suspicious,
            "cached": len(keys) - len(missing), "sent": len(missing)}


def textts_preview(script: str) -> list[dict]:
    """textts' own furigana suggestions per line (`items[]` with `display`, `annotated`, `reading`)."""
    return textts_call("textts.preview_script", "POST", "/api/v1/preview-script", {"script": script},
                       timeout=120).get("items", [])


def unannotated_lines(script: str) -> list[str]:
    """Spoken lines with kanji but no furigana: the voice guesses those readings."""
    return [l.strip() for l in script.splitlines() if _is_speech(l) and _KANJI_NO_RUBY.search(l)]


def voice_with_qc(script: str, roles: dict | None, args: argparse.Namespace, title: str, name: str) -> tuple[dict, dict]:
    """Voices the script, has textts listen back to each line, and where a line is read wrong teaches
    textts the kanji words of that line (from the script's furigana) and voices the script again."""
    if args.no_qc:
        return textts_dialogue(title, name, script, roles, args.level, getattr(args, "speed", 1.0)), {"skipped": True}
    attempts = max(1, args.max_attempts)
    history: list[dict] = []
    taught: set[tuple[str, str]] = set()
    result: dict = {}
    for attempt in range(1, attempts + 1):
        result = textts_dialogue(title, name, script, roles, args.level, getattr(args, "speed", 1.0))
        qc = textts_check_cached(script, roles, args.level, args.qc_threshold, Path(args.out) / f"{name}.qc-lines.json")
        def _is_short_utterance(display: str) -> bool:
            plain = re.sub(r"\{[^}]*\}|[。、！？「」『』・\s]", "", display or "")
            return len(plain) < 5
        suspects = [r for r in qc.get("results", []) if not r.get("ok") and not _is_short_utterance(r.get("display") or "")]
        entry = {"attempt": attempt, "checked": qc.get("checked"),
                 "suspicious": [{"id": r.get("id"), "display": r.get("display"), "heard": r.get("heard"),
                                 "score": r.get("score")} for r in suspects]}
        history.append(entry)
        if not suspects:
            return result, {"ok": True, "attempts": attempt, "history": history}
        pairs = [p for r in suspects for p in lesson_qc.word_candidates(r.get("display") or "")]
        new_pairs = [p for p in dict.fromkeys(pairs) if p not in taught]
        if not new_pairs:  # every word was already taught: voicing again would change nothing
            break
        taught.update(new_pairs)
        entry["readings_added"] = lesson_qc.add_readings(new_pairs, TEXTTS_URL)
        if not entry["readings_added"]:
            break
    return result, {"ok": False, "attempts": len(history), "history": history}


def run_engine_qc(project: Path, voices: Path) -> dict:
    """AivisSpeech's own reading of every line vs the furigana (lesson_qc engine). Teaches the readings
    it finds; `retry` is True only when the reading dictionary actually changed (a voice again can help)."""
    before = lesson_qc.textts_readings(TEXTTS_URL)
    code = lesson_qc.engine(project, voices, AIVIS_URL, fix=True)
    if code == 2:
        return {"ok": None, "note": "AivisSpeech did not answer; engine check skipped", "retry": False}
    after = lesson_qc.textts_readings(TEXTTS_URL)
    return {"ok": code == 0, "retry": after != before, "readings_added": sorted(set(after) - set(before))}


# ---- OpenCut -------------------------------------------------------------


_ENV_CACHE: dict | None = None


def opencut_env() -> dict:
    """`opencut env --json`: the FFmpeg binaries, Node and what is missing. Printed even when it exits 1."""
    cmd = [find_opencut(), "env"]
    done = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", errors="replace")
    try:
        return json.loads(done.stdout)
    except json.JSONDecodeError as error:
        raise PtcError(f"`opencut env` printed no report: {done.stderr.strip() or error}") from error


def tool_env() -> dict:
    """The process environment with the resolved ffmpeg/ffprobe/node folders first on PATH, so every
    child (lesson.ts, `lesson words`, opencut) uses the same binaries the report names. Cached."""
    global _ENV_CACHE
    if _ENV_CACHE is not None:
        return _ENV_CACHE
    env = dict(os.environ)
    try:
        report = opencut_env()
    except PtcError:
        _ENV_CACHE = env  # no opencut yet: fall back to the plain environment (check() reports it)
        return env
    folders: list[str] = []
    for proto_dir in (Path.home() / ".proto" / "bin", Path.home() / ".proto" / "shims"):
        if proto_dir.is_dir():
            folders.append(str(proto_dir))
    for key in ("ffmpeg", "ffprobe", "node"):
        tool = report.get(key)
        if tool and tool.get("path"):
            folders.append(str(Path(tool["path"]).parent))
            env[f"OPENCUT_{key.upper()}"] = tool["path"]  # what the Python and TS helpers read
            if key == "ffmpeg":
                env["OPENCUT_FFMPEG_DIR"] = str(Path(tool["path"]).parent)
    env["PATH"] = os.pathsep.join(dict.fromkeys(folders + [env.get("PATH", "")]))
    _ENV_CACHE = env
    return env


def find_opencut() -> str:
    env = os.environ.get("OPENCUT_BIN")
    if env:
        return env
    on_path = shutil.which("opencut")
    if on_path:
        return on_path
    for profile in ("release", "debug"):
        for name in ("opencut.exe", "opencut"):
            candidate = CARGO_ROOT / "target" / profile / name
            if candidate.exists():
                return str(candidate)
    raise PtcError("opencut not found: build it (`cargo build -p opencut-cli`) or set OPENCUT_BIN")


def run(cmd: list[str]) -> None:
    done = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", errors="replace", env=tool_env())
    if done.returncode != 0:
        raise PtcError(f"{' '.join(cmd[:3])} failed:\n{done.stderr.strip() or done.stdout.strip()}")


def apply_visuals(
    project: Path,
    visuals: str,
    karaoke: bool = False,
    *,
    scene_cache: bool = False,
    cache_dir: str | None = None,
) -> None:
    """Renders the lesson's scenes (apps/intro `lesson build`) and makes them the project's picture."""
    if karaoke:
        # Run mandatory faster-whisper (int8) to generate `<name>.words.json` for karaoke timing.
        import lesson_qc  # noqa: PLC0415

        res = lesson_qc.pron_data(project.resolve(), None, fix=False, transcribe=True)
        if res.get("error"):
            raise PtcError(f"faster-whisper words timing failed: {res['error']}")
    extra: list[str] = []
    if karaoke:
        extra.append("--captions")
    use_cache = scene_cache or os.environ.get("OPENCUT_SCENE_CACHE") == "1"
    if use_cache and karaoke:
        # Hash phía Rust (izumi scene-plan) chưa gồm captions/karaoke: không dựng plan sai nhãn.
        raise PtcError("karaoke và scene cache không dùng chung được (PR 2): tắt một trong hai")
    plan_path: Path | None = None
    if use_cache:
        import scene_cache as sc_mod  # noqa: PLC0415

        # Mục 5.3 PR 2: `izumi scene-plan` (Rust) ghi plan trước khi dựng; lesson.ts chỉ đọc plan này.
        name = project.name[: -len(".project.json")] if project.name.endswith(".project.json") else project.stem
        plan_path = project.resolve().parent / f"{name}.scene-plan.json"
        resolved_cache = Path(cache_dir).resolve() if cache_dir else sc_mod.DEFAULT_CACHE_DIR
        izumi_scene_plan(
            "--visuals", str(Path(visuals).resolve()),
            "--project", str(project.resolve()),
            "--cache-dir", str(resolved_cache),
            "--out", str(plan_path),
            "--opencut-dir", str(REPO),
        )
        extra += ["--scene-cache", "--scene-plan", str(plan_path), "--cache-dir", str(resolved_cache)]

    t0 = time.monotonic()
    done = lesson_node("build", str(Path(visuals).resolve()), str(project.resolve()), *extra)
    duration_ms = int((time.monotonic() - t0) * 1000)
    if done.returncode != 0:
        raise PtcError("lesson visuals failed:\n" + (done.stderr.strip() or done.stdout.strip()))
    if plan_path is not None:
        # Plan không được cũ: mã nguồn đổi giữa lúc dựng thì dừng, không gắn nhãn sai.
        izumi_scene_plan("--verify", str(plan_path))
        plan = json.loads(plan_path.read_text(encoding="utf-8"))
        record_scene_metrics(project.stem.replace(".project", ""), duration_ms, plan)
        max_gb = float(os.environ.get("OPENCUT_SCENE_CACHE_MAX_GB", "10.0"))
        if max_gb > 0:
            import opencut_db  # noqa: PLC0415
            import scene_cache as sc_mod  # noqa: PLC0415

            store = sc_mod.SceneCacheStore(
                Path(cache_dir).resolve() if cache_dir else sc_mod.DEFAULT_CACHE_DIR,
                max_bytes=int(max_gb * 1024 * 1024 * 1024),
                db_path=opencut_db.DEFAULT_DB,
            )
            store.prune_lru(max_bytes=store.max_bytes)


def izumi_scene_plan(*args: str) -> dict:
    """Chạy `izumi scene-plan ...`; lỗi thì dừng ngay (không có đường băm dự phòng)."""
    izumi = os.environ.get("IZUMI_BIN") or shutil.which("izumi")
    if not izumi:
        raise PtcError("scene cache cần binary `izumi` (cargo build -p izumi-cli, hoặc đặt IZUMI_BIN)")
    done = subprocess.run(
        [izumi, "scene-plan", *args],
        capture_output=True, text=True, encoding="utf-8", errors="replace", env=tool_env(),
    )
    if done.returncode != 0:
        raise PtcError("izumi scene-plan failed:\n" + (done.stderr.strip() or done.stdout.strip()))
    lines = done.stdout.strip().splitlines()
    return json.loads(lines[-1]) if lines else {}


def record_scene_metrics(job_id: str, duration_ms: int, plan: dict) -> None:
    """Ghi số đo render (`duration_ms`, `cache_hit_rate`) vào `job_steps`; lỗi không làm hỏng bài."""
    try:
        import opencut_db  # noqa: PLC0415

        scenes = plan.get("scenes") or []
        hits = int(plan.get("hits", 0))
        total = len(scenes)
        saved = sum(int(s.get("duration_frames", 0)) for s in scenes if s.get("cached"))
        opencut_db.record_job_step(
            job_id,
            "render",
            status="done",
            duration_ms=int(duration_ms),
            cache_hit_rate=(hits / total) if total else 0.0,
            details={
                "hits": hits,
                "misses": int(plan.get("misses", total - hits)),
                "saved_frames": saved,
                "total_frames": int(plan.get("total_frames", 0)),
                "aspect_ratio": plan.get("aspect_ratio", "16:9"),
            },
            db_path=opencut_db.DEFAULT_DB,
        )
    except Exception as exc:  # noqa: BLE001
        print(f"[scene_cache] metrics skipped: {exc}", file=sys.stderr)


def _factory_track(args: argparse.Namespace, name: str, out: Path, status: str, **kwargs) -> None:
    """Optionally record lesson stage transitions into `workspace/opencut.db` (non-blocking)."""
    db_arg = getattr(args, "factory_db", None)
    if not db_arg and os.environ.get("OPENCUT_FACTORY_TRACK") != "1":
        return
    try:
        import factory_state

        db = factory_state.FactoryStateDB(db_arg or factory_state.DEFAULT_DB)
        aspect = "9:16" if getattr(args, "short", False) else "16:9"
        db.upsert_lesson(
            name,
            title=getattr(args, "title", None) or name,
            level=getattr(args, "level", None) or "N5",
            aspect=aspect,
            lesson_dir=str(out.resolve()),
            status=status,
            agent="opencut_ptc",
        )
        db.transition(name, status, agent="opencut_ptc", **kwargs)
        cache_report_path = out / f"{name}.render-cache.json"
        if cache_report_path.exists():
            db.record_render_cache(
                name,
                json.loads(cache_report_path.read_text(encoding="utf-8")),
                aspect=aspect,
            )
    except Exception as exc:  # noqa: BLE001
        print(f"[factory_state] skipped: {exc}", file=sys.stderr)


def add_question_markers(project_path: Path, questions: list[dict], starts: list[int]) -> int:
    """One `question` marker per question, at its first spoken line's cue (intro offset included)."""
    project = json.loads(project_path.read_text(encoding="utf-8"))
    cues = project.get("subtitles", [])
    markers = project.setdefault("markers", [])
    for question, first_line in zip(questions, starts):
        if first_line >= len(cues):
            raise PtcError(
                f"question {question['id']} starts at line {first_line}, but the project has {len(cues)} subtitles"
            )
        markers.append(
            {
                "time": round(cues[first_line]["start"], 3),
                "kind": "question",
                "label": question.get("code") or f"Q{question['id']}",
                "ref": f"qbank:{question['id']}",
            }
        )
    markers.sort(key=lambda m: m["time"])
    project_path.write_text(json.dumps(project, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    return len(questions)


def make_lesson(args: argparse.Namespace) -> dict:
    """Builds the lesson; when the engine check finds a line it can fix (a reading now taught), builds it
    again, up to --max-attempts times, so the teacher only sees what the pipeline could not repair."""
    attempts = max(1, args.max_attempts)
    for n in range(1, attempts + 1):
        out = _build_once(args, last=(n == attempts))
        if not out.pop("_retry", False):
            out["qc"]["build_attempts"] = n
            return out
        print(f"attempt {n}: the engine check taught textts new readings; building the lesson again", file=sys.stderr)
    raise AssertionError("unreachable")


def _resolve_scenes_arg(args: argparse.Namespace) -> None:
    """With --script and no --visuals: use the scenes file next to the script when there is one."""
    if args.script and not args.visuals:
        from_script = Path(args.script).resolve()
        base = re.sub(r"\.script(\.vi)?\.txt$|\.txt$", "", from_script.name)
        sibling = from_script.with_name(f"{base}.visuals.json")
        if sibling.exists():
            args.visuals = str(sibling)


def stage_tts(args: argparse.Namespace, out: Path, name: str) -> dict:
    """Stage `tts`: the script (QBank questions, or a lesson file) voiced by textts, with the listen-back QC.
    Returns what the later stages need; the caller keeps it in <name>.tts.json."""
    chapters: list[tuple[str, int]] = []
    from_script = Path(args.script).resolve() if args.script else None
    if from_script:
        if not from_script.exists():
            raise PtcError(f"no such script: {from_script}")
        questions: list[dict] = []
    elif args.question:
        questions = [qbank_question(i) for i in args.question]
    elif args.chapter is not None:
        questions = qbank_chapter_questions(args.chapter, args.limit)
    else:
        raise PtcError("give --question <id> (repeatable) or --chapter <id>")
    if not questions and not from_script:
        raise PtcError("no listening questions found")
    if not args.dry_run and not _izumi.routable("textts.generate_dialogue"):  # via Izumi: it starts textts itself
        try:
            http_json("GET", f"{TEXTTS_URL}/api/v1/health", timeout=5)
        except PtcError as error:
            raise PtcError(f"textts preflight failed at {TEXTTS_URL}: {error}") from error

    warnings: list[str] = []
    starts: list[int] = []
    if from_script:
        script, script_tr, chapters = parse_lesson_script(from_script)
        if args.visuals and args.visuals != "auto":
            # Before any voice is made: scenes that do not fit the script are found here, not after a render.
            warnings = check_scenes(args.visuals, from_script)
    else:
        script, script_tr, starts = build_script(questions)
    (out / f"{name}.script.txt").write_text(script, encoding="utf-8")
    # With --script the input is never overwritten (it may live in this folder and holds the `##` chapter
    # lines); what OpenCut imports is a cleaned copy beside it.
    translated_path = out / (f"{name}.import.txt" if from_script else f"{name}.script.vi.txt")
    translated_path.write_text(script_tr, encoding="utf-8")
    if args.dry_run:
        return {"dry_run": True, "questions": [q["id"] for q in questions], "chapters": [c[0] for c in chapters],
                "warnings": warnings, "script": str(out / f"{name}.script.txt"),
                "unannotated_lines": unannotated_lines(script)[:20], "qc": {}}

    roles = None
    voices = Path(args.voices) if args.voices else REPO / "scripts" / "lesson_voices.json"
    if from_script and voices.exists():
        roles = json.loads(voices.read_text(encoding="utf-8"))
    qc: dict = {"unannotated_lines": unannotated_lines(script)[:20]}
    result, voice_qc = voice_with_qc(script, roles, args, args.title or name, name)
    qc["voice"] = voice_qc
    audio, srt, timeline = textts_outputs(result, out / "textts")
    manifest_path: str | None = None
    audio_queries_path: str | None = None
    try:
        from vislib.timelock import (
            build_audio_manifest_from_timeline,
            clean_text_for_tts,
            mora_timings_from_audio_query,
            moras_from_audio_query,
            parse_script_lines_for_manifest,
        )

        parsed_lines = parse_script_lines_for_manifest(translated_path)
        # Optionally fetch per-line AivisSpeech `/audio_query` JSON (mora consonant/vowel timings)
        queries: list[dict] = []
        if roles and parsed_lines:
            known = lesson_qc.textts_readings(TEXTTS_URL)
            for ln in parsed_lines:
                voice = (roles.get(str(ln.get("role", "1"))) or roles.get("1") or {}).get("voice")
                if not voice:
                    queries = []
                    break
                spoken = clean_text_for_tts(ln.get("text", ""))
                for w in sorted(known, key=len, reverse=True):
                    spoken = spoken.replace(w, known[w])
                req = urllib.request.Request(
                    f"{AIVIS_URL}/audio_query?" + urllib.parse.urlencode({"text": spoken, "speaker": voice}),
                    method="POST",
                )
                try:
                    queries.append(json.load(urllib.request.urlopen(req, timeout=8)))
                except Exception:  # noqa: BLE001
                    queries = []
                    break
        if queries:
            aq_file = out / f"{name}.audio_queries.json"
            aq_file.write_text(json.dumps(queries, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
            audio_queries_path = str(aq_file)

        manifest_file = out / f"{name}.audio_manifest.json"
        manifest = build_audio_manifest_from_timeline(timeline, parsed_lines, name)
        if queries:
            for u, aq in zip(manifest.utterances, queries):
                if isinstance(aq, dict) and aq.get("accent_phrases"):
                    u.words = moras_from_audio_query(aq, utterance_start_s=u.start_s)
                    u.moras = mora_timings_from_audio_query(aq, utterance_start_s=u.start_s)
        manifest.save(manifest_file)
        manifest_path = str(manifest_file)
    except Exception as exc:  # noqa: BLE001
        print(f"[timelock] could not write audio_manifest.json: {exc}", file=sys.stderr)
    return {"dry_run": False, "name": name, "title": args.title or name, "questions": questions,
            "starts": starts, "chapters": [list(c) for c in chapters], "translated": str(translated_path),
            "audio": str(audio), "srt": str(srt), "timeline": str(timeline),
            "audio_manifest": manifest_path,
            "audio_queries": audio_queries_path,
            "duration_s": result.get("duration_s"), "warnings": warnings, "qc": qc}


def _asset_static_rel(clip: Path) -> str:
    """Convert an asset path under assets/ to a Remotion staticFile-relative path."""
    return clip.resolve().relative_to((REPO / "assets").resolve()).as_posix()


def ensure_hook_and_broll(visuals_path: Path | None, intro_path: Path | None, aspect: str = "16:9", topic: str | None = None) -> None:
    """Non-destructively fill missing Hook video_bg in intro.json and B-roll background in visuals.json."""
    try:
        import opencut_scenes
    except ImportError:
        return

    if intro_path and intro_path.exists() and intro_path.suffix.lower() == ".json":
        try:
            intro_data = json.loads(intro_path.read_text(encoding="utf-8"))
        except (OSError, UnicodeDecodeError, json.JSONDecodeError):
            intro_data = None
        if isinstance(intro_data, dict) and not intro_data.get("video_bg"):
            hook = opencut_scenes.pick_video_asset(kind="hooks", topic=topic, aspect=aspect)
            if hook:
                intro_data["video_bg"] = _asset_static_rel(hook)
                intro_path.write_text(json.dumps(intro_data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")

    if visuals_path and visuals_path.exists():
        try:
            vis_data = json.loads(visuals_path.read_text(encoding="utf-8"))
        except (OSError, json.JSONDecodeError):
            return
        scenes = vis_data.get("scenes") if isinstance(vis_data, dict) else None
        if not isinstance(scenes, list):
            return
        has_mp4 = any(isinstance(s, dict) and isinstance(s.get("background"), str) and s["background"].lower().endswith(".mp4") for s in scenes)
        if has_mp4:
            return
        broll = opencut_scenes.pick_video_asset(kind="broll", topic=topic, aspect=aspect)
        if not broll:
            return
        rel = _asset_static_rel(broll)
        injected = 0
        for s in scenes:
            if not isinstance(s, dict) or s.get("template") != "vn":
                continue
            if s.get("background") is None or s.get("broll") == "auto":
                s["background"] = rel
                s.pop("broll", None)
                injected += 1
                if injected >= 2:
                    break
        if injected:
            visuals_path.write_text(json.dumps(vis_data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


def check_vislib_submission(out: Path, visuals_path: Path | None = None, strict: bool = False) -> dict:
    """Verify `make_visuals.py` exists, imports `scripts.vislib` (or legacy `_vislib`), and is not stale vs visuals JSON."""
    mv = out / "make_visuals.py"
    if not mv.exists():
        msg = f"[vislib] CANH BAO: Thieu {mv} (quy chuan nha kho tong yeu cau nop make_visuals.py import scripts.vislib)."
        if strict:
            raise PtcError(msg)
        print(msg, file=sys.stderr)
        return {"ok": False, "reason": "missing_make_visuals_py", "path": str(mv)}
    text = mv.read_text(encoding="utf-8", errors="replace")
    uses_vislib = ("scripts.vislib" in text) or ("_vislib" in text)
    if not uses_vislib:
        msg = f"[vislib] CANH BAO: {mv} chua import tu scripts.vislib."
        if strict:
            raise PtcError(msg)
        print(msg, file=sys.stderr)
        return {"ok": False, "reason": "missing_vislib_import", "path": str(mv)}
    stale = False
    if visuals_path is not None and visuals_path.exists():
        stale = (visuals_path.stat().st_mtime + 1.0) < mv.stat().st_mtime
        if stale:
            print(f"[vislib] CANH BAO: {mv.name} moi hon {visuals_path.name}; hay chay lai `python {mv}` de dong bo.",
                  file=sys.stderr)
    return {
        "ok": True,
        "legacy_shim": "_vislib" in text and "scripts.vislib" not in text,
        "stale": stale,
        "path": str(mv),
    }


def stage_scenes(args: argparse.Namespace, out: Path, name: str, state: dict) -> dict:
    """Stage `scenes`: import the voice into a project, draw the scenes, the mascot and the markers, then the
    engine check. With --visuals auto the scenes Claude wrote are kept when the cue count has not changed,
    so editing a line does not call Claude again. Sets state: project, markers, retry (engine taught readings)."""
    opencut = find_opencut()
    project = out / f"{name}.project.json"
    intro_path = Path(args.intro) if args.intro else None
    if intro_path and not (args.visuals and args.visuals != "auto"):
        ensure_hook_and_broll(None, intro_path, aspect="9:16" if getattr(args, "short", False) else "16:9", topic=state.get("title"))
    cmd = [opencut, "import-textts", state["audio"], "--srt", state["srt"], "--timeline", state["timeline"],
           "--script", state["translated"], "--title", state["title"], "-o", str(project)]
    for flag, value in (("--intro", args.intro), ("--outro", args.outro)):
        if value:
            cmd += [flag, value]
    for slide in args.slide or []:
        cmd += ["--slide", slide]
    run(cmd)

    qc = state["qc"]
    if args.visuals:
        # The body picture: Remotion scenes timed by the project's cues. Before the mascot,
        # which is drawn over it.
        visuals = args.visuals
        if visuals == "auto":
            sibling = out / f"{name}.visuals.json"
            cues_now = len(json.loads(project.read_text(encoding="utf-8")).get("subtitles", []))
            if sibling.exists() and state.get("visuals_cues") == cues_now:
                visuals = str(sibling)  # same cue layout: the scenes already written are kept
            else:
                import opencut_scenes
                try:
                    visuals = str(opencut_scenes.generate(project, sibling))
                except opencut_scenes.SceneQuarantine as error:
                    raise QuarantineError(f"auto scenes need review: {error}") from error
                except opencut_scenes.ScenesError as error:
                    raise PtcError(f"auto scenes failed: {error}") from error
                state["visuals_cues"] = cues_now
            args.visuals = visuals  # a later pass of this lesson reuses these scenes, not new ones
        try:
            imeji_resolve_visuals(Path(visuals), policy="cache_only")
        except PtcError:
            pass  # imeji server offline; continue with existing visuals
        try:
            import imeji_v2

            imeji_v2.resolve_visuals_assets(Path(visuals))
        except Exception:
            pass  # imeji v2 offline or no prompt-based assets; continue
        ensure_hook_and_broll(Path(visuals), intro_path, aspect="9:16" if getattr(args, "short", False) else "16:9", topic=state.get("title"))
        try:
            import line_cut_ptc
            v_path = Path(visuals)
            v_data = json.loads(v_path.read_text(encoding="utf-8"))
            all_inks: list[dict] = []
            for sc in v_data.get("scenes", []):
                if not isinstance(sc, dict) or not sc.get("ink"):
                    continue
                raw_inks = sc["ink"] if isinstance(sc["ink"], list) else [sc["ink"]]
                all_inks.extend(ik for ik in raw_inks if isinstance(ik, dict))
            if all_inks:
                client = line_cut_ptc.LineCutClient()
                max_sec = max((float(ik.get("cue", 0)) + float(ik.get("duration", 1.8)) + 1.0 for ik in all_inks), default=10.0)
                chk = client.check(line_cut_ptc.build_scene(all_inks, seconds=max(6.0, max_sec)))
                qc["line_cut"] = {"ok": chk.ok, "items": chk.items, "warnings": chk.warnings, "errors": chk.errors}
        except Exception as exc:
            print(f"[line_cut] skipped or failed: {exc}", file=sys.stderr)
        qc["vislib"] = check_vislib_submission(out, Path(visuals), strict=getattr(args, "strict_vislib", False))
        apply_visuals(
            project,
            visuals,
            karaoke=args.karaoke,
            scene_cache=getattr(args, "scene_cache", False),
            cache_dir=getattr(args, "cache_dir", None),
        )

    if args.mascot:
        # After intro/outro, so poses sit on the final timeline: one per sentence.
        run([opencut, "mascot", str(project), "--avatar", args.mascot])

    # Cue times already include any intro, so markers follow the project.
    markers = add_question_markers(project, state["questions"], state["starts"]) if state["questions"] else 0
    if state["chapters"]:
        markers += add_chapter_markers(project, [tuple(c) for c in state["chapters"]])
    elif args.script and Path(args.script).exists():
        _, _, parsed_ch = parse_lesson_script(Path(args.script))
        if parsed_ch:
            state["chapters"] = [list(c) for c in parsed_ch]
            markers += add_chapter_markers(project, parsed_ch)

    # Engine check: AivisSpeech's own reading of each line against the furigana. Done before rendering,
    # so a line it can fix is fixed by a new voice pass instead of being rendered wrong.
    engine_retry = False
    if not args.no_qc:
        voices_file = Path(args.voices) if args.voices else REPO / "scripts" / "lesson_voices.json"
        qc["engine"] = run_engine_qc(project, voices_file)
        engine_retry = bool(qc["engine"].get("retry"))
    state.update(project=str(project), markers=markers, retry=engine_retry)
    return state


def stage_render(args: argparse.Namespace, out: Path, name: str, state: dict, stage: str) -> dict:
    """Stage `render`: the video (always in this stage; with `all` only when --render), the Short, and the
    QBank manifest. Writes <name>.qc.json."""
    opencut = find_opencut()
    project = Path(state["project"])
    qc = state["qc"]
    video = None
    if args.render or stage == "render":
        video = out / f"{name}.mp4"
        native = os.environ.get("IZUMI_NATIVE_RENDERED_MP4")
        if native:
            # Rust (opencut-render) vừa dựng đúng file này ngay trước bước này (Mục 5.2): chỉ chạy tiếp qc/Short/manifest.
            if Path(native).resolve() != video.resolve() or not video.is_file():
                raise PtcError(f"IZUMI_NATIVE_RENDERED_MP4={native} không khớp video {video}")
        else:
            cmd = [opencut, "render", str(project), "-o", str(video)]
            # --karaoke draws the subtitles itself; burning them in again would double them.
            if args.burn_subtitles and not (args.visuals and args.karaoke):
                cmd.append("--burn-subtitles")
            run(cmd)

    if args.short:
        # The Short beside the main video: a grammar point with its practice question, vertical, under 60 s.
        visuals = Path(args.visuals) if args.visuals and args.visuals != "auto" else out / f"{name}.visuals.json"
        if visuals.exists():
            import opencut_scenes
            try:
                qc["short"] = opencut_scenes.make_short(visuals, project)
            except opencut_scenes.ScenesError as error:
                qc["short"] = {"error": str(error)}
        else:
            qc["short"] = {"error": "needs --visuals (scenes) to pick a grammar point"}

    questions = state["questions"]
    qbank = write_qbank_manifest(out, name, questions, Path(state["audio"]), qc) if questions else None
    report = {"project": str(project), "video": str(video) if video else None,
              "questions": [q["id"] for q in questions], "markers": state.get("markers", 0),
              "duration_s": state.get("duration_s"), "qc": qc, "qbank": str(qbank) if qbank else None}
    (out / f"{name}.qc.json").write_text(json.dumps(qc, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    return report


def _build_once(args: argparse.Namespace, last: bool = True) -> dict:
    """One pass over the stages. `--stage tts|scenes|render` runs one stage; its outputs are kept in
    <name>.tts.json and the project, so a later stage (or a rerun of one stage) does not redo the others.
    `all` (default) runs them in order, and voices again when the engine taught readings (not on `last`)."""
    stage = getattr(args, "stage", None) or "all"
    _resolve_scenes_arg(args)
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    name = args.name or out.name
    state_path = out / f"{name}.tts.json"

    if stage in ("all", "tts"):
        previous = json.loads(state_path.read_text(encoding="utf-8")) if state_path.exists() else {}
        state = stage_tts(args, out, name)
        if state.get("dry_run"):
            return state
        state["visuals_cues"] = previous.get("visuals_cues")  # kept: the scenes stage compares cue counts
        state_path.write_text(json.dumps(state, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        _factory_track(args, name, out, "TTS_DONE", qc_summary=state.get("qc"))
        if stage == "tts":
            return {"stage": "tts", "state": str(state_path), "qc": state["qc"]}
    else:
        if not state_path.exists():
            raise PtcError(f"{state_path.name} is missing: run the tts stage first")
        state = json.loads(state_path.read_text(encoding="utf-8"))

    native_rendered = bool(os.environ.get("IZUMI_NATIVE_RENDERED_MP4"))
    native_project = out / f"{name}.project.json"
    if native_rendered and native_project.is_file():
        state.setdefault("project", str(native_project))
    if stage in ("all", "scenes") and not (native_rendered and native_project.is_file()):
        state = stage_scenes(args, out, name, state)
        state_path.write_text(json.dumps(state, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        engine_ok = state.get("qc", {}).get("engine", {}).get("ok") is not False
        _factory_track(
            args,
            name,
            out,
            "QC_PASS" if engine_ok else "NEEDS_REVIEW",
            qc_summary=state.get("qc"),
        )
        if stage == "scenes":
            return {"stage": "scenes", "project": state["project"], "qc": state["qc"], "retry": state["retry"]}
        if state["retry"] and not last:
            return {"_retry": True, "qc": state["qc"]}

    report = stage_render(args, out, name, state, stage)
    if report.get("video"):
        short_info = report.get("qc", {}).get("short")
        short_path = short_info.get("video") if isinstance(short_info, dict) else None
        _factory_track(
            args,
            name,
            out,
            "RENDERED",
            video_path=report.get("video"),
            short_path=short_path,
            qc_summary=report.get("qc"),
        )
    report["_retry"] = False
    return report


def write_qbank_manifest(out: Path, name: str, questions: list[dict], audio: Path, qc: dict) -> Path:
    """What to write back to QBank, for the QBank MCP tools (attach_audio, set_status): the audio of a
    single-question lesson, and the QC verdict. Status is never set here: the teacher approves in QBank."""
    voice_ok = bool(qc.get("voice", {}).get("ok", qc.get("voice", {}).get("skipped")))
    engine_ok = qc.get("engine", {}).get("ok") is not False
    path = out / f"{name}.qbank.json"
    manifest = {
        "lesson": name,
        "qc_passed": voice_ok and engine_ok,
        "questions": [{"id": q["id"], "code": q.get("code"), "status": q.get("status"),
                       "chapter_id": q.get("chapter_id")} for q in questions],
        "audio": str(audio),
        "actions": [],
    }
    if len(questions) == 1 and manifest["qc_passed"]:
        manifest["actions"].append({"tool": "attach_audio", "question_id": questions[0]["id"], "file_path": str(audio)})
    elif len(questions) == 1:
        manifest["actions"].append({"tool": "none", "reason": "QC did not pass; review qc.json before attaching"})
    else:
        manifest["actions"].append({"tool": "none", "reason": "several questions share one lesson audio; attach it to a passage or the chapter by hand"})
    path.write_text(json.dumps(manifest, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    return path


def check() -> int:
    ok = True
    for label, url in (("QBank", f"{QBANK_URL}/api/questions?limit=1"), ("textts", f"{TEXTTS_URL}/api/v1/health")):
        try:
            http_json("GET", url, timeout=5)
            print(f"{label}: ok ({url.split('/api')[0]})")
        except PtcError as error:
            ok = False
            print(f"{label}: DOWN - {error}")
    try:
        budget = http_json("GET", f"{IMEJI_URL}/v1/budget/status", timeout=3)
        print(f"imeji: ok ({IMEJI_URL}, used={budget.get('used_vnd', 0)}/{budget.get('hard_cap_vnd', 258491)} VND)")
    except PtcError:
        print(f"imeji: offline ({IMEJI_URL}) [optional]")
    try:
        import imeji_v2

        h2 = imeji_v2.health(timeout=2.5)
        print(f"imeji_v2: ok ({imeji_v2.IMEJI_V2_URL}, profile={h2.get('hardware_profile')}, active={h2.get('active_gpu_provider')})")
    except Exception:
        print(f"imeji_v2: offline ({os.environ.get('IMEJI_V2_URL', 'http://127.0.0.1:8002')}) [optional]")
    try:
        report = opencut_env()
        print(f"opencut: {report['opencut']['path']}")
        for key in ("ffmpeg", "ffprobe", "node"):
            tool = report.get(key)
            print(f"  {key}: {tool['path'] + ' (' + (tool.get('version') or '?') + ')' if tool else 'MISSING'}")
        for item in report.get("issues", []):
            ok = False
            print(f"  ISSUE: {item}")
        for item in report.get("warnings", []):
            print(f"  warning: {item}")
    except PtcError as error:
        ok = False
        print(f"opencut: {error}")
    return 0 if ok else 1


def qc_script(script_path: Path, args: argparse.Namespace) -> dict:
    """Script QC without building anything: textts' furigana suggestions, lines missing furigana, and
    the listen-back check (voices the script once, scores each line)."""
    script, _, _ = parse_lesson_script(script_path)
    roles = None
    voices = Path(args.voices) if args.voices else REPO / "scripts" / "lesson_voices.json"
    if voices.exists():
        roles = json.loads(voices.read_text(encoding="utf-8"))
    qc = textts_check_audio(script, roles, args.qc_threshold)
    suspicious = [r for r in qc.get("results", []) if not r.get("ok")]
    return {"script": str(script_path), "unannotated_lines": unannotated_lines(script)[:20],
            "suspicious": suspicious, "checked": qc.get("checked"), "ok": not suspicious}


def _clean_jp_text(text: str) -> str:
    return re.sub(r"\{[^}]*\}|\[\[|\]\]", "", text or "").strip()


def _extract_lesson_label(name: str, title: str) -> str:
    for src in (title, name):
        m = re.search(r"(?:bài|bai|minna[-_\s]*|第)\s*0*(\d+)", src, re.IGNORECASE)
        if m:
            return f"BÀI {int(m.group(1))}"
    return (name or title or "BÀI HỌC").upper()


def _extract_topic(title: str, scenes: list[dict]) -> str:
    for s in scenes:
        b = s.get("board") or {}
        if b.get("title") and "formula" in b:
            t = re.sub(r"^(?:Bước nền|Mẫu|Ngữ pháp)\s*\d*\s*:\s*", "", _clean_jp_text(str(b["title"])), flags=re.IGNORECASE).strip()
            if t:
                return t
        if s.get("template") == "grammar" and s.get("title"):
            return _clean_jp_text(str(s["title"]))
    if "|" in (title or ""):
        part = title.split("|")[-1].strip()
        if part:
            return (part[:32].rsplit(" ", 1)[0] if len(part) > 32 and " " in part[:32] else part[:32]).rstrip(" ・,，。、&")
    return title or "Ngữ Pháp"


BUSINESS_SERIES = "ビジネス日本語"
BUSINESS_SERIES_VI = "Tiếng Nhật thương mại"


def _is_business(name: str, title: str) -> bool:
    """Loạt Tiếng Nhật thương mại (【Tiếng Nhật thương mại】 / 【ビジネス日本語】, bài biz-*): không phải Minna no Nihongo."""
    t = title or ""
    return BUSINESS_SERIES in t or BUSINESS_SERIES_VI in t or (name or "").startswith("biz-")


BUSINESS_BG_DIR = Path("apps") / "intro" / "public" / "thumbnails" / "biz"
TRY_N2_BG = Path("apps") / "intro" / "public" / "thumbnails" / "try-n2" / "bg.webp"


def _is_try_n2(name: str, title: str) -> bool:
    """Loạt giáo trình TRY! N2 (bài try-n2-* hoặc tiêu đề chứa TRY! N2)."""
    n = (name or "").lower()
    t = (title or "").upper()
    return n.startswith("try-n2") or "TRY! N2" in t or "TRY N2" in t


def _try_n2_spec(name: str, title: str, scenes: list[dict], lesson_dir: Path | None = None) -> dict:
    """Mẫu thumbnail loạt TRY! N2 (TryN2Thumbnail.tsx): nền lễ hội yukata + 4 khối chữ 4 góc."""
    clean_title = _clean_jp_text(re.sub(r"\s*\|.*$", "", title or "")).strip()
    custom = _thumb_text(lesson_dir)
    # Tách số bài 第N課 hoặc Bài N (Option A) và phạm vi mẫu (X〜Y)
    m_ch = re.search(r"第\s*(\d+)\s*課", clean_title) or re.search(r"Bài\s*(\d+)", clean_title, flags=re.IGNORECASE)
    chapter_lbl = f"第{m_ch.group(1)}課" if m_ch else "文法"
    m_rng = re.search(r"(\d+)\s*[〜~\-–]\s*(\d+)", clean_title) or re.search(r"try-n2-(\d+)-(\d+)", (name or "").lower())
    range_lbl = f"({m_rng.group(1)}〜{m_rng.group(2)})" if m_rng else ""
    lesson_lines = custom.get("lesson") or ([chapter_lbl, range_lbl] if range_lbl else [chapter_lbl])
    series_lines = custom.get("series") or ["TRY!", "N2"]

    # Tách tiêu đề Nhật (bỏ tiền tố TRY! N2 / 第N課 / Bài N / (X〜Y))
    jp_raw = re.sub(r"^(?:【?TRY!?\s*N2】?)\s*", "", clean_title, flags=re.IGNORECASE)
    jp_raw = re.sub(r"(?:第\s*\d+\s*課|Bài\s*\d+)\s*", "", jp_raw, flags=re.IGNORECASE)
    jp_raw = re.sub(r"[（(]\s*\d+\s*[〜~\-–]\s*\d+\s*[）)]\s*", "", jp_raw).strip()
    if not jp_raw and "|" in (title or ""):
        after_pipe = (title or "").split("|", 1)[1].strip()
        after_colon = after_pipe.split(":", 1)[1].strip() if ":" in after_pipe else after_pipe
        if re.search(r"[\u3040-\u30ff\u4e00-\u9faf]", after_colon):
            jp_raw = _clean_jp_text(after_colon.split(",")[0].split("、")[0]).strip()
    jp_lines = custom.get("jp") or (_split_jp_title(jp_raw, width=6, max_lines=2) if jp_raw else [chapter_lbl])
    vi_lines = custom.get("vi") or ["Ngữ pháp", "TRY! N2"]
    if isinstance(vi_lines, str):
        vi_lines = [vi_lines]

    bg = TRY_N2_BG.relative_to(Path("apps") / "intro" / "public").as_posix()
    return {
        "layout": "try-n2",
        "background": custom.get("background") or bg,
        "seriesLines": [str(x) for x in series_lines],
        "lessonLines": [str(x) for x in lesson_lines],
        "jpLines": [str(x) for x in jp_lines],
        "viLines": [str(x) for x in vi_lines],
    }


def _split_jp_title(text: str, width: int = 5, max_lines: int = 3) -> list[str]:
    """Tách tiêu đề Nhật thành dòng ngắn để xếp cột (ngắt sau の・と を、（）, mỗi dòng ~`width` ký tự)."""
    parts = [p for p in re.split(r"(?<=[の・とを、）])|(?=（)", text) if p]
    lines: list[str] = []
    for part in parts:
        if lines and len(lines[-1]) + len(part) <= width:
            lines[-1] += part
        else:
            lines.append(part)
    if len(lines) > max_lines:
        lines = lines[: max_lines - 1] + ["".join(lines[max_lines - 1:])]
    return lines


def _thumb_text(lesson_dir: Path | None) -> dict:
    """Chữ thumbnail người/AI soạn cho bài: `storyboard.json` > "thumbnail", hoặc `thumbnail.json` trong thư mục bài."""
    if lesson_dir is None:
        return {}
    for path, key in ((lesson_dir / "storyboard.json", "thumbnail"), (lesson_dir / "thumbnail.json", None)):
        try:
            data = json.loads(path.read_text(encoding="utf-8"))
        except (OSError, ValueError):
            continue
        block = data.get(key) if key else data
        if isinstance(block, dict) and (block.get("jp") or block.get("vi")):
            return block
    return {}


def _business_spec(name: str, title: str, scenes: list[dict], lesson_dir: Path | None = None) -> dict:
    """Mẫu thumbnail loạt 【Tiếng Nhật thương mại】 / 【ビジネス日本語】 (BusinessThumbnail.tsx)."""
    raw_title = title or ""
    head = re.sub(r"\s*\|.*$", "", raw_title)
    t = head.replace(f"【{BUSINESS_SERIES}】", "").replace(f"【{BUSINESS_SERIES_VI}】", "").strip()
    m = re.search(r"(?:第\s*(\d+)\s*章|Chương\s*(\d+))\s*([①-⑳])?", t, flags=re.IGNORECASE)
    chapter = (m.group(1) or m.group(2)) if m else ""
    num_badge = m.group(3) if m else None
    label = (f"第{chapter}章" + (f" {num_badge}" if num_badge else "")) if chapter else BUSINESS_SERIES
    rest = (t[m.end():] if m else t).strip(" 　・:：")
    jp_topic = rest
    if not rest and "|" in raw_title:
        after_pipe = raw_title.split("|", 1)[1].strip()
        m_jp = re.search(r"[（(]([^()（）]*[\u3040-\u30ff\u4e00-\u9faf][^()（）]*)[）)]", after_pipe)
        if m_jp:
            jp_topic = m_jp.group(1).strip()
            rest = jp_topic
        else:
            jp_topic = ""
            rest = after_pipe
    topic = rest or name
    custom = _thumb_text(lesson_dir)
    jp = custom.get("jp") or ([label] + _split_jp_title(jp_topic) if jp_topic else [label])
    vi = custom.get("vi") or ([f"Chương {chapter}" + (f" {num_badge}" if num_badge else "") + ":"] if chapter else []) \
        + ["Tiếng Nhật", "công sở"]
    if isinstance(vi, str):
        vi = [vi]
    bg_dir = REPO / BUSINESS_BG_DIR
    bg = bg_dir / f"ch{chapter}.webp"
    if not bg.exists():
        found = sorted(bg_dir.glob("*.webp")) if bg_dir.is_dir() else []
        bg = found[0] if found else bg
    return {"layout": "business", "background": bg.relative_to(REPO / "apps" / "intro" / "public").as_posix(),
            "jpLines": [str(x) for x in jp], "viLines": [str(x) for x in vi], "topic": topic}


def build_thumbnail_spec(
    name: str,
    title: str = "",
    visuals_path: Path | None = None,
    overrides: dict | None = None,
    is_short: bool = False,
) -> dict:
    """Builds Hybrid thumbnail props (`lessonLabel`, `seriesLabel`, `topic`, `ribbon`, `examples`) from visuals.json."""
    scenes: list[dict] = []
    if visuals_path and visuals_path.exists():
        try:
            scenes = json.loads(visuals_path.read_text(encoding="utf-8")).get("scenes", [])
        except (OSError, ValueError):
            scenes = []

    ribbon = ""
    examples: list[dict] = []

    # 1. Extract ribbon from first grammar / board.formula scene
    for s in scenes:
        if s.get("template") == "grammar":
            res = (s.get("result") or {}).get("text")
            if res:
                ribbon = _clean_jp_text(res)
                break
        b = s.get("board") or {}
        if b.get("formula"):
            formula_str = str(b["formula"])
            # If formula is a bridge "A → B" (e.g. "[[て]] → [[た]]"), prefer the target highlight after "→"
            rhs_hl = re.findall(r"→[^\n]*?\[\[([^\]]+)\]\]", formula_str) if "→" in formula_str else []
            hl = rhs_hl or re.findall(r"\[\[([^\]]+)\]\]", formula_str)
            raw = hl[0] if hl else formula_str
            clean = _clean_jp_text(raw).replace("（か）", "")
            # If highlight is a single kana (e.g. "た", "て", "る") and board title names a form ("た形", "辞書形"...), use that form
            title_clean = _clean_jp_text(str(b.get("title") or ""))
            form_m = re.search(r"([たてない辞書可能意向命令禁止条件受身使役]+形)", title_clean)
            if len(clean) == 1 and form_m:
                clean = f"〜{form_m.group(1)}"
            elif clean and re.match(r"^[\u3041-\u3096]", clean) and len(clean) <= 12:
                clean = f"〜{clean}"
            ribbon = clean
            break

    # 2. Extract up to 3 examples from examples scene or board.drills
    for s in scenes:
        if s.get("template") == "examples" and s.get("items"):
            for item in s["items"][:3]:
                jp = _clean_jp_text(item.get("text", ""))
                vi = (item.get("translation") or "").strip()
                if jp:
                    examples.append({"jp": jp, **({"vi": vi} if vi else {})})
            if examples:
                break
        b = s.get("board") or {}
        if b.get("drills"):
            for d in b["drills"][:3]:
                word = _clean_jp_text(d.get("word", ""))
                tail = _clean_jp_text(d.get("tail", "")).lstrip("→").strip()
                if tail and word:
                    # Combine stem/object with conjugated tail if tail starts with the verb stem
                    jp = f"{word.split('ます')[0]}{tail}" if "ます" in word and len(tail) > 2 else f"{word} {tail}"
                    # Better: if tail already contains a particle/verb, prefer concise form
                    if "→" in str(d.get("tail", "")):
                        prefix = re.split(r"[^\u3040-\u30ff\u4e00-\u9faf]+", word)[0] if "を" in word or "に" in word or "で" in word else ""
                        if "を" in word:
                            jp = word.split("を")[0] + "を" + tail
                        elif "に" in word:
                            jp = word.split("に")[0] + "に" + tail
                        elif "で" in word:
                            jp = word.split("で")[0] + "で" + tail
                        elif len(tail) <= 10 and not any(tail.endswith(suf) for suf in ("です", "ます", "でした", "ました", "ません")):
                            jp = f"{word} → {tail}"
                        else:
                            jp = tail
                    examples.append({"jp": jp})
                elif word:
                    examples.append({"jp": word})
            if examples:
                break

    if _is_try_n2(name, title):
        spec = _try_n2_spec(name, title, scenes, visuals_path.parent if visuals_path else None)
        if is_short:
            spec["short"] = True
        for k, v in (overrides or {}).items():
            if v is not None and v != "":
                spec[k] = v
        return spec

    if _is_business(name, title):
        spec = _business_spec(name, title, scenes, visuals_path.parent if visuals_path else None)
        if is_short:
            spec["short"] = True
        for k, v in (overrides or {}).items():
            if v is not None and v != "":
                spec[k] = v
        return spec

    spec = {
        "lessonLabel": _extract_lesson_label(name, title),
        "seriesLabel": "Minna no Nihongo",
        "topic": _extract_topic(title, scenes),
        "ribbon": ribbon or "文法ポイント",
        "examples": examples[:(2 if is_short else 3)],
        **({"short": True} if is_short else {}),
    }
    if overrides:
        for k, v in overrides.items():
            if v is not None and v != "":
                spec[k] = v
    return spec


def render_thumbnail(out: Path, name: str, title: str = "", visuals_path: Path | None = None,
                     overrides: dict | None = None, force: bool = False, is_short: bool = False) -> Path:
    """Writes `<name>.thumb.json` (preserving user edits unless `force=True`) and renders `<name>.thumb.png`."""
    meta = out / f"{name}.thumb.json"
    png = out / f"{name}.thumb.png"
    if force or not meta.exists():
        spec = build_thumbnail_spec(name, title=title, visuals_path=visuals_path, overrides=overrides, is_short=is_short)
        out.mkdir(parents=True, exist_ok=True)
        meta.write_text(json.dumps(spec, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    cmd_args = ["thumbnail", str(meta.resolve()), "-o", str(png.resolve())]
    if is_short:
        cmd_args.append("--short")
    done = lesson_node(*cmd_args)
    if done.returncode != 0 or not png.exists():
        raise PtcError(f"thumbnail render failed:\n{(done.stdout or '')[-1500:]}\n{(done.stderr or '')[-1500:]}")
    return png


def main(argv: list[str] | None = None) -> int:
    global TTS_ENGINE, TTS_OUT_DIR
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="command", required=True)
    sub.add_parser("check", help="Check that QBank, textts and opencut are reachable")
    qc_cmd = sub.add_parser("qc", help="QC a lesson script with textts (listen-back check) without building the lesson")
    qc_cmd.add_argument("--script", required=True)
    qc_cmd.add_argument("--voices", metavar="JSON")
    qc_cmd.add_argument("--qc-threshold", type=float, default=0.9)
    chap = sub.add_parser("chapters", help="Put a script's ## chapters into an already voiced project")
    chap.add_argument("--script", required=True)
    chap.add_argument("--project", required=True)
    thumb = sub.add_parser("thumbnail", help="Generate 1280x720 YouTube thumbnail from visuals.json (Hybrid chalkboard template)")
    thumb.add_argument("--out", required=True, help="Lesson output folder (e.g. lessons/minna-15)")
    thumb.add_argument("--name", help="Lesson name (default: folder name)")
    thumb.add_argument("--title", default="", help="Video title (used to infer lesson number and topic)")
    thumb.add_argument("--visuals", help="Path to <name>.visuals.json (auto-detected in --out if omitted)")
    thumb.add_argument("--short", action="store_true", help="Render 1080x1920 YouTube Shorts thumbnail")
    thumb.add_argument("--force", action="store_true", help="Overwrite existing <name>.thumb.json")
    lesson = sub.add_parser("lesson", help="Listening questions from QBank -> lesson project (and video)")
    lesson.add_argument("--question", type=int, action="append", help="QBank question id; repeat for several")
    lesson.add_argument("--script", metavar="SCRIPT_TXT",
                        help="A lesson script (`[1] 日本語 // Tiếng Việt`, `## Chapter`) instead of QBank questions")
    lesson.add_argument("--level", choices=["N5", "N4", "N3", "N2", "N1"],
                        help="JLPT metadata level (for speed 0, slows down textts reading)")
    lesson.add_argument("--speed", type=float, default=1.0,
                        help="Reading speed mode: 1.0 (default natural speed), or 0 to use --level pacing")
    lesson.add_argument("--voices", metavar="JSON",
                        help="With --script: role -> voice (default scripts/lesson_voices.json: 1 まい, 2 fumifumi, 3 花音)")
    lesson.add_argument("--chapter", type=int, help="QBank chapter id: every listening question in it")
    lesson.add_argument("--limit", type=int, default=0, help="With --chapter: at most this many questions")
    lesson.add_argument("--out", required=True, help="Output folder")
    lesson.add_argument("--name", help="File name (default: the folder name)")
    lesson.add_argument("--title")
    lesson.add_argument("--intro")
    lesson.add_argument("--outro")
    lesson.add_argument("--slide", action="append")
    lesson.add_argument("--mascot", metavar="AVATAR_DIR",
                        help="Chibi in the corner, changing pose per sentence (e.g. apps/intro/public/avatars/izumi)")
    lesson.add_argument("--visuals", metavar="VISUALS_JSON",
                        help="Scenes for the body (charts, diagrams...), timed by cue: apps/intro/scenes/*.visuals.json, "
                             "or `auto` to have Claude write them (needs ANTHROPIC_API_KEY)")
    lesson.add_argument("--karaoke", action="store_true",
                        help="With --visuals: subtitles lit word by word at the voice's pace (needs `bun run lesson whisper-setup` once); "
                             "replaces --burn-subtitles, so intro/outro lines are not burned in")
    lesson.add_argument("--render", action="store_true", help="Also render the video")
    lesson.add_argument("--short", action="store_true",
                        help="Also render a Short (vertical, under 60 s) beside the video: a grammar point and its practice question (needs --visuals)")
    lesson.add_argument("--burn-subtitles", action="store_true")
    lesson.add_argument("--dry-run", action="store_true", help="Only write the textts script")
    lesson.add_argument("--stage", choices=["all", "tts", "scenes", "render"], default="all",
                        help="Run one stage: tts (voice, QC), scenes (project, scenes, mascot, engine QC), render "
                             "(video, Short). Each keeps its output in <name>.tts.json or the project, so the "
                             "next stage runs later without the earlier ones (default all)")
    lesson.add_argument("--no-qc", action="store_true", help="Skip the listen-back check and the engine check")
    lesson.add_argument("--engine", choices=["python", "rust"], default=None,
                        help="tts engine: python (default, calls textts directly) or rust (izumi pipeline tts, "
                             "content-hash cache in scene_cache); falls back to IZUMI_TTS_ENGINE env var")
    lesson.add_argument("--strict-vislib", action="store_true",
                        help="Fail if lessons/<name>/make_visuals.py importing scripts.vislib is missing")
    lesson.add_argument("--scene-cache", action="store_true",
                        help="Enable SHA256 scene-level render cache (cache/scenes/<hash>.mp4 + lossless FFmpeg concat)")
    lesson.add_argument("--cache-dir", metavar="DIR",
                        help="Override scene cache directory (default: cache/scenes)")
    lesson.add_argument("--factory-db", metavar="SQLITE_PATH",
                        help="Track pipeline transitions in factory_state.sqlite (or set OPENCUT_FACTORY_TRACK=1)")
    lesson.add_argument("--qc-threshold", type=float, default=0.9, help="Listen-back score below which a line is wrong (0.5-1)")
    lesson.add_argument("--max-attempts", type=int, default=2,
                        help="Voice and build again when QC taught textts new readings (default 2)")
    args = parser.parse_args(argv)
    try:
        if args.command == "check":
            return check()
        if args.command == "qc":
            report = qc_script(Path(args.script), args)
            print(json.dumps(report, ensure_ascii=False, indent=2))
            return 0 if report["ok"] else 1
        if args.command == "chapters":
            print(f"{apply_chapters(Path(args.script), Path(args.project))} chapters")
            return 0
        if args.command == "thumbnail":
            out = Path(args.out)
            name = args.name or out.name
            vis = Path(args.visuals) if args.visuals else (out / f"{name}.visuals.json")
            png = render_thumbnail(out, name, title=args.title, visuals_path=vis, force=args.force, is_short=args.short)
            print(str(png))
            return 0
        TTS_ENGINE = _resolve_tts_engine(getattr(args, "engine", None))
        TTS_OUT_DIR = Path(args.out) if getattr(args, "out", None) else None
        print(json.dumps(make_lesson(args), ensure_ascii=False, indent=2))
        return 0
    except QuarantineError as error:
        print(f"quarantine: {error}", file=sys.stderr)
        return 3
    except PtcError as error:
        print(f"error: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
