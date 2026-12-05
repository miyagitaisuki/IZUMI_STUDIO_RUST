//! Port `apps/opencut/scripts/vislib/presets.py` (Chặng 4 · 4.3a): hằng preset, trang phục, sprite, `cast`.
//!
//! Python giữ `CAST`/`WHO`/`OUTFIT_DEFAULT_BG` là biến toàn cục mà bài sửa được (`global_patch` trong ops);
//! Rust gom chúng vào [`PresetsState`] do người gọi sở hữu (không có trạng thái toàn cục). `OUTFITS` và việc dò
//! sprite đọc đĩa qua [`AssetFs`]. Hằng chép tay có drift test với `vislib_core/constants.json`.

use std::path::Path;

use crate::assets_fs::AssetFs;
use crate::error::VislibError;
use crate::py::{py_repr_str, PyDict, PyValue};

/// Giá trị trong preset dạng dict (`CAMERA`, `OVERLAY`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PresetScalar {
    /// Chuỗi.
    Str(&'static str),
    /// Số thực.
    Num(f64),
}

impl PresetScalar {
    /// Giá trị Python tương ứng.
    pub fn to_py(self) -> PyValue {
        match self {
            PresetScalar::Str(s) => PyValue::from(s),
            PresetScalar::Num(x) => PyValue::Float(x),
        }
    }
}

/// Dict Python của một preset dạng `{khóa: giá trị}` (vd `CAMERA.ZOOM_IN`).
pub fn preset_dict(entries: &[(&str, PresetScalar)]) -> PyValue {
    PyValue::Dict(entries.iter().map(|(k, v)| (*k, v.to_py())).collect())
}

/// Tra một cặp `(tên, giá trị)` trong bảng hằng.
pub fn lookup<'a, T>(table: &'a [(&str, T)], name: &str) -> Option<&'a T> {
    table.iter().find(|(k, _)| *k == name).map(|(_, v)| v)
}

/// Lớp `BG`: tên hằng → đường dẫn nền (thứ tự khai báo).
pub const BG: &[(&str, &str)] = &[
    (
        "OFFICE",
        "scenes/background/modern_japanese_office_interior_b299132a.webp",
    ),
    (
        "OFFICE2",
        "scenes/background/modern_japanese_office_interior___667ad3de.webp",
    ),
    (
        "SEMINAR",
        "scenes/background/japanese_corporate_seminar_class__b111b3da.webp",
    ),
    (
        "LOBBY",
        "scenes/background/japanese_corporate_reception_lob__15d3f439.webp",
    ),
    (
        "DESK",
        "scenes/background/japanese_office_desk_workstation_765512d1.webp",
    ),
    (
        "DESK2",
        "scenes/background/japanese_office_desk_workstation_f19018e5.webp",
    ),
    (
        "MEETING",
        "scenes/background/modern_office_meeting_room_illus__26bbfe21.webp",
    ),
    (
        "MEETING2",
        "scenes/background/modern_japanese_company_meeting___a688a78f.webp",
    ),
    (
        "LOUNGE",
        "scenes/background/modern_office_lounge_illustration_edc3d104.webp",
    ),
    (
        "WORKSPACE",
        "scenes/background/modern_workspace_illustration_4e302e95.webp",
    ),
    (
        "CLASS",
        "scenes/background/empty_classroom_with_sunlight_st__cea25e80.webp",
    ),
    (
        "LIBRARY",
        "scenes/background/school_library_illustration_3735c31f.webp",
    ),
    (
        "TRACK",
        "scenes/background/japanese_school_athletic_field_b__f5e7c7ce.webp",
    ),
    (
        "KITCHEN",
        "scenes/background/clean_pastel_anime_home_kitchen_071a3224.webp",
    ),
    (
        "BEDROOM",
        "scenes/background/cozy_japanese_bedroom_at_night_9a47bb12.webp",
    ),
    (
        "CAFE_BG",
        "scenes/background/cozy_japanese_cafe_interior_illu__40279dfc.webp",
    ),
    (
        "SHOPPING",
        "scenes/background/daytime_japanese_shopping_street__d8b2ad45.webp",
    ),
    (
        "CLINIC",
        "scenes/background/clinic_consultation_room_interior_9e2fb753.webp",
    ),
    (
        "SHRINE",
        "scenes/background/shrine_entrance_with_cherry_blos__ea2df22e.webp",
    ),
    (
        "RAINY",
        "scenes/background/rainy_japanese_street_illustration_45b6d544.webp",
    ),
    (
        "SNOWY",
        "scenes/background/snowy_japanese_neighborhood_stre__deda92c2.webp",
    ),
    (
        "BEACH",
        "scenes/background/sunny_japanese_summer_beach_illu__02fe9d65.webp",
    ),
    ("PARK", "scenes/background/bg_park_sunny.webp"),
    (
        "STATION_BG",
        "scenes/background/japanese_train_station_platform___837bf4c0.webp",
    ),
    ("CAFE", "video/broll/16x9/broll_cafe_study.mp4"),
    (
        "STATION",
        "video/broll/16x9/broll_train_station_platform.mp4",
    ),
    ("SAKURA_WALK", "video/broll/16x9/broll_sakura_walk.mp4"),
    ("CLINIC_WAIT", "video/broll/16x9/broll_clinic_waiting.mp4"),
    ("TICKET_GATE", "video/broll/16x9/broll_ticket_gate.mp4"),
    (
        "SUPERMARKET",
        "video/broll/16x9/broll_supermarket_checkout.mp4",
    ),
    ("OFFICE_TYPING", "video/broll/16x9/broll_office_typing.mp4"),
    (
        "MATSURI_SUNSET",
        "video/broll/16x9/broll_matsuri_sunset.mp4",
    ),
    ("GRADIENT_SOFT", "video/loops/16x9/loop_gradient_soft.mp4"),
    (
        "CLASSROOM_SUN",
        "video/loops/16x9/loop_classroom_sunbeams.mp4",
    ),
];

