#!/usr/bin/env python3
"""Bước 4: một lệnh dựng duy nhất cho bài giảng đã có `make_visuals.py` (`pipeline/4_build.py`).

    python pipeline/4_build.py lessons/<ten> --stage preview   # giọng, cảnh, kiểm DOM, ảnh tĩnh
    python pipeline/4_build.py lessons/<ten>                   # thêm render, mix, logo, QC, thumbnail, Short
    python pipeline/4_build.py lessons/<ten> --dry-run         # chỉ in các lệnh

Intro logo IZUMI project (đứng trước intro của bài) và logo góc nằm sẵn trong các bước, không có cờ để bỏ.
Chạy qua Izumi (`hub\\izumi.cmd up`) để các dịch vụ và biến `*_URL` sẵn sàng. Chỉ dùng thư viện chuẩn.
"""
from __future__ import annotations

import argparse
from contextlib import contextmanager
import hashlib
import json
import logging
import os
from pathlib import Path
import shutil
import signal
import subprocess
import sys
import time
import urllib.request

_LOG = logging.getLogger("4_build")
REPO = Path(__file__).resolve().parent.parent
INTRO_APP = REPO / "apps" / "intro"
CUSTOM_SCENES_ROOT = INTRO_APP / "src" / "lesson" / "_custom_scenes"
CUSTOM_REGISTRY_FILE = INTRO_APP / "src" / "lesson" / "_custom_registry.generated.ts"
CUSTOM_SYNC_LOCK = REPO / "workspace" / ".remotion_custom_sync.lock"
BRAND_INTRO_SECONDS = 6.0  # khớp scripts/brand_intro.py:INTRO_SECONDS; BGM chỉ bắt đầu sau đoạn intro này
MICRO_LESSON_THRESHOLD_S = 120.0


def _bun() -> str:
    found = shutil.which("bun")
    if found:
        return found
    exe = "bun.exe" if os.name == "nt" else "bun"
    for folder in ("bin", "shims"):
        candidate = Path.home() / ".proto" / folder / exe
        if candidate.is_file():
            return str(candidate)
    return "bun"


def _title(lesson: Path) -> str:
    storyboard = lesson / "storyboard.json"
    if storyboard.is_file():
        return str(json.loads(storyboard.read_text(encoding="utf-8")).get("title") or lesson.name)
    return lesson.name


def _short_cue(path: Path) -> int | None:
    """Cue của cảnh grammar đầu tiên trong file Short."""
    for scene in json.loads(path.read_text(encoding="utf-8")).get("scenes", []):
        if scene.get("template") == "grammar":
            return scene.get("cue")
    return None


def _has_imeji_prompts(lesson: Path) -> bool:
    sb = lesson / "storyboard.json"
    if not sb.is_file():
        return False
    try:
        data = json.loads(sb.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError):
        return False
    keys = ("image_prompt", "image_prompts", "sfx_prompts")
    scenes = [s for s in data.get("scenes") or [] if isinstance(s, dict)]
    return any(item.get(k) for item in (data, *scenes) for k in keys)


def _bgm_mood(lesson: Path) -> str:
    """Official BGM mood/track from storyboard `bgm` string (Google Lyria), default 'long'."""
    sb = lesson / "storyboard.json"
    if not sb.is_file():
        return "long"
    try:
        bgm = json.loads(sb.read_text(encoding="utf-8")).get("bgm")
    except (OSError, json.JSONDecodeError):
        return "long"
    if isinstance(bgm, str):
        val = bgm.strip()
        if val and " " not in val and len(val) <= 48:
            return val
    return "long"


def _blender_shots(lesson: Path) -> list[Path]:
    d = lesson / "blender_shots"
    return sorted(d.glob("*.json")) if d.is_dir() else []


def _shot_output(lesson: Path, spec: Path) -> Path:
    """Shot nằm trong `public/` để cảnh trỏ tới bằng `blender-shots/<bài>/<tên>.mp4`."""
    return INTRO_APP / "public" / "blender-shots" / lesson.name / f"{spec.stem}.mp4"


def _shot_key(spec: Path) -> str:
    """Đổi khi file mô tả, script dựng shot, hoặc file mà shot trỏ tới đổi."""
    digest = hashlib.sha256(spec.read_bytes())
    package = REPO.parent.parent / "packages" / "izumi_blender"
    for source in sorted(package.rglob("*.py")):
        digest.update(source.read_bytes())

    def walk(value):
        if isinstance(value, dict):
            for item in value.values():
                yield from walk(item)
        elif isinstance(value, list):
            for item in value:
                yield from walk(item)
        elif isinstance(value, str):
            yield value

    for text in walk(json.loads(spec.read_text(encoding="utf-8"))):
        for base in (spec.parent, REPO, REPO.parent.parent):
            try:
                path = base / text
                if path.is_file():
                    info = path.stat()
                    digest.update(f"{path}|{info.st_size}|{info.st_mtime_ns}".encode())
                    break
            except (OSError, ValueError):
                break
    return digest.hexdigest()


