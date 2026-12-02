"""Audio-First Time-Lock utilities for `scripts/vislib`.

Loads utterance & word timestamps from AivisSpeech (`textts`) outputs:
  1. `<name>.audio_manifest.json` (or `audio_manifest.json`)
  2. `<name>.timeline.json` (or timeline path referenced by `<name>.tts.json`)
  3. `<name>.project.json` (`subtitles[]` + optional `<name>.words.json`)
  4. Pre-TTS fallback synthesized from `<name>.script.vi.txt` + `splits.json`

Supports interchangeable utterance ID aliases: `"u01"` <-> `"L001"` <-> cue `0`.
"""
from __future__ import annotations

from dataclasses import dataclass, field
import json
import os
from pathlib import Path
import re
from typing import Any

_RUBY_RE = re.compile(r"([一-鿿々]+)\{([^}]+)\}")
_PIPE_RUBY_RE = re.compile(r"\{([^{}|]+)\|([^{}|]+)\}")
_TAG_RE = re.compile(r"\{[^}]*\}|\[\[|\]\]")
_BOOKMARK_RE = re.compile(r"<bookmark\s+mark\s*=\s*['\"]([^'\"]+)['\"]\s*/?>")
_UID_ALIAS_RE = re.compile(r"^[uUlL]0*(\d+)$")


def _normalize_ruby_syntax(text: str) -> str:
    """Normalize `{kanji|reading}` into `kanji{reading}` so both syntaxes behave identically."""
    return _PIPE_RUBY_RE.sub(lambda m: f"{m.group(1)}{{{m.group(2)}}}", str(text or ""))


def clean_text_for_tts(text: str) -> str:
    """Strip `<bookmark mark='...'/>`, highlight `[[...]]`, and furigana reading annotations
    so AivisSpeech `/audio_query` never speaks 'bookmark' or markup tokens."""
    no_bm = _BOOKMARK_RE.sub("", _normalize_ruby_syntax(text))
    no_hl = no_bm.replace("[[", "").replace("]]", "")
    return _RUBY_RE.sub(lambda m: m.group(1), no_hl).strip()


def _plain_text(text: str) -> str:
    return clean_text_for_tts(text)


def _reading_text(text: str) -> str:
    """Convert `食{た}べる` or `{食|た}べる` -> `たべる` and strip highlights/bookmarks for kana/mora alignment."""
    cleaned = _BOOKMARK_RE.sub("", _normalize_ruby_syntax(text)).replace("[[", "").replace("]]", "")
    return _RUBY_RE.sub(lambda m: m.group(2), cleaned).strip()


def _to_katakana(text: str) -> str:
    return "".join(chr(ord(c) + 0x60) if "ぁ" <= c <= "ゖ" else c for c in text)


def _strip_bookmarks(text: str) -> tuple[str, dict[str, int], dict[str, int]]:
    """Extract `<bookmark mark='X'/>` positions as both plain-text offsets AND kana reading offsets
    (so single-kanji long-furigana words like `承{うけたまわ}` align 1-to-1 with AivisSpeech moras)."""
    plain_marks: dict[str, int] = {}
    reading_marks: dict[str, int] = {}
    out_chunks: list[str] = []
    plain_len = 0
    reading_len = 0
    last = 0
    raw = _normalize_ruby_syntax(text)
    for m in _BOOKMARK_RE.finditer(raw):
        seg = raw[last : m.start()]
        out_chunks.append(seg)
        plain_seg = _RUBY_RE.sub(lambda r: r.group(1), seg.replace("[[", "").replace("]]", ""))
        reading_seg = _RUBY_RE.sub(lambda r: r.group(2), seg.replace("[[", "").replace("]]", ""))
        plain_len += len(plain_seg)
        reading_len += len(reading_seg)
        plain_marks[m.group(1)] = plain_len
        reading_marks[m.group(1)] = reading_len
        last = m.end()
    out_chunks.append(raw[last:])
    return "".join(out_chunks), plain_marks, reading_marks


class TimeInterpolator:
    """Piecewise linear interpolator mapping text character offset -> audio seconds (inspired by manim-voiceover)."""

    def __init__(self, x_points: list[float], y_points: list[float]):
        if not x_points or len(x_points) != len(y_points):
            self.xs = [0.0, 1.0]
            self.ys = [0.0, 0.0]
        else:
            self.xs = list(x_points)
            self.ys = list(y_points)

    def interpolate(self, x: float) -> float:
        if x <= self.xs[0]:
            return _round3(self.ys[0])
        if x >= self.xs[-1]:
            return _round3(self.ys[-1])
        for i in range(len(self.xs) - 1):
            x0, x1 = self.xs[i], self.xs[i + 1]
            if x0 <= x <= x1:
                if x1 <= x0:
                    return _round3(self.ys[i])
                t = (x - x0) / (x1 - x0)
                return _round3(self.ys[i] + t * (self.ys[i + 1] - self.ys[i]))
        return _round3(self.ys[-1])

    @classmethod
    def from_boundaries(
        cls,
        text: str,
        boundaries: list[WordTiming],
        start_s: float,
        end_s: float,
        *,
        use_reading: bool = False,
    ) -> TimeInterpolator:
        ref = _reading_text(text) if use_reading else _plain_text(text)
        total_len = max(1, len(ref))
        if not boundaries:
            return cls([0.0, float(total_len)], [start_s, end_s])
        # Build monotonic char-offset -> audio-time knots across word/mora boundaries
        b_total = sum(max(1, len(_plain_text(b.text))) for b in boundaries) or 1
        xs: list[float] = [0.0]
        ys: list[float] = [start_s]
        acc = 0
        for b in boundaries:
            w_len = max(1, len(_plain_text(b.text)))
            x_start = (acc / b_total) * total_len
            if x_start > xs[-1]:
                xs.append(x_start)
                ys.append(b.start_s)
            acc += w_len
            x_end = (acc / b_total) * total_len
            if x_end > xs[-1]:
                xs.append(x_end)
                ys.append(b.end_s)
        if xs[-1] < float(total_len):
            xs.append(float(total_len))
            ys.append(end_s)
        return cls(xs, ys)