/// Lớp `CAMERA`.
pub const CAMERA: &[(&str, &[(&str, PresetScalar)])] = &[
    (
        "ZOOM_IN",
        &[
            ("zoom", PresetScalar::Num(1.06)),
            ("ease", PresetScalar::Str("out")),
        ],
    ),
    (
        "ZOOM_OUT",
        &[
            ("zoom", PresetScalar::Num(0.96)),
            ("ease", PresetScalar::Str("out")),
        ],
    ),
    (
        "PAN_LEFT",
        &[
            ("panX", PresetScalar::Num(-0.03)),
            ("ease", PresetScalar::Str("out")),
        ],
    ),
    (
        "PAN_RIGHT",
        &[
            ("panX", PresetScalar::Num(0.03)),
            ("ease", PresetScalar::Str("out")),
        ],
    ),
];

/// Lớp `ACCENT`: tên hằng → tên sticker Lottie.
pub const ACCENT: &[(&str, &str)] = &[
    ("CHECK", "check"),
    ("CROSS", "cross"),
    ("STAR", "star"),
    ("ARROW_HANDDRAWN", "arrow_handdrawn"),
    ("AUDIO_WAVE", "audio_wave"),
    ("BADGE_AHA", "badge_aha"),
    ("BADGE_ANGRY", "badge_angry"),
    ("BADGE_EXCLAIM", "badge_exclaim"),
    ("BADGE_QUESTION", "badge_question"),
    ("BADGE_SPARKLE", "badge_sparkle"),
    ("BADGE_SWEAT", "badge_sweat"),
    ("CIRCLE_HIGHLIGHT", "circle_highlight"),
    ("CONFETTI_BURST", "confetti_burst"),
    ("TAP_HAND", "tap_hand"),
    ("TIMER_RING", "timer_ring"),
    ("UNDERLINE_DRAW", "underline_draw"),
    ("ARROW_HANDDRAWN_BLUE", "arrow_handdrawn_blue"),
    ("UNDERLINE_DRAW_BLUE", "underline_draw_blue"),
    ("CIRCLE_HIGHLIGHT_BLUE", "circle_highlight_blue"),
    ("BADGE_THINKING", "badge_thinking"),
    ("BADGE_HEART", "badge_heart"),
    ("BADGE_SHY", "badge_shy"),
    ("BADGE_SIGH", "badge_sigh"),
    ("SPEECH_TYPING", "speech_typing"),
    ("STAMP_OK", "stamp_ok"),
    ("STAMP_NG", "stamp_ng"),
    ("SWAP_ARROWS", "swap_arrows"),
    ("COUNTDOWN_5S", "countdown_5s"),
    ("MIC_SPEAK", "mic_speak"),
    ("CROWN_PERFECT", "crown_perfect"),
    ("SWIPE_UP", "swipe_up"),
    ("WATER_RIPPLE_LOOP", "water_ripple_loop"),
    ("SPARKLE_AMBIENT_LOOP", "sparkle_ambient_loop"),
    ("SUBSCRIBE_CTA_VI", "subscribe_cta_vi"),
];

