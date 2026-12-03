//! Cầu nối schema: gate Rust KHÔNG được chấp nhận `storyboard.json` mà schema chung từ chối.
//!
//! `schemas/storyboard.schema.json` được xuất từ mô hình Pydantic của gate Python bằng
//! `tools/gen_storyboard_schema.py` (nguồn sự thật về CẤU TRÚC). Schema chỉ diễn đạt kiểu, enum, bắt buộc và
//! giới hạn số; các luật liên trường (neo thời gian, overlay bị cấm, furigana...) nằm trong gate nên Rust được
//! phép nghiêm hơn schema, nhưng không bao giờ được lỏng hơn.
//!
//! Hai cách kiểm: (1) mọi ca parity có sẵn; (2) property test đột biến một trường của storyboard hợp lệ
//! thành giá trị JSON tuỳ ý. Nếu schema từ chối mà Rust cho qua thì test fail kèm ví dụ nhỏ nhất.

use std::fs;
use std::path::PathBuf;
use std::sync::LazyLock;

use izumi_gate::report::Severity;
use izumi_gate::storyboard::validate_storyboard_text;
use jsonschema::Validator;
use proptest::prelude::*;
use serde_json::{json, Value};

const SCHEMA_TEXT: &str = include_str!("../../../schemas/storyboard.schema.json");

static VALIDATOR: LazyLock<Validator> = LazyLock::new(|| {
    let schema: Value = serde_json::from_str(SCHEMA_TEXT).expect("schema là JSON hợp lệ");
    jsonschema::validator_for(&schema).expect("schema biên dịch được")
});

/// Giống bước chuẩn bị của gate Python: thiếu `lesson_id` thì gate tự điền (tên thư mục bài).
fn with_gate_defaults(instance: &Value) -> Value {
    let mut out = instance.clone();
    if let Some(obj) = out.as_object_mut() {
        obj.entry("lesson_id").or_insert_with(|| json!("lesson"));
    }
    out
}

fn schema_accepts(instance: &Value) -> bool {
    VALIDATOR.is_valid(&with_gate_defaults(instance))
}

fn rust_rejects(instance: &Value) -> bool {
    let (_, violations) = validate_storyboard_text(&instance.to_string(), None);
    violations.iter().any(|v| v.severity == Severity::Error)
}

fn assert_rust_not_looser(instance: &Value, label: &str) {
    if !schema_accepts(instance) {
        assert!(
            rust_rejects(instance),
            "{label}: schema từ chối nhưng gate Rust cho qua:\n{instance:#}"
        );
    }
}

fn valid_base() -> Value {
    let scene = |i: usize, component: &str| {
        json!({
            "scene_id": format!("s{i:02}"),
            "background": "bg",
            "main_component": component,
            "overlay": ["dust_particles"],
            "anchor": format!("u{i:02}"),
            "text_lines": [format!("Bài {i}")]
        })
    };
    json!({
        "lesson_id": "x",
        "level": "N2",
        "profile": "grammar",
        "aspect": "16:9",
        "scenes": [scene(0, "title_card"), scene(1, "cards")]
    })
}

#[test]
fn base_storyboard_is_accepted_by_schema_and_rust() {
    let base = valid_base();
    assert!(
        schema_accepts(&base),
        "storyboard cơ sở phải hợp lệ theo schema"
    );
    assert!(
        !rust_rejects(&base),
        "storyboard cơ sở phải hợp lệ theo Rust"
    );
}

#[test]
fn schema_text_matches_expected_shape() {
    let schema: Value = serde_json::from_str(SCHEMA_TEXT).expect("json");
    assert_eq!(schema["required"], json!(["lesson_id", "scenes"]));
    assert_eq!(schema["properties"]["scenes"]["minItems"], json!(2));
}

#[test]
fn rust_is_never_looser_than_schema_on_parity_cases() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/parity");
    let mut checked = 0;
    for entry in fs::read_dir(&dir).expect("read parity dir").flatten() {
        let path = entry.path().join("storyboard.json");
        let Ok(raw) = fs::read_to_string(&path) else {
            continue;
        };
        let Ok(instance) = serde_json::from_str::<Value>(&raw) else {
            continue; // ca invalid_json: không phải JSON nên không có gì để so
        };
        assert_rust_not_looser(&instance, &entry.file_name().to_string_lossy());
        checked += 1;
    }
    assert!(checked >= 60, "chỉ kiểm được {checked} ca parity");
}

