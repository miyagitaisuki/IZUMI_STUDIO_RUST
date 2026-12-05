//! Drift test: hằng chép tay sang Rust (`presets`, `profiles`, `guardrails`) phải bằng hằng Python mà
//! `tools/gen_vislib_core_golden.py` xuất ra `vislib_core/constants.json` (quy tắc 13).

use std::path::Path;

use izumi_vislib::asset_index;
use izumi_vislib::effects_menu;
use izumi_vislib::guardrails;
use izumi_vislib::presets::{self, preset_dict, PresetScalar};
use izumi_vislib::profiles::{LEVEL_PRESETS, PROFILES};
use izumi_vislib::{PyDict, PyValue, RealFs};

fn constants() -> PyDict {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden_lessons/fixtures/vislib_core/constants.json");
    let text = std::fs::read_to_string(&path).expect("đọc constants.json");
    let root = PyValue::from_json_str(&text).expect("parse constants.json");
    root.as_dict()
        .and_then(|d| d.get("constants"))
        .and_then(PyValue::as_dict)
        .cloned()
        .expect("có khóa constants")
}

fn section(name: &str) -> PyDict {
    constants()
        .get(name)
        .and_then(PyValue::as_dict)
        .cloned()
        .unwrap_or_else(|| panic!("thiếu mục {name}"))
}

fn strs(list: &[&str]) -> PyValue {
    PyValue::List(list.iter().map(|s| PyValue::from(*s)).collect())
}

fn str_table(table: &[(&str, &str)]) -> PyValue {
    PyValue::Dict(table.iter().map(|(k, v)| (*k, PyValue::from(*v))).collect())
}

fn dict_table(table: &[(&str, &[(&str, PresetScalar)])]) -> PyValue {
    PyValue::Dict(table.iter().map(|(k, v)| (*k, preset_dict(v))).collect())
}

fn assert_const(sec: &PyDict, name: &str, ours: PyValue) {
    let theirs = sec
        .get(name)
        .unwrap_or_else(|| panic!("Python không có {name}"));
    assert_eq!(&ours, theirs, "{name} lệch Python");
}

#[test]
fn presets_constants_match_python() {
    let sec = section("presets");
    assert_const(&sec, "BG", str_table(presets::BG));
    assert_const(&sec, "CAMERA", dict_table(presets::CAMERA));
    assert_const(&sec, "ACCENT", str_table(presets::ACCENT));
    assert_const(&sec, "OVERLAY", dict_table(presets::OVERLAY));
    assert_const(&sec, "THUMBS", str_table(presets::THUMBS));
    assert_const(&sec, "MOCKUPS", str_table(presets::MOCKUPS));
    assert_const(&sec, "CHARACTER_ART", str_table(presets::CHARACTER_ART));
    assert_const(&sec, "BASE_OUTFITS", strs(presets::BASE_OUTFITS));
    assert_const(
        &sec,
        "OUTFIT_DEFAULT_BG",
        str_table(presets::OUTFIT_DEFAULT_BG),
    );
    assert_const(
        &sec,
        "POSE_FALLBACKS",
        PyValue::Dict(
            presets::POSE_FALLBACKS
                .iter()
                .map(|(k, v)| (*k, strs(v)))
                .collect(),
        ),
    );
    assert_const(&sec, "WHO", str_table(presets::WHO));
    assert_const(&sec, "CAST", str_table(presets::CAST));
    assert_const(&sec, "DEFAULT_INTRO_BG", presets::DEFAULT_INTRO_BG.into());
    assert_const(&sec, "DEFAULT_OUTRO_BG", presets::DEFAULT_OUTRO_BG.into());
    assert_const(&sec, "SPEAKER_IZUMI", PyValue::Int(presets::SPEAKER_IZUMI));
    assert_const(&sec, "IZUMI", presets::IZUMI.into());
    assert_eq!(
        sec.len(),
        16,
        "Python thêm hằng mới vào presets: port rồi thêm vào test này"
    );
}

#[test]
fn profiles_constants_match_python() {
    let sec = section("profiles");
    let profiles: PyDict = PROFILES
        .iter()
        .map(|p| {
            let entry: PyDict = [
                ("preferred_components", strs(p.preferred_components)),
                ("annotation_rules", str_table(p.annotation_rules)),
                ("short_strategy", p.short_strategy.into()),
                ("default_outfit", p.default_outfit.into()),
                ("default_subtitle", p.default_subtitle.into()),
            ]
            .into_iter()
            .collect();
            (p.name, PyValue::Dict(entry))
        })
        .collect();
    assert_const(&sec, "PROFILES", PyValue::Dict(profiles));
    let levels: PyDict = LEVEL_PRESETS
        .iter()
        .map(|l| {
            let entry: PyDict = [
                ("furigana", l.furigana.to_py()),
                ("max_chars_per_line", PyValue::Int(l.max_chars_per_line)),
                ("aivis_speed", PyValue::Float(l.aivis_speed)),
                ("kaiwa_frequency", l.kaiwa_frequency.into()),
            ]
            .into_iter()
            .collect();
            (l.name, PyValue::Dict(entry))
        })
        .collect();
    assert_const(&sec, "LEVEL_PRESETS", PyValue::Dict(levels));
}