/// Lớp `OVERLAY`.
pub const OVERLAY: &[(&str, &[(&str, PresetScalar)])] = &[
    (
        "DUST_PARTICLES",
        &[
            ("kind", PresetScalar::Str("dust_particles")),
            ("opacity", PresetScalar::Num(0.35)),
        ],
    ),
    (
        "CINEMA_LETTERBOX",
        &[("kind", PresetScalar::Str("cinema_letterbox"))],
    ),
    ("WHITE_FLASH", &[("kind", PresetScalar::Str("white_flash"))]),
    (
        "GOD_RAY",
        &[
            ("kind", PresetScalar::Str("god_ray")),
            ("opacity", PresetScalar::Num(0.28)),
        ],
    ),
    (
        "LUMINOUS_RIBBON",
        &[("kind", PresetScalar::Str("luminous_ribbon"))],
    ),
    ("SPEEDLINES", &[("kind", PresetScalar::Str("speedlines"))]),
    (
        "IMPACT_FLASH",
        &[
            ("kind", PresetScalar::Str("impact_flash")),
            ("color", PresetScalar::Str("#FDE047")),
        ],
    ),
    (
        "CAMERA_VIEWFINDER",
        &[
            ("kind", PresetScalar::Str("camera_viewfinder")),
            ("label", PresetScalar::Str("REC ●")),
        ],
    ),
    (
        "MAGICAL_TRANSITION",
        &[("kind", PresetScalar::Str("magical_transition"))],
    ),
    (
        "GRID_NOTEBOOK",
        &[
            ("kind", PresetScalar::Str("grid_notebook")),
            ("opacity", PresetScalar::Num(0.32)),
        ],
    ),
    (
        "WASHI_PAPER",
        &[
            ("kind", PresetScalar::Str("washi_paper")),
            ("opacity", PresetScalar::Num(0.32)),
        ],
    ),
    (
        "NEXT_STOP_HUD",
        &[
            ("kind", PresetScalar::Str("next_stop_hud")),
            ("label", PresetScalar::Str("Next lesson")),
            ("opacity", PresetScalar::Num(0.96)),
        ],
    ),
    (
        "LINE_BADGE",
        &[
            ("kind", PresetScalar::Str("line_badge")),
            ("label", PresetScalar::Str("文法")),
            ("color", PresetScalar::Str("#D63329")),
        ],
    ),
    (
        "SHUTTER_FLASH",
        &[("kind", PresetScalar::Str("shutter_flash"))],
    ),
    (
        "EYE_BLINK_REVEAL",
        &[("kind", PresetScalar::Str("eye_blink_reveal"))],
    ),
    (
        "CHROMATIC_PULSE",
        &[("kind", PresetScalar::Str("chromatic_pulse"))],
    ),
    (
        "STRIPED_IRIS_WIPE",
        &[("kind", PresetScalar::Str("striped_iris_wipe"))],
    ),
];

/// `THUMBS`.
pub const THUMBS: &[(&str, &str)] = &[
    ("izumi_confident", "izumi-thumbs/izumi_confident_cutout.png"),
    ("izumi_confused", "izumi-thumbs/izumi_confused_cutout.png"),
    (
        "izumi_fullbody",
        "izumi-thumbs/izumi_fullbody_full_cutout.png",
    ),
    ("izumi_secret", "izumi-thumbs/izumi_secret_cutout.png"),
    ("izumi_surprise", "izumi-thumbs/izumi_surprise.png"),
    (
        "izumi_whiteboard",
        "izumi-thumbs/izumi_whiteboard_cutout.png",
    ),
    (
        "hana_peace",
        "hana-thumbs/hana_fixed_proportions_cutout.png",
    ),
];