def _round3(val: float) -> float:
    return round(float(val), 3)


def normalize_utterance_index(uid: str | int) -> int | None:
    """Parse `'u01'` / `'L001'` -> 0-based index, or return int directly."""
    if isinstance(uid, bool):
        return None
    if isinstance(uid, int):
        return uid
    m = _UID_ALIAS_RE.match(str(uid).strip())
    if m:
        idx = int(m.group(1)) - 1
        return idx if idx >= 0 else None
    return None


@dataclass
class WordTiming:
    id: str
    text: str
    start_s: float
    end_s: float
    interpolated: bool = False

    def to_dict(self) -> dict[str, Any]:
        d: dict[str, Any] = {
            "id": self.id,
            "text": self.text,
            "start_s": _round3(self.start_s),
            "end_s": _round3(self.end_s),
        }
        if self.interpolated:
            d["interpolated"] = True
        return d


@dataclass
class Utterance:
    id: str
    line_id: str
    cue: int
    orig_cue: int
    role: str
    start_s: float
    end_s: float
    text: str = ""
    vi: str = ""
    words: list[WordTiming] = field(default_factory=list)
    moras: list[WordTiming] = field(default_factory=list)

    @property
    def duration_s(self) -> float:
        return _round3(max(0.0, self.end_s - self.start_s))

    def to_dict(self) -> dict[str, Any]:
        d: dict[str, Any] = {
            "id": self.id,
            "line_id": self.line_id,
            "cue": self.cue,
            "orig_cue": self.orig_cue,
            "role": self.role,
            "start_s": _round3(self.start_s),
            "end_s": _round3(self.end_s),
            "duration_s": self.duration_s,
            "text": self.text,
            "vi": self.vi,
            "words": [w.to_dict() for w in self.words],
        }
        if self.moras:
            d["moras"] = [m.to_dict() for m in self.moras]
        return d


@dataclass
class TimePoint:
    """A single time-locked point anchored to an utterance (and optionally a word)."""

    utterance_id: str
    cue: int
    abs_s: float
    offset_s: float = 0.0
    word_id: str | None = None
    word_text: str | None = None
    resolved: bool = True

    def relative_to(self, scene_start_s: float) -> float:
        return _round3(max(0.0, self.abs_s - scene_start_s))

    def to_dict(self, scene_start_s: float | None = None) -> dict[str, Any]:
        d: dict[str, Any] = {
            "utterance_id": self.utterance_id,
            "cue": self.cue,
            "abs_s": _round3(self.abs_s),
        }
        if scene_start_s is not None:
            d["at_s"] = self.relative_to(scene_start_s)
        if self.offset_s:
            d["offset_s"] = _round3(self.offset_s)
        if self.word_id:
            d["word"] = self.word_id
        if self.word_text:
            d["word_text"] = self.word_text
        if not self.resolved:
            d["resolved"] = False
        return d


@dataclass
class TimeAnchor:
    """A scene-level time lock covering [start_utterance .. end_utterance]."""

    start_utterance: str
    end_utterance: str
    cue: int
    until_cue: int
    start_s: float
    end_s: float
    beats: list[float] = field(default_factory=list)
    resolved: bool = True
    triggers: dict[str, dict[str, Any]] = field(default_factory=dict)

    @property
    def duration_s(self) -> float:
        return _round3(max(0.0, self.end_s - self.start_s))

    def with_trigger(self, name: str, point: TimePoint) -> TimeAnchor:
        new_triggers = dict(self.triggers)
        new_triggers[name] = point.to_dict(scene_start_s=self.start_s)
        return TimeAnchor(
            start_utterance=self.start_utterance,
            end_utterance=self.end_utterance,
            cue=self.cue,
            until_cue=self.until_cue,
            start_s=self.start_s,
            end_s=self.end_s,
            beats=list(self.beats),
            resolved=self.resolved,
            triggers=new_triggers,
        )

    def to_dict(self) -> dict[str, Any]:
        d: dict[str, Any] = {
            "start_utterance": self.start_utterance,
            "end_utterance": self.end_utterance,
            "cue": self.cue,
            "until_cue": self.until_cue,
            "start_s": _round3(self.start_s),
            "end_s": _round3(self.end_s),
            "duration_s": self.duration_s,
        }
        if self.beats:
            d["beats"] = [_round3(b) for b in self.beats]
        if self.triggers:
            d["triggers"] = self.triggers
        if not self.resolved:
            d["resolved"] = False
        return d


