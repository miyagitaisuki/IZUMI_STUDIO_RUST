#!/usr/bin/env python3
"""Checks on a lesson before it is published (standard library + Pillow for `layout`).

  python scripts/lesson_qc.py pron   <x.project.json> [--words x.words.json] [--fix]
  python scripts/lesson_qc.py engine <x.project.json> [--voices scripts/lesson_voices.json]
  python scripts/lesson_qc.py layout <folder-of-scene-stills> [--safe L,T,R,B]
  python scripts/lesson_qc.py video  <x.mp4> [--short] [--json out.json]

pron    Compares what Whisper heard (`node apps/intro/scripts/lesson.ts words`) with each
        subtitle line. A line that sounds too different is a suspect: the voice may have
        misread a kanji. `--fix` adds the line's furigana words (`漢字{かな}`) to textts'
        reading dictionary (POST /api/v1/readings), so a re-voice reads them as written.
        Whisper (base model) also mishears, so a suspect is a place to listen, not proof.
engine  Asks AivisSpeech how it will read each line (`/audio_query`: the moras it will say) and compares
        that with the furigana. Exact, unlike Whisper: a line is a suspect only if the engine reads it
        differently from what the script says (particles は/へ/を and long vowels are allowed for).
layout  Looks at scene stills (`lesson.ts preview`): dark text outside the safe area means
        a scene overflowed (the subtitles and the chibi use the rest of the screen).
video   ffprobe: size, codec, length, loudness (-16 LUFS target).

Exit status 1 when something needs attention.
"""
from __future__ import annotations

import argparse
import difflib
import homographs
import json
import os
import re
import shutil
import subprocess
import sys
import unicodedata
import urllib.request
from pathlib import Path

if str(Path(__file__).resolve().parent) not in sys.path:
    sys.path.insert(0, str(Path(__file__).resolve().parent))
import python_env  # noqa: E402

try:  # scripts/ on sys.path (python scripts/x.py) or the repo root (from scripts import ...)
    import izumi_client as _izumi  # type: ignore
except ImportError:  # pragma: no cover
    from scripts import izumi_client as _izumi  # type: ignore

# Reading dictionary calls go through the Izumi catalog (`textts.get_readings` / `textts.add_reading`); no hub,
# no command yet or IZUMI_CLIENT=off -> straight HTTP to `url`.
TEXTTS_URL = (_izumi.env("TEXTTS_URL") or "http://127.0.0.1:8000").rstrip("/")
RUBY = re.compile(r"([一-鿿々]+)\{([^}]+)\}")
KANJI = re.compile(r"[一-鿿々]")
JA_RUN = re.compile(r"[ぁ-んァ-ヶ一-鿿々ー・]+")
NON_JA_ALPHA = re.compile(r"[A-Za-zÀ-ỹ]")
SMALL_KANA = frozenset("ャュョァィゥェォヮヵヶ")
PUNCT = re.compile(r"[\s、。，．,.!?！？「」『』（）()・\-ー〜~'\"]+")
THRESHOLD = 0.55
KANA_CER_THRESHOLD = 0.25
LONG_SENTENCE_MORA = 25
LONG_SENTENCE_CER_THRESHOLD = 0.15
HOMOGRAPH_CER_THRESHOLD = 0.10
DEFAULT_WHISPER_MODEL = os.environ.get("OPENCUT_WHISPER_MODEL", "large-v3-turbo")
DEFAULT_WHISPER_COMPUTE = os.environ.get("OPENCUT_WHISPER_COMPUTE", "int8")
DEFAULT_WHISPER_DEVICE = os.environ.get("OPENCUT_WHISPER_DEVICE", "cpu")


def norm(text: str) -> str:
    return PUNCT.sub("", unicodedata.normalize("NFKC", text))


def surface(text: str) -> str:
    return RUBY.sub(lambda m: m.group(1), text)


def reading(text: str) -> str:
    return RUBY.sub(lambda m: m.group(2), text)


def similarity(expected: str, heard: str) -> float:
    """Best of: the sentence as written (kanji) and as read (kana) against what was heard."""
    h = norm(heard)
    if not h:
        return 0.0
    return max(difflib.SequenceMatcher(None, norm(surface(expected)), h).ratio(),
               difflib.SequenceMatcher(None, norm(reading(expected)), h).ratio())


def _levenshtein(a: str, b: str) -> int:
    """Standard Levenshtein edit distance (stdlib only)."""
    if a == b:
        return 0
    if not a:
        return len(b)
    if not b:
        return len(a)
    prev = list(range(len(b) + 1))
    for i, ca in enumerate(a, start=1):
        curr = [i]
        for j, cb in enumerate(b, start=1):
            cost = 0 if ca == cb else 1
            curr.append(min(prev[j] + 1, curr[j - 1] + 1, prev[j - 1] + cost))
        prev = curr
    return prev[-1]


def kana_cer(expected_kana: str, heard_kana: str) -> float:
    """Character Error Rate (CER) on normalized Katakana strings (0.0 = exact match, 1.0 = total mismatch)."""
    ref = kana_norm(expected_kana)
    hyp = kana_norm(heard_kana)
    if not ref:
        return 0.0 if not hyp else 1.0
    if not hyp:
        return 1.0
    return min(1.0, _levenshtein(ref, hyp) / len(ref))


_KATAKANA_WORKER = r"""
import json, sys
texts = json.loads(sys.stdin.read() or "[]")
converter = None
try:
    from sudachipy import dictionary, tokenizer
    tok = dictionary.Dictionary().create()
    mode = tokenizer.Tokenizer.SplitMode.C
    def converter(s):
        out = []
        for m in tok.tokenize(s, mode):
            rd = m.reading_form()
            out.append(rd if rd else m.surface())
        return "".join(out)
except Exception:
    try:
        import fugashi
        tagger = fugashi.Tagger()
        def converter(s):
            out = []
            for w in tagger(s):
                kana = getattr(w.feature, "kana", None) or getattr(w.feature, "pron", None)
                out.append(kana if kana and kana != "*" else w.surface)
            return "".join(out)
    except Exception:
        converter = lambda s: s
print(json.dumps([converter(t) for t in texts], ensure_ascii=False))
"""


def to_katakana_batch(texts: list[str], *, python_exe: Path | None = None) -> list[str]:
    """Convert Japanese strings to Katakana via SudachiPy or fugashi in the unified NLP Python env."""
    if not texts:
        return []
    if not any(KANJI.search(t) for t in texts):
        return [kana_norm(t) for t in texts]
    py = python_exe or python_env.resolve_nlp_python()
    done = subprocess.run(
        [str(py), "-c", _KATAKANA_WORKER],
        input=json.dumps(texts, ensure_ascii=False),
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
        timeout=60,
    )
    if done.returncode == 0 and done.stdout.strip():
        try:
            converted = json.loads(done.stdout)
            if isinstance(converted, list) and len(converted) == len(texts):
                return [str(x) for x in converted]
        except ValueError:
            pass
    return list(texts)