/// `MOCKUPS`.
pub const MOCKUPS: &[(&str, &str)] = &[
    ("browser", "illustrations/mockups/mockup_browser.png"),
    (
        "receipt_konbini",
        "illustrations/mockups/mockup_receipt_konbini.png",
    ),
    ("menu_paper", "illustrations/mockups/mockup_menu_paper.png"),
    ("email_app", "illustrations/mockups/mockup_email_app.png"),
    ("ic_card", "illustrations/mockups/mockup_ic_card.png"),
    (
        "station_board",
        "illustrations/mockups/mockup_station_board.png",
    ),
    ("menu_wood", "illustrations/mockups/mockup_menu_wood.png"),
    (
        "shinkansen_ticket",
        "illustrations/mockups/mockup_shinkansen_ticket.png",
    ),
    (
        "smartphone_desk",
        "illustrations/mockups/mockup_smartphone_desk.png",
    ),
];

/// `CHARACTER_ART`.
pub const CHARACTER_ART: &[(&str, &str)] = &[
    (
        "izumi_fullbody",
        "illustrations/character_art/izumi_fullbody.png",
    ),
    (
        "fumi_fullbody",
        "illustrations/character_art/fumi_fullbody.png",
    ),
    (
        "hana_fullbody",
        "illustrations/character_art/hana_fullbody.png",
    ),
    (
        "izumi_classroom_board",
        "illustrations/character_art/izumi_classroom_board.png",
    ),
    (
        "izumi_calligraphy",
        "illustrations/character_art/izumi_calligraphy.jpg",
    ),
    ("fumi_kendo", "illustrations/character_art/fumi_kendo.jpg"),
    (
        "hana_sunset_walk",
        "illustrations/character_art/hana_sunset_walk.png",
    ),
    (
        "hana_library_nap",
        "illustrations/character_art/hana_library_nap.png",
    ),
    (
        "trio_library",
        "illustrations/character_art/trio_library.png",
    ),
    (
        "trio_festival",
        "illustrations/character_art/trio_festival.jpg",
    ),
    (
        "duo_sakura_walk",
        "illustrations/character_art/duo_sakura_walk.jpg",
    ),
];

/// `_BASE_OUTFITS`: trang phục Izumi có sẵn (thư mục `izumi-vn/izumi_*` khác được thêm động, xem [`outfits`]).
pub const BASE_OUTFITS: &[&str] = &[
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
];
/// `OUTFIT_DEFAULT_BG` mặc định.
pub const OUTFIT_DEFAULT_BG: &[(&str, &str)] = &[
    (
        "izumi_apron",
        "scenes/background/clean_pastel_anime_home_kitchen_071a3224.webp",
    ),
    (
        "izumi_baito",
        "scenes/background/cozy_japanese_cafe_interior_illu__40279dfc.webp",
    ),
    (
        "izumi_beach",
        "scenes/background/sunny_japanese_summer_beach_illu__02fe9d65.webp",
    ),
    (
        "izumi_casual",
        "scenes/background/cozy_japanese_cafe_interior_illu__40279dfc.webp",
    ),
    (
        "izumi_doctor",
        "scenes/background/clinic_consultation_room_interior_9e2fb753.webp",
    ),
    (
        "izumi_library",
        "scenes/background/school_library_illustration_3735c31f.webp",
    ),
    (
        "izumi_rainy",
        "scenes/background/rainy_japanese_street_illustration_45b6d544.webp",
    ),
    (
        "izumi_school",
        "scenes/background/empty_classroom_with_sunlight_st__cea25e80.webp",
    ),
    (
        "izumi_sleepwear",
        "scenes/background/cozy_japanese_bedroom_at_night_9a47bb12.webp",
    ),
    (
        "izumi_sport",
        "scenes/background/japanese_school_athletic_field_b__f5e7c7ce.webp",
    ),
    (
        "izumi_teacher",
        "scenes/background/modern_japanese_office_interior_b299132a.webp",
    ),
    (
        "izumi_tradition",
        "scenes/background/shrine_entrance_with_cherry_blos__ea2df22e.webp",
    ),
    (
        "izumi_travel",
        "scenes/background/japanese_train_station_platform___837bf4c0.webp",
    ),
    (
        "izumi_winter",
        "scenes/background/snowy_japanese_neighborhood_stre__deda92c2.webp",
    ),
];