def _orig_cue_map(by_old: dict[int, list[int]] | None) -> dict[int, int]:
    """Map new cue index -> original cue index."""
    out: dict[int, int] = {}
    if not by_old:
        return out
    for orig, news in by_old.items():
        for n in news:
            out[n] = orig
    return out


def audio_query_duration(audio_query: dict[str, Any]) -> float:
    """Exact total duration (seconds) of a VOICEVOX / AivisSpeech `/audio_query` JSON,
    including `prePhonemeLength`, all moras, `pause_mora`, and `postPhonemeLength`, scaled by `speedScale`."""
    speed = float(audio_query.get("speedScale") or 1.0)
    if speed <= 0:
        speed = 1.0
    total = float(audio_query.get("prePhonemeLength") or 0.0)
    for ap in audio_query.get("accent_phrases") or []:
        for m in ap.get("moras") or []:
            total += float(m.get("consonant_length") or 0.0) + float(m.get("vowel_length") or 0.0)
        pause = ap.get("pause_mora")
        if isinstance(pause, dict):
            total += float(pause.get("consonant_length") or 0.0) + float(pause.get("vowel_length") or 0.0)
    total += float(audio_query.get("postPhonemeLength") or 0.0)
    return _round3(total / speed)


def mora_timings_from_audio_query(
    audio_query: dict[str, Any],
    *,
    utterance_start_s: float = 0.0,
) -> list[WordTiming]:
    """Compute individual mora-level timestamps from an AivisSpeech `/audio_query` JSON."""
    speed = float(audio_query.get("speedScale") or 1.0)
    if speed <= 0:
        speed = 1.0
    cursor = float(utterance_start_s) + float(audio_query.get("prePhonemeLength") or 0.0) / speed
    out: list[WordTiming] = []
    idx = 0
    for ap in audio_query.get("accent_phrases") or []:
        for m in ap.get("moras") or []:
            idx += 1
            m_start = cursor
            dur = (float(m.get("consonant_length") or 0.0) + float(m.get("vowel_length") or 0.0)) / speed
            cursor += dur
            out.append(
                WordTiming(
                    id=f"m{idx:03d}",
                    text=str(m.get("text", "")),
                    start_s=_round3(m_start),
                    end_s=_round3(cursor),
                    interpolated=False,
                )
            )
        pause = ap.get("pause_mora")
        if isinstance(pause, dict):
            cursor += (float(pause.get("consonant_length") or 0.0) + float(pause.get("vowel_length") or 0.0)) / speed
    return out


def moras_from_audio_query(
    audio_query: dict[str, Any],
    *,
    utterance_start_s: float = 0.0,
) -> list[WordTiming]:
    """Compute exact per-AccentPhrase timestamps (in seconds) from an AivisSpeech `/audio_query` JSON.

    Sums `consonant_length + vowel_length` across every `AccentPhrase.moras` and `pause_mora`,
    scaled by `speedScale` and offset by `prePhonemeLength`.
    """
    speed = float(audio_query.get("speedScale") or 1.0)
    if speed <= 0:
        speed = 1.0
    cursor = float(utterance_start_s) + float(audio_query.get("prePhonemeLength") or 0.0) / speed
    out: list[WordTiming] = []
    for ap_idx, ap in enumerate(audio_query.get("accent_phrases") or [], start=1):
        moras = ap.get("moras") or []
        if not moras:
            continue
        p_start = cursor
        chars: list[str] = []
        for m in moras:
            chars.append(str(m.get("text", "")))
            c_len = float(m.get("consonant_length") or 0.0)
            v_len = float(m.get("vowel_length") or 0.0)
            cursor += (c_len + v_len) / speed
        p_end = cursor
        out.append(
            WordTiming(
                id=f"w{ap_idx:02d}",
                text="".join(chars),
                start_s=_round3(p_start),
                end_s=_round3(p_end),
                interpolated=False,
            )
        )
        pause = ap.get("pause_mora")
        if isinstance(pause, dict):
            cursor += (float(pause.get("consonant_length") or 0.0) + float(pause.get("vowel_length") or 0.0)) / speed
    return out


