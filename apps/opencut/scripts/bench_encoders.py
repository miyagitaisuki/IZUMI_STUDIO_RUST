#!/usr/bin/env python3
"""Measures H.264 encoders on one clip before any of them is made the default (standard library only).

Every candidate encodes the same source. Quality is scored against a reference encode
(x264 CRF 18, preset medium: the `ENC` of izumi-media) with VMAF (libvmaf) and PSNR. The
final-output thresholds (Mục 5.5, approved) are VMAF >= 93 and PSNR >= 40 dB against that reference.
Candidates whose encoder ffmpeg does not have are listed as skipped; the script does not pick a winner.

  python scripts/bench_encoders.py --source out.mp4 --out-dir scratch/enc --json scratch/enc/report.json
  python scripts/bench_encoders.py clip.mp4 --out-dir scratch/enc --only nvenc_hq_p6_cq19 --seconds 60

Set OPENCUT_FFMPEG to the ffmpeg binary (default: the one on PATH). ffmpeg must include libvmaf.
"""
from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import time
from pathlib import Path

REFERENCE = "x264_crf18_medium"

# NVENC HQ as approved for the preview/final candidate (RTX 5060 Ti 16 GB).
NVENC_HQ = ["-c:v", "h264_nvenc", "-preset", "p6", "-rc", "vbr", "-cq", "19", "-b:v", "0",
            "-spatial-aq", "1", "-temporal-aq", "1"]

def nvenc_hq(cq: int) -> list[str]:
    """NVENC HQ như bản chốt, chỉ đổi hằng số CQ (dùng để so ở mức dung lượng gần x264)."""
    return [*NVENC_HQ[:NVENC_HQ.index("-cq") + 1], str(cq), *NVENC_HQ[NVENC_HQ.index("-cq") + 2:]]


# `pre`: options placed before `-i` (decoder side). `enc`: encoder options after `-i`.
CANDIDATES: dict[str, dict[str, list[str]]] = {
    REFERENCE: {"enc": ["-c:v", "libx264", "-preset", "medium", "-crf", "18"]},
    "nvenc_hq_p6_cq19": {"enc": NVENC_HQ},
    "nvenc_hq_p6_cq19_cuda_decode": {"pre": ["-hwaccel", "cuda"], "enc": NVENC_HQ},
    "nvenc_hq_p6_cq23_cuda_decode": {"pre": ["-hwaccel", "cuda"], "enc": nvenc_hq(23)},
    "nvenc_hq_p6_cq25_cuda_decode": {"pre": ["-hwaccel", "cuda"], "enc": nvenc_hq(25)},
    "libopenh264_4M": {"enc": ["-c:v", "libopenh264", "-b:v", "4M"]},
}


def ffmpeg() -> str:
    exe = os.environ.get("OPENCUT_FFMPEG") or shutil.which("ffmpeg")
    if not exe:
        raise SystemExit("ffmpeg not found: set OPENCUT_FFMPEG")
    return exe


def _ffprobe(exe: str) -> str:
    sibling = Path(exe).with_name("ffprobe.exe" if os.name == "nt" else "ffprobe")
    return str(sibling) if sibling.is_file() else "ffprobe"


def _ffmpeg_list(exe: str, flag: str) -> str:
    return subprocess.run([exe, "-hide_banner", flag], capture_output=True, text=True,
                          encoding="utf-8", errors="replace").stdout


def encoder_names(exe: str) -> set[str]:
    return {m.group(1) for m in re.finditer(r"^\s*V\S*\s+(\S+)", _ffmpeg_list(exe, "-encoders"), re.M)}


def filter_names(exe: str) -> set[str]:
    return {m.group(1) for m in re.finditer(r"^\s*\S{2,3}\s+(\S+)\s+\S+->\S+", _ffmpeg_list(exe, "-filters"), re.M)}


def encoder_of(spec: dict[str, list[str]]) -> str:
    enc = spec["enc"]
    return enc[enc.index("-c:v") + 1]


def duration_of(exe: str, src: Path) -> float:
    out = subprocess.run([_ffprobe(exe), "-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", str(src)],
                         capture_output=True, text=True, encoding="utf-8", errors="replace").stdout.strip()
    return float(out)


def encode(exe: str, src: Path, dst: Path, spec: dict[str, list[str]], seconds: float) -> float:
    cmd = [exe, "-y", "-hide_banner", "-loglevel", "error", *spec.get("pre", [])]
    if seconds > 0:
        cmd += ["-t", str(seconds)]
    cmd += ["-i", str(src), "-map", "0:v:0", *spec["enc"], "-pix_fmt", "yuv420p", "-an", str(dst)]
    start = time.perf_counter()
    done = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", errors="replace")
    elapsed = time.perf_counter() - start
    if done.returncode != 0:
        raise RuntimeError(f"ffmpeg lỗi khi mã hoá {dst.name}: {done.stderr.strip()[-300:]}")
    return elapsed


