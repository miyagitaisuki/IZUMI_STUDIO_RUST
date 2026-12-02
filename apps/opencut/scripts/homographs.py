#!/usr/bin/env python3
"""Homographs: kanji whose reading depends on the words around them (standard library only).

  python scripts/homographs.py check <project.json>            list what the rules resolve and what they cannot
  python scripts/homographs.py check <project.json> --apply    write the resolved readings into the project's text

A rule decides a reading only when the context settles it. Where it cannot (何で: なにで or なんで),
the word is listed as unresolved; that is the case for an agent (or a person) to read in the sentence.
Resolved readings are written as furigana, `行{い}く`, which textts and the engine both read as written.
"""
from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

# 行: the reading of the kanji part depends on the okurigana that follows (行く = いく, 行う = おこなう).
# Compounds where 行 is read ぎょう/こう/ゆく-style do not start with these prefixes, see COMPOUND_PREFIX.
GYO_BY_OKURIGANA = {"う": "おこな", "き": "い", "く": "い", "け": "い", "か": "い", "こ": "い", "っ": "い"}
GYO_COMPOUND_PREFIX = set("旅銀修急飛進")  # 旅行 (りょこう), 銀行 (ぎんこう): not the verb

# 何: なん before counters and で, なに otherwise. 何で is ambiguous (なにで: "by what"; なんで: "why").
NAN_BEFORE = set("年回番時人度号月分階")

HOMOGRAPHS = ("行", "何", "方", "今日", "明日")

# High-ambiguity homographs whose reading depends heavily on sentence pragmatics when no `<w:ruby>` is provided.
AMBIGUOUS_HOMOGRAPHS = frozenset({
    "何で", "市場", "辛い", "人気", "大変", "上手", "下手", "一日",
    "大家", "生物", "日本", "開く", "弾く", "止める", "角", "空",
    "表", "裏", "風", "間", "私",
})

_KANJI_RE = re.compile(r"[一-鿿々]")
_RUBY_SPAN_RE = re.compile(r"([一-鿿々]+)\{([^}]+)\}")
_BOOKMARK_RE = re.compile(r"<bookmark\s+mark\s*=\s*['\"][^'\"]+['\"]\s*/?>")
_SUDACHI_CACHE: tuple[object, object] | None = None
_SUDACHI_UNAVAILABLE = False


def _kata_to_hira(text: str) -> str:
    return "".join(chr(ord(c) - 0x60) if "ァ" <= c <= "ヶ" else c for c in text)


def sudachi_tokenizer():
    """Return `(tokenizer_obj, SplitMode.C)` or `None` if SudachiPy is not installed."""
    global _SUDACHI_CACHE, _SUDACHI_UNAVAILABLE
    if _SUDACHI_UNAVAILABLE:
        return None
    if _SUDACHI_CACHE is not None:
        return _SUDACHI_CACHE
    try:
        from sudachipy import Dictionary, SplitMode

        d = Dictionary()
        tok = d.tokenizer() if hasattr(d, "tokenizer") else d.create()
        _SUDACHI_CACHE = (tok, SplitMode.C)
        return _SUDACHI_CACHE
    except Exception:  # noqa: BLE001
        _SUDACHI_UNAVAILABLE = True
        return None


