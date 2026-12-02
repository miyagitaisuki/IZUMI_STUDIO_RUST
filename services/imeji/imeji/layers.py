"""Layered character rig, validator, and 0-VND lip-sync frame composer for Izumi."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

from PIL import Image, ImageDraw

from .config import BASE_DIR


def get_layers_dir(base_dir: Path = BASE_DIR) -> Path:
    return base_dir / "assets" / "characters" / "izumi" / "layers"


def load_slots(layers_dir: Path | None = None) -> dict[str, Any]:
    target = (layers_dir or get_layers_dir()) / "slots.json"
    if not target.exists():
        raise FileNotFoundError(f"slots.json not found at {target}")
    return json.loads(target.read_text(encoding="utf-8"))


def _slot_entries(slot_cfg: dict[str, Any], slot_name: str = "") -> dict[str, str]:
    if "states" in slot_cfg:
        return dict(slot_cfg["states"])
    if "visemes" in slot_cfg:
        return dict(slot_cfg["visemes"])
    if "variants" in slot_cfg:
        prefix = slot_name or "body"
        return {v: f"{prefix}/{v}.png" for v in slot_cfg["variants"] if v != "none"}
    return {}


def validate_layers(layers_dir: Path | None = None) -> dict[str, Any]:
    """Validate that all layer files referenced by slots.json exist and match expected dimensions."""
    root = layers_dir or get_layers_dir()
    slots_data = load_slots(root)
    slots = slots_data.get("slots", {})

    missing: list[str] = []
    size_mismatches: list[dict[str, Any]] = []
    valid_count = 0

    for slot_name, cfg in slots.items():
        expected_size = tuple(cfg["size"])
        entries = _slot_entries(cfg, slot_name)
        for state_name, rel_path in entries.items():
            full_path = root / rel_path
            if not full_path.exists():
                missing.append(f"{slot_name}.{state_name} ({rel_path})")
                continue
            with Image.open(full_path) as img:
                if img.size != expected_size:
                    size_mismatches.append(
                        {
                            "slot": f"{slot_name}.{state_name}",
                            "path": rel_path,
                            "got": list(img.size),
                            "expected": list(expected_size),
                        }
                    )
                else:
                    valid_count += 1

    return {
        "valid": len(missing) == 0 and len(size_mismatches) == 0,
        "valid_count": valid_count,
        "missing": missing,
        "size_mismatches": size_mismatches,
    }


def compose_izumi_frame(
    layers_dir: Path | None = None,
    *,
    body: str = "default",
    outfit: str | None = None,
    eyes: str = "open",
    eyebrows: str = "neutral",
    mouth: str = "closed",
) -> Image.Image:
    """Alpha-composite Izumi layers in slots.json layer_order at 0 VND."""
    root = layers_dir or get_layers_dir()
    slots_data = load_slots(root)
    canvas_w = int(slots_data["canvas"]["width"])
    canvas_h = int(slots_data["canvas"]["height"])
    layer_order = list(slots_data.get("layer_order", ["body", "outfit", "eyes", "eyebrows", "mouth"]))
    slots = slots_data["slots"]
    body_offsets = slots_data.get("body_offsets", {})
    raw_offset = body_offsets.get(body, [0, 0])
    face_dx, face_dy = int(raw_offset[0]), int(raw_offset[1])

    selected: dict[str, str | None] = {
        "body": body,
        "outfit": outfit,
        "eyes": eyes,
        "eyebrows": eyebrows,
        "mouth": mouth,
    }

    canvas = Image.new("RGBA", (canvas_w, canvas_h), (0, 0, 0, 0))
    for slot_name in layer_order:
        cfg = slots.get(slot_name)
        if cfg is None:
            continue
        choice = selected.get(slot_name)
        if slot_name == "outfit" and (choice is None or choice == "none"):
            continue
        entries = _slot_entries(cfg, slot_name)
        if not choice or choice not in entries:
            raise ValueError(f"Unknown state '{choice}' for slot '{slot_name}'. Valid: {sorted(entries)}")
        layer_path = root / entries[choice]
        if not layer_path.exists():
            raise FileNotFoundError(f"Layer image not found: {layer_path}")

        anchor_x, anchor_y = int(cfg["anchor"][0]), int(cfg["anchor"][1])
        if slot_name in {"eyes", "eyebrows", "mouth"}:
            anchor_x += face_dx
            anchor_y += face_dy
        exp_w, exp_h = int(cfg["size"][0]), int(cfg["size"][1])
        with Image.open(layer_path) as layer_img:
            rgba = layer_img.convert("RGBA")
            if rgba.size != (exp_w, exp_h):
                rgba = rgba.resize((exp_w, exp_h), Image.Resampling.LANCZOS)
            canvas.alpha_composite(rgba, dest=(anchor_x, anchor_y))

    return canvas


def extract_slot_crop(
    sprite_img: Image.Image,
    slot_name: str,
    layers_dir: Path | None = None,
) -> Image.Image:
    """Extract a slot-sized RGBA crop from a 1432x2000 Izumi sprite."""
    slots_data = load_slots(layers_dir)
    cfg = slots_data["slots"][slot_name]
    ax, ay = int(cfg["anchor"][0]), int(cfg["anchor"][1])
    w, h = int(cfg["size"][0]), int(cfg["size"][1])
    return sprite_img.convert("RGBA").crop((ax, ay, ax + w, ay + h))


def ensure_starter_layers(layers_dir: Path | None = None, *, overwrite: bool = False) -> dict[str, Any]:
    """Generate clean anime-style RGBA starter layers matching slots.json anchors/sizes (0 VND)."""
    root = layers_dir or get_layers_dir()
    slots_data = load_slots(root)
    slots = slots_data["slots"]
    created: list[str] = []

    def _save_if_needed(rel_path: str, img: Image.Image) -> None:
        out = root / rel_path
        if out.exists() and not overwrite:
            return
        out.parent.mkdir(parents=True, exist_ok=True)
        img.save(out, format="PNG")
        created.append(rel_path)

    # 1. Body base (1432x2000 blank-face silhouette guide ready for swap-in)
    bw, bh = slots["body"]["size"]
    for variant in slots["body"]["variants"]:
        body_img = Image.new("RGBA", (bw, bh), (0, 0, 0, 0))
        d = ImageDraw.Draw(body_img)
        # Soft anime head + shoulders guide (skin tone #FDE2D2, navy collar #2D3A6E)
        d.ellipse([486, 200, 946, 660], fill=(253, 226, 210, 255), outline=(90, 60, 60, 255), width=4)
        d.rounded_rectangle([460, 660, 972, 1980], radius=90, fill=(45, 58, 110, 255), outline=(30, 38, 75, 255), width=4)
        _save_if_needed(f"body/{variant}.png", body_img)

    # 2. Eyes (360x140)
    ew, eh = slots["eyes"]["size"]
    eye_ink = (42, 34, 62, 255)
    iris_col = (72, 118, 210, 255)
    for state, rel in slots["eyes"]["states"].items():
        img = Image.new("RGBA", (ew, eh), (0, 0, 0, 0))
        d = ImageDraw.Draw(img)
        for cx in (90, 270):
            if state == "open":
                d.ellipse([cx - 38, 25, cx + 38, 115], fill=(255, 255, 255, 255), outline=eye_ink, width=5)
                d.ellipse([cx - 22, 40, cx + 22, 102], fill=iris_col)
                d.ellipse([cx - 10, 56, cx + 10, 84], fill=eye_ink)
                d.ellipse([cx - 14, 44, cx - 2, 56], fill=(255, 255, 255, 255))
            elif state == "half":
                d.chord([cx - 38, 45, cx + 38, 115], start=0, end=180, fill=(255, 255, 255, 255), outline=eye_ink, width=5)
                d.ellipse([cx - 18, 56, cx + 18, 98], fill=iris_col)
                d.line([cx - 42, 72, cx + 42, 72], fill=eye_ink, width=7)
            elif state == "closed":
                d.arc([cx - 38, 50, cx + 38, 96], start=10, end=170, fill=eye_ink, width=7)
            elif state == "smile":
                d.arc([cx - 38, 45, cx + 38, 95], start=190, end=350, fill=eye_ink, width=7)
        _save_if_needed(rel, img)

    # 3. Eyebrows (360x80)
    ebw, ebh = slots["eyebrows"]["size"]
    for state, rel in slots["eyebrows"]["states"].items():
        img = Image.new("RGBA", (ebw, ebh), (0, 0, 0, 0))
        d = ImageDraw.Draw(img)
        for side, cx in ((-1, 90), (1, 270)):
            if state == "neutral":
                d.line([cx - 36, 44, cx + 36, 42], fill=eye_ink, width=6)
            elif state == "happy":
                d.arc([cx - 38, 24, cx + 38, 64], start=190, end=350, fill=eye_ink, width=6)
            elif state == "thinking":
                y1, y2 = (50, 32) if side < 0 else (36, 48)
                d.line([cx - 36, y1, cx + 36, y2], fill=eye_ink, width=6)
            elif state == "surprised":
                d.arc([cx - 36, 14, cx + 36, 52], start=190, end=350, fill=eye_ink, width=6)
        _save_if_needed(rel, img)

    # 4. Mouth visemes (160x90)
    mw, mh = slots["mouth"]["size"]
    mouth_ink = (145, 58, 72, 255)
    mouth_fill = (218, 96, 114, 255)
    for viseme, rel in slots["mouth"]["visemes"].items():
        img = Image.new("RGBA", (mw, mh), (0, 0, 0, 0))
        d = ImageDraw.Draw(img)
        cx, cy = mw // 2, mh // 2
        if viseme == "closed":
            d.arc([cx - 24, cy - 8, cx + 24, cy + 14], start=10, end=170, fill=mouth_ink, width=5)
        elif viseme == "a":
            d.ellipse([cx - 22, cy - 22, cx + 22, cy + 24], fill=mouth_fill, outline=mouth_ink, width=4)
        elif viseme == "i":
            d.rounded_rectangle([cx - 28, cy - 10, cx + 28, cy + 12], radius=8, fill=mouth_fill, outline=mouth_ink, width=4)
        elif viseme == "u":
            d.ellipse([cx - 12, cy - 12, cx + 12, cy + 14], fill=mouth_fill, outline=mouth_ink, width=4)
        elif viseme == "e":
            d.rounded_rectangle([cx - 24, cy - 14, cx + 24, cy + 16], radius=10, fill=mouth_fill, outline=mouth_ink, width=4)
        elif viseme == "o":
            d.ellipse([cx - 18, cy - 20, cx + 18, cy + 20], fill=mouth_fill, outline=mouth_ink, width=4)
        _save_if_needed(rel, img)

    return {"created": created, "validation": validate_layers(root)}
