"""Auto-Enrichment layer for `scripts/vislib`.

Automatically attaches default overlays (`dust_particles`, `progress_pill`),
outfit-matched backgrounds (`bg_for_outfit`), and synchronized SFX cues
(`whoosh`, `pop`, `ting`, `chalk`) whenever the author did not specify them.
"""
from __future__ import annotations

import copy
from typing import Any

from .presets import bg_for_outfit

SFX_KINDS = (
    "whoosh", "pop", "ting", "click", "chalk",
    "camera_shutter", "sub_bass_drop", "ui_window_snap",
    "anime_speed_whoosh", "ethereal_swell", "impact_flash_hit",
)


def _round3(val: float) -> float:
    return round(float(val), 3)


def _line_offset_s(scene: dict[str, Any], line_idx: int, audio: Any | None = None) -> float:
    """Resolve the relative time (seconds from scene start) of `line_idx`."""
    anchor = scene.get("anchor")
    if isinstance(anchor, dict):
        beats = anchor.get("beats")
        if isinstance(beats, list) and 0 <= line_idx < len(beats):
            return _round3(float(beats[line_idx]))
    cue = scene.get("cue")
    if audio is not None and isinstance(cue, int):
        target_cue = cue + line_idx
        try:
            u0 = audio.utterance(cue)
            ut = audio.utterance(target_cue)
            return _round3(max(0.0, ut.start_s - u0.start_s))
        except Exception:  # noqa: BLE001
            pass
    return _round3(line_idx * 2.5)


def _append_sfx(
    sfx_list: list[dict[str, Any]],
    *,
    kind: str,
    at_s: float,
    utterance_id: str | None = None,
    duration_s: float | None = None,
    at_reveal: bool = False,
) -> None:
    if kind not in SFX_KINDS:
        return
    at_s = _round3(max(0.0, at_s))
    # Avoid duplicating the same SFX kind within 0.25s
    for existing in sfx_list:
        if existing.get("kind") == kind:
            if at_reveal and existing.get("at_reveal"):
                return
            if abs(float(existing.get("at_s", -99.0)) - at_s) < 0.25:
                return
    entry: dict[str, Any] = {"kind": kind, "at_s": at_s, "source": "auto_enrich"}
    if utterance_id:
        entry["utterance_id"] = utterance_id
    if duration_s is not None:
        entry["duration_s"] = _round3(duration_s)
    if at_reveal:
        entry["at_reveal"] = True
    sfx_list.append(entry)


def _utterance_for_line(scene: dict[str, Any], line_idx: int, audio: Any | None) -> str | None:
    cue = scene.get("cue")
    if audio is not None and isinstance(cue, int):
        try:
            return audio.utterance(cue + line_idx).id
        except Exception:  # noqa: BLE001
            return None
    return None