/// `_POSE_FALLBACKS`: pose thay thế khi trang phục thiếu pose (thứ tự thử).
pub const POSE_FALLBACKS: &[(&str, &[&str])] = &[
    (
        "explaining",
        &["explaining", "pointing", "smile", "happy", "neutral"],
    ),
    (
        "pointing",
        &["pointing", "explaining", "confident", "smile"],
    ),
    ("proud", &["proud", "confident", "happy", "smile", "clap"]),
    ("cheer", &["cheer", "happy", "proud", "clap", "smile"]),
    ("wave", &["wave", "bow", "smile", "happy", "explaining"]),
    ("happy", &["happy", "smile", "cheer", "proud"]),
    ("neutral", &["neutral", "smile", "listening", "happy"]),
    ("thinking", &["thinking", "listening", "worried", "dizzy"]),
    ("worried", &["worried", "dizzy", "sad_cute", "thinking"]),
    ("surprised", &["surprised", "dizzy", "wink"]),
    ("wink", &["wink", "shy", "smile", "happy"]),
];
/// `WHO` mặc định (bài có thể sửa, xem [`PresetsState`]).
pub const WHO: &[(&str, &str)] = &[("1", "いずみ先生"), ("2", "ふみ"), ("3", "はな")];

/// `CAST` mặc định (bài có thể sửa, xem [`PresetsState`]).
pub const CAST: &[(&str, &str)] = &[
    ("ふみ", "cast/fumi/fumi_office/O01_"),
    ("はな", "cast/hana/hana_office/O01_"),
];

/// `DEFAULT_INTRO_BG`.
pub const DEFAULT_INTRO_BG: &str = "scenes/intro/camera_moving_across_study_desk_b0533230.mp4";
/// `DEFAULT_OUTRO_BG`: ảnh anime tĩnh (Intro.tsx zoom chậm), không hoa anh đào.
pub const DEFAULT_OUTRO_BG: &str = "scenes/background/bg_residential_street_sunset.webp";
/// `SPEAKER_IZUMI`: id giọng AivisSpeech của Izumi.
pub const SPEAKER_IZUMI: i64 = 1_431_611_904;
/// `IZUMI` = `izumi_prefix("izumi_teacher")`.
pub const IZUMI: &str = "izumi-vn/izumi_teacher/O01_";

/// Ba dict preset mà bài được phép sửa (`global_patch`): bản của một lần chạy, khởi tạo từ hằng mặc định.
#[derive(Debug, Clone, PartialEq)]
pub struct PresetsState {
    /// `CAST`: tên nhân vật phụ → tiền tố sprite.
    pub cast: PyDict,
    /// `WHO`: số vai → tên hiển thị.
    pub who: PyDict,
    /// `OUTFIT_DEFAULT_BG`: trang phục → nền mặc định.
    pub outfit_default_bg: PyDict,
}

impl Default for PresetsState {
    fn default() -> Self {
        let to_dict = |table: &[(&str, &str)]| -> PyDict {
            table.iter().map(|(k, v)| (*k, PyValue::from(*v))).collect()
        };
        Self {
            cast: to_dict(CAST),
            who: to_dict(WHO),
            outfit_default_bg: to_dict(OUTFIT_DEFAULT_BG),
        }
    }
}

/// `OUTFITS`: [`BASE_OUTFITS`] rồi các thư mục `izumi_*` khác trong `outfit_dir` (sắp theo tên).
///
/// `outfit_dir` là `apps/intro/public/izumi-vn`. Thư mục không tồn tại thì chỉ có trang phục gốc.
/// Ownership: chỉ mượn; cấp phát một `Vec<String>`. Độ phức tạp O(k log k) với k mục con.
///
/// # Errors
///
/// [`VislibError::Io`] khi thư mục tồn tại mà không đọc được (Python cũng ném lúc import).
pub fn outfits(fs: &dyn AssetFs, outfit_dir: &Path) -> Result<Vec<String>, VislibError> {
    let mut out: Vec<String> = BASE_OUTFITS.iter().map(|s| (*s).to_owned()).collect();
    if !fs.is_dir(outfit_dir) {
        return Ok(out);
    }
    let names = fs.list_dir(outfit_dir).map_err(|source| VislibError::Io {
        path: outfit_dir.to_path_buf(),
        source,
    })?;
    let mut extra: Vec<String> = names
        .into_iter()
        .filter(|d| {
            d.starts_with("izumi_")
                && !BASE_OUTFITS.contains(&d.as_str())
                && fs.is_dir(&outfit_dir.join(d))
        })
        .collect();
    extra.sort();
    out.extend(extra);
    Ok(out)
}