def _shot_is_current(lesson: Path, spec: Path) -> bool:
    out = _shot_output(lesson, spec)
    stamp = out.with_suffix(".hash")
    return out.is_file() and stamp.is_file() and stamp.read_text(encoding="utf-8") == _shot_key(spec)


@contextmanager
def _file_lock(lock_path: Path, timeout_s: float = 120.0):
    lock_path.parent.mkdir(parents=True, exist_ok=True)
    deadline = time.monotonic() + timeout_s
    fd = None
    while fd is None:
        try:
            fd = os.open(str(lock_path), os.O_CREAT | os.O_EXCL | os.O_WRONLY)
            os.write(fd, str(os.getpid()).encode("ascii"))
        except FileExistsError:
            try:
                if time.time() - lock_path.stat().st_mtime > timeout_s:
                    lock_path.unlink(missing_ok=True)
                    continue
            except OSError as exc:
                _LOG.debug("Bỏ qua lỗi kiểm tra stale lock %s: %s", lock_path, exc)
            if time.monotonic() >= deadline:
                raise TimeoutError(f"Timed out waiting for lock: {lock_path}")
            time.sleep(0.1)
    try:
        yield
    finally:
        if fd is not None:
            os.close(fd)
        lock_path.unlink(missing_ok=True)


def sync_custom_scenes(
    lesson: Path,
    *,
    custom_root: Path = CUSTOM_SCENES_ROOT,
    registry_file: Path = CUSTOM_REGISTRY_FILE,
    lock_path: Path = CUSTOM_SYNC_LOCK,
) -> Path:
    """Copy `lessons/<ten>/custom_scenes/*.tsx` into namespaced `_custom_scenes/<lesson_id>/`
    under a file lock and regenerate `_custom_registry.generated.ts`."""
    lesson_id = lesson.name
    src_dir = lesson / "custom_scenes"
    with _file_lock(lock_path):
        target_dir = custom_root / lesson_id
        if target_dir.exists():
            shutil.rmtree(target_dir)
        tsx_files = sorted(src_dir.glob("*.tsx")) if src_dir.is_dir() else []
        if tsx_files:
            target_dir.mkdir(parents=True, exist_ok=True)
            for fp in tsx_files:
                shutil.copy2(fp, target_dir / fp.name)

        imports: list[str] = []
        entries: list[str] = []
        idx = 0
        if custom_root.is_dir():
            for ldir in sorted(p for p in custom_root.iterdir() if p.is_dir()):
                for tsx in sorted(ldir.glob("*.tsx")):
                    var_name = f"CustomScene_{idx}"
                    idx += 1
                    rel = f"./_custom_scenes/{ldir.name}/{tsx.stem}"
                    imports.append(f'import {var_name} from "{rel}";')
                    entries.append(f'  "{ldir.name}/{tsx.stem}": {var_name},')

        lines = [
            "// Auto-generated by pipeline/4_build.py. Do not edit manually.",
            'import type React from "react";',
            *imports,
            "",
            "export const CUSTOM_SCENE_REGISTRY: Record<string, React.ComponentType<any>> = {",
            *entries,
            "};",
            "",
        ]
        registry_file.parent.mkdir(parents=True, exist_ok=True)
        registry_file.write_text("\n".join(lines), encoding="utf-8")
    return registry_file


def _is_micro_lesson(lesson: Path) -> bool:
    """Return True if lesson total duration < 120s or `skip_brand_intro: true` in project.yaml."""
    proj = lesson / "project.yaml"
    if proj.is_file():
        try:
            import yaml  # noqa: PLC0415
            cfg = yaml.safe_load(proj.read_text(encoding="utf-8-sig")) or {}
            if isinstance(cfg, dict):
                if cfg.get("skip_brand_intro") is True:
                    return True
                dur = cfg.get("target_duration_s")
                if isinstance(dur, (int, float)) and 0 < float(dur) < MICRO_LESSON_THRESHOLD_S:
                    return True
        except Exception as exc:
            _LOG.debug("Không đọc được thời lượng micro-lesson: %s", exc)
    for cand in (lesson / f"{lesson.name}.audio_manifest.json", lesson / f"{lesson.name}.timeline.json"):
        if cand.is_file():
            try:
                data = json.loads(cand.read_text(encoding="utf-8"))
                total = data.get("total_duration_s") or data.get("duration_s")
                if isinstance(total, (int, float)) and 0 < float(total) < MICRO_LESSON_THRESHOLD_S:
                    return True
            except (OSError, json.JSONDecodeError) as exc:
                _LOG.debug("Không đọc được manifest/timeline %s: %s", cand, exc)
    return False