_FASTER_WHISPER_WORKER = r"""
import json, sys
audio_path, model_name, compute_type, device = sys.argv[1:5]
try:
    from faster_whisper import WhisperModel
except ImportError as exc:
    sys.stderr.write(f"MISSING_FASTER_WHISPER: {exc}\n")
    raise SystemExit(42)
def _decode_audio(path, sr=16000):
    # PyAV >= 17 dropped `metadata_errors`, which faster-whisper's decode_audio still passes:
    # decode with PyAV directly so any PyAV version works.
    import av
    import numpy as np
    chunks = []
    with av.open(path, mode="r") as container:
        resampler = av.audio.resampler.AudioResampler(format="s16", layout="mono", rate=sr)
        for frame in container.decode(audio=0):
            for out in resampler.resample(frame):
                chunks.append(out.to_ndarray().reshape(-1))
        for out in resampler.resample(None):
            chunks.append(out.to_ndarray().reshape(-1))
    if not chunks:
        return np.zeros(0, dtype=np.float32)
    return np.concatenate(chunks).astype(np.float32) / 32768.0
model = WhisperModel(model_name, device=device, compute_type=compute_type)
segments, _info = model.transcribe(_decode_audio(audio_path), language="ja", word_timestamps=True, vad_filter=True)
words = []
for seg in segments:
    if seg.words:
        for w in seg.words:
            txt = (w.word or "").strip()
            if txt:
                words.append({"text": txt, "start": round(float(w.start), 3), "end": round(float(w.end), 3)})
    else:
        txt = (seg.text or "").strip()
        if txt:
            words.append({"text": txt, "start": round(float(seg.start), 3), "end": round(float(seg.end), 3)})
print(json.dumps(words, ensure_ascii=False))
"""


def transcribe_faster_whisper(
    audio_path: Path,
    *,
    model: str = DEFAULT_WHISPER_MODEL,
    compute_type: str = DEFAULT_WHISPER_COMPUTE,
    device: str = DEFAULT_WHISPER_DEVICE,
    python_exe: Path | None = None,
) -> list[dict]:
    """Mandatory faster-whisper (int8) Japanese transcription returning word-level timestamps."""
    if not audio_path.is_file():
        raise FileNotFoundError(f"audio file not found for faster-whisper QC: {audio_path}")
    py = python_exe or python_env.resolve_nlp_python()
    done = subprocess.run(
        [str(py), "-c", _FASTER_WHISPER_WORKER, str(audio_path.resolve()), model, compute_type, device],
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
        timeout=600,
        # The worker prints Japanese JSON; without this a piped stdout on Windows is cp1252.
        env={**os.environ, "PYTHONIOENCODING": "utf-8", "PYTHONUTF8": "1"},
    )
    if done.returncode == 42 or "MISSING_FASTER_WHISPER" in done.stderr:
        raise RuntimeError(
            f"faster-whisper is required for Kana pronunciation QC (checked {py}): "
            "run `uv sync --python 3.12 --extra nlp`"
        )
    if done.returncode != 0:
        raise RuntimeError(f"faster-whisper failed ({done.returncode}): {done.stderr.strip()[:400]}")
    data = json.loads(done.stdout or "[]")
    if not isinstance(data, list):
        raise RuntimeError("faster-whisper returned unexpected payload")
    return data


def _body_clip(project: dict) -> dict | None:
    clips = [a for a in (project.get("audio") or []) if a.get("duration")]
    if clips:
        return max(clips, key=lambda a: float(a.get("duration") or 0))
    return (project.get("audio") or [None])[0]


def count_moras(katakana: str) -> int:
    """Count Japanese moras in normalized Katakana (small yoon/sutegana do not add a mora)."""
    if not katakana:
        return 0
    return sum(1 for ch in katakana if ch not in SMALL_KANA)


def extract_japanese_only(text: str) -> tuple[str, bool]:
    """Return `(japanese_only_text, has_non_ja_alpha)` by keeping Japanese script runs."""
    has_non_ja = bool(NON_JA_ALPHA.search(text))
    if not has_non_ja:
        return text, False
    return "".join(JA_RUN.findall(text)), True


def _body_offset(project: dict) -> float:
    """Whisper times count from the body voice start (the longest audio clip, matching lesson.ts)."""
    body = _body_clip(project)
    return float(body.get("start") or 0) if body else 0.0


