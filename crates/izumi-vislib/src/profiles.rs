//! Port phần thuần của `apps/opencut/scripts/vislib/profiles.py` (Chặng 4 · 4.3a).
//!
//! Chỉ `build_project_profile` và `get_project_lane` trên dict. Đọc/ghi YAML (`save/load_project_yaml`,
//! `load_style_recipe`) để lại Python và `izumi-gate::lane` (quyết định D3).

use crate::error::VislibError;
use crate::py::{py_lower, py_repr_str, py_str_or_empty, py_strip, PyDict, PyValue};

/// Một mục của `PROFILES`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProfileSpec {
    /// Khóa (`grammar`, `keigo`...).
    pub name: &'static str,
    /// `preferred_components`.
    pub preferred_components: &'static [&'static str],
    /// `annotation_rules` (thứ tự khóa giữ như Python).
    pub annotation_rules: &'static [(&'static str, &'static str)],
    /// `short_strategy`.
    pub short_strategy: &'static str,
    /// `default_outfit`.
    pub default_outfit: &'static str,
    /// `default_subtitle`.
    pub default_subtitle: &'static str,
}

/// `furigana` của một trình độ: `True` hoặc chuỗi `"rare_kanji_only"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Furigana {
    /// `True`/`False`.
    Flag(bool),
    /// `"rare_kanji_only"`.
    RareKanjiOnly,
}

impl Furigana {
    /// Giá trị Python tương ứng.
    pub fn to_py(self) -> PyValue {
        match self {
            Furigana::Flag(b) => PyValue::Bool(b),
            Furigana::RareKanjiOnly => PyValue::from("rare_kanji_only"),
        }
    }
}

/// Một mục của `LEVEL_PRESETS`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LevelSpec {
    /// Khóa (`N5`...`N1`).
    pub name: &'static str,
    /// `furigana`.
    pub furigana: Furigana,
    /// `max_chars_per_line`.
    pub max_chars_per_line: i64,
    /// `aivis_speed`.
    pub aivis_speed: f64,
    /// `kaiwa_frequency`.
    pub kaiwa_frequency: &'static str,
}

/// `PROFILES` (thứ tự = `PROFILE_NAMES`).
pub const PROFILES: &[ProfileSpec] = &[
    ProfileSpec {
        name: "business_email",
        preferred_components: &["email", "doc", "compare", "chalk"],
        annotation_rules: &[
            ("focus_underline", "line_cut_strike_impolite"),
            ("red_circled", "keigo_callout_with_ting"),
        ],
        short_strategy: "focus_zoom",
        default_outfit: "izumi_teacher",
        default_subtitle: "Email công việc",
    },
    ProfileSpec {
        name: "keigo",
        preferred_components: &["compare", "kaiwa", "cards", "OUTFITS"],
        annotation_rules: &[
            ("focus_underline", "contrast_politeness_tier"),
            ("red_circled", "highlight_honorific_with_ting"),
        ],
        short_strategy: "sequential_flip",
        default_outfit: "izumi_teacher",
        default_subtitle: "Kính ngữ",
    },
    ProfileSpec {
        name: "grammar",
        preferred_components: &["grammar", "chalkboard", "kaiwa"],
        annotation_rules: &[
            ("focus_underline", "pin_grammar_slot"),
            ("red_circled", "accent_primary_structure"),
        ],
        short_strategy: "pinned_top",
        default_outfit: "izumi_school",
        default_subtitle: "Ngữ pháp & hội thoại",
    },
    ProfileSpec {
        name: "exam_drill",
        preferred_components: &["drills", "chalk", "cards", "chart"],
        annotation_rules: &[
            ("focus_underline", "trap_analysis"),
            ("red_circled", "red_circle_anim_with_ting"),
        ],
        short_strategy: "vertical_stack",
        default_outfit: "izumi_library",
        default_subtitle: "Luyện đề JLPT",
    },
];

/// `LEVEL_PRESETS` (thứ tự = `LEVEL_NAMES`).
pub const LEVEL_PRESETS: &[LevelSpec] = &[
    LevelSpec {
        name: "N5",
        furigana: Furigana::Flag(true),
        max_chars_per_line: 25,
        aivis_speed: 0.92,
        kaiwa_frequency: "high",
    },
    LevelSpec {
        name: "N4",
        furigana: Furigana::Flag(true),
        max_chars_per_line: 25,
        aivis_speed: 0.92,
        kaiwa_frequency: "high",
    },
    LevelSpec {
        name: "N3",
        furigana: Furigana::Flag(true),
        max_chars_per_line: 30,
        aivis_speed: 0.98,
        kaiwa_frequency: "medium",
    },
    LevelSpec {
        name: "N2",
        furigana: Furigana::RareKanjiOnly,
        max_chars_per_line: 36,
        aivis_speed: 1.02,
        kaiwa_frequency: "low",
    },
    LevelSpec {
        name: "N1",
        furigana: Furigana::RareKanjiOnly,
        max_chars_per_line: 36,
        aivis_speed: 1.02,
        kaiwa_frequency: "low",
    },
];

/// Tham số có tên của `build_project_profile` (mặc định giống Python).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProfileOptions<'a> {
    /// `profile` (mặc định `"grammar"`).
    pub profile: &'a str,
    /// `level` (mặc định `"N5"`).
    pub level: &'a str,
    /// `style` (rỗng hoặc `None` ⇒ `"default"`).
    pub style: Option<&'a str>,
    /// `outfit` (rỗng hoặc `None` ⇒ trang phục mặc định của profile; **không** kiểm tên).
    pub outfit: Option<&'a str>,
    /// `title` (rỗng ⇒ dùng tên bài).
    pub title: &'a str,
}