def _step_timeout_s(label: str) -> float:
    """Timeout phân tầng cho từng bước build; ghi đè bằng OPENCUT_STEP_TIMEOUT_S."""
    override = os.environ.get("OPENCUT_STEP_TIMEOUT_S")
    if override:
        try:
            val = float(override)
            if val > 0:
                return val
        except ValueError:
            pass
    low = label.lower()
    if low.startswith("blender ") or "render" in low or "remotion" in low or "mix" in low:
        return 2400.0
    return 900.0


def _kill_process_tree(proc: subprocess.Popen) -> None:
    """Diệt sạch tiến trình con (trên Windows dùng taskkill /T /F để không sót blender/ffmpeg/chrome)."""
    try:
        if os.name == "nt":
            subprocess.run(
                ["taskkill", "/T", "/F", "/PID", str(proc.pid)],
                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=10,
            )
        else:
            os.killpg(proc.pid, signal.SIGKILL)
    except Exception as exc:
        _LOG.debug("Lỗi kill process tree pid=%s: %s", proc.pid, exc)
        try:
            proc.kill()
        except OSError:
            pass


def _run_step_with_timeout(command: list[str], *, cwd: Path, env: dict[str, str], timeout_s: float) -> int:
    kwargs: dict = {"cwd": cwd, "env": env}
    if os.name != "nt":
        kwargs["start_new_session"] = True
    proc = subprocess.Popen(command, **kwargs)
    try:
        return proc.wait(timeout=timeout_s)
    except subprocess.TimeoutExpired:
        _LOG.error("Bước build quá thời gian %.0fs — diệt cây tiến trình pid=%s", timeout_s, proc.pid)
        _kill_process_tree(proc)
        try:
            proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            pass
        return 124


def _hub_url() -> str:
    return os.environ.get("IZUMI_HUB_URL", "http://127.0.0.1:8700").rstrip("/")


def _hub_gpu_request(endpoint: str, payload: dict, timeout: float = 125.0) -> dict | None:
    """Call Izumi Hub GPU endpoint; returns parsed JSON on HTTP 2xx/4xx (e.g. 409 busy), None only if offline."""
    hub_base = _hub_url()
    headers = {"Content-Type": "application/json", "X-Izumi": "1"}
    token = os.environ.get("IZUMI_TOKEN")
    if token:
        headers["Authorization"] = f"Bearer {token}"
    req = urllib.request.Request(
        f"{hub_base}{endpoint}",
        data=json.dumps(payload).encode("utf-8"),
        headers=headers,
        method="POST",
    )
    try:
        with urllib.request.urlopen(req, timeout=timeout) as resp:
            return json.loads(resp.read().decode("utf-8"))
    except urllib.error.HTTPError as exc:
        try:
            return json.loads(exc.read().decode("utf-8"))
        except Exception:
            return {"ok": False, "error": f"http_{exc.code}"}
    except Exception:
        return None


def _acquire_gpu_or_fallback() -> tuple[bool, str | None]:
    """Acquire central GPU lease via Hub; return (lease_held, busy_error).

    When Hub is online and rejects with 409 gpu_busy, return (False, error) so caller
    aborts instead of risking CUDA OOM. Only fall back to direct unload when Hub is offline.
    """
    res = _hub_gpu_request(
        "/api/gpu/acquire",
        {"owner": "render", "pid": os.getpid(), "wait_s": 120.0, "ttl_s": 1800.0},
        timeout=130.0,
    )
    if res is not None:
        if res.get("ok"):
            return True, None
        err = str(res.get("error") or "gpu_busy")
        if err == "gpu_busy" or err.startswith("gpu_busy"):
            detail = err
            holder = res.get("holder")
            if isinstance(holder, dict) and holder.get("owner"):
                detail = f"{detail} (đang giữ bởi {holder['owner']})"
            return False, f"GPU đang bận ({detail}), dừng để tránh tràn VRAM."
        return False, f"Hub từ chối cấp GPU ({err}), kiểm tra IZUMI_TOKEN / IZUMI_HUB_URL."
    ollama_base = os.environ.get("OLLAMA_HOST", "http://127.0.0.1:11434").rstrip("/")
    try:
        with urllib.request.urlopen(f"{ollama_base}/api/ps", timeout=2.0) as resp:
            ps = json.loads(resp.read().decode("utf-8"))
        for m in ps.get("models", []):
            name = m.get("name")
            if name:
                req = urllib.request.Request(
                    f"{ollama_base}/api/generate",
                    data=json.dumps({"model": name, "prompt": "", "keep_alive": 0}).encode("utf-8"),
                    headers={"Content-Type": "application/json"},
                    method="POST",
                )
                urllib.request.urlopen(req, timeout=3.0).close()
    except Exception as exc:
        _LOG.warning("fallback ollama unload skipped: %s", exc)
    imeji_v2_base = os.environ.get("IMEJI_V2_URL", "http://127.0.0.1:8002").rstrip("/")
    try:
        req = urllib.request.Request(f"{imeji_v2_base}/system/unload", data=b"{}", method="POST")
        urllib.request.urlopen(req, timeout=2.0).close()
    except Exception as exc:
        _LOG.warning("fallback imeji_v2 unload skipped: %s", exc)
    return False, None


