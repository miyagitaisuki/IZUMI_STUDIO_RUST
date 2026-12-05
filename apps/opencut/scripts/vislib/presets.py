"""Reusable asset presets, outfits, sprite fallback resolver, and camera helpers for OpenCut lessons."""
import os
import re


# `IZUMI_VISLIB_PUBLIC_DIR` chỉ dùng để kiểm (golden ops cố định thư mục sprite); mặc định không đổi.
_PUBLIC_DIR = os.environ.get("IZUMI_VISLIB_PUBLIC_DIR") or os.path.abspath(
    os.path.join(os.path.dirname(__file__), "..", "..", "apps", "intro", "public")
)


class BG:
    # Office & business
    OFFICE = "scenes/background/modern_japanese_office_interior_b299132a.webp"
    OFFICE2 = "scenes/background/modern_japanese_office_interior___667ad3de.webp"
    SEMINAR = "scenes/background/japanese_corporate_seminar_class__b111b3da.webp"
    LOBBY = "scenes/background/japanese_corporate_reception_lob__15d3f439.webp"
    DESK = "scenes/background/japanese_office_desk_workstation_765512d1.webp"
    DESK2 = "scenes/background/japanese_office_desk_workstation_f19018e5.webp"
    MEETING = "scenes/background/modern_office_meeting_room_illus__26bbfe21.webp"
    MEETING2 = "scenes/background/modern_japanese_company_meeting___a688a78f.webp"
    LOUNGE = "scenes/background/modern_office_lounge_illustration_edc3d104.webp"
    WORKSPACE = "scenes/background/modern_workspace_illustration_4e302e95.webp"
    # School & daily life
    CLASS = "scenes/background/empty_classroom_with_sunlight_st__cea25e80.webp"
    LIBRARY = "scenes/background/school_library_illustration_3735c31f.webp"
    TRACK = "scenes/background/japanese_school_athletic_field_b__f5e7c7ce.webp"
    KITCHEN = "scenes/background/clean_pastel_anime_home_kitchen_071a3224.webp"
    BEDROOM = "scenes/background/cozy_japanese_bedroom_at_night_9a47bb12.webp"
    CAFE_BG = "scenes/background/cozy_japanese_cafe_interior_illu__40279dfc.webp"
    SHOPPING = "scenes/background/daytime_japanese_shopping_street__d8b2ad45.webp"
    CLINIC = "scenes/background/clinic_consultation_room_interior_9e2fb753.webp"
    SHRINE = "scenes/background/shrine_entrance_with_cherry_blos__ea2df22e.webp"
    RAINY = "scenes/background/rainy_japanese_street_illustration_45b6d544.webp"
    SNOWY = "scenes/background/snowy_japanese_neighborhood_stre__deda92c2.webp"
    BEACH = "scenes/background/sunny_japanese_summer_beach_illu__02fe9d65.webp"
    PARK = "scenes/background/bg_park_sunny.webp"
    STATION_BG = "scenes/background/japanese_train_station_platform___837bf4c0.webp"
    # B-roll & ambient loop video backgrounds
    CAFE = "video/broll/16x9/broll_cafe_study.mp4"
    STATION = "video/broll/16x9/broll_train_station_platform.mp4"
    SAKURA_WALK = "video/broll/16x9/broll_sakura_walk.mp4"
    CLINIC_WAIT = "video/broll/16x9/broll_clinic_waiting.mp4"
    TICKET_GATE = "video/broll/16x9/broll_ticket_gate.mp4"
    SUPERMARKET = "video/broll/16x9/broll_supermarket_checkout.mp4"
    OFFICE_TYPING = "video/broll/16x9/broll_office_typing.mp4"
    MATSURI_SUNSET = "video/broll/16x9/broll_matsuri_sunset.mp4"
    GRADIENT_SOFT = "video/loops/16x9/loop_gradient_soft.mp4"
    CLASSROOM_SUN = "video/loops/16x9/loop_classroom_sunbeams.mp4"


class CAMERA:
    ZOOM_IN = {"zoom": 1.06, "ease": "out"}
    ZOOM_OUT = {"zoom": 0.96, "ease": "out"}
    PAN_LEFT = {"panX": -0.03, "ease": "out"}
    PAN_RIGHT = {"panX": 0.03, "ease": "out"}