class VoiceoverTracker:
    """Manim-voiceover inspired tracker wrapping one utterance or a multi-utterance span.

    Provides:
      - `.duration` (total seconds from audio)
      - `.time_of_bookmark(mark)` / `.time_until_bookmark(mark, from_s=0.0)`
      - `.get_remaining_duration(elapsed_s=0.0, buff=0.0)`
      - `.point_at_bookmark(mark)` / `.point_at_text(substring)` -> `TimePoint`
    """

    def __init__(self, utterances: list[Utterance], *, resolved: bool = True):
        if not utterances:
            raise ValueError("VoiceoverTracker requires at least one utterance")
        self.utterances = list(utterances)
        self.resolved = resolved
        self.start_t = self.utterances[0].start_s
        self.end_t = self.utterances[-1].end_s
        self.duration = _round3(max(0.0, self.end_t - self.start_t))
        self.bookmark_times: dict[str, float] = {}
        self._bookmark_cues: dict[str, tuple[str, int]] = {}
        self._interpolators: dict[int, TimeInterpolator] = {}
        self._process_bookmarks()

    def _process_bookmarks(self) -> None:
        for u in self.utterances:
            clean_text, plain_marks, reading_marks = _strip_bookmarks(u.text)
            use_mora = bool(u.moras)
            boundaries = u.moras if use_mora else u.words
            # Store plain interpolator for surface-text lookup, and reading interpolator when moras exist
            plain_interp = TimeInterpolator.from_boundaries(clean_text, boundaries, u.start_s, u.end_s, use_reading=False)
            mora_interp = (
                TimeInterpolator.from_boundaries(clean_text, u.moras, u.start_s, u.end_s, use_reading=True)
                if use_mora
                else plain_interp
            )
            self._interpolators[u.cue] = plain_interp
            for name, p_off in plain_marks.items():
                if use_mora:
                    r_off = reading_marks.get(name, p_off)
                    self.bookmark_times[name] = mora_interp.interpolate(float(r_off))
                else:
                    self.bookmark_times[name] = plain_interp.interpolate(float(p_off))
                self._bookmark_cues[name] = (u.id, u.cue)

    def time_of_bookmark(self, mark: str) -> float:
        """Absolute audio timestamp (seconds) of `<bookmark mark='...'/>`."""
        if mark not in self.bookmark_times:
            raise KeyError(f"Bookmark {mark!r} not found in tracked utterances (available: {sorted(self.bookmark_times)})")
        return self.bookmark_times[mark]

    def time_until_bookmark(self, mark: str, from_s: float = 0.0) -> float:
        """Duration in seconds from `self.start_t + from_s` until bookmark `mark`."""
        target = self.time_of_bookmark(mark)
        return _round3(max(0.0, target - (self.start_t + float(from_s))))

    def get_remaining_duration(self, elapsed_s: float = 0.0, buff: float = 0.0) -> float:
        """Remaining seconds in the tracked voiceover after `elapsed_s` (plus optional `buff`)."""
        return _round3(max(0.0, self.duration - float(elapsed_s) + float(buff)))

    def point_at_bookmark(self, mark: str, offset_s: float = 0.0) -> TimePoint:
        abs_s = _round3(max(0.0, self.time_of_bookmark(mark) + float(offset_s)))
        uid, cue = self._bookmark_cues[mark]
        return TimePoint(
            utterance_id=uid,
            cue=cue,
            abs_s=abs_s,
            offset_s=float(offset_s),
            word_id=f"bm:{mark}",
            word_text=mark,
            resolved=self.resolved,
        )

    def point_at_text(self, substring: str, offset_s: float = 0.0) -> TimePoint:
        """Locate exact audio timestamp of a Japanese word/kanji substring using mora/word interpolation."""
        needle_plain = _plain_text(substring)
        needle_kata = _to_katakana(_reading_text(substring))
        for u in self.utterances:
            # 1. Exact kana/mora match when AivisSpeech mora timings exist
            if u.moras and needle_kata:
                joined_moras = "".join(m.text for m in u.moras)
                m_pos = joined_moras.find(needle_kata)
                if m_pos >= 0:
                    acc = 0
                    for m in u.moras:
                        if acc + len(m.text) > m_pos:
                            return TimePoint(
                                utterance_id=u.id,
                                cue=u.cue,
                                abs_s=_round3(max(0.0, m.start_s + float(offset_s))),
                                offset_s=float(offset_s),
                                word_id=m.id,
                                word_text=needle_plain or needle_kata,
                                resolved=self.resolved,
                            )
                        acc += len(m.text)
            # 2. Piecewise linear interpolation over plain text offset (manim-voiceover TimeInterpolator)
            plain_u = _plain_text(u.text)
            pos = plain_u.find(needle_plain) if needle_plain else -1
            if pos >= 0:
                interp = self._interpolators[u.cue]
                return TimePoint(
                    utterance_id=u.id,
                    cue=u.cue,
                    abs_s=_round3(max(0.0, interp.interpolate(float(pos)) + float(offset_s))),
                    offset_s=float(offset_s),
                    word_text=needle_plain,
                    resolved=self.resolved and bool(u.moras or u.words),
                )
        u0 = self.utterances[0]
        return TimePoint(utterance_id=u0.id, cue=u0.cue, abs_s=u0.start_s, resolved=False)


def _attach_words_from_whisper(utterances: list[Utterance], words_data: list[dict[str, Any]]) -> None:
    """Attach token timings from `<name>.words.json` (body-relative seconds) to matching utterances."""
    if not words_data or not utterances:
        return
    for u in utterances:
        lo = u.start_s - 0.15
        hi = u.end_s + 0.15
        matched: list[WordTiming] = []
        for w in words_data:
            ws = float(w.get("start", 0.0))
            we = float(w.get("end", ws))
            mid = (ws + we) / 2.0
            txt = str(w.get("text", "")).strip()
            if txt and lo <= mid <= hi:
                matched.append(
                    WordTiming(
                        id=f"w{len(matched) + 1:02d}",
                        text=txt,
                        start_s=max(u.start_s, ws),
                        end_s=min(u.end_s, max(ws, we)),
                        interpolated=False,
                    )
                )
        if matched:
            u.words = matched


