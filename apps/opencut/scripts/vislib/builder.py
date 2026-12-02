"""Lesson builder for mapping original script cues, splits, Audio-First Time-Lock,
Auto-Enrichment, Dual-Aspect LayoutSolver, boards, intro/outro, and Shorts."""
from __future__ import annotations

import copy
import json
import os
import re
import sys

from .enrichment import enrich_scenes
from .guardrails import check_script_lines, validate_visuals
from .layout_solver import LayoutSolver
from .presets import (
    BG,
    CAST,
    DEFAULT_INTRO_BG,
    DEFAULT_OUTRO_BG,
    SPEAKER_IZUMI,
    WHO,
    bg_for_outfit,
    cast,
    izumi_prefix,
    resolve_sprite,
)
from .profiles import get_project_lane, load_project_yaml, load_style_recipe
from .timelock import AudioManifest, TimeAnchor, TimePoint


class Lesson:
    def __init__(self, file, outfit="izumi_teacher", warn_script=False, audio_manifest=None):
        self.dir = os.path.dirname(os.path.abspath(file))
        self.name = os.path.basename(self.dir)
        self.outfit = outfit
        self.izumi = izumi_prefix(outfit)
        self.default_bg = bg_for_outfit(outfit)
        self._audio_manifest_arg = audio_manifest
        self._audio: AudioManifest | None = None
        self._profile_loaded = False
        self._profile: dict | None = None
        src = os.path.join(self.dir, f"{self.name}.script.vi.txt")
        sp = os.path.join(self.dir, "splits.json")
        if os.path.exists(sp):
            with open(sp, encoding="utf-8") as f:
                splits = set(json.load(f))
        else:
            splits = set()
        self.lines, self.by_old, old = [], {}, 0
        if os.path.exists(src):
            with open(src, encoding="utf-8") as f:
                for l in f:
                    m = re.match(r"^\[([0-9])\] (.*?) // (.*)$", l.rstrip("\n"))
                    if m:
                        self.lines.append({"who": WHO[m.group(1)], "role": m.group(1), "text": m.group(2), "vi": m.group(3)})
                        self.by_old.setdefault(old, []).append(len(self.lines) - 1)
                        if not (old in splits and len(self.by_old[old]) < 2):
                            old += 1
        if warn_script and self.lines:
            self.check_script(print_warnings=True)

    @property
    def profile(self) -> dict | None:
        """Lazy-loaded `project.yaml` profile for this lesson (None if absent)."""
        if not self._profile_loaded:
            self._profile_loaded = True
            self._profile = load_project_yaml(os.path.join(self.dir, "project.yaml"))
        return self._profile

    @property
    def lane(self) -> str:
        """Operating lane ('creative' by default; 'factory' only if explicitly set)."""
        return get_project_lane(self.profile)

    @property
    def style_recipe(self) -> dict | None:
        """Lazy-loaded `style_recipes/<name>.yaml` referenced by `project.yaml`."""
        prof = self.profile
        if not prof or not prof.get("style_recipe"):
            return None
        return load_style_recipe(prof["style_recipe"])

    @property
    def audio(self) -> AudioManifest:
        """Lazy-loaded AivisSpeech AudioManifest for Audio-First Time-Lock."""
        if self._audio is None:
            if isinstance(self._audio_manifest_arg, AudioManifest):
                self._audio = self._audio_manifest_arg
            elif self._audio_manifest_arg:
                path = str(self._audio_manifest_arg)
                if path.endswith(".timeline.json"):
                    self._audio = AudioManifest.from_timeline(path, lines=self.lines, by_old=self.by_old, lesson=self.name)
                elif path.endswith(".project.json"):
                    self._audio = AudioManifest.from_project(path, lines=self.lines, by_old=self.by_old)
                else:
                    self._audio = AudioManifest.from_audio_manifest(path, by_old=self.by_old)
            else:
                self._audio = AudioManifest.from_lesson_dir(
                    self.dir, self.name, lines=self.lines, by_old=self.by_old
                )
        return self._audio

    def check_script(self, print_warnings=True):
        """Warn early if any line in `<name>.script.vi.txt` exceeds VN dialogue box length limits."""
        issues = check_script_lines(self.lines)
        if print_warnings:
            for _, _, _, _, msg in issues:
                print(f"[vislib script warn] {msg}", file=sys.stderr)
        return issues

    def N(self, c):
        return self.by_old[c][0]

    def E(self, c):
        return self.by_old[c][-1]

    def _line_index(self, cue, o):
        """Index into the scene's lines of the first new line of original cue o."""
        return sum(len(self.by_old[k]) for k in range(cue, o))

    def _resolve_anchor_and_cues(self, cue, until, anchor, trigger_line_cut=None, trigger_red_circle=None):
        """Resolve `(start_new_cue, end_new_cue, resolved_anchor_or_None)` for legacy or anchored calls."""
        resolved_anchor: TimeAnchor | None = None
        if anchor is not None:
            if isinstance(anchor, TimeAnchor):
                resolved_anchor = anchor
            elif isinstance(anchor, tuple) and len(anchor) == 2:
                resolved_anchor = self.audio.span(anchor[0], anchor[1])
            else:
                resolved_anchor = self.audio.span(anchor)
            start_new, end_new = resolved_anchor.cue, resolved_anchor.until_cue
        else:
            if cue is None:
                raise ValueError("Provide either (cue, until) or anchor=L.audio.span(...)")
            if isinstance(cue, str):
                resolved_anchor = self.audio.span(cue, until)
                start_new, end_new = resolved_anchor.cue, resolved_anchor.until_cue
            else:
                end_orig = cue if until is None else until
                start_new, end_new = self.N(cue), self.E(end_orig)
                if len(self.audio) > end_new:
                    try:
                        resolved_anchor = self.audio.span(cue, end_orig)
                    except Exception:  # noqa: BLE001
                        resolved_anchor = None

        if resolved_anchor is not None:
            if trigger_line_cut is not None:
                pt = trigger_line_cut if isinstance(trigger_line_cut, TimePoint) else self.audio.at(trigger_line_cut)
                resolved_anchor = resolved_anchor.with_trigger("line_cut", pt)
            if trigger_red_circle is not None:
                pt = trigger_red_circle if isinstance(trigger_red_circle, TimePoint) else self.audio.at(trigger_red_circle)
                resolved_anchor = resolved_anchor.with_trigger("red_circle", pt)
        return start_new, end_new, resolved_anchor

    def _resolve_at_line(self, at_val, scene_start_new_cue, orig_start_cue=None):
        """Resolve `at` (original cue int, utterance_id str, or TimePoint) into 0-based `atLine`."""
        if isinstance(at_val, TimePoint):
            return max(0, at_val.cue - scene_start_new_cue)
        if isinstance(at_val, str):
            u = self.audio.utterance(at_val)
            return max(0, u.cue - scene_start_new_cue)
        if isinstance(at_val, int) and not isinstance(at_val, bool):
            if orig_start_cue is not None and at_val in self.by_old:
                return self._line_index(orig_start_cue, at_val)
            return max(0, at_val - scene_start_new_cue)
        return 0

    def _resolve_ink_times(self, ink, resolved_anchor: TimeAnchor | None):
        """Resolve `anchor_ref` on chalk/ink items into relative `cue` seconds."""
        if ink is None:
            return None
        is_list = isinstance(ink, list)
        items = copy.deepcopy(ink if is_list else [ink])
        scene_start_s = resolved_anchor.start_s if resolved_anchor is not None else 0.0
        for ik in items:
            if not isinstance(ik, dict):
                continue
            ref = ik.get("anchor_ref")
            if not isinstance(ref, dict):
                continue
            if "abs_s" in ref:
                abs_s = float(ref["abs_s"])
            elif "utterance_id" in ref:
                pt = self.audio.at(ref["utterance_id"], float(ref.get("offset_s", 0.0)))
                abs_s = pt.abs_s
                ref["abs_s"] = abs_s
                ref["cue"] = pt.cue
            else:
                continue
            ik["cue"] = round(max(0.0, abs_s - scene_start_s), 3)
        return items if is_list else items[0]

    def vn(self, cue=None, until=None, bg=None, sprite="explaining.png", board=None, danmaku=None, ink=None,
           camera=None, bubbles=None, choice=None, accent=None, accent_at=None, accent_duration=None, accent_pos=None,
           overlay=None, sfx=None, hide_sprite=False, *,
           anchor=None, trigger_line_cut=None, trigger_red_circle=None):
        """Build a VN scene across original cues `[cue..until]` or `anchor=L.audio.span(...)`.
        danmaku: {original_cue_or_uid: (word, meaning) | [(word, meaning), ...]}
        bubbles: {original_cue_or_uid: (word, meaning) | {"word": ..., "meaning": ...}}
        ink: list of ink dicts from chalk(...)
        hide_sprite: when True (or `sprite=None`), omits chibi sprites for full-frame 2.5D/3D scenes.
        """
        start_new, end_new, resolved_anchor = self._resolve_anchor_and_cues(
            cue, until, anchor, trigger_line_cut=trigger_line_cut, trigger_red_circle=trigger_red_circle
        )
        orig_start_cue = cue if (anchor is None and isinstance(cue, int)) else None
        bg = bg or self.default_bg
        hide = bool(hide_sprite) or sprite is None
        izumi_sprite = None if hide else resolve_sprite(self.outfit, sprite)

        # Normalize danmaku & bubbles maps to new cue indices so both int orig cues and utterance IDs work
        dm_by_new = {}
        if danmaku:
            for k, v in danmaku.items():
                target_new = self.audio.utterance(k).cue if isinstance(k, str) else (self.N(k) if k in self.by_old else k)
                dm_by_new[target_new] = v
        bub_by_new = {}
        if bubbles:
            for k, v in bubbles.items():
                target_new = self.audio.utterance(k).cue if isinstance(k, str) else (self.N(k) if k in self.by_old else k)
                bub_by_new[target_new] = v

        ls = []
        for i in range(start_new, end_new + 1):
            raw_ln = self.lines[i]
            d = {"who": raw_ln["who"], "text": raw_ln["text"], "vi": raw_ln["vi"]}
            if not hide:
                if d["who"] in CAST:
                    d["sprite"] = cast(d["who"], d["text"])
                else:
                    d["sprite"] = izumi_sprite
            if i in dm_by_new:
                items = dm_by_new[i] if isinstance(dm_by_new[i], list) else [dm_by_new[i]]
                d["danmaku"] = [{"word": w, "meaning": m, "lane": j % 2} for j, (w, m) in enumerate(items)]
            if i in bub_by_new:
                b = bub_by_new[i]
                d["bubble"] = b if isinstance(b, dict) else {"word": b[0], "meaning": b[1]}
            ls.append(d)

        s = {
            "template": "vn",
            "cue": start_new,
            "until_cue": end_new,
            "background": bg,
            "lines": ls,
        }
        if hide:
            s["hide_sprite"] = True
        else:
            s["sprite"] = izumi_sprite
        if resolved_anchor is not None and (anchor is not None or trigger_line_cut is not None or trigger_red_circle is not None):
            s["anchor"] = resolved_anchor.to_dict()

        if board:
            b_copy = copy.deepcopy(board)
            for key in ("rows", "kaiwa", "drills", "photos"):
                for r in b_copy.get(key, []):
                    if "at" in r:
                        r["atLine"] = self._resolve_at_line(r.pop("at"), start_new, orig_start_cue)
                    if "answerAt" in r:
                        r["answerLine"] = self._resolve_at_line(r.pop("answerAt"), start_new, orig_start_cue)
            doc_obj = b_copy.get("document")
            if doc_obj:
                for m in doc_obj["marks"]:
                    if "at" in m:
                        m["atLine"] = self._resolve_at_line(m.pop("at"), start_new, orig_start_cue)
            s["board"] = b_copy

        if ink:
            s["ink"] = self._resolve_ink_times(ink, resolved_anchor)
        if camera:
            s["camera"] = camera
        if choice:
            s["choice"] = choice
        if accent:
            s["accent"] = accent
        if overlay:
            s["overlay"] = copy.deepcopy(overlay)
        if sfx:
            s["sfx"] = copy.deepcopy(sfx)
        if accent_at is not None:
            if isinstance(accent_at, TimePoint):
                base_s = resolved_anchor.start_s if resolved_anchor is not None else 0.0
                s["accent_at"] = accent_at.relative_to(base_s)
            elif isinstance(accent_at, str):
                base_s = resolved_anchor.start_s if resolved_anchor is not None else 0.0
                s["accent_at"] = self.audio.at(accent_at).relative_to(base_s)
            else:
                s["accent_at"] = accent_at
        if accent_duration is not None:
            s["accent_duration"] = float(accent_duration)
        if accent_pos is not None:
            s["accent_pos"] = copy.deepcopy(accent_pos)
        return s

    def practice(self, cue=None, until=None, question="", options=None, answer=0, explain="",
                 delay=1, title="Trắc nghiệm", think=5, *, anchor=None):
        start_new, end_new, resolved_anchor = self._resolve_anchor_and_cues(cue, until, anchor)
        s = {
            "template": "practice",
            "cue": start_new,
            "until_cue": end_new,
            "title": title,
            "question": question,
            "options": options or [],
            "answer": answer,
            "think": think,
            "delay": delay,
            "explain": explain,
        }
        if resolved_anchor is not None and anchor is not None:
            s["anchor"] = resolved_anchor.to_dict()
        return s

    def dialogue(self, cue=None, until=None, background=None, title=None, layout="bubbles", hide_sprite=False, *, anchor=None):
        """Build a dialogue scene across original cues `[cue..until]` or `anchor`."""
        start_new, end_new, resolved_anchor = self._resolve_anchor_and_cues(cue, until, anchor)
        ls = []
        for i in range(start_new, end_new + 1):
            raw_ln = self.lines[i]
            ls.append({"who": raw_ln["who"], "text": raw_ln["text"], "vi": raw_ln["vi"], "cue": i})
        s = {"template": "dialogue", "cue": start_new, "until_cue": end_new, "lines": ls, "layout": layout}
        if background:
            s["background"] = background
        if title:
            s["title"] = title
        if hide_sprite:
            s["hide_sprite"] = True
        if resolved_anchor is not None and anchor is not None:
            s["anchor"] = resolved_anchor.to_dict()
        return s

    def conv(self, d, cue=None, until=None, *, anchor=None, trigger_line_cut=None, trigger_red_circle=None, ink=None, overlay=None, sfx=None,
             accent=None, accent_at=None, accent_duration=None, accent_pos=None, hide_sprite=False):
        """Attach `cue`/`until_cue` (and optional `anchor`) to a standalone scene dict."""
        start_new, end_new, resolved_anchor = self._resolve_anchor_and_cues(
            cue, until, anchor, trigger_line_cut=trigger_line_cut, trigger_red_circle=trigger_red_circle
        )
        d["cue"], d["until_cue"] = start_new, end_new
        if hide_sprite:
            d["hide_sprite"] = True
            d.pop("sprite", None)
            d.pop("lineSprites", None)
        if (
            not d.get("hide_sprite")
            and d.get("template") != "dialogue"
            and "lineSprites" not in d
            and self.lines
            and 0 <= start_new <= end_new < len(self.lines)
            and any(self.lines[i]["who"] in CAST for i in range(start_new, end_new + 1))
        ):
            base_sp = d.get("sprite") or resolve_sprite(self.outfit, "explaining.png")
            d["lineSprites"] = [
                cast(self.lines[i]["who"], self.lines[i]["text"]) if self.lines[i]["who"] in CAST else base_sp
                for i in range(start_new, end_new + 1)
            ]
        if resolved_anchor is not None and (anchor is not None or trigger_line_cut is not None or trigger_red_circle is not None):
            d["anchor"] = resolved_anchor.to_dict()
        if ink is not None:
            d["ink"] = self._resolve_ink_times(ink, resolved_anchor)
        if overlay is not None:
            d["overlay"] = copy.deepcopy(overlay)
        if sfx is not None:
            d["sfx"] = copy.deepcopy(sfx)
        if accent is not None:
            d["accent"] = accent
        if accent_at is not None:
            if isinstance(accent_at, str):
                accent_at = self.audio.at(accent_at)
            if isinstance(accent_at, TimePoint):
                accent_at = accent_at.relative_to(resolved_anchor.start_s if resolved_anchor is not None else 0.0)
            d["accent_at"] = accent_at
        if accent_duration is not None:
            d["accent_duration"] = float(accent_duration)
        if accent_pos is not None:
            d["accent_pos"] = copy.deepcopy(accent_pos)
        return d

    def custom_scene(
        self,
        id: str,
        component: str,
        span,
        props: dict | None = None,
        caption_safe: bool = True,
        allow_static: bool = False,
        background: str | None = None,
        overlay=None,
        accent: str | None = None,
        notes: str | None = None,
    ):
        """Build a `custom_scene` referencing `lessons/<ten>/custom_scenes/<component>.tsx`."""
        if self.lane == "factory":
            raise ValueError("custom_scene() is forbidden when project.yaml sets lane: factory")
        if not isinstance(component, str) or not re.match(r"^[A-Z][A-Za-z0-9]*$", component):
            raise ValueError(f"custom_scene component must be PascalCase identifier (got {component!r})")
        custom_dir = os.path.join(self.dir, "custom_scenes")
        expected_file = f"{component}.tsx"
        if not os.path.isdir(custom_dir) or expected_file not in os.listdir(custom_dir):
            raise FileNotFoundError(
                f"Missing custom scene component (exact case required): {os.path.join(custom_dir, expected_file)}"
            )
        if span is None or isinstance(span, (float, bool, dict)):
            raise ValueError("custom_scene() requires span from L.audio.span/word or cue (hardcoded seconds forbidden)")
        if isinstance(span, tuple):
            if len(span) != 2 or any(isinstance(x, (float, bool)) for x in span):
                raise ValueError("custom_scene() tuple span must be (start_cue_or_utt, end_cue_or_utt)")
            start_new, end_new, resolved_anchor = self._resolve_anchor_and_cues(span[0], span[1], None)
        elif isinstance(span, TimeAnchor):
            start_new, end_new, resolved_anchor = self._resolve_anchor_and_cues(None, None, span)
        elif isinstance(span, TimePoint):
            start_new, end_new, resolved_anchor = span.cue, span.cue, TimeAnchor(
                start_s=span.t_s, end_s=span.t_s, cue=span.cue, until_cue=span.cue,
                utterances=[span.utterance_id] if span.utterance_id else [],
            )
        elif isinstance(span, (str, int)):
            start_new, end_new, resolved_anchor = self._resolve_anchor_and_cues(span, None, None)
        else:
            raise ValueError(f"Unsupported span type for custom_scene(): {type(span).__name__}")

        scene = {
            "template": "custom_scene",
            "kind": "custom_scene",
            "id": str(id),
            "lesson_id": self.name,
            "cue": start_new,
            "until_cue": end_new,
            "custom_component": component,
            "custom_props": copy.deepcopy(props) if props else {},
            "caption_safe": bool(caption_safe),
            "allow_static": bool(allow_static),
            "background": background or self.default_bg,
        }
        if resolved_anchor is not None:
            scene["anchor"] = resolved_anchor.to_dict()
        if overlay is not None:
            scene["overlay"] = copy.deepcopy(overlay)
        if accent is not None:
            scene["accent"] = accent
        if notes is not None:
            scene["notes"] = notes
        return scene

    def intro(self, title, subtitle, text, translation, sprite="wave.png",
              video_bg=DEFAULT_INTRO_BG, speaker=SPEAKER_IZUMI, save=False):
        """Build (and optionally write) <name>.intro.json keeping the lesson's outfit."""
        data = {
            "scene_type": "intro",
            "avatar": "izumi-vn",
            "sprite": resolve_sprite(self.outfit, sprite),
            "video_bg": video_bg,
            "subtitle": subtitle,
            "title": title,
            "text": text,
            "translation": translation,
            "speaker": speaker,
        }
        if save:
            out = os.path.join(self.dir, f"{self.name}.intro.json")
            with open(out, "w", encoding="utf-8") as f:
                json.dump(data, f, ensure_ascii=False, indent=2)
        return data

    def outro(self, title, subtitle, text, translation, sprite="cheer.png",
              video_bg=DEFAULT_OUTRO_BG, speaker=SPEAKER_IZUMI, save=False):
        """Build (and optionally write) <name>.outro.json keeping the lesson's outfit."""
        data = {
            "scene_type": "outro",
            "avatar": "izumi-vn",
            "sprite": resolve_sprite(self.outfit, sprite),
            "video_bg": video_bg,
            "subtitle": subtitle,
            "title": title,
            "text": text,
            "translation": translation,
            "speaker": speaker,
        }
        if save:
            out = os.path.join(self.dir, f"{self.name}.outro.json")
            with open(out, "w", encoding="utf-8") as f:
                json.dump(data, f, ensure_ascii=False, indent=2)
        return data

    def check(self, scenes, strict=False, check_assets=True):
        """Run Python-side Content Guardrail checks on scenes."""
        data = {"scenes": scenes}
        cue_count = len(self.lines) if self.lines else None
        errors, warnings = validate_visuals(data, cue_count=cue_count, check_assets=check_assets, lane=self.lane)
        for w in warnings:
            print(f"[vislib warn] {w}", file=sys.stderr)
        for e in errors:
            print(f"[vislib error] {e}", file=sys.stderr)
        if strict and errors:
            raise ValueError(f"vislib guardrail failed with {len(errors)} error(s): {errors[0]}")
        return errors, warnings

    def compile(self, scenes, *, aspect="16:9", auto_enrich=True):
        """Compile scenes through Auto-Enrichment + Dual-Aspect LayoutSolver."""
        audio_ref = self.audio if len(self.lines) > 0 else None
        work = enrich_scenes(scenes, outfit=self.outfit, audio=audio_ref) if auto_enrich else copy.deepcopy(scenes)
        for sc in work:
            raw_ink = sc.get("ink")
            if isinstance(raw_ink, dict):
                raw_ink.pop("anchor_ref", None)
            elif isinstance(raw_ink, list):
                for ik in raw_ink:
                    if isinstance(ik, dict):
                        ik.pop("anchor_ref", None)
        solved = LayoutSolver(aspect=aspect).solve_scenes(work)
        payload = {
            "schema_version": 2,
            "aspect": aspect,
            "scenes": solved,
        }
        if audio_ref is not None and audio_ref.source_path:
            payload["audio_manifest"] = os.path.basename(audio_ref.source_path)
        return payload

    def save(self, scenes, check=True, strict=False, *, auto_enrich=True, aspect="16:9", emit_short=False):
        if check:
            self.check(scenes, strict=strict)
        payload = self.compile(scenes, aspect=aspect, auto_enrich=auto_enrich)
        out = os.path.join(self.dir, f"{self.name}.visuals.json")
        with open(out, "w", encoding="utf-8") as f:
            json.dump(payload, f, ensure_ascii=False, indent=2)
        print(self.name, "cues", len(self.lines), "scenes", len(payload["scenes"]))

        want_short = emit_short or os.environ.get("OPENCUT_SHORT") == "1"
        if want_short:
            short_payload = self.compile(scenes, aspect="9:16", auto_enrich=auto_enrich)
            short_out = os.path.join(self.dir, f"{self.name}.visuals_9x16.json")
            with open(short_out, "w", encoding="utf-8") as f:
                json.dump(short_payload, f, ensure_ascii=False, indent=2)
            print(self.name, "9:16 scenes", len(short_payload["scenes"]), "->", short_out)
            return out, short_out
        return out