def _release_vram_before_render() -> bool:
    held, _ = _acquire_gpu_or_fallback()
    return held


def _release_gpu_lease_after_render(acquired: bool) -> None:
    if acquired:
        _hub_gpu_request("/api/gpu/release", {"owner": "render"}, timeout=5.0)


def _build_steps_meta(lesson: Path, stage: str = "all", title: str | None = None,
                      level: str = "N5") -> list[tuple[str, list[str], Path, bool]]:
    """Danh sách (tên bước, lệnh, thư mục chạy, cần_gpu_lease)."""
    name = lesson.name
    title = title or _title(lesson)
    py, bun, node = sys.executable, _bun(), "node"

    def at(suffix: str) -> str:
        return str(lesson / f"{name}{suffix}")

    def script(relative: str, *args: str) -> list[str]:
        return [py, str(REPO / relative), *args]

    ptc = script("scripts/opencut_ptc.py", "lesson", "--out", str(lesson), "--name", name, "--title", title,
                 "--level", level, "--script", at(".script.vi.txt"), "--visuals", at(".visuals.json"), "--karaoke")
    micro = _is_micro_lesson(lesson)
    intro_clip = at(".intro.mp4") if micro else at(".brand-intro.mp4")
    bgm_delay = 0.0 if micro else BRAND_INTRO_SECONDS
    clips = ["--intro", intro_clip, "--outro", at(".outro.mp4")]
    steps: list[tuple[str, list[str], Path, bool]] = [
        ("gate coder", script("pipeline/3_gate_coder.py", str(lesson / "make_visuals.py")), REPO, False),
    ]
    if _has_imeji_prompts(lesson):
        steps.append(("imeji assets", script("pipeline/2b_gen_assets.py", str(lesson)), REPO, True))
    blender_cli = REPO.parent.parent / "packages" / "izumi_blender" / "cli.py"
    for spec_path in _blender_shots(lesson):
        out_mp4 = _shot_output(lesson, spec_path)
        steps.append((f"blender {spec_path.stem}",
                      [py, str(blender_cli), "shot", "--spec", str(spec_path), "--out", str(out_mp4)], REPO, True))
    steps += [
        ("make_visuals", [py, str(lesson / "make_visuals.py")], REPO, False),
        ("tts", ptc + ["--stage", "tts"], REPO, False),
    ]
    for kind in ("intro", "outro"):
        steps += [
            (f"{kind} voice", [bun, "run", "scripts/speak.ts", at(f".{kind}.json")], INTRO_APP, False),
            (f"{kind} render", [bun, "run", "scripts/render.ts", f"scenes/{name}.{kind}.props.json",
                                "-o", at(f".{kind}.mp4")], INTRO_APP, True),
        ]
    if not micro:
        steps.append(("brand intro", script("scripts/brand_intro.py", "concat", at(".intro.mp4"), "-o", at(".brand-intro.mp4")), REPO, False))
    steps += [
        ("scenes", ptc + clips + ["--stage", "scenes"], REPO, False),
        ("dom audit", [node, "scripts/lesson.ts", "check", at(".visuals.json"), at(".project.json"), "--audit-mode"],
         INTRO_APP, False),
        ("preview", [node, "scripts/lesson.ts", "preview", at(".visuals.json"), at(".project.json"), "--sample",
                     "-o", str(lesson / "_preview")], INTRO_APP, True),
    ]
    if stage == "preview":
        return steps

    mix = script("scripts/lesson_audio.py", "mix", at(".mp4"), "--mood", _bgm_mood(lesson),
                 "--bgm-delay", f"{bgm_delay:g}")
    for flag, suffix in (("--markers", ".markers.json"), ("--ink-events", ".ink-events.json"),
                         ("--sfx-events", ".sfx-events.json")):
        mix += [flag, at(suffix)]
    steps += [
        ("render", ptc + clips + ["--render", "--scene-cache"], REPO, True),
        ("mix", mix + ["-o", at(".mixed.mp4")], REPO, False),
        ("corner logo", script("scripts/brand_intro.py", "apply", at(".mixed.mp4"), "-o", at(".final.mp4")), REPO, False),
        ("qc video", script("scripts/lesson_qc.py", "video", at(".final.mp4")), REPO, False),
        ("thumbnail", script("scripts/opencut_ptc.py", "thumbnail", "--out", str(lesson), "--name", name,
                             "--title", title), REPO, False),
    ]

    short = lesson / f"{name}.short.visuals.json"
    if short.is_file():
        cue = _short_cue(short)
        if cue is None:
            raise SystemExit(f"[4_build] {short.name}: không có cảnh grammar để lấy cue cho Short")
        steps += [
            ("short render", [node, "scripts/lesson.ts", "short", str(short), at(".project.json"),
                              "--grammar", str(cue), "-o", at(".short.mp4")], INTRO_APP, True),
            ("short mix", script("scripts/lesson_audio.py", "mix", at(".short.mp4"), "--mood", "shorts",
                                 "-o", at(".short.mixed.mp4")), REPO, False),
            ("short logo", script("scripts/brand_intro.py", "apply", at(".short.mixed.mp4"),
                                  "-o", at(".short.final.mp4"), "--short"), REPO, False),
            ("short qc", script("scripts/lesson_qc.py", "video", at(".short.final.mp4"), "--short"), REPO, False),
        ]
    return steps