fn check_outfit(outfits: &[String], outfit: &str) -> Result<(), VislibError> {
    if outfits.iter().any(|o| o == outfit) {
        return Ok(());
    }
    Err(VislibError::PyValueError(format!(
        "Unknown outfit {}; expected one of {}",
        py_repr_str(outfit),
        outfits.join(", ")
    )))
}

/// `bg_for_outfit(outfit)`: nền mặc định của trang phục (mặc định Python: `"izumi_teacher"`).
///
/// Giữ đúng Python: `OUTFIT_DEFAULT_BG["izumi_teacher"]` được tra **trước** (kể cả khi `outfit` có mục riêng).
/// Trả tham chiếu vào `state`, không sao chép.
///
/// # Errors
///
/// [`VislibError::PyValueError`] khi `outfit` không thuộc `outfits`; [`VislibError::PyKeyError`] khi bài đã
/// xoá mục `izumi_teacher` khỏi `OUTFIT_DEFAULT_BG`.
pub fn bg_for_outfit<'a>(
    state: &'a PresetsState,
    outfits: &[String],
    outfit: &str,
) -> Result<&'a PyValue, VislibError> {
    check_outfit(outfits, outfit)?;
    let fallback = state
        .outfit_default_bg
        .get("izumi_teacher")
        .ok_or_else(|| VislibError::PyKeyError(py_repr_str("izumi_teacher")))?;
    Ok(state.outfit_default_bg.get(outfit).unwrap_or(fallback))
}

/// `izumi_prefix(outfit)`: `izumi-vn/<outfit>/O01_`.
///
/// # Errors
///
/// [`VislibError::PyValueError`] khi `outfit` không thuộc `outfits`.
pub fn izumi_prefix(outfits: &[String], outfit: &str) -> Result<String, VislibError> {
    check_outfit(outfits, outfit)?;
    Ok(format!("izumi-vn/{outfit}/O01_"))
}

/// `os.path.splitext` (POSIX): tách đuôi sau dấu chấm cuối của tên file; chấm đầu tên không tính là đuôi.
fn splitext(path: &str) -> (&str, &str) {
    let sep = path.rfind('/').map_or(0, |i| i + 1);
    let Some(dot) = path.rfind('.') else {
        return (path, "");
    };
    if dot < sep || path[sep..dot].chars().all(|c| c == '.') {
        return (path, "");
    }
    path.split_at(dot)
}

/// `resolve_sprite(outfit, pose)`: đường dẫn sprite, thử pose thay thế ([`POSE_FALLBACKS`]) khi trang phục thiếu pose.
///
/// `public_dir` là `apps/intro/public` (Python: `_PUBLIC_DIR`, đổi được bằng `IZUMI_VISLIB_PUBLIC_DIR`).
/// Thư mục không tồn tại thì không dò, trả đường dẫn gốc.
///
/// # Errors
///
/// [`VislibError::PyValueError`] khi `outfit` không thuộc `outfits`.
pub fn resolve_sprite(
    fs: &dyn AssetFs,
    public_dir: &Path,
    outfits: &[String],
    outfit: &str,
    pose: &str,
) -> Result<String, VislibError> {
    let prefix = izumi_prefix(outfits, outfit)?;
    let fname = if pose.contains('.') {
        pose.to_owned()
    } else {
        format!("{pose}.png")
    };
    if !fs.is_dir(public_dir) {
        return Ok(prefix + &fname);
    }
    let outfit_dir = public_dir.join("izumi-vn").join(outfit);
    if fs.exists(&outfit_dir.join(format!("O01_{fname}"))) {
        return Ok(prefix + &fname);
    }
    let (stem, ext) = splitext(&fname);
    for alt in lookup(POSE_FALLBACKS, stem).copied().unwrap_or(&[]) {
        let cand = format!("O01_{alt}{ext}");
        if fs.exists(&outfit_dir.join(&cand)) {
            return Ok(format!("izumi-vn/{outfit}/{cand}"));
        }
    }
    Ok(prefix + &fname)
}