def pron_data(
    project_path: Path,
    words_path: Path | None,
    fix: bool,
    *,
    cer_threshold: float = KANA_CER_THRESHOLD,
    homograph_cer_threshold: float = HOMOGRAPH_CER_THRESHOLD,
    transcribe: bool = False,
    model: str = DEFAULT_WHISPER_MODEL,
    compute_type: str = DEFAULT_WHISPER_COMPUTE,
    device: str = DEFAULT_WHISPER_DEVICE,
    python_exe: Path | None = None,
) -> dict:
    """Compare faster-whisper ASR transcript against each cue on normalized Katakana (CER)."""
    project = json.loads(project_path.read_text(encoding="utf-8"))
    words_path = words_path or project_path.with_name(re.sub(r"\.project\.json$|\.json$", "", project_path.name) + ".words.json")
    if transcribe or not words_path.exists():
        body = _body_clip(project)
        audio_rel = (body or {}).get("path") if isinstance(body, dict) else None
        if not audio_rel:
            return {"ok": None, "total": 0, "suspects": [], "readings_added": [],
                    "error": f"{words_path} not found and project has no audio clip for faster-whisper"}
        audio_path = Path(audio_rel)
        if not audio_path.is_absolute():
            audio_path = (project_path.parent / audio_path).resolve()
        try:
            heard = transcribe_faster_whisper(
                audio_path, model=model, compute_type=compute_type, device=device, python_exe=python_exe
            )
        except Exception as exc:  # noqa: BLE001
            return {"ok": None, "total": 0, "suspects": [], "readings_added": [], "error": str(exc)}
        tmp_w = words_path.with_name(f"{words_path.name}.{os.getpid()}.tmp")
        tmp_w.write_text(json.dumps(heard, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        os.replace(tmp_w, words_path)
    else:
        heard = json.loads(words_path.read_text(encoding="utf-8"))

    offset = _body_offset(project)  # Whisper times count from the body start
    cues = project.get("subtitles", [])
    raw_expected: list[str] = []
    raw_heard: list[str] = []
    mixed_flags: list[bool] = []
    skipped_non_ja = 0
    for cue in cues:
        lo, hi = cue["start"] - offset - 0.3, cue["end"] - offset + 0.3
        said = "".join(w["text"] for w in heard if lo <= (w["start"] + w["end"]) / 2 <= hi)
        exp_ja, exp_mixed = extract_japanese_only(reading(cue["text"]))
        hrd_ja, _ = extract_japanese_only(said)
        if not exp_ja:
            skipped_non_ja += 1
        raw_expected.append(exp_ja)
        raw_heard.append(hrd_ja)
        mixed_flags.append(exp_mixed)

    exp_katakana = to_katakana_batch(raw_expected, python_exe=python_exe)
    heard_katakana = to_katakana_batch(raw_heard, python_exe=python_exe)

    suspects: list[dict] = []
    for i, cue in enumerate(cues):
        said = raw_heard[i]
        exp_k = kana_norm(exp_katakana[i])
        if not exp_k:
            continue
        hrd_k = kana_norm(heard_katakana[i])
        mora_n = count_moras(exp_k)
        cer = kana_cer(exp_k, hrd_k)
        score = round(max(0.0, 1.0 - cer), 2)
        _annotated, resolved, unresolved = homographs.annotate(cue["text"])
        has_homograph_risk = bool(resolved or unresolved)
        if has_homograph_risk:
            limit = homograph_cer_threshold
        elif 1 <= mora_n <= 5:
            # Allow 1-mora tolerance on very short utterances (3-5 moras) to prevent false positives.
            limit = max(cer_threshold, round(1.0 / mora_n, 3))
        elif mora_n >= LONG_SENTENCE_MORA:
            # Tighter threshold on long sentences so a 2-mora kanji misreading is still caught.
            limit = min(cer_threshold, LONG_SENTENCE_CER_THRESHOLD)
        else:
            limit = cer_threshold
        if cer > limit:
            suspects.append({
                "line": i,
                "score": score,
                "cer": round(cer, 3),
                "threshold_cer": limit,
                "mora_count": mora_n,
                "mixed_script": mixed_flags[i],
                "homograph_risk": has_homograph_risk,
                "written": surface(cue["text"]),
                "expected_kana": exp_k,
                "heard": said or "(nothing)",
                "heard_kana": hrd_k or "(nothing)",
                "display": cue["text"],
            })
    added: list[str] = []
    if fix and suspects:
        # A single kanji with okurigana (行{い}きます) is a stem, not a word: an entry for it would be
        # applied inside other words. Only words of two or more kanji are added.
        added = add_readings([pair for s_ in suspects for pair in word_candidates(s_["display"])], TEXTTS_URL)
    return {
        "ok": not suspects,
        "engine": "faster-whisper",
        "model": model,
        "compute_type": compute_type,
        "cer_threshold": cer_threshold,
        "total": len(cues),
        "skipped_non_ja": skipped_non_ja,
        "suspects": suspects,
        "readings_added": added,
        "error": None,
    }


def pron(
    project_path: Path,
    words_path: Path | None,
    fix: bool,
    *,
    cer_threshold: float = KANA_CER_THRESHOLD,
    transcribe: bool = False,
    model: str = DEFAULT_WHISPER_MODEL,
) -> int:
    data = pron_data(project_path, words_path, fix, cer_threshold=cer_threshold, transcribe=transcribe, model=model)
    if data["error"]:
        print(f"error: {data['error']}", file=sys.stderr)
        return 2
    total = data["total"]
    print(f"{total - len(data['suspects'])}/{total} lines match Katakana reading (CER <= {cer_threshold})")
    for s_ in data["suspects"]:
        tag = " [HOMOGRAPH]" if s_.get("homograph_risk") else ""
        print(
            f"  line {s_['line']}: CER {s_['cer']:.2f} ({s_.get('mora_count', 0)} mora){tag}"
            f"  kana: {s_['expected_kana']}  |  heard: {s_['heard_kana']}"
        )
    if fix and data["suspects"]:
        print(f"added to textts' reading dictionary: {', '.join(data['readings_added']) or 'nothing'}; voice the lesson again to apply them")
    return 1 if data["suspects"] else 0


def kana_norm(text: str) -> str:
    """Hiragana -> katakana, minus punctuation, with the spellings that sound alike made equal
    (particle は/へ/を, long vowels)."""
    out = "".join(chr(ord(c) + 0x60) if "ぁ" <= c <= "ゖ" else c for c in PUNCT.sub("", unicodedata.normalize("NFKC", text)))
    for a, b in (("ヘ", "エ"), ("ハ", "ワ"), ("ヲ", "オ"), ("ー", "")):
        out = out.replace(a, b)
    # long vowels: ...エイ / ...オウ are spoken エー / オー
    return re.sub(r"([エケセテネメレゲゼデベペ])イ", r"\1エ", re.sub(r"([オコソトノモヨロゴゾドボポョ])ウ", r"\1オ", out))


# A word made of kanji (with okurigana between them): 三{みっ}つ目{め} -> 三つ目 / みっつめ.
SEGMENT = re.compile(r"(?:[一-鿿々]+\{[^}]+\}(?:(?![はがをにでとものへや])[ぁ-ん]{1,2}(?=[一-鿿々]+\{))?)+")


def word_candidates(text: str) -> list[tuple[str, str]]:
    """Words of a furigana line to teach textts: two or more kanji, or kanji joined by okurigana."""
    out = []
    for m in SEGMENT.finditer(text):
        seg = m.group(0)
        word, kana = surface(seg), reading(seg)
        if len(re.sub(r"[ぁ-ん]", "", word)) >= 2:
            out.append((word, kana))
    return out


def textts_readings(url: str) -> dict[str, str]:
    try:
        data = _izumi.call_or("textts.get_readings", {},
                              lambda: json.load(urllib.request.urlopen(f"{url}/api/v1/readings", timeout=15)),
                              timeout=15)
        return (data or {}).get("readings", {})
    except Exception:  # noqa: BLE001
        return {}


def add_readings(pairs: list[tuple[str, str]], url: str) -> list[str]:
    done = []
    for word, kana in dict.fromkeys(pairs):
        args = {"word": word, "reading": kana}

        def over_http(args: dict = args) -> None:
            req = urllib.request.Request(f"{url}/api/v1/readings", method="POST",
                                         data=json.dumps(args).encode("utf-8"),
                                         headers={"Content-Type": "application/json"})
            urllib.request.urlopen(req, timeout=20).read()

        try:
            _izumi.call_or("textts.add_reading", args, over_http, timeout=20)
            done.append(f"{word}={kana}")
        except Exception as error:  # noqa: BLE001
            print(f"  could not add {word}={kana}: {error}", file=sys.stderr)
    return done


def engine_data(project_path: Path, voices_path: Path, url: str, fix: bool = False) -> dict:
    """Per line: the moras AivisSpeech will say vs the furigana of the script. Data only; `engine` prints it."""
    import urllib.parse  # noqa: PLC0415

    known = textts_readings(TEXTTS_URL)

    project = json.loads(project_path.read_text(encoding="utf-8"))
    voices = json.loads(voices_path.read_text(encoding="utf-8")) if voices_path.exists() else {}
    suspects: list[dict] = []
    cues = project.get("subtitles", [])
    for i, cue in enumerate(cues):
        voice = (voices.get(str(cue.get("role", "1"))) or voices.get("1") or {}).get("voice")
        if not voice:
            continue
        spoken = surface(cue["text"])
        for word in sorted(known, key=len, reverse=True):
            spoken = spoken.replace(word, known[word])
        req = urllib.request.Request(f"{url}/audio_query?" + urllib.parse.urlencode({"text": spoken, "speaker": voice}), method="POST")
        try:
            query = json.load(urllib.request.urlopen(req, timeout=30))
        except Exception as error:  # noqa: BLE001
            return {"ok": None, "total": len(cues), "suspects": [], "readings_added": [],
                    "error": f"AivisSpeech at {url}: {error}"}
        said = "".join(m["text"] for ap in query["accent_phrases"] for m in ap["moras"])
        want = reading(cue["text"])
        for word in sorted(known, key=len, reverse=True):  # Latin words (QBank) are taught to textts in kana
            want = want.replace(word, known[word])
        score = difflib.SequenceMatcher(None, kana_norm(want), kana_norm(said)).ratio()
        if score < 0.85:
            suspects.append({"line": i, "score": round(score, 2), "furigana": want, "engine_says": said,
                             "display": cue["text"]})
    added: list[str] = []
    if fix and suspects:
        pairs = [pair for s_ in suspects for pair in word_candidates(s_["display"])]
        added = add_readings(pairs, TEXTTS_URL)
    return {"ok": not suspects, "total": len(cues), "suspects": suspects, "readings_added": added, "error": None}


def engine(project_path: Path, voices_path: Path, url: str, fix: bool = False) -> int:
    data = engine_data(project_path, voices_path, url, fix)
    if data["error"]:
        print(f"error: {data['error']}", file=sys.stderr)
        return 2
    total = data["total"]
    print(f"{total - len(data['suspects'])}/{total} lines are read by the engine as the furigana says")
    for s_ in data["suspects"]:
        print(f"  line {s_['line']}: {s_['score']:.2f}  furigana: {s_['furigana']}  |  engine says: {s_['engine_says']}")
    if fix and data["suspects"]:
        print(f"added to textts' reading dictionary: {', '.join(data['readings_added']) or 'nothing'}; run the check again, then voice the lesson again")
    return 1 if data["suspects"] else 0


# Template chrome drawn outside the safe area on purpose (not overflowing text): the item counter pill in the
# top-right corner of practice/quiz boards. Boxes are (left, top, right, bottom) on the 1920x1080 still.
LAYOUT_CHROME = ((1700, 0, 1920, 60),)
# Stills of these templates sit on photo backgrounds with characters: dark pixels there are scenery, not text,
# so the dark-pixel check cannot judge them (the DOM audit and the preview stills do).
LAYOUT_PHOTO_TEMPLATES = ("vn",)


def _is_photo_still(im) -> bool:
    """Detect whether a still has a photo background or character sprite in the lower-right corner."""
    w, h = im.size
    if w < 400 or h < 400:
        return False
    px = im.load()
    # The pastel Backdrop is near-white/pastel in the right-side character column (x: 1550..1850, y: 250..850).
    # If >= 15% of samples there are non-pastel / saturated / dark (character hair/suit or photo background), skip pixel check.
    busy = 0
    total = 0
    for y in range(int(h * 0.25), int(h * 0.8), 24):
        for x in range(int(w * 0.8), int(w * 0.96), 24):
            r, g, b = px[x, y]
            total += 1
            if min(r, g, b) < 210 or (max(r, g, b) - min(r, g, b)) > 45:
                busy += 1
    return total > 0 and (busy / total) >= 0.15


def layout_data(folder: Path, safe: tuple[int, int, int, int]) -> dict:
    """Dark text pixels outside the safe area of each still. Data only; `layout` prints it."""
    from PIL import Image  # noqa: PLC0415

    stills = sorted(folder.glob("[0-9][0-9]-*.png"))  # `lesson.ts preview` names them 01-title-cue0.png ...
    if not stills:
        return {"ok": None, "total": 0, "scenes": [], "error": f"no stills in {folder}"}
    left, top, right, bottom = safe
    scenes: list[dict] = []
    for path in stills:
        template = path.stem.split("-")[1] if path.stem.count("-") >= 2 else ""
        if template in LAYOUT_PHOTO_TEMPLATES:
            scenes.append({"file": path.name, "ok": True, "dark_outside": None,
                           "skipped": f"'{template}' still on a photo background: checked by eye / DOM audit"})
            continue
        im = Image.open(path).convert("RGB")
        if _is_photo_still(im):
            scenes.append({"file": path.name, "ok": True, "dark_outside": None,
                           "skipped": f"'{template}' still with photo background / character sprite: checked by DOM audit"})
            continue
        w, h = im.size
        px = im.load()
        out = 0
        # Sampling every 2nd pixel is plenty: text strokes are thick.
        for y in range(0, h, 2):
            for x in range(0, w, 2):
                if left <= x <= right and top <= y <= bottom:
                    continue
                if any(cl <= x <= cr and ct <= y <= cb for cl, ct, cr, cb in LAYOUT_CHROME):
                    continue
                r, g, b = px[x, y]
                if r < 90 and g < 100 and b < 150:  # navy / ink text
                    out += 1
        scenes.append({"file": path.name, "ok": out <= 12, "dark_outside": out})
    return {"ok": all(sc["ok"] for sc in scenes), "total": len(scenes), "scenes": scenes, "error": None}


def dom_layout_data(report_path: Path) -> dict:
    """Read DOM bounding-box audit report (`layout_report.json` from `lesson.ts check --audit-mode`)."""
    if not report_path.exists():
        return {"ok": None, "total": 0, "scenes": [], "violations": [], "error": f"{report_path} not found"}
    raw = json.loads(report_path.read_text(encoding="utf-8-sig"))
    summary = raw.get("summary") or {}
    scenes = raw.get("scenes") or []
    violations: list[dict] = []
    for sc in scenes:
        for v in sc.get("violations") or []:
            violations.append({
                "scene_index": sc.get("scene_index"),
                "template": sc.get("template"),
                "cue": sc.get("cue"),
                "frame": sc.get("frame"),
                **v,
            })
    err_count = int(summary.get("error_count", sum(1 for v in violations if v.get("severity") == "error")))
    return {
        "ok": err_count == 0,
        "total": int(summary.get("total_scenes", len(scenes))),
        "error_count": err_count,
        "warning_count": int(summary.get("warning_count", sum(1 for v in violations if v.get("severity") == "warning"))),
        "aspect": raw.get("aspect", "16:9"),
        "scenes": scenes,
        "violations": violations,
        "error": None,
    }


def layout(folder: Path, safe: tuple[int, int, int, int]) -> int:
    data = layout_data(folder, safe)
    if data["error"]:
        print(f"error: {data['error']}", file=sys.stderr)
        return 2
    for sc in data["scenes"]:
        status = "ok" if sc["ok"] else "OVERFLOW"
        print(f"  {sc['file']}: {status}" + (f" ({sc['dark_outside']} dark samples outside the safe area)" if sc["dark_outside"] else ""))
    good = sum(sc["ok"] for sc in data["scenes"])
    print(f"{good}/{data['total']} scenes inside the safe area")
    return 0 if data["ok"] else 1


def _srgb_channel(c: int) -> float:
    v = c / 255.0
    return v / 12.92 if v <= 0.03928 else ((v + 0.055) / 1.055) ** 2.4


def wcag_relative_luminance(rgb: tuple[int, int, int]) -> float:
    r, g, b = rgb
    return 0.2126 * _srgb_channel(r) + 0.7152 * _srgb_channel(g) + 0.0722 * _srgb_channel(b)


def wcag_contrast_ratio(fg_rgb: tuple[int, int, int], bg_rgb: tuple[int, int, int]) -> float:
    l1 = wcag_relative_luminance(fg_rgb)
    l2 = wcag_relative_luminance(bg_rgb)
    hi, lo = max(l1, l2), min(l1, l2)
    return (hi + 0.05) / (lo + 0.05)


def _median_rgb(pixels: list[tuple[int, int, int]]) -> tuple[int, int, int]:
    if not pixels:
        return (0, 0, 0)
    rs = sorted(p[0] for p in pixels)
    gs = sorted(p[1] for p in pixels)
    bs = sorted(p[2] for p in pixels)
    mid = len(pixels) // 2
    return (rs[mid], gs[mid], bs[mid])


def check_png_contrast(
    png_path: Path,
    boxes: list[dict],
    *,
    min_normal: float = 4.5,
    min_large: float = 3.0,
    composition: str = "16x9",
    scene_id: str = "",
    timestamp_s: float = 0.0,
) -> list[dict]:
    """Measure local WCAG contrast on a rendered PNG frame for text bounding boxes."""
    from PIL import Image  # noqa: PLC0415

    img = Image.open(png_path).convert("RGB")
    w_img, h_img = img.size
    issues: list[dict] = []

    for box in boxes:
        rect = box.get("rect") or {}
        x0 = max(0, int(rect.get("x", 0)))
        y0 = max(0, int(rect.get("y", 0)))
        x1 = min(w_img, int(rect.get("x", 0) + rect.get("w", 0)))
        y1 = min(h_img, int(rect.get("y", 0) + rect.get("h", 0)))
        if x1 <= x0 + 2 or y1 <= y0 + 2:
            continue

        # Sample border ring 2..6px around the box for local background color
        pad = 4
        bx0, by0 = max(0, x0 - pad), max(0, y0 - pad)
        bx1, by1 = min(w_img, x1 + pad), min(h_img, y1 + pad)
        bg_samples: list[tuple[int, int, int]] = []
        for x in range(bx0, bx1, max(1, (bx1 - bx0) // 16)):
            if y0 - 2 >= 0:
                bg_samples.append(img.getpixel((x, max(0, y0 - 2))))
            if y1 + 1 < h_img:
                bg_samples.append(img.getpixel((x, min(h_img - 1, y1 + 1))))
        for y in range(by0, by1, max(1, (by1 - by0) // 8)):
            if x0 - 2 >= 0:
                bg_samples.append(img.getpixel((max(0, x0 - 2), y)))
            if x1 + 1 < w_img:
                bg_samples.append(img.getpixel((min(w_img - 1, x1 + 1), y)))
        bg_rgb = _median_rgb(bg_samples) if bg_samples else img.getpixel((x0, y0))

        # Sample interior pixels and pick the top-contrast stroke pixels as fg_rgb
        step_x = max(1, (x1 - x0) // 24)
        step_y = max(1, (y1 - y0) // 12)
        interior: list[tuple[float, tuple[int, int, int]]] = []
        for y in range(y0, y1, step_y):
            for x in range(x0, x1, step_x):
                px = img.getpixel((x, y))
                dist = abs(px[0] - bg_rgb[0]) + abs(px[1] - bg_rgb[1]) + abs(px[2] - bg_rgb[2])
                interior.append((dist, px))
        if not interior:
            continue
        interior.sort(key=lambda item: item[0], reverse=True)
        top_n = max(1, len(interior) // 6)
        fg_rgb = _median_rgb([p for _, p in interior[:top_n]])

        ratio = wcag_contrast_ratio(fg_rgb, bg_rgb)
        fs = float(box.get("fontSizePx") or 0)
        threshold = min_large if fs >= 24.0 else min_normal
        if ratio < threshold:
            issues.append({
                "scene_id": scene_id,
                "composition": composition,
                "timestamp_s": timestamp_s,
                "error_type": "LOW_WCAG_CONTRAST",
                "detail": (
                    f"box '{box.get('id', '?')}' contrast {ratio:.2f}:1 < {threshold:.1f}:1 "
                    f"(fg={fg_rgb}, bg={bg_rgb}, font={fs:.0f}px)"
                ),
                "suggested_fix": "Darken/lighten text or add a subtle backdrop scrim behind the text block.",
            })
    return issues


def filter_frozen_segments(
    frozen_segments: list[dict],
    scenes: list[dict],
    *,
    max_freeze_s: float = 8.0,
    composition: str = "16x9",
) -> list[dict]:
    """Filter ffmpeg freezedetect segments, exempting scenes with `allow_static: true`."""
    issues: list[dict] = []
    for seg in frozen_segments:
        dur = float(seg.get("duration_s", 0.0))
        if dur <= max_freeze_s:
            continue
        sid = seg.get("scene_id", "")
        matched = next((s for s in scenes if s.get("id") == sid or s.get("scene_id") == sid), None)
        if matched and matched.get("allow_static") is True:
            continue
        if seg.get("allow_static") is True:
            continue
        issues.append({
            "scene_id": sid,
            "composition": composition,
            "timestamp_s": float(seg.get("start_s", 0.0)),
            "error_type": "FROZEN_FRAME",
            "detail": f"static frame lasted {dur:.1f}s (> {max_freeze_s:.1f}s) without allow_static=True",
            "suggested_fix": "Add motion/animation or set allow_static=True if this is an intentional reading drill.",
        })
    return issues


def write_qc_report(report_path: Path, issues: list[dict]) -> Path:
    report_path.parent.mkdir(parents=True, exist_ok=True)
    payload = {
        "ok": len(issues) == 0,
        "issue_count": len(issues),
        "issues": issues,
    }
    report_path.write_text(json.dumps(payload, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    return report_path


BLACK_MIN_S = 0.5     # khung đen ngắn hơn thế là chuyển cảnh, không tính
BLACK_PIX_TH = 0.10   # điểm ảnh tối hơn 10% độ sáng là "đen"
BLACK_EDGE_S = 1.0    # fade đen ở đầu/cuối video là cố ý


def black_segments(ffmpeg: str, path: Path, duration: float) -> list[dict]:
    """Đoạn đen dài >= BLACK_MIN_S nằm giữa video (bỏ fade ở đầu/cuối), theo `blackdetect` của ffmpeg."""
    err = subprocess.run([ffmpeg, "-hide_banner", "-nostats", "-i", str(path), "-vf",
                          f"blackdetect=d={BLACK_MIN_S}:pix_th={BLACK_PIX_TH}", "-an", "-f", "null", "-"],
                         capture_output=True, text=True, encoding="utf-8", errors="replace").stderr
    found = []
    for start, end in re.findall(r"black_start:(-?[\d.]+)\s+black_end:(-?[\d.]+)", err):
        a, b = float(start), float(end)
        if a < BLACK_EDGE_S or b > duration - BLACK_EDGE_S:
            continue
        found.append({"start_s": round(a, 2), "end_s": round(b, 2), "duration_s": round(b - a, 2)})
    return found


def video(path: Path, size: tuple[int, int] = (1920, 1080), max_seconds: float | None = None,
          json_out: Path | None = None) -> int:
    """Kiểm file video cuối: khung, codec, âm lượng, khung đen. Ghi kết quả đo ra `<tên>.qc-video.json`."""
    ffprobe = os.environ.get("OPENCUT_FFPROBE") or shutil.which("ffprobe")
    ffmpeg = os.environ.get("OPENCUT_FFMPEG") or shutil.which("ffmpeg")
    if not ffprobe or not ffmpeg:
        print("error: ffprobe/ffmpeg not on PATH", file=sys.stderr)
        return 2
    info = json.loads(subprocess.run([ffprobe, "-v", "error", "-show_streams", "-show_format", "-of", "json", str(path)],
                                     capture_output=True, text=True, check=True).stdout)
    v = next(s for s in info["streams"] if s["codec_type"] == "video")
    a = next((s for s in info["streams"] if s["codec_type"] == "audio"), None)
    loud = subprocess.run([ffmpeg, "-hide_banner", "-nostats", "-i", str(path), "-af", "ebur128=peak=true", "-f", "null", "-"],
                          capture_output=True, text=True, encoding="utf-8", errors="replace").stderr
    lufs = re.findall(r"I:\s+(-?\d+\.\d)\s+LUFS", loud)
    peak = re.findall(r"Peak:\s+(-?\d+\.\d)\s+dBFS", loud)
    got = float(lufs[-1]) if lufs else None
    checks = {
        f"{size[0]}x{size[1]}": (v["width"], v["height"]) == size,
        "H.264": v["codec_name"] == "h264",
        "has audio": a is not None,
        "loudness -16 +/-1.5 LUFS": got is not None and abs(got + 16) <= 1.5,
        "true peak <= -1 dBTP": bool(peak) and float(peak[-1]) <= -0.9,
    }
    duration = float(info["format"]["duration"])
    blacks = black_segments(ffmpeg, path, duration)
    checks[f"no black frames >= {BLACK_MIN_S:g} s"] = not blacks
    if max_seconds is not None:
        checks[f"shorter than {max_seconds:g} s"] = duration < max_seconds
    print(f"{path.name}: {v['width']}x{v['height']} {v['codec_name']}, {duration:.1f} s, "
          f"{got} LUFS, peak {peak[-1] if peak else '?'} dBFS")
    for name, ok in checks.items():
        print(f"  {'ok  ' if ok else 'FAIL'} {name}")
    for seg in blacks:
        print(f"       black {seg['start_s']:.2f}-{seg['end_s']:.2f} s ({seg['duration_s']:.2f} s)")
    passed = all(checks.values())
    out = json_out or path.with_name(f"{path.stem}.qc-video.json")
    out.write_text(json.dumps({
        "status": "PASSED" if passed else "FAILED",
        "file": path.name,
        "measured": {"width": v["width"], "height": v["height"], "codec": v["codec_name"],
                     "duration_s": round(duration, 2), "lufs": got,
                     "true_peak_dbfs": float(peak[-1]) if peak else None, "black_segments": blacks},
        "checks": checks,
    }, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    return 0 if passed else 1


RETRY_BUDGET = 3  # attempts per issue before the loop gives up on it


def state_hash(project_path: Path) -> str:
    """Fingerprint of what the voice and text say: changes when the agent edits a line, not when a check runs."""
    import hashlib  # noqa: PLC0415

    project = json.loads(project_path.read_text(encoding="utf-8"))
    body = [(c.get("text", ""), c.get("role", "")) for c in project.get("subtitles", [])]
    return hashlib.sha256(json.dumps(body, ensure_ascii=False).encode("utf-8")).hexdigest()[:16]


def _issue_key(issue: dict) -> str:
    return f"{issue['type']}|{issue.get('scene_id', '')}|{issue.get('field', '')}"


def _circuit(project_path: Path, issues: list[dict]) -> dict:
    """Circuit breaker over runs. A run is recorded in `<project>.qc-history.json`.
    OPEN when the same state already failed before (the agent is oscillating between two edits),
    or when an issue has used its retry budget. OPEN means: stop, quarantine, and ask a person."""
    history_path = project_path.with_name(re.sub(r"\.project\.json$|\.json$", "", project_path.name) + ".qc-history.json")
    history = json.loads(history_path.read_text(encoding="utf-8")) if history_path.exists() else {"runs": []}
    current = state_hash(project_path)
    keys = [_issue_key(i) for i in issues]
    previous = history["runs"][-1]["state"] if history["runs"] else None
    # A -> B -> A: this state failed before and the lesson has changed since. A -> A (no edit) is not a loop.
    repeats = bool(issues) and current != previous and any(
        r["state"] == current and r["status"] == "FAILED" for r in history["runs"])
    spent = [k for k in set(keys) if sum(1 for r in history["runs"] if k in r.get("issue_keys", [])) >= RETRY_BUDGET]
    reason = None
    if repeats:
        reason = "this state of the lesson already failed earlier: the edits are going back and forth"
    elif spent:
        reason = f"retry budget used up for: {', '.join(sorted(spent))}"
    status = "FAILED" if issues else "PASSED"
    # Only a changed lesson is an attempt: checking the same state again is not a new try.
    if current != previous:
        history["runs"].append({"state": current, "status": status, "issue_keys": keys})
        history_path.write_text(json.dumps(history, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    return {"state_hash": current, "circuit": "OPEN" if reason else "CLOSED", "circuit_reason": reason,
            "attempts_recorded": len(history["runs"])}


def report(project_path: Path, words_path: Path | None, stills: Path | None, voices_path: Path,
           url: str, safe: tuple[int, int, int, int], fix: bool = False,
           dom_report: Path | None = None, *, transcribe: bool = False,
           cer_threshold: float = KANA_CER_THRESHOLD, model: str = DEFAULT_WHISPER_MODEL) -> dict:
    """All checks as one structured result an agent can act on.

    status: PASSED (all checks ran and passed), FAILED (issues to fix), or QUARANTINE (the circuit
    breaker opened: stop editing, a person must look). A check that could not run is listed under
    `unchecked`; it is never counted as a pass."""
    checks: dict[str, dict] = {}
    checks["pron"] = pron_data(
        project_path,
        words_path,
        False,
        cer_threshold=cer_threshold,
        transcribe=transcribe,
        model=model,
    )
    checks["engine"] = engine_data(project_path, voices_path, url, fix)
    if stills is not None:
        checks["layout"] = layout_data(stills, safe)
    if dom_report is not None:
        checks["dom_layout"] = dom_layout_data(dom_report)
    unchecked = [name for name, c in checks.items() if c.get("error") or c.get("ok") is None]

    issues: list[dict] = []
    n = 0

    def add(issue: dict) -> None:
        nonlocal n
        n += 1
        issues.append({"issue_id": f"err_{n:02d}", **issue})

    for line in checks.get("engine", {}).get("suspects", []):
        token, expected, got = _first_difference(line["furigana"], line["engine_says"])
        annotated, resolved, unresolved = homographs.annotate(line["display"])
        issue = {"scene_id": f"cue_{line['line']:03d}", "type": "PRON_MISMATCH", "field": f"subtitles[{line['line']}].text",
                 "token": token, "expected_reading": expected, "tts_phonemes": got,
                 "metrics": {"similarity": line["score"], "threshold": 0.85},
                 "suggestion": f"write the reading explicitly in the text: {token}{{{expected}}} (the engine reads {got})"
                 if token else "reword or add furigana for the words of this line"}
        if resolved:  # a homograph rule settles the reading: give the exact text to write
            issue["homograph_fix"] = annotated
            issue["suggestion"] = f"write the readings the rules decide: {annotated}"
        if unresolved:  # the sentence decides: an agent (or a person) reads it
            issue["homograph_unresolved"] = [u["word"] for u in unresolved]
        add(issue)
    # Whisper hears homophones as other kanji (件名 -> 県名) and drops short words: when the exact engine check
    # ran and agrees with the furigana for a line, a Whisper doubt on that line is a warning, not an issue.
    engine = checks.get("engine", {})
    engine_ran = not engine.get("error") and engine.get("ok") is not None
    engine_doubts = {line["line"] for line in engine.get("suspects", [])}
    warnings: list[dict] = []
    for line in checks.get("pron", {}).get("suspects", []):
        if engine_ran and line["line"] not in engine_doubts:
            warnings.append({"scene_id": f"cue_{line['line']:03d}", "type": "HEARD_MISMATCH_ENGINE_OK",
                             "heard": line["heard"], "metrics": {"cer": line.get("cer"), "similarity": line["score"]},
                             "note": "the engine reads this line as the furigana says; Whisper alone is not trusted"})
            continue
        add({"scene_id": f"cue_{line['line']:03d}", "type": "HEARD_MISMATCH", "field": f"subtitles[{line['line']}].text",
             "heard": line["heard"],
             "metrics": {
                 "cer": line.get("cer"),
                 "threshold_cer": line.get("threshold_cer", KANA_CER_THRESHOLD),
                 "similarity": line["score"],
             },
             "suggestion": "check the kanji readings of this line; a listening pass with the engine check confirms it"})
    for index, sc in enumerate(checks.get("layout", {}).get("scenes", []), start=1):
        if not sc["ok"]:
            add({"scene_id": f"scene_{index:02d}_{sc['file'].split('-', 1)[-1].rsplit('.', 1)[0]}",
                 "type": "LAYOUT_OVERFLOW", "field": "scene_still",
                 "metrics": {"dark_samples_outside_safe": sc["dark_outside"], "allowed": 12},
                 "suggestion": "shorten the text of this scene or split it (the safe area is SAFE in src/lesson/theme.tsx)"})
    for v in checks.get("dom_layout", {}).get("violations", []):
        if v.get("severity") == "error":
            add({"scene_id": f"scene_{int(v.get('scene_index', 0)) + 1:02d}_{v.get('template', 'scene')}",
                 "type": f"DOM_{v.get('code', 'LAYOUT_ERROR')}",
                 "field": str(v.get("element_id") or v.get("role") or "dom"),
                 "metrics": {"rect": v.get("rect"), "overflow_px": v.get("overflow_px"), "region": v.get("region")},
                 "suggestion": v.get("message") or "adjust layout font_scale or enable auto_split for this scene"})

    circuit = _circuit(project_path, issues)
    if circuit["circuit"] == "OPEN":
        status = "QUARANTINE"
    elif issues or unchecked:
        status = "FAILED"
    else:
        status = "PASSED"
    return {"status": status, "ok": status == "PASSED", **circuit,
            "checks": {k: {kk: vv for kk, vv in v.items() if kk != "suspects"} for k, v in checks.items()},
            "unchecked": unchecked, "issues": issues, "warnings": warnings}


def _first_difference(expected: str, said: str) -> tuple[str, str, str]:
    """The first word-sized span where the furigana and the engine's reading differ: (token, expected, said)."""
    e, g = kana_norm(expected), kana_norm(said)
    matcher = difflib.SequenceMatcher(None, e, g)
    for tag, i1, i2, j1, j2 in matcher.get_opcodes():
        if tag != "equal":
            return _kanji_near(expected, i1), e[i1:i2], g[j1:j2]
    return "", "", ""


def _kanji_near(text: str, kana_index: int) -> str:
    """The kanji run closest to a position in the kana reading (a rough token for the suggestion)."""
    runs = list(re.finditer(r"[一-鿿々]+", surface(text)))
    if not runs:
        return ""
    return max(runs, key=lambda m: -abs(m.start() - kana_index)).group(0)


def report_cli(args) -> int:
    stills = Path(args.stills) if args.stills else None
    dom_report = Path(args.dom_report) if getattr(args, "dom_report", None) else None
    data = report(Path(args.project), Path(args.words) if args.words else None, stills,
                  Path(args.voices), args.url.rstrip("/"), tuple(int(n) for n in args.safe.split(",")),
                  args.fix, dom_report=dom_report,
                  transcribe=getattr(args, "transcribe", False),
                  cer_threshold=getattr(args, "cer_threshold", KANA_CER_THRESHOLD),
                  model=getattr(args, "model", DEFAULT_WHISPER_MODEL))
    text = json.dumps(data, ensure_ascii=False, indent=2)
    print(text)
    if args.out:
        Path(args.out).write_text(text + "\n", encoding="utf-8")
    return 0 if data["ok"] else 1


def quarantine(project_path: Path, report_data: dict, stills: Path | None, dest: Path) -> Path:
    """Parks a lesson that is not ready: the project, the failing stills, and a qc_report.md a person can read
    in about 30 seconds. Nothing here is published."""
    import shutil  # noqa: PLC0415

    dest.mkdir(parents=True, exist_ok=True)
    shutil.copy2(project_path, dest / project_path.name)
    lines = [f"# QC report: {project_path.name}", "", f"Status: **{report_data['status']}**", ""]
    if report_data.get("circuit_reason"):
        lines += [f"Circuit breaker: {report_data['circuit_reason']}", ""]
    if report_data.get("unchecked"):
        lines += [f"Not checked: {', '.join(report_data['unchecked'])}", ""]
    for issue in report_data.get("issues", []):
        lines.append(f"- **{issue['issue_id']}** `{issue['type']}` {issue.get('scene_id', '')} ({issue.get('field', '')})")
        lines.append(f"  - metrics: {json.dumps(issue.get('metrics', {}), ensure_ascii=False)}")
        lines.append(f"  - suggestion: {issue.get('suggestion', '')}")
        if issue["type"] == "LAYOUT_OVERFLOW" and stills is not None:
            still = stills / issue.get("scene_id", "").replace("scene_", "", 1)
            matches = sorted(stills.glob(f"{issue['scene_id'].split('_')[1]}-*.png"))
            if matches:
                shutil.copy2(matches[0], dest / matches[0].name)
                lines.append(f"  - image: {matches[0].name}")
    (dest / "qc_report.md").write_text("\n".join(lines) + "\n", encoding="utf-8")
    (dest / "qc_report.json").write_text(json.dumps(report_data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    return dest


def quarantine_cli(args) -> int:
    stills = Path(args.stills) if args.stills else None
    project = Path(args.project)
    data = report(project, Path(args.words) if args.words else None, stills, Path(args.voices),
                  args.url.rstrip("/"), tuple(int(n) for n in args.safe.split(",")), False)
    if data["status"] == "PASSED":
        print("passed: nothing to quarantine")
        return 0
    folder = quarantine(project, data, stills, Path(args.dest) / re.sub(r"\.project\.json$|\.json$", "", project.name))
    print(f"{data['status']}: parked in {folder}")
    return 1


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="command", required=True)
    p = sub.add_parser("pron")
    p.add_argument("project")
    p.add_argument("--words")
    p.add_argument("--fix", action="store_true")
    p.add_argument("--transcribe", action="store_true", help="run faster-whisper (int8) on project audio first")
    p.add_argument("--cer-threshold", type=float, default=KANA_CER_THRESHOLD)
    p.add_argument("--model", default=DEFAULT_WHISPER_MODEL)
    e = sub.add_parser("engine")
    e.add_argument("project")
    e.add_argument("--voices", default=str(Path(__file__).resolve().parent / "lesson_voices.json"))
    e.add_argument("--fix", action="store_true", help="teach textts the readings of the suspect lines' words")
    e.add_argument("--url", default=os.environ.get("AIVIS_URL", "http://127.0.0.1:10101"))
    la = sub.add_parser("layout")
    la.add_argument("folder")
    la.add_argument("--safe", default="90,36,1830,680", help="left,top,right,bottom in pixels")
    qp = sub.add_parser("quarantine", help="park a lesson that fails QC: qc_report.md, the project, the failing stills")
    qp.add_argument("project")
    qp.add_argument("--words")
    qp.add_argument("--stills")
    qp.add_argument("--voices", default=str(Path(__file__).resolve().parent / "lesson_voices.json"))
    qp.add_argument("--url", default=os.environ.get("AIVIS_URL", "http://127.0.0.1:10101"))
    qp.add_argument("--safe", default="90,36,1830,680")
    qp.add_argument("--dest", default="quarantine")
    rp = sub.add_parser("report", help="every check at once, as JSON: pron, engine, layout (with --stills)")
    rp.add_argument("project")
    rp.add_argument("--words")
    rp.add_argument("--stills", help="folder of scene stills (lesson.ts preview) for the layout check")
    rp.add_argument("--dom-report", help="layout_report.json from `lesson.ts check --audit-mode`")
    rp.add_argument("--voices", default=str(Path(__file__).resolve().parent / "lesson_voices.json"))
    rp.add_argument("--url", default=os.environ.get("AIVIS_URL", "http://127.0.0.1:10101"))
    rp.add_argument("--safe", default="90,36,1830,680")
    rp.add_argument("--fix", action="store_true", help="teach textts the readings of engine suspects")
    rp.add_argument("--transcribe", action="store_true", help="run faster-whisper (int8) on project audio")
    rp.add_argument("--cer-threshold", type=float, default=KANA_CER_THRESHOLD)
    rp.add_argument("--model", default=DEFAULT_WHISPER_MODEL)
    rp.add_argument("--out", help="also write the JSON report to this file (the publish gate reads it)")
    v = sub.add_parser("video")
    v.add_argument("file")
    v.add_argument("--short", action="store_true", help="a Short: 1080x1920, under 60 s")
    v.add_argument("--json", help="where to write the measurements (default: <video>.qc-video.json next to it)")
    args = parser.parse_args(argv)
    if args.command == "pron":
        return pron(
            Path(args.project),
            Path(args.words) if args.words else None,
            args.fix,
            cer_threshold=args.cer_threshold,
            transcribe=args.transcribe,
            model=args.model,
        )
    if args.command == "engine":
        return engine(Path(args.project), Path(args.voices), args.url.rstrip("/"), args.fix)
    if args.command == "quarantine":
        return quarantine_cli(args)
    if args.command == "report":
        return report_cli(args)
    if args.command == "layout":
        return layout(Path(args.folder), tuple(int(n) for n in args.safe.split(",")))  # type: ignore[arg-type]
    json_out = Path(args.json) if args.json else None
    if args.short:
        return video(Path(args.file), (1080, 1920), 60, json_out=json_out)
    return video(Path(args.file), json_out=json_out)


if __name__ == "__main__":
    raise SystemExit(main())