def build_steps(lesson: Path, stage: str = "all", title: str | None = None,
                level: str = "N5") -> list[tuple[str, list[str], Path]]:
    """Danh sách (tên bước, lệnh, thư mục chạy). `lesson` là đường dẫn tuyệt đối của thư mục bài."""
    return [(lbl, cmd, cwd) for lbl, cmd, cwd, _ in _build_steps_meta(lesson, stage, title, level)]


def _existing_only(command: list[str]) -> list[str]:
    """Bỏ cờ sự kiện của bước mix khi file không được sinh ra."""
    out = list(command)
    for flag in ("--markers", "--ink-events", "--sfx-events"):
        if flag in out:
            i = out.index(flag)
            if not Path(out[i + 1]).is_file():
                del out[i:i + 2]
    return out


AOI_QC_FILE = "aoi_preview_qc.json"


def _file_sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest() if path.is_file() else ""


def _aoi_qc_hashes(lesson: Path) -> dict[str, str]:
    return {
        "make_visuals_sha256": _file_sha256(lesson / "make_visuals.py"),
        "storyboard_sha256": _file_sha256(lesson / "storyboard.json"),
    }


def _inspect_preview_image_with_aoi(img_path: Path) -> tuple[bool, str]:
    """Gọi Aoi (Hub /api/qwen/chat) chấm 1 ảnh _preview/; trả (ok, ghi_chú)."""
    import base64

    hub_url = _hub_url()
    headers = {"Content-Type": "application/json", "X-Izumi": "1"}
    token = os.environ.get("IZUMI_TOKEN")
    if token:
        headers["Authorization"] = f"Bearer {token}"
    try:
        num_ctx = max(1024, min(32768, int(os.environ.get("AOI_QC_NUM_CTX", "4096"))))
    except ValueError:
        num_ctx = 4096
    b64 = base64.b64encode(img_path.read_bytes()).decode("ascii")
    prompt = (
        "Kiểm tra ảnh preview bài giảng theo 4 tiêu chí: (1) chữ đè nhau, (2) tràn khung, "
        "(3) phụ đề bị chìm thiếu tương phản, (4) lỗi nhân vật/nền. "
        'Trả về JSON duy nhất: {"pass": true/false, "issue": "mô tả ngắn và gợi ý sửa nếu fail"}.'
    )
    body = json.dumps({
        "messages": [{"role": "user", "content": prompt, "images": [b64]}],
        "num_ctx": num_ctx,
        "allow_tools": False,
        "wait_s": 60.0,
    }).encode("utf-8")
    req = urllib.request.Request(f"{hub_url}/api/qwen/chat", data=body, headers=headers, method="POST")
    try:
        with urllib.request.urlopen(req, timeout=90.0) as resp:
            data = json.loads(resp.read().decode("utf-8"))
    except (urllib.error.URLError, TimeoutError, OSError) as exc:
        raise ConnectionError(f"Aoi/Hub offline: {exc}") from exc
    if data.get("ok") is False:
        return False, str(data.get("error") or "Aoi trả về ok=False")
    reply = str(data.get("reply") or data.get("content") or "").strip()
    if not reply:
        return False, "Aoi trả về phản hồi rỗng (fail-closed)"
    try:
        start = reply.find("{")
        end = reply.rfind("}")
        parsed = json.loads(reply[start:end + 1]) if start != -1 and end != -1 else {}
        if isinstance(parsed.get("pass"), bool):
            return parsed["pass"], str(parsed.get("issue") or "")
    except ValueError:
        pass
    return False, f"Aoi không trả về JSON {{'pass': bool}} hợp lệ: {reply[:200]}"