/// Bỏ `{...}` như `re.sub(r"\{[^}]*\}", "", text)`.
fn strip_braces(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        let Some(close) = rest[open..].find('}') else {
            break;
        };
        out.push_str(&rest[..open]);
        rest = &rest[open + close + 1..];
    }
    out.push_str(rest);
    out
}

/// `cast(who, text)`: sprite toàn thân của Fumi/Hana, nét mặt đoán từ câu thoại.
///
/// Thứ tự ưu tiên như Python: ngạc nhiên → suy nghĩ → vui → bình thường.
///
/// # Errors
///
/// [`VislibError::PyKeyError`] khi `who` không có trong `CAST`; [`VislibError::PyTypeError`] khi bài gán
/// cho `CAST[who]` một giá trị không phải chuỗi.
pub fn cast(state: &PresetsState, who: &str, text: &str) -> Result<String, VislibError> {
    let t = strip_braces(text);
    let has_any = |words: &[&str]| words.iter().any(|w| t.contains(w));
    let face = if has_any(&["えっ", "ひゃ", "えー", "！？", "なんと"]) {
        "surprised"
    } else if has_any(&["？", "?", "うーん", "ええと", "…"]) {
        "thinking"
    } else if has_any(&[
        "やった",
        "すごい",
        "なるほど",
        "わかりました",
        "分かりました",
        "覚えました",
        "正解",
        "よく",
        "！",
    ]) {
        "happy"
    } else {
        "neutral"
    };
    let prefix = state
        .cast
        .get(who)
        .ok_or_else(|| VislibError::PyKeyError(py_repr_str(who)))?;
    let prefix = prefix.as_str().ok_or_else(|| {
        VislibError::type_error(format!("CAST[{who:?}] là {}", prefix.type_name()))
    })?;
    Ok(format!("{prefix}{face}.png"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use std::io;
    use std::path::PathBuf;

    /// Cây file giả: tập đường dẫn file và thư mục.
    struct MemFs {
        dirs: BTreeSet<PathBuf>,
        files: BTreeSet<PathBuf>,
    }

    impl AssetFs for MemFs {
        fn exists(&self, path: &Path) -> bool {
            self.files.contains(path) || self.dirs.contains(path)
        }
        fn is_dir(&self, path: &Path) -> bool {
            self.dirs.contains(path)
        }
        fn list_dir(&self, path: &Path) -> io::Result<Vec<String>> {
            Ok(self
                .dirs
                .iter()
                .chain(&self.files)
                .filter(|p| p.parent() == Some(path))
                .filter_map(|p| p.file_name()?.to_str().map(str::to_owned))
                .collect())
        }
    }

    #[test]
    fn outfits_appends_extra_izumi_dirs_sorted() {
        let root = PathBuf::from("/pub/izumi-vn");
        let fs = MemFs {
            dirs: [
                &root,
                &root.join("izumi_zz"),
                &root.join("izumi_aa"),
                &root.join("izumi_teacher"),
                &root.join("other"),
            ]
            .into_iter()
            .cloned()
            .collect(),
            files: [root.join("izumi_file")].into_iter().collect(),
        };
        let got = outfits(&fs, &root).unwrap();
        assert_eq!(&got[..BASE_OUTFITS.len()], BASE_OUTFITS);
        assert_eq!(&got[BASE_OUTFITS.len()..], ["izumi_aa", "izumi_zz"]);
    }

    #[test]
    fn outfits_without_dir_is_base_only() {
        let fs = MemFs {
            dirs: BTreeSet::new(),
            files: BTreeSet::new(),
        };
        assert_eq!(outfits(&fs, Path::new("/none")).unwrap(), BASE_OUTFITS);
    }

    #[test]
    fn splitext_matches_posixpath() {
        assert_eq!(splitext("smile.png"), ("smile", ".png"));
        assert_eq!(splitext(".png"), (".png", ""));
        assert_eq!(splitext("a.b.png"), ("a.b", ".png"));
        assert_eq!(splitext("..x"), ("..x", ""));
        assert_eq!(splitext("dir.d/file"), ("dir.d/file", ""));
    }

    #[test]
    fn strip_braces_keeps_unclosed() {
        assert_eq!(strip_braces("{a}b{c"), "b{c");
        assert_eq!(strip_braces(""), "");
    }
}
