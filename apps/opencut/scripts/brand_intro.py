"""Nhận diện kênh IZUMI project: intro logo 6s và logo góc trên trái (kiểu đài truyền hình).

    python scripts/brand_intro.py            # tạo assets/brand/* nếu thiếu
    python scripts/brand_intro.py --force    # tạo lại

Tạo ra (gitignore, sinh lại được):
    assets/brand/izumi_intro_16x9.mp4   1920x1080, 30fps, AAC 48 kHz stereo
    assets/brand/izumi_intro_9x16.mp4   1080x1920 cho Shorts
    assets/brand/izumi_corner.png       logo góc, nền trong suốt

Chuyển động: ô 泉 rơi xuống nảy (0.3-1.2s), "IZUMI project" trượt vào (1.2-2.0s), vệt sáng + 4 nốt
Đô-Mi-Son-Đô (2.0s), mờ về trắng (5.2-6.0s). Âm thanh tự tổng hợp, không bản quyền.
"""
from __future__ import annotations

import argparse
import math
import os
import struct
import subprocess
import sys
import tempfile
import wave
from pathlib import Path
from typing import TYPE_CHECKING

if TYPE_CHECKING:  # Pillow is imported inside the drawing functions (extras `pipeline`)
    from PIL import Image, ImageFont

REPO = Path(__file__).resolve().parents[1]
BRAND = REPO / "assets" / "brand"
INTRO_16x9 = BRAND / "izumi_intro_16x9.mp4"
INTRO_9x16 = BRAND / "izumi_intro_9x16.mp4"
CORNER = BRAND / "izumi_corner.png"
INTRO_SECONDS = 6.0

BLUE = (46, 146, 214)
FPS = 30
FONTS = Path(os.environ.get("WINDIR", r"C:\Windows")) / "Fonts"


def _font(names: list[str], size: int, weight: int | None = None) -> ImageFont.FreeTypeFont:
    from PIL import ImageFont  # Pillow: only when drawing (extras `pipeline`)
    for n in names:
        p = FONTS / n
        if p.exists():
            f = ImageFont.truetype(str(p), size)
            if weight is not None:
                try:
                    f.set_variation_by_axes([weight])
                except Exception:
                    pass
            return f
    raise FileNotFoundError(f"none of these fonts found in {FONTS}: {names}")


KANJI = ["NotoSansJP-VF.ttf", "YuGothB.ttc", "meiryob.ttc"]
LATIN_BOLD = ["bahnschrift.ttf", "segoeuib.ttf"]
LATIN_LIGHT = ["segoeuil.ttf", "segoeui.ttf"]


