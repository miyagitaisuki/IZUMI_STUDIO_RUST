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

// ---------------------------------------------------------------- PR 2: boards, effects_menu, asset_index, TimePoint

use std::sync::atomic::{AtomicUsize, Ordering};

use izumi_vislib::asset_index::{self, IMAGES};
use izumi_vislib::boards::{self, CHALK_LINE_STEP, CHALK_MAX_SIZE};
use izumi_vislib::{effects_menu, TimePoint, VislibError};

/// Giá trị có cả tuple (đầu vào kiểu `make_visuals.py`) và `TimePoint`.
fn board_value() -> impl Strategy<Value = PyValue> {
    let leaf = prop_oneof![
        leaf(),
        ("u[0-9]{2}", 0i64..20, 0.0f64..60.0)
            .prop_map(|(u, c, a)| PyValue::TimePoint(Box::new(TimePoint::new(u, c, a)))),
    ];
    leaf.prop_recursive(4, 48, 5, |inner| {
        prop_oneof![
            prop::collection::vec(inner.clone(), 0..5).prop_map(PyValue::Tuple),
            prop::collection::vec(inner.clone(), 0..5).prop_map(PyValue::List),
            prop::collection::vec((prop::sample::select(KEYS), inner), 0..4)
                .prop_map(|kv| PyValue::Dict(kv.into_iter().collect::<PyDict>())),
        ]
    })
}

fn is_python_error(err: &VislibError) -> bool {
    matches!(
        err.py_exception_type(),
        Some("TypeError" | "ValueError" | "IndexError" | "KeyError")
    ) || matches!(err, VislibError::Unsupported { .. })
}

fn ink_text() -> impl Strategy<Value = String> {
    "[あいうえお漢字日本語かきくけこ ]{0,40}"
}

fn time_value() -> impl Strategy<Value = PyValue> {
    prop_oneof![
        (0.0f64..100.0).prop_map(PyValue::Float),
        (0i64..100).prop_map(PyValue::Int),
        "u[0-9]{2}".prop_map(PyValue::from),
        ("u[0-9]{2}", 0.0f64..5.0)
            .prop_map(|(u, o)| PyValue::Tuple(vec![PyValue::from(u), PyValue::Float(o)])),
    ]
}

fn scene_value() -> impl Strategy<Value = PyValue> {
    let overlay = prop_oneof![
        Just(PyValue::None),
        prop::sample::select(guardrails::OVERLAY_KINDS).prop_map(PyValue::from),
        prop::collection::vec(prop::sample::select(guardrails::OVERLAY_KINDS), 0..4)
            .prop_map(|v| PyValue::List(v.into_iter().map(PyValue::from).collect())),
    ];
    let component = prop::sample::select(&["grammar", "email", "doc", "vn", "chalkboard"][..]);
    let accent = prop_oneof![
        Just(PyValue::None),
        prop::sample::select(&["check", "star", "cross", "badge_aha", ""][..])
            .prop_map(PyValue::from),
        (0i64..3).prop_map(PyValue::Int),
    ];
    (overlay, component, accent).prop_map(|(o, c, a)| {
        PyValue::Dict(
            [
                ("overlay", o),
                ("main_component", PyValue::from(c)),
                ("accent", a),
            ]
            .into_iter()
            .collect(),
        )
    })
}