def enrich_scene(
    scene: dict[str, Any],
    *,
    index: int = 0,
    outfit: str = "izumi_teacher",
    audio: Any | None = None,
) -> dict[str, Any]:
    """Return an enriched copy of `scene` with default SFX, overlays, and outfit-synced BG."""
    sc = copy.deepcopy(scene)
    template = sc.get("template")
    board = sc.get("board") if isinstance(sc.get("board"), dict) else None
    sfx_list: list[dict[str, Any]] = list(sc.get("sfx") or [])

    # 1. Auto-sync background & character sprite with outfit when omitted
    if not sc.get("background"):
        sc["background"] = bg_for_outfit(outfit)
    if template != "vn" and template != "title" and not sc.get("hide_sprite") and not sc.get("sprite"):
        from .presets import resolve_sprite

        sc["sprite"] = resolve_sprite(outfit, "explaining.png")

    # 2. Scene transition whoosh for scenes after the first
    if index > 0:
        _append_sfx(
            sfx_list,
            kind="whoosh",
            at_s=0.0,
            utterance_id=_utterance_for_line(sc, 0, audio),
        )

    # 3. Chalkboard & ink -> dust_particles overlay + chalk.wav SFX
    has_chalkboard = bool(board and board.get("style") == "chalkboard")
    raw_ink = sc.get("ink")
    ink_list = raw_ink if isinstance(raw_ink, list) else ([raw_ink] if isinstance(raw_ink, dict) else [])
    if has_chalkboard or ink_list:
        sc.setdefault("overlay", {"kind": "dust_particles", "opacity": 0.35})
        if ink_list:
            for ik in ink_list:
                if not isinstance(ik, dict):
                    continue
                if ik.get("type") in ("write", "kanji"):
                    ik.setdefault("sound", True)
                    ik_cue = float(ik.get("cue", 0.0))
                    ik_dur = float(ik.get("duration", 1.6))
                    ref = ik.get("anchor_ref") if isinstance(ik.get("anchor_ref"), dict) else {}
                    _append_sfx(
                        sfx_list,
                        kind="chalk",
                        at_s=ik_cue,
                        duration_s=ik_dur,
                        utterance_id=ref.get("utterance_id"),
                    )
        elif has_chalkboard:
            _append_sfx(
                sfx_list,
                kind="chalk",
                at_s=0.25,
                duration_s=1.4,
                utterance_id=_utterance_for_line(sc, 0, audio),
            )

    # 4. Cards / Drills / Practice -> progress_pill overlay + pop/ting SFX
    if board and board.get("style") == "cards" and isinstance(board.get("rows"), list):
        rows = board["rows"]
        sc.setdefault("overlay", {"kind": "progress_pill", "total": len(rows)})
        for i, r in enumerate(rows):
            at_line = r.get("atLine")
            if isinstance(at_line, int):
                at_s = _line_offset_s(sc, at_line, audio) + 0.05
                uid = _utterance_for_line(sc, at_line, audio)
            else:
                at_s = 0.35 + i * 0.45
                uid = _utterance_for_line(sc, 0, audio)
            _append_sfx(sfx_list, kind="pop", at_s=at_s, utterance_id=uid)

    if board and isinstance(board.get("drills"), list) and board["drills"]:
        drills = board["drills"]
        sc.setdefault("overlay", {"kind": "progress_pill", "total": len(drills)})
        for i, d in enumerate(drills):
            at_line = d.get("atLine")
            if isinstance(at_line, int):
                _append_sfx(
                    sfx_list,
                    kind="pop",
                    at_s=_line_offset_s(sc, at_line, audio) + 0.05,
                    utterance_id=_utterance_for_line(sc, at_line, audio),
                )
            if d.get("mode") == "quiz" or d.get("answerLine") is not None:
                ans_line = d.get("answerLine")
                if not isinstance(ans_line, int) and isinstance(at_line, int):
                    ans_line = at_line + 1
                if isinstance(ans_line, int):
                    _append_sfx(
                        sfx_list,
                        kind="ting",
                        at_s=_line_offset_s(sc, ans_line, audio) + 0.05,
                        utterance_id=_utterance_for_line(sc, ans_line, audio),
                    )
            elif not isinstance(at_line, int):
                _append_sfx(sfx_list, kind="pop", at_s=0.35 + i * 0.45)

    if template == "practice":
        opts = sc.get("options") or []
        sc.setdefault("overlay", {"kind": "progress_pill", "total": len(opts)})
        _append_sfx(sfx_list, kind="pop", at_s=0.35, utterance_id=_utterance_for_line(sc, 0, audio))
        anchor = sc.get("anchor")
        dur = float(anchor.get("duration_s", 0.0)) if isinstance(anchor, dict) else 0.0
        think = float(sc.get("think", 5))
        delay = float(sc.get("delay", 0))
        if dur > 0.5:
            reveal_at = max(0.5, dur - max(1.5, dur - (delay + think)))
            # Match practiceTiming heuristic conservatively when duration is known
            reveal_at = min(dur - 0.5, delay + 0.35 + 0.45 * len(opts) + think)
            _append_sfx(sfx_list, kind="ting", at_s=max(0.5, reveal_at), at_reveal=True)
        else:
            _append_sfx(sfx_list, kind="ting", at_s=delay + think + 1.0, at_reveal=True)

    # 5. Accents, triggers (line_cut / red_circle), ring, email callout
    if sc.get("accent"):
        _append_sfx(sfx_list, kind="pop", at_s=float(sc.get("accent_at", 0.8)))

    if isinstance(sc.get("ring"), dict):
        _append_sfx(sfx_list, kind="ting", at_s=float(sc["ring"].get("at", 1.0)))

    if template == "email" and sc.get("callout"):
        _append_sfx(sfx_list, kind="pop", at_s=0.35)

    anchor = sc.get("anchor")
    if isinstance(anchor, dict) and isinstance(anchor.get("triggers"), dict):
        triggers = anchor["triggers"]
        lc = triggers.get("line_cut")
        if isinstance(lc, dict) and "at_s" in lc:
            _append_sfx(sfx_list, kind="pop", at_s=float(lc["at_s"]), utterance_id=lc.get("utterance_id"))
        rc = triggers.get("red_circle")
        if isinstance(rc, dict) and "at_s" in rc:
            _append_sfx(sfx_list, kind="ting", at_s=float(rc["at_s"]), utterance_id=rc.get("utterance_id"))

    # 6. Subtle reveal pop for standalone visual boards (compare, grammar, title, chart)
    if template in ("compare", "grammar", "title", "chart", "examples") and not any(
        e.get("kind") in ("pop", "ting") for e in sfx_list
    ):
        _append_sfx(sfx_list, kind="pop", at_s=0.35, utterance_id=_utterance_for_line(sc, 0, audio))

    if sfx_list:
        sfx_list.sort(key=lambda e: (float(e.get("at_s", 0.0)), str(e.get("kind", ""))))
        sc["sfx"] = sfx_list
    return sc


def enrich_scenes(
    scenes: list[dict[str, Any]],
    *,
    outfit: str = "izumi_teacher",
    audio: Any | None = None,
) -> list[dict[str, Any]]:
    """Apply Auto-Enrichment across a list of scenes."""
    return [
        enrich_scene(sc, index=i, outfit=outfit, audio=audio)
        for i, sc in enumerate(scenes)
    ]