def logo_tile(size: int) -> Image.Image:
    """Ô vuông bo góc xanh, chữ 泉 trắng (vẽ 2x rồi thu nhỏ cho mịn)."""
    from PIL import Image, ImageDraw  # Pillow: only when drawing (extras `pipeline`)
    s2 = size * 2
    big = Image.new("RGBA", (s2, s2), (0, 0, 0, 0))
    d = ImageDraw.Draw(big)
    d.rounded_rectangle((0, 0, s2 - 1, s2 - 1), radius=int(s2 * 0.21), fill=BLUE + (255,))
    d.text((s2 // 2, s2 // 2 + int(s2 * 0.02)), "泉", font=_font(KANJI, int(s2 * 0.635), 600), fill="white", anchor="mm")
    return big.resize((size, size), Image.LANCZOS)


def wordmark(scale: float = 1.0, color=BLUE) -> Image.Image:
    from PIL import Image, ImageDraw  # Pillow: only when drawing (extras `pipeline`)
    f1 = _font(LATIN_BOLD, int(150 * scale))
    f2 = _font(LATIN_LIGHT, int(110 * scale))
    img = Image.new("RGBA", (int(900 * scale), int(200 * scale)), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    mid = int(100 * scale)
    d.text((0, mid), "IZUMI", font=f1, fill=color + (255,), anchor="lm")
    w1 = d.textlength("IZUMI", font=f1)
    d.text((w1 + 30 * scale, mid + 8 * scale), "project", font=f2, fill=color + (255,), anchor="lm")
    return img.crop(img.getbbox())


def corner_logo() -> Image.Image:
    """Logo góc: ô 泉 nhỏ + chữ IZUMI, hơi trong suốt (cao 64 px ở khung 1080)."""
    from PIL import Image, ImageDraw  # Pillow: only when drawing (extras `pipeline`)
    h = 64
    tile = logo_tile(h)
    f = _font(LATIN_BOLD, 44)
    tmp = ImageDraw.Draw(Image.new("RGBA", (1, 1)))
    tw = int(tmp.textlength("IZUMI", font=f))
    img = Image.new("RGBA", (h + 14 + tw + 4, h), (0, 0, 0, 0))
    img.paste(tile, (0, 0), tile)
    d = ImageDraw.Draw(img)
    # viền trắng mảnh cho chữ đọc được trên nền tối lẫn sáng
    d.text((h + 14, h // 2), "IZUMI", font=f, fill=BLUE + (255,), anchor="lm", stroke_width=3, stroke_fill=(255, 255, 255, 255))
    a = img.getchannel("A").point(lambda v: int(v * 0.85))
    img.putalpha(a)
    return img


def _clamp(x: float) -> float:
    return max(0.0, min(1.0, x))


def _ease_out_cubic(x: float) -> float:
    return 1 - (1 - x) ** 3


def _bounce(x: float) -> float:
    n, dd = 7.5625, 2.75
    if x < 1 / dd:
        return n * x * x
    if x < 2 / dd:
        x -= 1.5 / dd
        return n * x * x + .75
    if x < 2.5 / dd:
        x -= 2.25 / dd
        return n * x * x + .9375
    x -= 2.625 / dd
    return n * x * x + .984375


def _frames(w: int, h: int):
    from PIL import Image, ImageDraw  # Pillow: only when drawing (extras `pipeline`)
    portrait = h > w
    size = 300 if portrait else 260
    tile = logo_tile(size)
    text = wordmark(0.85 if portrait else 1.0)
    if portrait:  # ô trên, chữ dưới, cả hai canh giữa
        gap = 70
        top = (h - (size + gap + text.height)) // 2
        lx, ly = (w - size) // 2, top
        tx, ty = (w - text.width) // 2, top + size + gap
    else:  # ô trái, chữ phải
        gap = 60
        lx = (w - (size + gap + text.width)) // 2
        ly = (h - size) // 2
        tx, ty = lx + size + gap, h // 2 - text.height // 2
    white = Image.new("RGB", (w, h), "white")
    for i in range(int(INTRO_SECONDS * FPS)):
        t = i / FPS
        img = white.copy()
        p = _clamp((t - 0.3) / 0.9)
        if p > 0:
            y = int(-size + (ly + size) * _bounce(p))
            lg = tile
            sp = (t - 2.0) / 0.5
            if 0 <= sp <= 1:  # vệt sáng chéo
                lg = tile.copy()
                sh = Image.new("RGBA", lg.size, (0, 0, 0, 0))
                cx = -80 + sp * (size + 160)
                ImageDraw.Draw(sh).polygon([(cx, 0), (cx + 50, 0), (cx - 30, size), (cx - 80, size)], fill=(255, 255, 255, 110))
                sh.putalpha(Image.composite(sh.getchannel("A"), Image.new("L", lg.size, 0), lg.getchannel("A")))
                lg = Image.alpha_composite(lg, sh)
            img.paste(lg, (lx, y), lg)
        q = _clamp((t - 1.2) / 0.8)
        if q > 0:
            e = _ease_out_cubic(q)
            a = text.copy()
            a.putalpha(a.getchannel("A").point(lambda v: int(v * e)))
            dx, dy = (0, int((1 - e) * 160)) if portrait else (int((1 - e) * 220), 0)
            img.paste(a, (tx + dx, ty + dy), a)
        f = _clamp((t - 5.2) / 0.8)
        if f > 0:
            img = Image.blend(img, white, f)
        yield img


def _audio(path: Path) -> None:
    sr = 48000
    n = int(sr * INTRO_SECONDS)
    buf = [0.0] * n

    def ting(at, freqs, amp, decay):
        s = int(at * sr)
        for i in range(int(sr * 1.6)):
            if s + i >= n:
                break
            tt = i / sr
            v = sum(math.sin(2 * math.pi * fr * tt) / (k + 1) for k, fr in enumerate(freqs))
            buf[s + i] += amp * v * math.exp(-tt * decay) * min(1, tt / 0.012)

    ting(0.62, [520, 1040], 0.18, 25)  # chạm đất
    for k, fr in enumerate([523.3, 659.3, 784.0, 1046.5]):  # Đô-Mi-Son-Đô
        ting(2.0 + k * 0.08, [fr, fr * 2], 0.16 if k < 3 else 0.2, 9 if k < 3 else 3.5)
    with wave.open(str(path), "wb") as w:
        w.setnchannels(2)
        w.setsampwidth(2)
        w.setframerate(sr)
        w.writeframes(b"".join(struct.pack("<hh", s, s) for s in (int(max(-1, min(1, x)) * 32000) for x in buf)))


def render_intro(out: Path, w: int, h: int) -> Path:
    out.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as td:
        wav = Path(td) / "intro.wav"
        _audio(wav)
        ff = subprocess.Popen(
            ["ffmpeg", "-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", f"{w}x{h}",
             "-r", str(FPS), "-i", "-", "-i", str(wav), "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "16",
             "-c:a", "aac", "-b:a", "192k", "-ar", "48000", "-ac", "2", "-shortest", str(out)],
            stdin=subprocess.PIPE)
        for frame in _frames(w, h):
            ff.stdin.write(frame.tobytes())
        ff.stdin.close()
        if ff.wait() != 0:
            raise RuntimeError(f"ffmpeg failed making {out}")
    return out


def ensure(force: bool = False) -> dict[str, Path]:
    """Tạo các file nhận diện còn thiếu; trả về đường dẫn."""
    BRAND.mkdir(parents=True, exist_ok=True)
    if force or not CORNER.exists():
        corner_logo().save(CORNER)
    if force or not INTRO_16x9.exists():
        render_intro(INTRO_16x9, 1920, 1080)
    if force or not INTRO_9x16.exists():
        render_intro(INTRO_9x16, 1080, 1920)
    return {"intro_16x9": INTRO_16x9, "intro_9x16": INTRO_9x16, "corner": CORNER}


def _has_audio(path: Path) -> bool:
    r = subprocess.run(["ffprobe", "-v", "error", "-select_streams", "a", "-show_entries", "stream=index",
                        "-of", "csv=p=0", str(path)], capture_output=True, text=True)
    return bool(r.stdout.strip())


def _ffmpeg(args: list[str]) -> None:
    r = subprocess.run(["ffmpeg", "-y", "-v", "error", *args], capture_output=True, text=True, encoding="utf-8", errors="replace")
    if r.returncode != 0:
        raise RuntimeError(r.stderr[-1500:])


ENC = ["-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "18", "-preset", "medium",
       "-c:a", "aac", "-b:a", "192k", "-ar", "48000", "-ac", "2", "-movflags", "+faststart"]


def _duration(path: Path) -> float:
    r = subprocess.run(["ffprobe", "-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", str(path)],
                       capture_output=True, text=True)
    return float(r.stdout.strip())


def _norm(vi: int, ai: int, w: int, h: int, tag: str) -> str:
    """Chuẩn hóa hình (khung, fps, sar) của input vi và tiếng của input ai về cùng định dạng."""
    return (f"[{vi}:v]scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2:white,"
            f"fps={FPS},setsar=1,format=yuv420p[v{tag}];"
            f"[{ai}:a]aresample=48000,aformat=channel_layouts=stereo[a{tag}];")


def _inputs(clips: list[Path]) -> tuple[list[str], list[tuple[int, int]]]:
    """-i cho từng clip; clip câm được lót một nguồn im lặng dài bằng nó. Trả về (args, [(vi, ai)])."""
    args: list[str] = []
    pairs: list[tuple[int, int]] = []
    n = 0
    for clip in clips:
        args += ["-i", str(clip)]
        vi = n
        n += 1
        if _has_audio(clip):
            pairs.append((vi, vi))
        else:
            args += ["-f", "lavfi", "-t", f"{_duration(clip):.3f}", "-i", "anullsrc=r=48000:cl=stereo"]
            pairs.append((vi, n))
            n += 1
    return args, pairs


def concat(first: Path, second: Path, out: Path, w: int = 1920, h: int = 1080) -> Path:
    """Nối hai clip (intro logo + intro bài) thành một, chuẩn hóa khung, fps và âm thanh."""
    args, pairs = _inputs([first, second])
    fc = "".join(_norm(vi, ai, w, h, str(k)) for k, (vi, ai) in enumerate(pairs))
    fc += "[v0][a0][v1][a1]concat=n=2:v=1:a=1[v][a]"
    out.parent.mkdir(parents=True, exist_ok=True)
    _ffmpeg([*args, "-filter_complex", fc, "-map", "[v]", "-map", "[a]", *ENC, str(out)])
    return out


def apply(video: Path, out: Path, short: bool = False) -> Path:
    """Gắn nhận diện vào video đã mix.
    long: video đã có intro logo trong timeline; chỉ đặt logo góc từ giây 6 đến hết.
    short: nối intro dọc 6s vào đầu, logo góc suốt phần nội dung."""
    ensure()
    margin_x, margin_y = (40, 80) if short else (40, 32)
    out.parent.mkdir(parents=True, exist_ok=True)
    if not short:
        fc = (f"[1:v]format=rgba[lg];[0:v][lg]overlay={margin_x}:{margin_y}:"
              f"enable='gte(t,{INTRO_SECONDS})'[v]")
        _ffmpeg(["-i", str(video), "-i", str(CORNER), "-filter_complex", fc, "-map", "[v]", "-map", "0:a?", *ENC, str(out)])
        return out
    w, h = 1080, 1920
    args, pairs = _inputs([INTRO_9x16, video])
    logo_index = sum(1 for x in args if x == "-i")
    fc = (_norm(*pairs[0], w, h, "i") + _norm(*pairs[1], w, h, "m")
          + f"[{logo_index}:v]format=rgba[lg];[vm][lg]overlay={margin_x}:{margin_y}[vml];"
          + "[vi][ai][vml][am]concat=n=2:v=1:a=1[v][a]")
    _ffmpeg([*args, "-i", str(CORNER), "-filter_complex", fc, "-map", "[v]", "-map", "[a]", *ENC, str(out)])
    return out


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd")
    ap.add_argument("--force", action="store_true", help="tạo lại dù file đã có")
    c = sub.add_parser("concat", help="nối intro logo 16:9 với một clip (intro của bài)")
    c.add_argument("clip", type=Path)
    c.add_argument("-o", "--out", type=Path, required=True)
    a = sub.add_parser("apply", help="gắn logo góc (và intro dọc cho Shorts) vào video đã mix")
    a.add_argument("video", type=Path)
    a.add_argument("-o", "--out", type=Path, required=True)
    a.add_argument("--short", action="store_true")
    args = ap.parse_args(argv)
    paths = ensure(args.force)
    if args.cmd == "concat":
        print(concat(paths["intro_16x9"], args.clip, args.out))
    elif args.cmd == "apply":
        print(apply(args.video, args.out, args.short))
    else:
        for k, p in paths.items():
            print(f"{k}: {p}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