static TREE_ID: AtomicUsize = AtomicUsize::new(0);

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    #[test]
    fn boards_never_panic(
        name in prop::sample::select(boards::FUNCTIONS),
        args in prop::collection::vec(board_value(), 0..6),
        kwargs in prop::collection::vec((prop::sample::select(&["title", "items", "mode", "rows", "result"][..]), board_value()), 0..2),
    ) {
        let kwargs: PyDict = kwargs.into_iter().collect();
        if let Err(err) = boards::call(name, &args, &kwargs) {
            prop_assert!(is_python_error(&err), "{err}");
        }
    }

    #[test]
    fn chalk_layout_invariants(
        rows in prop::collection::vec((any::<bool>(), ink_text(), time_value()), 0..20),
    ) {
        let items: Vec<PyValue> = rows
            .iter()
            .map(|(kanji, text, t)| {
                let text = PyValue::from(text.as_str());
                if *kanji {
                    PyValue::Tuple(vec!["kanji".into(), text, "かな".into(), t.clone()])
                } else {
                    PyValue::Tuple(vec!["write".into(), text, t.clone()])
                }
            })
            .collect();
        let out = boards::chalk(&items).map_err(|e| TestCaseError::fail(e.to_string()))?;
        prop_assert_eq!(out.len(), items.len());
        let mut y = 0.2_f64;
        for (entry, (kanji, _, _)) in out.iter().zip(&rows) {
            let d = entry.as_dict().ok_or_else(|| TestCaseError::fail("không phải dict"))?;
            if *kanji {
                continue;
            }
            prop_assert_eq!(d.get("y"), Some(&PyValue::Float(y)));
            let size = d.get("size").and_then(PyValue::as_number).unwrap_or(-1.0);
            prop_assert!(size > 0.0 && size <= CHALK_MAX_SIZE, "size {}", size);
            y += CHALK_LINE_STEP;
        }
    }

    #[test]
    fn effect_warnings_start_with_ceiling(scenes in prop::collection::vec(scene_value(), 0..14)) {
        let ceiling = effects_menu::ceiling_warnings(&scenes).map_err(|e| TestCaseError::fail(e.to_string()))?;
        let all = effects_menu::effect_warnings(&scenes).map_err(|e| TestCaseError::fail(e.to_string()))?;
        prop_assert!(all.len() >= ceiling.len());
        prop_assert_eq!(&all[..ceiling.len()], ceiling.as_slice());
    }

    #[test]
    fn timepoint_json_round_trip(
        u in "\\PC{0,8}", cue in -5i64..1000, abs_s in -1.0e4f64..1.0e4, offset in -5.0f64..5.0,
        word in proptest::option::of("[a-z0-9]{0,4}"), resolved in any::<bool>(),
    ) {
        let mut tp = TimePoint::new(u, cue, abs_s);
        tp.offset_s = offset;
        tp.word_id = word;
        tp.resolved = resolved;
        let v = PyValue::TimePoint(Box::new(tp));
        let text = serde_json::to_string(&v).map_err(|e| TestCaseError::fail(e.to_string()))?;
        let back = PyValue::from_json_str(&text).map_err(|e| TestCaseError::fail(e.to_string()))?.untag();
        prop_assert_eq!(back, v);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(40))]

    #[test]
    fn scan_group_unique_stems_and_sorted(
        files in prop::collection::vec(("[a-c]{1,2}(/[a-c]{1,2})?", prop::sample::select(&[".webp", ".png", ".PNG", ".jpg", ".txt", ""][..])), 0..20),
    ) {
        let id = TREE_ID.fetch_add(1, Ordering::Relaxed);
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("vislib_scan_prop_{id}"));
        if root.exists() {
            std::fs::remove_dir_all(&root).map_err(|e| TestCaseError::fail(e.to_string()))?;
        }
        std::fs::create_dir_all(&root).map_err(|e| TestCaseError::fail(e.to_string()))?;
        for (stem, ext) in &files {
            let path = root.join(format!("{stem}{ext}"));
            if let Some(parent) = path.parent() {
                // Một tên có thể vừa là file vừa là thư mục trong dữ liệu ngẫu nhiên: bỏ qua ca đó.
                if std::fs::create_dir_all(parent).is_err() {
                    continue;
                }
            }
            if !path.is_dir() {
                let _ = std::fs::write(&path, b"");
            }
        }
        let got = asset_index::scan_group(&root, IMAGES, &[]).map_err(|e| TestCaseError::fail(e.to_string()))?;
        let rels: Vec<&str> = got.iter().map(|f| f.rel.as_str()).collect();
        let mut sorted = rels.clone();
        sorted.sort_unstable();
        prop_assert_eq!(&rels, &sorted);
        let stems: std::collections::HashSet<String> = rels
            .iter()
            .map(|r| r.rsplit_once('.').map_or(*r, |(s, _)| s).to_lowercase())
            .collect();
        let n = rels.len();
        // Windows không phân biệt hoa thường: `a.png` và `a.PNG` là một file; Linux có thể giữ cả hai đuôi
        // khác chữ hoa nhưng khóa (rel bỏ đuôi) vẫn trùng nên chỉ còn một.
        prop_assert_eq!(stems.len(), n);
        let _ = std::fs::remove_dir_all(&root);
    }
}