/// Các lỗ hổng do cầu nối tìm ra lần đầu (Rust từng cho qua kiểu sai / `null`); giữ lại làm ca cố định.
#[test]
fn rust_rejects_wrong_types_the_schema_rejects() {
    let cases: &[(Option<usize>, &str, Value)] = &[
        (None, "profile", json!([true])),
        (None, "profile", Value::Null),
        (None, "level", Value::Null),
        (None, "lane", Value::Null),
        (None, "aspect", Value::Null),
        (None, "style_recipe", json!(3)),
        (None, "creative_direction", json!("x")),
        (Some(0), "notes", Value::Null),
        (Some(0), "outfit", json!(1)),
        (Some(0), "accent_anchor", json!([])),
        (Some(0), "custom_component", json!(true)),
        (Some(0), "accent_pos", json!([1, 2])),
        (Some(0), "image_prompt", json!(5)),
        (Some(0), "image_prompts", json!("x")),
        (Some(0), "sfx_prompts", json!([1])),
    ];
    for (scene, field, value) in cases {
        let mutated = mutate(&valid_base(), *scene, field, Some(value.clone()));
        assert!(!schema_accepts(&mutated), "{field}: schema phải từ chối");
        assert!(rust_rejects(&mutated), "{field}: Rust phải từ chối");
    }
}

/// Các trường cấp cảnh có trong schema (lấy từ schema để không chép tay danh sách).
fn scene_fields() -> Vec<String> {
    let schema: Value = serde_json::from_str(SCHEMA_TEXT).expect("json");
    schema["$defs"]["StoryboardScene"]["properties"]
        .as_object()
        .map(|o| o.keys().cloned().collect())
        .unwrap_or_default()
}

fn top_fields() -> Vec<String> {
    let schema: Value = serde_json::from_str(SCHEMA_TEXT).expect("json");
    schema["properties"]
        .as_object()
        .map(|o| o.keys().filter(|&k| k != "scenes").cloned().collect())
        .unwrap_or_default()
}

fn arb_leaf() -> impl Strategy<Value = Value> {
    prop_oneof![
        Just(Value::Null),
        Just(json!(true)),
        Just(json!(0)),
        Just(json!(-1)),
        Just(json!(1.5)),
        Just(json!(3)),
        Just(json!("")),
        Just(json!("x")),
        Just(json!("N2")),
        Just(json!("16:9")),
        Just(json!("hook")),
        Just(json!("cards")),
    ]
}

fn arb_value() -> impl Strategy<Value = Value> {
    arb_leaf().prop_recursive(2, 6, 3, |inner| {
        prop_oneof![
            prop::collection::vec(inner.clone(), 0..3).prop_map(Value::Array),
            prop::collection::vec(("[a-z]{1,4}", inner), 0..3)
                .prop_map(|kv| Value::Object(kv.into_iter().collect())),
        ]
    })
}

/// Đột biến một trường: thay bằng giá trị tuỳ ý, hoặc xoá (`None`).
fn mutate(base: &Value, scene: Option<usize>, field: &str, replacement: Option<Value>) -> Value {
    let mut out = base.clone();
    let target = match scene {
        Some(i) => out["scenes"][i].as_object_mut(),
        None => out.as_object_mut(),
    };
    if let Some(obj) = target {
        match replacement {
            Some(v) => {
                obj.insert(field.to_string(), v);
            }
            None => {
                obj.remove(field);
            }
        }
    }
    out
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(768))]

    #[test]
    fn rust_never_accepts_scene_field_mutations_the_schema_rejects(
        scene in 0usize..2,
        field_idx in 0usize..64,
        replacement in prop::option::of(arb_value()),
    ) {
        let fields = scene_fields();
        let field = &fields[field_idx % fields.len()];
        let mutated = mutate(&valid_base(), Some(scene), field, replacement);
        assert_rust_not_looser(&mutated, &format!("scenes[{scene}].{field}"));
    }

    #[test]
    fn rust_never_accepts_top_level_mutations_the_schema_rejects(
        field_idx in 0usize..64,
        replacement in prop::option::of(arb_value()),
    ) {
        let fields = top_fields();
        let field = &fields[field_idx % fields.len()];
        let mutated = mutate(&valid_base(), None, field, replacement);
        assert_rust_not_looser(&mutated, field);
    }
}