class ACCENT:
    """Preset Lottie sticker cho `L.vn(..., accent=...)` / `L.conv(..., accent=...)`."""

    CHECK = "check"
    CROSS = "cross"
    STAR = "star"
    ARROW_HANDDRAWN = "arrow_handdrawn"
    AUDIO_WAVE = "audio_wave"
    BADGE_AHA = "badge_aha"
    BADGE_ANGRY = "badge_angry"
    BADGE_EXCLAIM = "badge_exclaim"
    BADGE_QUESTION = "badge_question"
    BADGE_SPARKLE = "badge_sparkle"
    BADGE_SWEAT = "badge_sweat"
    CIRCLE_HIGHLIGHT = "circle_highlight"
    CONFETTI_BURST = "confetti_burst"
    TAP_HAND = "tap_hand"
    TIMER_RING = "timer_ring"
    UNDERLINE_DRAW = "underline_draw"
    ARROW_HANDDRAWN_BLUE = "arrow_handdrawn_blue"
    UNDERLINE_DRAW_BLUE = "underline_draw_blue"
    CIRCLE_HIGHLIGHT_BLUE = "circle_highlight_blue"
    BADGE_THINKING = "badge_thinking"
    BADGE_HEART = "badge_heart"
    BADGE_SHY = "badge_shy"
    BADGE_SIGH = "badge_sigh"
    SPEECH_TYPING = "speech_typing"
    STAMP_OK = "stamp_ok"
    STAMP_NG = "stamp_ng"
    SWAP_ARROWS = "swap_arrows"
    COUNTDOWN_5S = "countdown_5s"
    MIC_SPEAK = "mic_speak"
    CROWN_PERFECT = "crown_perfect"
    SWIPE_UP = "swipe_up"
    WATER_RIPPLE_LOOP = "water_ripple_loop"
    SPARKLE_AMBIENT_LOOP = "sparkle_ambient_loop"
    SUBSCRIBE_CTA_VI = "subscribe_cta_vi"


class OVERLAY:
    """Preset overlay cho `L.vn(..., overlay=...)` / `L.conv(..., overlay=...)`."""

    DUST_PARTICLES = {"kind": "dust_particles", "opacity": 0.35}
    CINEMA_LETTERBOX = {"kind": "cinema_letterbox"}
    WHITE_FLASH = {"kind": "white_flash"}
    GOD_RAY = {"kind": "god_ray", "opacity": 0.28}
    LUMINOUS_RIBBON = {"kind": "luminous_ribbon"}
    SPEEDLINES = {"kind": "speedlines"}
    IMPACT_FLASH = {"kind": "impact_flash", "color": "#FDE047"}
    CAMERA_VIEWFINDER = {"kind": "camera_viewfinder", "label": "REC ●"}
    MAGICAL_TRANSITION = {"kind": "magical_transition"}
    GRID_NOTEBOOK = {"kind": "grid_notebook", "opacity": 0.32}
    WASHI_PAPER = {"kind": "washi_paper", "opacity": 0.32}
    NEXT_STOP_HUD = {"kind": "next_stop_hud", "label": "Next lesson", "opacity": 0.96}
    LINE_BADGE = {"kind": "line_badge", "label": "文法", "color": "#D63329"}
    SHUTTER_FLASH = {"kind": "shutter_flash"}
    EYE_BLINK_REVEAL = {"kind": "eye_blink_reveal"}
    CHROMATIC_PULSE = {"kind": "chromatic_pulse"}
    STRIPED_IRIS_WIPE = {"kind": "striped_iris_wipe"}


THUMBS = {
    "izumi_confident": "izumi-thumbs/izumi_confident_cutout.png",
    "izumi_confused": "izumi-thumbs/izumi_confused_cutout.png",
    "izumi_fullbody": "izumi-thumbs/izumi_fullbody_full_cutout.png",
    "izumi_secret": "izumi-thumbs/izumi_secret_cutout.png",
    "izumi_surprise": "izumi-thumbs/izumi_surprise.png",
    "izumi_whiteboard": "izumi-thumbs/izumi_whiteboard_cutout.png",
    "hana_peace": "hana-thumbs/hana_fixed_proportions_cutout.png",
}

MOCKUPS = {
    "browser": "illustrations/mockups/mockup_browser.png",
    "receipt_konbini": "illustrations/mockups/mockup_receipt_konbini.png",
    "menu_paper": "illustrations/mockups/mockup_menu_paper.png",
    "email_app": "illustrations/mockups/mockup_email_app.png",
    "ic_card": "illustrations/mockups/mockup_ic_card.png",
    "station_board": "illustrations/mockups/mockup_station_board.png",
    "menu_wood": "illustrations/mockups/mockup_menu_wood.png",
    "shinkansen_ticket": "illustrations/mockups/mockup_shinkansen_ticket.png",
    "smartphone_desk": "illustrations/mockups/mockup_smartphone_desk.png",
}

CHARACTER_ART = {
    "izumi_fullbody": "illustrations/character_art/izumi_fullbody.png",
    "fumi_fullbody": "illustrations/character_art/fumi_fullbody.png",
    "hana_fullbody": "illustrations/character_art/hana_fullbody.png",
    "izumi_classroom_board": "illustrations/character_art/izumi_classroom_board.png",
    "izumi_calligraphy": "illustrations/character_art/izumi_calligraphy.jpg",
    "fumi_kendo": "illustrations/character_art/fumi_kendo.jpg",
    "hana_sunset_walk": "illustrations/character_art/hana_sunset_walk.png",
    "hana_library_nap": "illustrations/character_art/hana_library_nap.png",
    "trio_library": "illustrations/character_art/trio_library.png",
    "trio_festival": "illustrations/character_art/trio_festival.jpg",
    "duo_sakura_walk": "illustrations/character_art/duo_sakura_walk.jpg",
}