def vmaf(exe: str, dist: Path, ref: Path, log_json: Path) -> float:
    # libvmaf ghi log theo đường dẫn tương đối với cwd: chạy trong thư mục của log, dùng tên file
    # để tránh dấu ":" của ổ đĩa Windows trong chuỗi bộ lọc.
    graph = f"[0:v][1:v]libvmaf=log_fmt=json:log_path={log_json.name}"
    done = subprocess.run([exe, "-hide_banner", "-loglevel", "error", "-i", str(dist.resolve()),
                           "-i", str(ref.resolve()), "-lavfi", graph, "-f", "null", "-"],
                          cwd=str(log_json.parent.resolve()), capture_output=True, text=True,
                          encoding="utf-8", errors="replace")
    if done.returncode != 0:
        raise RuntimeError(f"libvmaf lỗi: {done.stderr.strip()[-300:]}")
    return float(json.loads(log_json.read_text(encoding="utf-8"))["pooled_metrics"]["vmaf"]["mean"])


def psnr(exe: str, dist: Path, ref: Path) -> float:
    done = subprocess.run([exe, "-hide_banner", "-loglevel", "info", "-i", str(dist), "-i", str(ref),
                           "-lavfi", "[0:v][1:v]psnr", "-f", "null", "-"],
                          capture_output=True, text=True, encoding="utf-8", errors="replace")
    if done.returncode != 0:
        raise RuntimeError(f"psnr lỗi: {done.stderr.strip()[-300:]}")
    match = re.findall(r"average:([0-9.]+|inf)", done.stderr)
    if not match:
        raise RuntimeError("không đọc được PSNR trung bình từ ffmpeg")
    return float("inf") if match[-1] == "inf" else float(match[-1])


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("source", type=Path, help="video nguồn (bản render của bài)")
    parser.add_argument("--out-dir", required=True, type=Path, help="thư mục ghi các bản mã hoá tạm")
    parser.add_argument("--seconds", type=float, default=0, help="chỉ đo N giây đầu; 0 = cả clip")
    parser.add_argument("--only", nargs="*", help="chỉ đo các ứng viên có tên này (luôn gồm tham chiếu)")
    parser.add_argument("--json", type=Path, help="ghi báo cáo JSON ra file này")
    parser.add_argument("--min-vmaf", type=float, default=93.0)
    parser.add_argument("--min-psnr", type=float, default=40.0)
    args = parser.parse_args(argv)

    if not args.source.is_file():
        print(f"không thấy nguồn: {args.source}", file=sys.stderr)
        return 2
    exe = ffmpeg()
    if "libvmaf" not in filter_names(exe):
        raise SystemExit("ffmpeg này không có bộ lọc libvmaf")
    have = encoder_names(exe)
    args.out_dir.mkdir(parents=True, exist_ok=True)
    src = args.source.resolve()
    clip_s = min(duration_of(exe, src), args.seconds) if args.seconds > 0 else duration_of(exe, src)

    names = [REFERENCE] + [n for n in CANDIDATES if n != REFERENCE and (not args.only or n in args.only)]
    results: list[dict] = []
    ref_path = args.out_dir / f"{REFERENCE}.mp4"
    print(f"== tham chiếu {REFERENCE}", flush=True)
    ref_time = encode(exe, src, ref_path, CANDIDATES[REFERENCE], args.seconds)
    results.append({"name": REFERENCE, "encode_s": round(ref_time, 2), "size_mb": round(ref_path.stat().st_size / 1e6, 2),
                    "kbps": round(ref_path.stat().st_size * 8 / 1000 / clip_s), "vmaf": None, "psnr_db": None,
                    "pass": None})

    for name in names[1:]:
        spec = CANDIDATES[name]
        if encoder_of(spec) not in have:
            results.append({"name": name, "skipped": f"ffmpeg không có encoder {encoder_of(spec)}"})
            print(f"== {name}: bỏ qua (không có {encoder_of(spec)})", flush=True)
            continue
        out = args.out_dir / f"{name}.mp4"
        print(f"== {name}", flush=True)
        try:
            elapsed = encode(exe, src, out, spec, args.seconds)
            v = vmaf(exe, out, ref_path, args.out_dir / f"{name}.vmaf.json")
            p = psnr(exe, out, ref_path)
        except RuntimeError as error:
            results.append({"name": name, "error": str(error), "pass": False})
            continue
        size = out.stat().st_size
        ok = v >= args.min_vmaf and p >= args.min_psnr
        results.append({"name": name, "encode_s": round(elapsed, 2), "size_mb": round(size / 1e6, 2),
                        "kbps": round(size * 8 / 1000 / clip_s), "vmaf": round(v, 2),
                        "psnr_db": round(p, 2) if p != float("inf") else "inf", "pass": ok})

    report = {"source": str(src), "reference": REFERENCE, "clip_seconds": round(clip_s, 2),
              "min_vmaf": args.min_vmaf, "min_psnr": args.min_psnr, "results": results}
    print("| ứng viên | mã hoá (s) | kích thước (MB) | kbps | VMAF | PSNR (dB) | đạt |")
    print("|---|---|---|---|---|---|---|")
    for r in results:
        if "skipped" in r or "error" in r:
            print(f"| {r['name']} | — | — | — | — | — | {r.get('skipped') or 'lỗi: ' + r['error'][:120]} |")
            continue
        if r["pass"] is None:
            print(f"| {r['name']} (tham chiếu) | {r['encode_s']} | {r['size_mb']} | {r['kbps']} | — | — | — |")
            continue
        print(f"| {r['name']} | {r['encode_s']} | {r['size_mb']} | {r['kbps']} | {r['vmaf']} | {r['psnr_db']} "
              f"| {'có' if r['pass'] else 'không'} |")
    if args.json:
        args.json.parent.mkdir(parents=True, exist_ok=True)
        args.json.write_text(json.dumps(report, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