def short(L, start, grammar, examples, bg=BG.OFFICE, sprite="explaining.png", examples_title=None):
    """Write <name>.short.visuals.json for `lesson.ts short` (vertical Short, < 60 s)."""
    a, b = start
    if examples[0][2] < grammar["cue"]:
        # lesson.ts short sorts scenes by cue and needs grammar first, then examples.
        raise ValueError(f"short(): examples start at cue {examples[0][2]}, before the grammar cue {grammar['cue']}")
    if b >= grammar["cue"]:
        raise ValueError(f"short(): opening VN span ({a}..{b}) must end before grammar cue {grammar['cue']}")
    lines = []
    for o in range(a, b + 1):
        for i in L.by_old[o]:
            ln = L.lines[i]
            who = "いずみ先生{せんせい}" if ln["who"] == "いずみ先生" else ln["who"]
            entry = {"cue": i, "who": who, "text": ln["text"], "vi": ln["vi"]}
            if ln["who"] in CAST:
                entry["sprite"] = cast(ln["who"], ln["text"])
            lines.append(entry)
    g = {
        "template": "grammar",
        "cue": L.N(grammar["cue"]),
        "background": bg,
        "title": grammar["title"],
        "parts": [{"text": t, "label": l, "tone": tone} for t, l, tone in grammar["parts"]],
        "join": grammar.get("join", "+"),
    }
    if grammar.get("result"):
        g["result"] = {"text": grammar["result"][0], "label": grammar["result"][1]}
    if grammar.get("note"):
        g["note"] = grammar["note"]
    ex = {
        "template": "examples",
        "cue": L.N(examples[0][2]),
        "until_cue": L.E(examples[-1][2]),
        "title": examples_title or "Ví dụ",
        "items": [{"text": t, "translation": v, "cue": L.N(c)} for t, v, c in examples],
    }
    data = {
        "scenes": [g, ex],
        "vn": [{
            "position": "start",
            "cue": L.N(a),
            "until_cue": L.E(b),
            "background": bg,
            "sprite": resolve_sprite(L.outfit, sprite),
            "lines": lines,
        }],
    }
    out = os.path.join(L.dir, f"{L.name}.short.visuals.json")
    with open(out, "w", encoding="utf-8") as f:
        json.dump(data, f, ensure_ascii=False, indent=2)
    print(L.name, "short: --grammar", g["cue"])
    return g["cue"]