_BASE_OUTFITS = (
    "izumi_apron",
    "izumi_baito",
    "izumi_beach",
    "izumi_casual",
    "izumi_doctor",
    "izumi_library",
    "izumi_rainy",
    "izumi_school",
    "izumi_sleepwear",
    "izumi_sport",
    "izumi_teacher",
    "izumi_tradition",
    "izumi_travel",
    "izumi_winter",
)
_OUTFIT_DIR = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "apps", "intro", "public", "izumi-vn")
# A new folder izumi-vn/izumi_<name>/ is a usable outfit right away.
OUTFITS = _BASE_OUTFITS + tuple(sorted(
    d for d in (os.listdir(_OUTFIT_DIR) if os.path.isdir(_OUTFIT_DIR) else [])
    if d.startswith("izumi_") and d not in _BASE_OUTFITS and os.path.isdir(os.path.join(_OUTFIT_DIR, d))
))

OUTFIT_DEFAULT_BG = {
    "izumi_apron": BG.KITCHEN,
    "izumi_baito": BG.CAFE_BG,
    "izumi_beach": BG.BEACH,
    "izumi_casual": BG.CAFE_BG,
    "izumi_doctor": BG.CLINIC,
    "izumi_library": BG.LIBRARY,
    "izumi_rainy": BG.RAINY,
    "izumi_school": BG.CLASS,
    "izumi_sleepwear": BG.BEDROOM,
    "izumi_sport": BG.TRACK,
    "izumi_teacher": BG.OFFICE,
    "izumi_tradition": BG.SHRINE,
    "izumi_travel": BG.STATION_BG,
    "izumi_winter": BG.SNOWY,
}


def bg_for_outfit(outfit="izumi_teacher"):
    """Return recommended default background asset matching the chosen Izumi outfit."""
    if outfit not in OUTFITS:
        raise ValueError(f"Unknown outfit {outfit!r}; expected one of {', '.join(OUTFITS)}")
    return OUTFIT_DEFAULT_BG.get(outfit, OUTFIT_DEFAULT_BG["izumi_teacher"])

_POSE_FALLBACKS = {
    "explaining": ("explaining", "pointing", "smile", "happy", "neutral"),
    "pointing": ("pointing", "explaining", "confident", "smile"),
    "proud": ("proud", "confident", "happy", "smile", "clap"),
    "cheer": ("cheer", "happy", "proud", "clap", "smile"),
    "wave": ("wave", "bow", "smile", "happy", "explaining"),
    "happy": ("happy", "smile", "cheer", "proud"),
    "neutral": ("neutral", "smile", "listening", "happy"),
    "thinking": ("thinking", "listening", "worried", "dizzy"),
    "worried": ("worried", "dizzy", "sad_cute", "thinking"),
    "surprised": ("surprised", "dizzy", "wink"),
    "wink": ("wink", "shy", "smile", "happy"),
}

DEFAULT_INTRO_BG = "scenes/intro/camera_moving_across_study_desk_b0533230.mp4"
# Anime still (slow zoom in Intro.tsx), no cherry blossom (DESIGN.md 3.1, 3.7).
DEFAULT_OUTRO_BG = "scenes/background/bg_residential_street_sunset.webp"
SPEAKER_IZUMI = 1431611904

WHO = {"1": "いずみ先生", "2": "ふみ", "3": "はな"}
CAST = {"ふみ": "cast/fumi/fumi_office/O01_", "はな": "cast/hana/hana_office/O01_"}


def izumi_prefix(outfit="izumi_teacher"):
    """Return sprite path prefix for the chosen Izumi outfit."""
    if outfit not in OUTFITS:
        raise ValueError(f"Unknown outfit {outfit!r}; expected one of {', '.join(OUTFITS)}")
    return f"izumi-vn/{outfit}/O01_"


def resolve_sprite(outfit, pose):
    """Resolve an Izumi sprite path, falling back across pose synonyms if an outfit lacks a pose."""
    prefix = izumi_prefix(outfit)
    fname = pose if "." in pose else f"{pose}.png"
    stem, ext = os.path.splitext(fname)
    if not os.path.isdir(_PUBLIC_DIR):
        return prefix + fname
    outfit_dir = os.path.join(_PUBLIC_DIR, "izumi-vn", outfit)
    if os.path.exists(os.path.join(outfit_dir, f"O01_{fname}")):
        return prefix + fname
    for alt in _POSE_FALLBACKS.get(stem, ()):
        cand = f"O01_{alt}{ext}"
        if os.path.exists(os.path.join(outfit_dir, cand)):
            return f"izumi-vn/{outfit}/{cand}"
    return prefix + fname


IZUMI = izumi_prefix("izumi_teacher")


def cast(who, text):
    """Full-body office sprite for Fumi/Hana (same scale as Izumi), expression inferred from line text."""
    t = re.sub(r"\{[^}]*\}", "", text)
    if re.search(r"えっ|ひゃ|えー|！？|なんと", t):
        face = "surprised"
    elif re.search(r"[？?]|うーん|ええと|…", t):
        face = "thinking"
    elif re.search(r"やった|すごい|なるほど|わかりました|分かりました|覚えました|正解|よく|！", t):
        face = "happy"
    else:
        face = "neutral"
    return CAST[who] + face + ".png"