#[test]
fn guardrails_constants_match_python() {
    let sec = section("guardrails");
    let int = |n: usize| PyValue::Int(i64::try_from(n).expect("hằng nhỏ"));
    assert_const(&sec, "TEMPLATES", strs(guardrails::TEMPLATES));
    assert_const(&sec, "TONES", strs(guardrails::TONES));
    assert_const(&sec, "ASPECTS", strs(guardrails::ASPECTS));
    assert_const(&sec, "SFX_KINDS", strs(guardrails::SFX_KINDS));
    assert_const(&sec, "OVERLAY_KINDS", strs(guardrails::OVERLAY_KINDS));
    assert_const(
        &sec,
        "DEPRECATED_OVERLAY_KINDS",
        strs(guardrails::DEPRECATED_OVERLAY_KINDS),
    );
    assert_const(&sec, "VI_TITLE_MAX", int(guardrails::VI_TITLE_MAX));
    assert_const(
        &sec,
        "VI_COMPARE_ITEM_MAX",
        int(guardrails::VI_COMPARE_ITEM_MAX),
    );
    assert_const(
        &sec,
        "VI_MARK_LABEL_MAX",
        int(guardrails::VI_MARK_LABEL_MAX),
    );
    // ACCENTS đọc từ thư mục Lottie: thư mục fixture cho cùng danh sách như Python.
    let lottie = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden_lessons/fixtures/vislib_core/_public/lottie");
    let accents = guardrails::accents(&RealFs, &lottie).expect("đọc lottie fixture");
    let accents: Vec<&str> = accents.iter().map(String::as_str).collect();
    assert_const(&sec, "ACCENTS_FIXTURE", strs(&accents));
    assert!(
        guardrails::EXTRA_RULES.is_empty(),
        "luật thừa phải ghi vào docs trước"
    );
}

#[test]
fn accents_of_missing_dir_is_error() {
    let missing = Path::new(env!("CARGO_MANIFEST_DIR")).join("khong_ton_tai_lottie");
    assert!(guardrails::accents(&RealFs, &missing).is_err());
}

#[test]
fn effects_menu_constants_match_python() {
    let sec = section("effects_menu");
    assert_const(&sec, "OVERLAY_MENU", str_table(effects_menu::OVERLAY_MENU));
    assert_const(&sec, "ACCENT_MENU", str_table(effects_menu::ACCENT_MENU));
    assert_const(&sec, "NO_DESCRIPTION", effects_menu::NO_DESCRIPTION.into());
    assert_const(
        &sec,
        "PARTICLE_OVERLAYS",
        strs(effects_menu::PARTICLE_OVERLAYS),
    );
    assert_const(
        &sec,
        "TEXT_HEAVY_COMPONENTS",
        strs(effects_menu::TEXT_HEAVY_COMPONENTS),
    );
    assert_eq!(
        sec.len(),
        5,
        "Python thêm hằng mới vào effects_menu: port rồi thêm vào test này"
    );
}

#[test]
fn asset_index_constants_match_python() {
    let sec = section("asset_index");
    assert_const(&sec, "PUBLIC", asset_index::PUBLIC.into());
    assert_const(&sec, "IMAGES", strs(asset_index::IMAGES));
    assert_const(&sec, "AUDIO", strs(asset_index::AUDIO));
    assert_const(
        &sec,
        "LISTED_ELSEWHERE",
        strs(asset_index::LISTED_ELSEWHERE),
    );
    let groups = asset_index::GROUPS
        .iter()
        .map(|g| {
            PyValue::List(vec![
                g.title.into(),
                g.folder.into(),
                strs(g.extensions),
                g.usage.into(),
            ])
        })
        .collect();
    assert_const(&sec, "GROUPS", PyValue::List(groups));
    // Python chỉ cắt nhánh `LISTED_ELSEWHERE` cho nhóm có thư mục `PUBLIC / "illustrations"`.
    for g in asset_index::GROUPS {
        let illustrations = g.folder == format!("{}/illustrations", asset_index::PUBLIC);
        assert_eq!(
            g.prune == asset_index::LISTED_ELSEWHERE,
            illustrations,
            "{}",
            g.title
        );
    }
    assert_eq!(
        sec.len(),
        5,
        "Python thêm hằng mới vào asset_index: port rồi thêm vào test này"
    );
}