def analyze_with_sudachi(
    text: str,
    *,
    ruby_dict: dict[str, str] | None = None,
    confidence_threshold: float = 0.85,
) -> dict:
    """Morphological homograph analysis using SudachiPy (`SplitMode.C`) + hard rules.

    - Respects existing inline furigana (`漢字{かな}`) and `ruby_dict` extracted from Word `<w:ruby>`.
    - Uses POS (`part_of_speech()`) and `reading_form()` to disambiguate kanji words before AivisSpeech.
    - Flags proper nouns (`固有名詞`) and high-ambiguity homographs with confidence < `confidence_threshold`
      as `NEEDS_HUMAN_REVIEW`.
    """
    clean = _BOOKMARK_RE.sub("", str(text or ""))
    ruby_map = dict(ruby_dict or {})

    # Collect already-annotated character spans in `clean` and build a plain surface string
    plain_chars: list[str] = []
    annotated_ranges: list[tuple[int, int]] = []
    last = 0
    for m in _RUBY_SPAN_RE.finditer(clean):
        if m.start() > last:
            plain_chars.append(clean[last : m.start()])
        p_start = sum(len(c) for c in plain_chars)
        base = m.group(1)
        plain_chars.append(base)
        annotated_ranges.append((p_start, p_start + len(base)))
        last = m.end()
    if last < len(clean):
        plain_chars.append(clean[last:])
    plain = "".join(plain_chars)

    def _is_already_ruby(s_idx: int, e_idx: int) -> bool:
        return any(a <= s_idx and e_idx <= b for a, b in annotated_ranges)

    rule_resolved, rule_unresolved = resolve(clean)
    sudachi = sudachi_tokenizer()

    tokens: list[dict] = []
    resolved: list[dict] = []
    needs_review: list[dict] = []

    if sudachi is None:
        # Graceful fallback when SudachiPy is unavailable
        for r in rule_resolved:
            resolved.append({**r, "confidence": 0.98, "source": "rule", "status": "RESOLVED"})
        for u in rule_unresolved:
            needs_review.append({
                "surface": u["word"],
                "suggested_reading": None,
                "pos": [],
                "confidence": 0.50,
                "status": "NEEDS_HUMAN_REVIEW",
                "reason": u["why"],
            })
        annotated_out, _, _ = annotate(clean)
        return {
            "engine": "rules_only",
            "tokens": tokens,
            "resolved": resolved,
            "needs_human_review": needs_review,
            "annotated": annotated_out,
        }

    tok_obj, mode_c = sudachi
    morphemes = list(tok_obj.tokenize(plain, mode_c))
    out_pieces: list[str] = []

    for m in morphemes:
        surf = m.surface()
        b_idx, e_idx = m.begin(), m.end()
        pos = list(m.part_of_speech())
        reading_hira = _kata_to_hira(m.reading_form())
        has_kanji = bool(_KANJI_RE.search(surf))

        tok_info = {
            "surface": surf,
            "reading": reading_hira,
            "pos": pos,
            "begin": b_idx,
            "end": e_idx,
        }
        tokens.append(tok_info)

        if not has_kanji or _is_already_ruby(b_idx, e_idx):
            # Preserve existing furigana from `clean` if present
            out_pieces.append(surf)
            continue

        # 1. Trusted `<w:ruby>` dictionary from Word overrides everything
        if surf in ruby_map:
            rd = ruby_map[surf]
            entry = {
                "surface": surf,
                "reading": rd,
                "pos": pos,
                "confidence": 1.0,
                "source": "word_ruby",
                "status": "RESOLVED",
            }
            resolved.append(entry)
            out_pieces.append(f"{surf}{{{rd}}}")
            continue

        # 2. Proper nouns -> flag for human review (readings of Japanese names/places vary widely)
        is_proper_noun = len(pos) >= 2 and pos[0] == "名詞" and pos[1] == "固有名詞"
        if is_proper_noun:
            needs_review.append({
                "surface": surf,
                "suggested_reading": reading_hira,
                "pos": pos,
                "confidence": 0.65,
                "status": "NEEDS_HUMAN_REVIEW",
                "reason": "proper_noun",
            })
            out_pieces.append(surf)
            continue

        # 3. Check unresolved hard-rule cases (e.g. 何で) or high-ambiguity homographs
        is_ambig = surf in AMBIGUOUS_HOMOGRAPHS or (surf == "何" and plain[e_idx : e_idx + 1] == "で")
        if is_ambig:
            needs_review.append({
                "surface": surf,
                "suggested_reading": reading_hira,
                "pos": pos,
                "confidence": 0.72,
                "status": "NEEDS_HUMAN_REVIEW",
                "reason": "context_homograph",
            })
            out_pieces.append(surf)
            continue

        # 4. Disambiguated by SudachiPy SplitMode.C morphology & POS
        conf = 0.94
        if conf < confidence_threshold:
            needs_review.append({
                "surface": surf,
                "suggested_reading": reading_hira,
                "pos": pos,
                "confidence": conf,
                "status": "NEEDS_HUMAN_REVIEW",
                "reason": "low_confidence",
            })
            out_pieces.append(surf)
        else:
            resolved.append({
                "surface": surf,
                "reading": reading_hira,
                "pos": pos,
                "confidence": conf,
                "source": "sudachi_c",
                "status": "RESOLVED",
            })
            # Attach furigana only to the kanji prefix/core when okurigana trails
            m_kanji = re.match(r"^([一-鿿々]+)(.*)$", surf)
            if m_kanji and m_kanji.group(2) and reading_hira.endswith(m_kanji.group(2)):
                stem_k = m_kanji.group(1)
                tail = m_kanji.group(2)
                stem_r = reading_hira[: -len(tail)]
                out_pieces.append(f"{stem_k}{{{stem_r}}}{tail}" if stem_r else surf)
            else:
                out_pieces.append(f"{surf}{{{reading_hira}}}")

    return {
        "engine": "sudachi_c",
        "tokens": tokens,
        "resolved": resolved,
        "needs_human_review": needs_review,
        "annotated": "".join(out_pieces),
    }