def _interpolate_words(u: Utterance) -> list[WordTiming]:
    """Synthesize word-level estimates from punctuation/chunk boundaries when Whisper words are absent."""
    plain = _plain_text(u.text)
    if not plain:
        return []
    # Split on Japanese/ASCII punctuation or spaces while preserving meaningful chunks
    chunks = [c for c in re.split(r"([、。！？!?・\s　「」『』（）()]+)", plain) if c.strip() and not re.fullmatch(r"[、。！？!?・\s　「」『』（）()]+", c)]
    if not chunks:
        chunks = [plain]
    total_chars = sum(len(c) for c in chunks) or 1
    dur = max(0.2, u.end_s - u.start_s)
    cursor = u.start_s
    out: list[WordTiming] = []
    for i, chunk in enumerate(chunks, start=1):
        span = dur * (len(chunk) / total_chars)
        out.append(
            WordTiming(
                id=f"w{i:02d}",
                text=chunk,
                start_s=_round3(cursor),
                end_s=_round3(cursor + span),
                interpolated=True,
            )
        )
        cursor += span
    return out


class AudioManifest:
    """Resolved AivisSpeech timing table for Audio-First Time-Lock."""

    def __init__(
        self,
        utterances: list[Utterance],
        *,
        lesson: str = "",
        engine: str = "aivis",
        duration_s: float | None = None,
        body_offset_s: float = 0.0,
        resolved: bool = True,
        source_path: str | None = None,
        by_old: dict[int, list[int]] | None = None,
    ):
        self.utterances = list(utterances)
        self.lesson = lesson
        self.engine = engine
        self.body_offset_s = float(body_offset_s)
        self.resolved = resolved
        self.source_path = source_path
        self.by_old = by_old or {}
        if duration_s is not None:
            self.duration_s = _round3(duration_s)
        elif self.utterances:
            self.duration_s = _round3(max(u.end_s for u in self.utterances))
        else:
            self.duration_s = 0.0

        self._by_id: dict[str, Utterance] = {}
        self._by_cue: dict[int, Utterance] = {}
        for u in self.utterances:
            self._by_id[u.id] = u
            self._by_id[u.id.lower()] = u
            self._by_id[u.line_id] = u
            self._by_id[u.line_id.lower()] = u
            self._by_cue[u.cue] = u

    def __len__(self) -> int:
        return len(self.utterances)

    def _resolve_cue_range(self, uid: str | int) -> tuple[int, int]:
        """Resolve an utterance reference to `(first_cue, last_cue)`."""
        if isinstance(uid, str):
            key = uid.strip()
            if key in self._by_id:
                c = self._by_id[key].cue
                return c, c
            if key.lower() in self._by_id:
                c = self._by_id[key.lower()].cue
                return c, c
            idx = normalize_utterance_index(key)
            if idx is not None and idx in self._by_cue:
                return idx, idx
            raise KeyError(f"Unknown utterance_id {uid!r} (manifest has {len(self.utterances)} utterances)")
        if isinstance(uid, int) and not isinstance(uid, bool):
            if self.by_old and uid in self.by_old:
                mapped = self.by_old[uid]
                return mapped[0], mapped[-1]
            if uid in self._by_cue:
                return uid, uid
            raise KeyError(f"Cue {uid} out of range (manifest has {len(self.utterances)} utterances)")
        raise TypeError(f"Unsupported utterance reference: {uid!r}")

    def utterance(self, uid: str | int) -> Utterance:
        first, _ = self._resolve_cue_range(uid)
        return self._by_cue[first]

    def span(self, start_uid: str | int, end_uid: str | int | None = None) -> TimeAnchor:
        """Create a TimeAnchor spanning `[start_uid .. end_uid]` (inclusive)."""
        start_cue, start_end_cue = self._resolve_cue_range(start_uid)
        if end_uid is None:
            end_cue = start_end_cue
        else:
            _, end_cue = self._resolve_cue_range(end_uid)
        if end_cue < start_cue:
            raise ValueError(f"Invalid audio span: end ({end_uid!r} -> cue {end_cue}) < start ({start_uid!r} -> cue {start_cue})")
        u_start = self._by_cue[start_cue]
        u_end = self._by_cue[end_cue]
        beats = [
            _round3(max(0.0, self._by_cue[c].start_s - u_start.start_s))
            for c in range(start_cue, end_cue + 1)
            if c in self._by_cue
        ]
        return TimeAnchor(
            start_utterance=u_start.id,
            end_utterance=u_end.id,
            cue=start_cue,
            until_cue=end_cue,
            start_s=u_start.start_s,
            end_s=u_end.end_s,
            beats=beats,
            resolved=self.resolved,
        )

    def at(self, uid: str | int, offset_s: float = 0.0) -> TimePoint:
        """Point anchored to the start of `uid` + optional `offset_s` seconds."""
        u = self.utterance(uid)
        abs_s = _round3(max(0.0, u.start_s + float(offset_s)))
        return TimePoint(
            utterance_id=u.id,
            cue=u.cue,
            abs_s=abs_s,
            offset_s=float(offset_s),
            resolved=self.resolved,
        )

    def track(self, start_uid: str | int, end_uid: str | int | None = None) -> VoiceoverTracker:
        """Create a manim-voiceover style `VoiceoverTracker` over `[start_uid .. end_uid]`."""
        start_cue, start_end_cue = self._resolve_cue_range(start_uid)
        end_cue = start_end_cue if end_uid is None else self._resolve_cue_range(end_uid)[1]
        uts = [self._by_cue[c] for c in range(start_cue, end_cue + 1) if c in self._by_cue]
        return VoiceoverTracker(uts, resolved=self.resolved)

    def word(self, uid: str | int, word_ref: str | int) -> TimePoint:
        """Point anchored to a specific word inside utterance `uid`.

        `word_ref` can be:
          - `"w03"` / `"w3"` (1-based word/AccentPhrase ID)
          - `"m005"` (1-based mora ID from AivisSpeech `/audio_query`)
          - `int` (0-based word index)
          - Japanese substring (matched against mora/word timings, then TimeInterpolator)
        """
        u = self.utterance(uid)
        words = u.words if u.words else _interpolate_words(u)

        if isinstance(word_ref, int) and not isinstance(word_ref, bool):
            if 0 <= word_ref < len(words):
                w = words[word_ref]
                return TimePoint(
                    utterance_id=u.id,
                    cue=u.cue,
                    abs_s=w.start_s,
                    word_id=w.id,
                    word_text=w.text,
                    resolved=self.resolved and not w.interpolated,
                )
            return self.at(uid)

        ref_str = str(word_ref).strip()
        m_mora = re.match(r"^[mM]0*(\d+)$", ref_str)
        if m_mora and u.moras:
            idx = int(m_mora.group(1)) - 1
            if 0 <= idx < len(u.moras):
                mr = u.moras[idx]
                return TimePoint(
                    utterance_id=u.id,
                    cue=u.cue,
                    abs_s=mr.start_s,
                    word_id=mr.id,
                    word_text=mr.text,
                    resolved=self.resolved,
                )

        m = re.match(r"^[wW]0*(\d+)$", ref_str)
        if m:
            idx = int(m.group(1)) - 1
            if 0 <= idx < len(words):
                w = words[idx]
                return TimePoint(
                    utterance_id=u.id,
                    cue=u.cue,
                    abs_s=w.start_s,
                    word_id=w.id,
                    word_text=w.text,
                    resolved=self.resolved and not w.interpolated,
                )

        # Delegate substring lookup to VoiceoverTracker (mora-exact + TimeInterpolator)
        return self.track(u.cue).point_at_text(ref_str)

    def to_dict(self) -> dict[str, Any]:
        return {
            "version": 1,
            "lesson": self.lesson,
            "engine": self.engine,
            "duration_s": self.duration_s,
            "body_offset_s": _round3(self.body_offset_s),
            "resolved": self.resolved,
            "utterances": [u.to_dict() for u in self.utterances],
        }

    def save(self, path: str | Path) -> Path:
        p = Path(path)
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(json.dumps(self.to_dict(), ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        return p

    @classmethod
    def from_audio_manifest(
        cls,
        path: str | Path,
        *,
        by_old: dict[int, list[int]] | None = None,
    ) -> AudioManifest:
        p = Path(path)
        data = json.loads(p.read_text(encoding="utf-8-sig"))
        orig_map = _orig_cue_map(by_old)
        utterances: list[Utterance] = []
        for idx, raw in enumerate(data.get("utterances") or []):
            cue = int(raw.get("cue", idx))
            uid = str(raw.get("id") or f"u{cue + 1:02d}")
            line_id = str(raw.get("line_id") or f"L{cue + 1:03d}")
            words = [
                WordTiming(
                    id=str(w.get("id") or f"w{wi + 1:02d}"),
                    text=str(w.get("text", "")),
                    start_s=float(w.get("start_s", w.get("start", 0.0))),
                    end_s=float(w.get("end_s", w.get("end", 0.0))),
                    interpolated=bool(w.get("interpolated", False)),
                )
                for wi, w in enumerate(raw.get("words") or [])
            ]
            utterances.append(
                Utterance(
                    id=uid,
                    line_id=line_id,
                    cue=cue,
                    orig_cue=int(raw.get("orig_cue", orig_map.get(cue, cue))),
                    role=str(raw.get("role", "1")),
                    start_s=float(raw.get("start_s", 0.0)),
                    end_s=float(raw.get("end_s", 0.0)),
                    text=str(raw.get("text", "")),
                    vi=str(raw.get("vi", "")),
                    words=words,
                )
            )
        return cls(
            utterances,
            lesson=str(data.get("lesson", p.stem)),
            engine=str(data.get("engine", "aivis")),
            duration_s=data.get("duration_s"),
            body_offset_s=float(data.get("body_offset_s", 0.0)),
            resolved=bool(data.get("resolved", True)),
            source_path=str(p),
            by_old=by_old,
        )

    @classmethod
    def from_timeline(
        cls,
        timeline_path: str | Path,
        *,
        lines: list[dict[str, Any]] | None = None,
        by_old: dict[int, list[int]] | None = None,
        words_path: str | Path | None = None,
        lesson: str = "",
    ) -> AudioManifest:
        p = Path(timeline_path)
        data = json.loads(p.read_text(encoding="utf-8-sig"))
        items = data.get("items") or []
        orig_map = _orig_cue_map(by_old)
        utterances: list[Utterance] = []
        for idx, it in enumerate(items):
            line_id = str(it.get("id") or f"L{idx + 1:03d}")
            uid = f"u{idx + 1:02d}"
            start_s = _round3(float(it.get("start_ms", 0)) / 1000.0)
            end_s = _round3(float(it.get("end_ms", 0)) / 1000.0)
            ln = lines[idx] if lines and idx < len(lines) else {}
            utterances.append(
                Utterance(
                    id=uid,
                    line_id=line_id,
                    cue=idx,
                    orig_cue=orig_map.get(idx, idx),
                    role=str(it.get("role", "1")),
                    start_s=start_s,
                    end_s=end_s,
                    text=str(ln.get("text", "")),
                    vi=str(ln.get("vi", "")),
                )
            )
        if words_path and Path(words_path).exists():
            _attach_words_from_whisper(utterances, json.loads(Path(words_path).read_text(encoding="utf-8-sig")))
        # Also attach exact AivisSpeech /audio_query mora timings if `<stem>.audio_queries.json` exists nearby
        aq_cand = p.parent / f"{p.stem.replace('.timeline', '')}.audio_queries.json"
        if aq_cand.exists():
            try:
                aq_list = json.loads(aq_cand.read_text(encoding="utf-8-sig"))
                if isinstance(aq_list, list):
                    for u, aq in zip(utterances, aq_list):
                        if isinstance(aq, dict) and aq.get("accent_phrases"):
                            u.words = moras_from_audio_query(aq, utterance_start_s=u.start_s)
                            u.moras = mora_timings_from_audio_query(aq, utterance_start_s=u.start_s)
            except (OSError, ValueError):
                pass
        dur_ms = data.get("duration_ms")
        dur_s = _round3(float(dur_ms) / 1000.0) if dur_ms is not None else None
        return cls(
            utterances,
            lesson=lesson or p.stem.replace(".timeline", ""),
            engine="aivis",
            duration_s=dur_s,
            body_offset_s=0.0,
            resolved=True,
            source_path=str(p),
            by_old=by_old,
        )

    @classmethod
    def from_audio_queries(
        cls,
        queries: list[dict[str, Any]],
        *,
        lines: list[dict[str, Any]] | None = None,
        by_old: dict[int, list[int]] | None = None,
        same_speaker_gap_s: float = 0.4,
        turn_gap_s: float = 0.8,
        initial_offset_s: float = 0.0,
        lesson: str = "",
    ) -> AudioManifest:
        """Build an exact `AudioManifest` purely from AivisSpeech `/audio_query` JSON responses."""
        orig_map = _orig_cue_map(by_old)
        utterances: list[Utterance] = []
        cursor = float(initial_offset_s)
        prev_role: str | None = None
        for idx, aq in enumerate(queries):
            ln = lines[idx] if lines and idx < len(lines) else {}
            role = str(ln.get("role", "1"))
            if prev_role is not None:
                cursor += same_speaker_gap_s if role == prev_role else turn_gap_s
            dur = audio_query_duration(aq)
            start_s = _round3(cursor)
            end_s = _round3(cursor + dur)
            utterances.append(
                Utterance(
                    id=f"u{idx + 1:02d}",
                    line_id=f"L{idx + 1:03d}",
                    cue=idx,
                    orig_cue=orig_map.get(idx, idx),
                    role=role,
                    start_s=start_s,
                    end_s=end_s,
                    text=str(ln.get("text", "")),
                    vi=str(ln.get("vi", "")),
                    words=moras_from_audio_query(aq, utterance_start_s=start_s),
                    moras=mora_timings_from_audio_query(aq, utterance_start_s=start_s),
                )
            )
            cursor = end_s
            prev_role = role
        return cls(
            utterances,
            lesson=lesson,
            engine="aivis",
            duration_s=_round3(cursor),
            resolved=True,
            by_old=by_old,
        )

    @classmethod
    def from_project(
        cls,
        project_path: str | Path,
        *,
        lines: list[dict[str, Any]] | None = None,
        by_old: dict[int, list[int]] | None = None,
        words_path: str | Path | None = None,
    ) -> AudioManifest:
        p = Path(project_path)
        data = json.loads(p.read_text(encoding="utf-8-sig"))
        clips = [a for a in (data.get("audio") or []) if a.get("duration")]
        if clips:
            body = max(clips, key=lambda a: float(a.get("duration") or 0.0))
            body_offset = float(body.get("start") or 0.0)
            body_dur = float(body.get("duration") or 0.0)
        else:
            subs = data.get("subtitles") or []
            body_offset = min((float(c.get("start", 0.0)) for c in subs), default=0.0)
            body_dur = max((float(c.get("end", 0.0)) for c in subs), default=0.0) - body_offset
        orig_map = _orig_cue_map(by_old)
        utterances: list[Utterance] = []
        for idx, sub in enumerate(data.get("subtitles") or []):
            s_rel = _round3(max(0.0, float(sub.get("start", 0.0)) - body_offset))
            e_rel = _round3(max(s_rel, float(sub.get("end", s_rel)) - body_offset))
            ln = lines[idx] if lines and idx < len(lines) else {}
            utterances.append(
                Utterance(
                    id=f"u{idx + 1:02d}",
                    line_id=f"L{idx + 1:03d}",
                    cue=idx,
                    orig_cue=orig_map.get(idx, idx),
                    role=str(sub.get("role", "1")),
                    start_s=s_rel,
                    end_s=e_rel,
                    text=str(sub.get("text") or ln.get("text") or ""),
                    vi=str(sub.get("translation") or ln.get("vi") or ""),
                )
            )
        if words_path and Path(words_path).exists():
            _attach_words_from_whisper(utterances, json.loads(Path(words_path).read_text(encoding="utf-8-sig")))
        return cls(
            utterances,
            lesson=p.stem.replace(".project", ""),
            engine="aivis",
            duration_s=body_dur if body_dur > 0 else None,
            body_offset_s=body_offset,
            resolved=True,
            source_path=str(p),
            by_old=by_old,
        )

    @classmethod
    def from_script_fallback(
        cls,
        lines: list[dict[str, Any]],
        *,
        by_old: dict[int, list[int]] | None = None,
        lesson: str = "",
    ) -> AudioManifest:
        """Synthesize an estimated manifest from script lines before TTS has run."""
        orig_map = _orig_cue_map(by_old)
        utterances: list[Utterance] = []
        cursor = 0.0
        for idx, ln in enumerate(lines):
            plain = _plain_text(ln.get("text", ""))
            dur = _round3(max(1.2, len(plain) / 6.5))
            utterances.append(
                Utterance(
                    id=f"u{idx + 1:02d}",
                    line_id=f"L{idx + 1:03d}",
                    cue=idx,
                    orig_cue=orig_map.get(idx, idx),
                    role=str(ln.get("role", "1")),
                    start_s=_round3(cursor),
                    end_s=_round3(cursor + dur),
                    text=str(ln.get("text", "")),
                    vi=str(ln.get("vi", "")),
                )
            )
            cursor += dur + 0.5
        return cls(
            utterances,
            lesson=lesson,
            engine="aivis",
            duration_s=_round3(cursor),
            resolved=False,
            source_path=None,
            by_old=by_old,
        )

    @classmethod
    def from_lesson_dir(
        cls,
        lesson_dir: str | Path,
        name: str,
        *,
        lines: list[dict[str, Any]] | None = None,
        by_old: dict[int, list[int]] | None = None,
    ) -> AudioManifest:
        d = Path(lesson_dir)
        words_cand = d / f"{name}.words.json"
        words_path = words_cand if words_cand.exists() else None

        # 1. Explicit audio_manifest.json
        for cand in (d / f"{name}.audio_manifest.json", d / "audio_manifest.json"):
            if cand.exists():
                return cls.from_audio_manifest(cand, by_old=by_old)

        # 2. textts timeline.json (direct sibling, textts/ subfolder, or referenced by <name>.tts.json)
        timeline_cands = [d / f"{name}.timeline.json", d / "textts" / f"{name}.timeline.json"]
        tts_json = d / f"{name}.tts.json"
        if tts_json.exists():
            try:
                tts_data = json.loads(tts_json.read_text(encoding="utf-8-sig"))
                if tts_data.get("timeline"):
                    timeline_cands.append(Path(tts_data["timeline"]))
            except (OSError, ValueError):
                pass
        for cand in timeline_cands:
            if cand.exists():
                return cls.from_timeline(cand, lines=lines, by_old=by_old, words_path=words_path, lesson=name)

        # 3. <name>.project.json
        proj = d / f"{name}.project.json"
        if proj.exists():
            return cls.from_project(proj, lines=lines, by_old=by_old, words_path=words_path)

        # 4. Pre-TTS script fallback
        return cls.from_script_fallback(lines or [], by_old=by_old, lesson=name)


def build_audio_manifest_from_timeline(
    timeline_path: str | Path,
    script_lines: list[dict[str, Any]] | None,
    name: str,
    *,
    words_path: str | Path | None = None,
    out_path: str | Path | None = None,
) -> AudioManifest:
    """Create (and optionally write) `<name>.audio_manifest.json` from AivisSpeech `timeline.json`."""
    manifest = AudioManifest.from_timeline(
        timeline_path,
        lines=script_lines,
        words_path=words_path,
        lesson=name,
    )
    if out_path is not None:
        manifest.save(out_path)
    return manifest


def parse_script_lines_for_manifest(script_path: str | Path) -> list[dict[str, str]]:
    """Parse `[role] text // vi` lines from a translated script file for manifest enrichment."""
    out: list[dict[str, str]] = []
    if not os.path.exists(script_path):
        return out
    with open(script_path, encoding="utf-8-sig") as f:
        for raw in f:
            line = raw.strip()
            if not line or line.startswith("#") or line.startswith("[pause") or line.startswith("[sfx") or line.startswith("[bgm"):
                continue
            m = re.match(r"^\[?(\d+)\]?[\s　]+(.*)$", line)
            if not m:
                continue
            role, body = m.group(1), m.group(2)
            if " // " in body:
                text, vi = body.split(" // ", 1)
            else:
                text, vi = body, ""
            out.append({"role": role, "text": text.strip(), "vi": vi.strip()})
    return out