def _run_aoi_preview_qc(lesson: Path) -> dict:
    """Chạy Aoi Vision QC trên ảnh mẫu trong `<lesson>/_preview/` và lưu `build/aoi_preview_qc.json`."""
    preview_dir = lesson / "_preview"
    images = sorted(preview_dir.glob("*.png")) if preview_dir.is_dir() else []
    hashes = _aoi_qc_hashes(lesson)
    report: dict = {
        "status": "PASS",
        "checked_images": [im.name for im in images],
        "issues": [],
        **hashes,
    }
    if not images:
        report["status"] = "FAIL"
        report["issues"].append({"image": "_preview", "issue": "không tìm thấy ảnh PNG nào trong _preview/"})
    else:
        for im in images:
            try:
                ok, note = _inspect_preview_image_with_aoi(im)
            except ConnectionError as exc:
                report["status"] = "OFFLINE"
                report["issues"].append({"image": im.name, "issue": str(exc)})
                break
            if not ok:
                report["status"] = "FAIL"
                report["issues"].append({"image": im.name, "issue": note or "Aoi đánh dấu lỗi bố cục/thẩm mỹ"})
    out = lesson / "build" / AOI_QC_FILE
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    return report


def _verify_aoi_preview_gate(lesson: Path, *, override_reason: str = "") -> tuple[bool, str]:
    """Khóa cứng render full nếu chưa có `build/aoi_preview_qc.json` đạt PASS khớp hash hiện tại."""
    reason = (override_reason or "").strip()
    if reason:
        _LOG.warning("[4_build] Override Aoi Hard Gate theo yêu cầu người dùng: %s", reason)
        return True, f"overridden: {reason}"
    qc_path = lesson / "build" / AOI_QC_FILE
    if not qc_path.is_file():
        return False, f"thiếu {qc_path} — chạy `python pipeline/4_build.py {lesson.name} --stage preview` trước"
    try:
        data = json.loads(qc_path.read_text(encoding="utf-8"))
    except (OSError, ValueError) as exc:
        return False, f"{AOI_QC_FILE} hỏng định dạng: {exc}"
    if data.get("status") != "PASS":
        return False, f"Aoi Preview QC chưa PASS (status={data.get('status')}, issues={len(data.get('issues') or [])})"
    cur = _aoi_qc_hashes(lesson)
    for k in ("make_visuals_sha256", "storyboard_sha256"):
        if cur[k] and data.get(k) != cur[k]:
            return False, f"{k} đã thay đổi sau lần preview cuối — cần chạy lại `--stage preview`"
    return True, "ok"


def _norm_step_name(name: str) -> str:
    return " ".join(name.strip().lower().replace("_", " ").replace("-", " ").split())


def _resolve_from_step(steps: list[tuple[str, list[str], Path]], from_step: str) -> int | None:
    target = _norm_step_name(from_step)
    if not target:
        return 0
    for idx, (label, _, _) in enumerate(steps):
        if _norm_step_name(label) == target:
            return idx
    return None


def _sample_vram_mb() -> int | None:
    """Đọc VRAM đang dùng (MiB) qua nvidia-smi (best-effort, không lỗi nếu thiếu GPU)."""
    try:
        out = subprocess.check_output(
            ["nvidia-smi", "--query-gpu=memory.used", "--format=csv,noheader,nounits"],
            text=True, timeout=3, stderr=subprocess.DEVNULL,
        )
        vals = [int(x.strip()) for x in out.splitlines() if x.strip().isdigit()]
        return max(vals) if vals else None
    except Exception:
        return None