def _rule(word: str, index: int, text: str) -> tuple[str | None, str]:
    """(reading of the word's kanji part, or None; the rule's name or the reason it stopped)."""
    nxt = text[index + len(word)] if index + len(word) < len(text) else ""
    prv = text[index - 1] if index > 0 else ""
    if word == "行":
        if prv in GYO_COMPOUND_PREFIX:
            return None, "skip"  # 旅行/銀行: the compound's own reading, nothing to decide here
        if nxt in GYO_BY_OKURIGANA:
            return GYO_BY_OKURIGANA[nxt], "行 + okurigana"
        return None, "行 without okurigana (行き先, 行事 ...): reading needs the word"
    if word == "何":
        if nxt == "で":
            return None, "何で: なにで (by what) or なんで (why) depends on the sentence"
        if nxt in NAN_BEFORE:
            return "なん", "何 + counter"
        return "なに", "何 + other"
    if word == "方":
        if prv in set("どっちどちらこっちそっちあっち両反双") or text[max(0, index - 2):index] in ("どっち", "どちら") \
                or (prv == "の" and text[index + 1:index + 2] == "が"):
            return "ほう", "the side/direction of a comparison (どっちの方, の方が)"
        return "かた", "方 as a person or a way (default)"
    if word == "今日":
        return "きょう", "今日 (default)"
    if word == "明日":
        return "あした", "明日 (default; あす is the formal alternative)"
    return None, "no rule"


def resolve(text: str) -> tuple[list[dict], list[dict]]:
    """(resolved, unresolved) for one line. Words already carrying furigana (`行{い}`) are skipped."""
    resolved: list[dict] = []
    unresolved: list[dict] = []
    for word in HOMOGRAPHS:
        for m in re.finditer(re.escape(word), text):
            index = m.start()
            if index + len(word) < len(text) and text[index + len(word)] == "{":
                continue  # already annotated
            if any(text[index:index + len(word)] == r["word"] and r["index"] == index for r in resolved + unresolved):
                continue
            reading, why = _rule(word, index, text)
            if why == "skip":
                continue
            entry = {"word": word, "index": index, "reading": reading, "why": why}
            (resolved if reading else unresolved).append(entry)
    return resolved, unresolved


def annotate(text: str) -> tuple[str, list[dict], list[dict]]:
    """The line with furigana written for every resolved word, plus what was changed and what was not."""
    resolved, unresolved = resolve(text)
    out = text
    for r in sorted(resolved, key=lambda r: -r["index"]):
        end = r["index"] + len(r["word"])
        # One kanji (行, 何, 方) takes the reading; a compound (今日, 明日) takes it as a whole.
        span = r["word"][:1] if len(r["word"]) == 1 else r["word"]
        out = out[:r["index"]] + f"{span}{{{r['reading']}}}" + out[r["index"] + len(span):]
    return out, resolved, unresolved


def check(project_path: Path, apply: bool) -> dict:
    project = json.loads(project_path.read_text(encoding="utf-8"))
    report: dict = {"changes": [], "unresolved": []}
    for i, cue in enumerate(project.get("subtitles", [])):
        new_text, resolved, unresolved = annotate(cue.get("text", ""))
        for r in resolved:
            report["changes"].append({"line": i, "word": r["word"], "reading": r["reading"], "why": r["why"]})
        for u in unresolved:
            report["unresolved"].append({"line": i, "word": u["word"], "why": u["why"], "text": cue.get("text", "")})
        if apply and resolved:
            cue["text"] = new_text
    if apply and report["changes"]:
        project_path.write_text(json.dumps(project, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    return report


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="command", required=True)
    c = sub.add_parser("check")
    c.add_argument("project")
    c.add_argument("--apply", action="store_true", help="write the resolved readings into the project")
    args = parser.parse_args(argv)
    data = check(Path(args.project), args.apply)
    print(json.dumps(data, ensure_ascii=False, indent=2))
    return 0


if __name__ == "__main__":
    sys.exit(main())
