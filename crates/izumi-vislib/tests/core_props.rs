//! Bất biến (proptest) cho Đợt 4.3a: hàm port không bao giờ panic trên đầu vào bất kỳ, và các hàm
//! định dạng kiểu Python giữ tính chất cơ bản. Golden (`core_golden.rs`) giữ giá trị đúng; ở đây giữ độ bền.

use std::path::Path;

use izumi_vislib::guardrails::{self, ValidateOptions};
use izumi_vislib::py::{py_float_repr, py_isspace, py_len, py_repr, py_round, py_strip};
use izumi_vislib::{PyDict, PyValue, RealFs};
use proptest::prelude::*;

/// Khóa hay gặp trong `visuals.json`, để cây ngẫu nhiên chạm được các nhánh sâu của `validate_visuals`.
const KEYS: &[&str] = &[
    "scenes",
    "template",
    "cue",
    "until_cue",
    "title",
    "lines",
    "board",
    "rows",
    "style",
    "document",
    "marks",
    "target",
    "id",
    "atLine",
    "danmaku",
    "meaning",
    "word",
    "sprite",
    "hide_sprite",
    "images",
    "src",
    "items",
    "parts",
    "text",
    "left",
    "right",
    "ink",
    "type",
    "x",
    "overlay",
    "kind",
    "sfx",
    "at_s",
    "layout",
    "font_scale",
    "anchor",
    "custom_component",
    "options",
    "answer",
    "label",
    "value",
];
const WORDS: &[&str] = &[
    "vn",
    "grammar",
    "compare",
    "chart",
    "title",
    "practice",
    "image",
    "examples",
    "email",
    "dialogue",
    "custom_scene",
    "cards",
    "write",
    "bar",
    "16:9",
    "pink",
    "whoosh",
    "Bài 1",
    "「漢字」",
    "四課",
    "→",
];

fn leaf() -> impl Strategy<Value = PyValue> {
    prop_oneof![
        Just(PyValue::None),
        any::<bool>().prop_map(PyValue::Bool),
        (-3i64..60).prop_map(PyValue::Int),
        (-2.0f64..2.0).prop_map(PyValue::Float),
        prop::sample::select(WORDS).prop_map(PyValue::from),
        "\\PC{0,12}".prop_map(PyValue::from),
    ]
}

fn tree() -> impl Strategy<Value = PyValue> {
    leaf().prop_recursive(5, 64, 6, |inner| {
        prop_oneof![
            prop::collection::vec(inner.clone(), 0..5).prop_map(PyValue::List),
            prop::collection::vec((prop::sample::select(KEYS), inner), 0..6)
                .prop_map(|kv| PyValue::Dict(kv.into_iter().collect::<PyDict>())),
        ]
    })
}

fn visuals() -> impl Strategy<Value = PyValue> {
    prop::collection::vec(tree(), 0..4)
        .prop_map(|scenes| PyValue::Dict([("scenes", PyValue::List(scenes))].into_iter().collect()))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    #[test]
    fn validate_visuals_never_panics(data in visuals(), check in any::<bool>(), factory in any::<bool>()) {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/golden_lessons/fixtures/vislib_core");
        let public = root.join("_public");
        let fallback = root.join("_imeji_bg");
        let accents = vec!["check".to_owned(), "star".to_owned()];
        let opts = ValidateOptions {
            cue_count: Some(10),
            public_dir: &public,
            check_assets: check,
            skip_asset_check: false,
            fallback_bg_dir: &fallback,
            lane: if factory { "factory" } else { "creative" },
            accents: &accents,
        };
        // Lỗi (nếu có) phải là ngoại lệ Python mô phỏng, không phải loại khác.
        if let Err(err) = guardrails::validate_visuals(&data, &opts, &RealFs) {
            prop_assert!(matches!(err.py_exception_type(), Some("TypeError" | "AttributeError")), "{err}");
        }
    }

    #[test]
    fn text_rules_never_panic(v in tree()) {
        let _ = guardrails::strip_tags(&v);
        let _ = guardrails::japanese_outside_quotes(&v);
        let _ = guardrails::is_vietnamese(&v);
        let _ = guardrails::check_ink_text(&v);
        let _ = py_repr(&v);
        if let PyValue::Dict(d) = &v {
            let _ = guardrails::explanation_fields(d);
        }
        if let PyValue::List(lines) = &v {
            let _ = guardrails::check_script_lines(lines);
        }
    }

    #[test]
    fn word_count_never_exceeds_char_count(s in "\\PC{0,40}") {
        let v = PyValue::from(s.as_str());
        prop_assert!(guardrails::word_count(&v) <= py_len(&s));
    }

    #[test]
    fn float_repr_round_trips(x in any::<f64>().prop_filter("hữu hạn", |x| x.is_finite())) {
        let shown = py_float_repr(x);
        let back: f64 = shown.parse().map_err(|e| TestCaseError::fail(format!("{shown}: {e}")))?;
        prop_assert_eq!(back.to_bits(), x.to_bits(), "{}", shown);
    }

    #[test]
    fn round3_is_within_half_milli(x in -1.0e6f64..1.0e6) {
        prop_assert!((py_round(x, 3) - x).abs() <= 0.000_500_1);
    }

    #[test]
    fn strip_leaves_no_python_whitespace_at_edges(s in "[ \\t\\n\\x1c-\\x1f\u{3000}a-z]{0,20}") {
        let t = py_strip(&s);
        prop_assert!(!t.starts_with(py_isspace) && !t.ends_with(py_isspace));
    }
}