def _sample_ram_used_mb() -> int | None:
    """Đọc RAM hệ thống đang dùng (MiB) bằng stdlib (Windows GlobalMemoryStatusEx / /proc/meminfo)."""
    if os.name == "nt":
        try:
            import ctypes

            class _MemStat(ctypes.Structure):
                _fields_ = [
                    ("dwLength", ctypes.c_ulong),
                    ("dwMemoryLoad", ctypes.c_ulong),
                    ("ullTotalPhys", ctypes.c_ulonglong),
                    ("ullAvailPhys", ctypes.c_ulonglong),
                    ("ullTotalPageFile", ctypes.c_ulonglong),
                    ("ullAvailPageFile", ctypes.c_ulonglong),
                    ("ullTotalVirtual", ctypes.c_ulonglong),
                    ("ullAvailVirtual", ctypes.c_ulonglong),
                    ("ullAvailExtendedVirtual", ctypes.c_ulonglong),
                ]

            stat = _MemStat()
            stat.dwLength = ctypes.sizeof(_MemStat)
            if ctypes.windll.kernel32.GlobalMemoryStatusEx(ctypes.byref(stat)):
                return int((stat.ullTotalPhys - stat.ullAvailPhys) // (1024 * 1024))
        except Exception:
            return None
    return None


def _build_plan_payload(lesson: Path, stage: str, title: str | None, level: str) -> dict:
    """Sinh cấu trúc JSON danh sách bước để đối chiếu golden (mục 0.2)."""
    steps_meta = _build_steps_meta(lesson, stage, title, level)
    return {
        "lesson": lesson.name,
        "stage": stage,
        "level": level,
        "micro_lesson": _is_micro_lesson(lesson),
        "steps": [
            {
                "index": idx,
                "label": label,
                "cmd": cmd,
                "cwd": str(cwd),
                "needs_gpu": needs_gpu,
            }
            for idx, (label, cmd, cwd, needs_gpu) in enumerate(steps_meta, start=1)
        ],
    }


def _write_build_timing(lesson: Path, stage: str, level: str, step_timings: list[dict],
                        total_elapsed_s: float, peak_vram_mb: int | None, peak_ram_mb: int | None) -> Path:
    """Ghi baseline thời gian từng bước + đỉnh VRAM/RAM vào `<bai>/_build_timing.json` (mục 0.3)."""
    out = lesson / "_build_timing.json"
    payload = {
        "lesson": lesson.name,
        "stage": stage,
        "level": level,
        "total_elapsed_s": round(total_elapsed_s, 3),
        "peak_vram_mb": peak_vram_mb,
        "peak_ram_mb": peak_ram_mb,
        "steps": step_timings,
    }
    out.write_text(json.dumps(payload, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    return out


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("lesson_dir", type=Path)
    parser.add_argument("--stage", choices=("preview", "all"), default="all")
    parser.add_argument("--title")
    parser.add_argument("--level", default="N5")
    parser.add_argument("--dry-run", action="store_true")
    parser.add_argument("--plan-json", action="store_true",
                        help="In danh sách bước (label, cmd, cwd, needs_gpu) thành JSON rồi thoát, không chạy")
    parser.add_argument("--from", dest="from_step", default="",
                        help="Bắt đầu chạy lại từ tên bước chỉ định (cổng 3 luôn tự chạy đầu tiên; xem bằng --list-steps)")
    parser.add_argument("--list-steps", action="store_true",
                        help="In danh sách các bước của stage hiện tại rồi thoát")
    parser.add_argument("--override-aoi-qc", default="",
                        help="Lý do bỏ qua cổng cứng Aoi Preview QC khi Ollama offline hoặc báo lỗi giả")
    args = parser.parse_args(argv)

    lesson = args.lesson_dir.resolve()
    if not (lesson / "make_visuals.py").is_file():
        print(f"[4_build] thiếu {lesson / 'make_visuals.py'} (vai coder viết trước)", file=sys.stderr)
        return 2

    if args.plan_json:
        print(json.dumps(_build_plan_payload(lesson, args.stage, args.title, args.level),
                         ensure_ascii=False, indent=2))
        return 0

    initial_steps = build_steps(lesson, args.stage, args.title, args.level)
    if args.list_steps:
        for i, (label, _, _) in enumerate(initial_steps, start=1):
            print(f"{i}. {label}")
        if args.stage == "all" and not (lesson / f"{lesson.name}.short.visuals.json").is_file():
            print("# Lưu ý: các bước 'short ...' chỉ xuất hiện sau khi make_visuals.py sinh *.short.visuals.json.")
        return 0

    start_idx = 0
    if args.from_step:
        found_idx = _resolve_from_step(initial_steps, args.from_step)
        if found_idx is None:
            names = ", ".join(lbl for lbl, _, _ in initial_steps)
            print(f"[4_build] không tìm thấy bước '{args.from_step}'. Các bước hợp lệ: {names}", file=sys.stderr)
            return 2
        start_idx = found_idx

    if not args.dry_run and args.stage == "all":
        ok_gate, gate_msg = _verify_aoi_preview_gate(lesson, override_reason=args.override_aoi_qc)
        if not ok_gate:
            print(f"[4_build] KHÓA CỨNG (Aoi Preview QC): {gate_msg}", file=sys.stderr)
            return 2

    lease_held = False
    if not args.dry_run:
        sync_custom_scenes(lesson)
        lease_held, busy_err = _acquire_gpu_or_fallback()
        if busy_err is not None:
            print(f"[4_build] {busy_err}", file=sys.stderr)
            return 2

    # Cổng 3 (gate coder, index 0) luôn chạy đầu tiên kể cả khi dùng --from để không đi vòng qua cổng.
    ran_gate_for_from = start_idx == 0
    done = 0 if not ran_gate_for_from else start_idx
    build_t0 = time.perf_counter()
    step_timings: list[dict] = []
    peak_vram_mb = _sample_vram_mb()
    peak_ram_mb = _sample_ram_used_mb()
    try:
        while True:
            steps_meta = _build_steps_meta(lesson, args.stage, args.title, args.level)
            if done >= len(steps_meta):
                if not args.dry_run and args.stage == "preview":
                    if lease_held:
                        _release_gpu_lease_after_render(True)
                        lease_held = False
                    rep = _run_aoi_preview_qc(lesson)
                    if rep["status"] != "PASS":
                        print(f"[4_build] Aoi Preview QC {rep['status']}: {rep['issues']}", file=sys.stderr)
                        return 2
                    print(f"[4_build] Aoi Preview QC PASS ({len(rep['checked_images'])} ảnh)", flush=True)
                return 0
            label, command, cwd, step_needs_gpu = steps_meta[done]
            command = command if args.dry_run else _existing_only(command)
            print(f"[4_build] {done + 1}. {label}: {subprocess.list2cmdline(command)}", flush=True)
            spec = lesson / "blender_shots" / f"{label.removeprefix('blender ')}.json"
            is_shot = label.startswith("blender ")
            if not args.dry_run and is_shot and _shot_is_current(lesson, spec):
                print(f"[4_build] bỏ qua '{label}': file mô tả không đổi", flush=True)
                step_timings.append({
                    "index": done + 1, "label": label, "needs_gpu": step_needs_gpu,
                    "skipped": True, "exit_code": 0, "elapsed_s": 0.0,
                })
            elif not args.dry_run:
                if is_shot:
                    _shot_output(lesson, spec).parent.mkdir(parents=True, exist_ok=True)
                step_env = os.environ.copy()
                step_env.setdefault("IZUMI_GPU_LEASE_OWNER", "render")
                step_t0 = time.perf_counter()
                code = _run_step_with_timeout(command, cwd=cwd, env=step_env, timeout_s=_step_timeout_s(label))
                vram_now = _sample_vram_mb()
                ram_now = _sample_ram_used_mb()
                if vram_now is not None:
                    peak_vram_mb = vram_now if peak_vram_mb is None else max(peak_vram_mb, vram_now)
                if ram_now is not None:
                    peak_ram_mb = ram_now if peak_ram_mb is None else max(peak_ram_mb, ram_now)
                step_timings.append({
                    "index": done + 1, "label": label, "needs_gpu": step_needs_gpu,
                    "skipped": False, "exit_code": code,
                    "elapsed_s": round(time.perf_counter() - step_t0, 3),
                    "vram_mb": vram_now, "ram_mb": ram_now,
                })
                if code:
                    print(f"[4_build] bước '{label}' lỗi (exit {code}), dừng.", file=sys.stderr)
                    return code
                if is_shot:
                    _shot_output(lesson, spec).with_suffix(".hash").write_text(_shot_key(spec), encoding="utf-8")
            if not ran_gate_for_from:
                ran_gate_for_from = True
                done = start_idx
            else:
                done += 1
            if lease_held and not args.dry_run:
                later_meta = _build_steps_meta(lesson, args.stage, args.title, args.level)[done:]
                if not any(needs_gpu for _, _, _, needs_gpu in later_meta):
                    _release_gpu_lease_after_render(True)
                    lease_held = False
    finally:
        if not args.dry_run and step_timings:
            _write_build_timing(lesson, args.stage, args.level, step_timings,
                                time.perf_counter() - build_t0, peak_vram_mb, peak_ram_mb)
        if lease_held:
            _release_gpu_lease_after_render(True)


if __name__ == "__main__":
    raise SystemExit(main())