impl Default for ProfileOptions<'_> {
    fn default() -> Self {
        Self {
            profile: "grammar",
            level: "N5",
            style: None,
            outfit: None,
            title: "",
        }
    }
}

fn names<T>(table: &[T], name: impl Fn(&T) -> &str) -> String {
    table.iter().map(name).collect::<Vec<_>>().join(", ")
}

/// `build_project_profile(name, ...)`: nội dung `project.yaml` dạng dict, đúng thứ tự khóa Python.
///
/// Ownership: chỉ mượn; cấp phát một dict mới. Độ phức tạp O(1) (bảng hằng nhỏ).
///
/// # Errors
///
/// [`VislibError::PyValueError`] khi `profile` hoặc `level` không có (kiểm `profile` trước, như Python).
pub fn build_project_profile(
    name: &str,
    opts: &ProfileOptions<'_>,
) -> Result<PyValue, VislibError> {
    let p = PROFILES
        .iter()
        .find(|p| p.name == opts.profile)
        .ok_or_else(|| {
            VislibError::PyValueError(format!(
                "Unknown profile {}; expected one of {}",
                py_repr_str(opts.profile),
                names(PROFILES, |p| p.name)
            ))
        })?;
    let l = LEVEL_PRESETS
        .iter()
        .find(|l| l.name == opts.level)
        .ok_or_else(|| {
            VislibError::PyValueError(format!(
                "Unknown level {}; expected one of {}",
                py_repr_str(opts.level),
                names(LEVEL_PRESETS, |l| l.name)
            ))
        })?;
    let or_default = |v: Option<&str>, default: &str| -> PyValue {
        PyValue::from(v.filter(|s| !s.is_empty()).unwrap_or(default))
    };
    let mut d = PyDict::with_capacity(13);
    d.insert("version", PyValue::Int(1));
    d.insert("lane", PyValue::from("creative"));
    d.insert("lesson", PyValue::from(name));
    d.insert("title", or_default(Some(opts.title), name));
    d.insert("profile", PyValue::from(opts.profile));
    d.insert("level", PyValue::from(opts.level));
    d.insert("style_recipe", or_default(opts.style, "default"));
    d.insert("outfit", or_default(opts.outfit, p.default_outfit));
    d.insert(
        "preferred_components",
        PyValue::List(
            p.preferred_components
                .iter()
                .map(|s| PyValue::from(*s))
                .collect(),
        ),
    );
    d.insert(
        "annotation_rules",
        PyValue::Dict(
            p.annotation_rules
                .iter()
                .map(|(k, v)| (*k, PyValue::from(*v)))
                .collect(),
        ),
    );
    d.insert("short_strategy", PyValue::from(p.short_strategy));
    let pedagogy: PyDict = [
        ("furigana", l.furigana.to_py()),
        ("max_chars_per_line", PyValue::Int(l.max_chars_per_line)),
        ("aivis_speed", PyValue::Float(l.aivis_speed)),
        ("kaiwa_frequency", PyValue::from(l.kaiwa_frequency)),
    ]
    .into_iter()
    .collect();
    d.insert("pedagogy", PyValue::Dict(pedagogy));
    let audio: PyDict = [
        ("engine", PyValue::from("aivis")),
        ("speed_scale", PyValue::Float(l.aivis_speed)),
    ]
    .into_iter()
    .collect();
    d.insert("audio", PyValue::Dict(audio));
    Ok(PyValue::Dict(d))
}

/// Làn sản xuất của bài.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lane {
    /// `creative` (mặc định).
    Creative,
    /// `factory`: chỉ khi khai báo rõ.
    Factory,
}

impl Lane {
    /// Tên như Python trả về.
    pub fn as_str(self) -> &'static str {
        match self {
            Lane::Creative => "creative",
            Lane::Factory => "factory",
        }
    }
}

/// `get_project_lane(profile)`: `factory` chỉ khi `profile` là dict có `lane` (sau `str().strip().lower()`)
/// bằng `"factory"`; mọi trường hợp khác là `creative`.
pub fn project_lane(profile: Option<&PyValue>) -> Lane {
    let Some(PyValue::Dict(d)) = profile else {
        return Lane::Creative;
    };
    let raw = d.get("lane").map(py_str_or_empty).unwrap_or_default();
    if py_lower(py_strip(&raw)) == "factory" {
        Lane::Factory
    } else {
        Lane::Creative
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_profile_is_checked_before_level() {
        let err = build_project_profile(
            "x",
            &ProfileOptions {
                profile: "a",
                level: "b",
                ..ProfileOptions::default()
            },
        )
        .unwrap_err();
        assert!(err.to_string().starts_with("Unknown profile 'a'"));
    }

    #[test]
    fn lane_needs_dict_with_factory() {
        let dict = |v: PyValue| PyValue::Dict([("lane", v)].into_iter().collect());
        assert_eq!(project_lane(None), Lane::Creative);
        assert_eq!(
            project_lane(Some(&dict(" FACTORY\u{1c}".into()))),
            Lane::Factory
        );
        assert_eq!(
            project_lane(Some(&dict(PyValue::Bool(true)))),
            Lane::Creative
        );
        assert_eq!(
            project_lane(Some(&PyValue::from("factory"))),
            Lane::Creative
        );
    }
}
