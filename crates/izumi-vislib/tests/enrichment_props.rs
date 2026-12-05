//! Bất biến (proptest) của `enrichment` (Chặng 4 · 4.3c PR 2):
//! - không panic: mọi cảnh ngẫu nhiên cho `Ok` hoặc một lỗi có kiểu (`Unsupported`, `TypeError`, `AttributeError`...);
//! - SFX tự thêm cùng loại cách nhau ít nhất 0.25 giây (quy tắc dedupe của `_append_sfx`);
//! - khi `Ok`, danh sách SFX sắp không giảm theo `at_s`;
//! - mọi SFX thêm vào có `kind` thuộc `SFX_KINDS` và `source == "auto_enrich"`.

use std::path::{Path, PathBuf};

use izumi_vislib::assets_fs::RealFs;
use izumi_vislib::enrichment::{enrich_scene, EnrichAudio, SpriteCtx, Utterance, SFX_KINDS};
use izumi_vislib::presets::{outfits, PresetsState};
use izumi_vislib::{PyDict, PyValue, VislibError};
use proptest::prelude::*;

struct Audio;

impl EnrichAudio for Audio {
    fn utterance(&self, i: i64) -> Option<Utterance> {
        let items = ["u0", "u1", "u2", "u3", "u4", "u5"];
        let n = items.len() as i64;
        let idx = if i < 0 { i + n } else { i };
        if idx < 0 || idx >= n {
            return None;
        }
        Some(Utterance {
            id: items[idx as usize].to_owned(),
            start_s: idx as f64 * 1.75,
        })
    }
}

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden_lessons/fixtures")
}

const TEMPLATES: [&str; 8] = [
    "vn",
    "title",
    "compare",
    "grammar",
    "practice",
    "email",
    "cards",
    "custom_scene",
];

fn num() -> impl Strategy<Value = PyValue> {
    prop_oneof![
        (-1.0f64..12.0).prop_map(PyValue::Float),
        (0i64..6).prop_map(PyValue::Int),
    ]
}

fn sfx_entry() -> impl Strategy<Value = PyValue> {
    (0usize..SFX_KINDS.len(), num()).prop_map(|(k, at)| {
        let mut d = PyDict::new();
        d.insert("kind", PyValue::from(SFX_KINDS[k]));
        d.insert("at_s", at);
        PyValue::Dict(d)
    })
}

fn scene() -> impl Strategy<Value = PyValue> {
    (
        0usize..TEMPLATES.len(),
        proptest::option::of(0i64..5),
        proptest::collection::vec((0.0f64..5.0).prop_map(PyValue::Float), 0..5),
        proptest::option::of(0.0f64..10.0),
        proptest::collection::vec(sfx_entry(), 0..6),
        any::<bool>(),
        any::<bool>(),
    )
        .prop_map(|(t, cue, beats, dur, sfx, accent, chalk)| {
            let mut sc = PyDict::new();
            sc.insert("template", PyValue::from(TEMPLATES[t]));
            if let Some(c) = cue {
                sc.insert("cue", PyValue::Int(c));
            }
            let mut anchor = PyDict::new();
            anchor.insert("beats", PyValue::List(beats));
            if let Some(d) = dur {
                anchor.insert("duration_s", PyValue::Float(d));
            }
            sc.insert("anchor", PyValue::Dict(anchor));
            sc.insert(
                "options",
                PyValue::List(vec![PyValue::from("a"), PyValue::from("b")]),
            );
            sc.insert("accent", PyValue::Bool(accent));
            if chalk {
                let mut board = PyDict::new();
                board.insert("style", PyValue::from("chalkboard"));
                sc.insert("board", PyValue::Dict(board));
            }
            sc.insert("sfx", PyValue::List(sfx));
            PyValue::Dict(sc)
        })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    #[test]
    fn enrich_scene_invariants(index in 0i64..4, sc in scene()) {
        let state = PresetsState::default();
        let real_outfit_dir = fixture_dir().join("../../../apps/opencut/apps/intro/public/izumi-vn");
        let outfit_list = outfits(&RealFs, &real_outfit_dir).expect("đọc trang phục");
        let public_dir = fixture_dir().join("vislib_core/_public");
        let ctx = SpriteCtx {
            presets: &state,
            outfits: &outfit_list,
            fs: &RealFs,
            public_dir: &public_dir,
        };
        let before = sc.clone();
        match enrich_scene(&sc, index, "izumi_teacher", Some(&Audio), &ctx) {
            Err(VislibError::Unsupported { .. })
            | Err(VislibError::PyTypeError { .. })
            | Err(VislibError::PyValueError(_))
            | Err(VislibError::PyKeyError(_)) => {}
            Err(other) => prop_assert!(false, "lỗi ngoài dự kiến: {other}"),
            Ok(out) => {
                prop_assert_eq!(&sc, &before, "đầu vào bị đổi");
                let PyValue::Dict(d) = out else {
                    return Err(TestCaseError::fail("kết quả không phải dict"));
                };
                let Some(sfx) = d.get("sfx").and_then(PyValue::as_list) else {
                    return Ok(());
                };
                let mut last = f64::NEG_INFINITY;
                for e in sfx {
                    let at = e
                        .as_dict()
                        .and_then(|x| x.get("at_s"))
                        .and_then(PyValue::as_number)
                        .unwrap_or(f64::NAN);
                    prop_assert!(at >= last, "sfx không sắp: {at} sau {last}");
                    last = at;
                }
                let auto: Vec<(String, f64)> = sfx
                    .iter()
                    .filter_map(|e| e.as_dict())
                    .filter(|x| x.get("source").and_then(PyValue::as_str) == Some("auto_enrich"))
                    .map(|x| {
                        let kind = x.get("kind").and_then(PyValue::as_str).unwrap_or("").to_owned();
                        let at = x.get("at_s").and_then(PyValue::as_number).unwrap_or(f64::NAN);
                        (kind, at)
                    })
                    .collect();
                for (kind, _) in &auto {
                    prop_assert!(SFX_KINDS.contains(&kind.as_str()), "loại lạ: {kind}");
                }
                for i in 0..auto.len() {
                    for j in (i + 1)..auto.len() {
                        if auto[i].0 == auto[j].0 {
                            prop_assert!(
                                (auto[i].1 - auto[j].1).abs() >= 0.25,
                                "SFX {} trùng: {} và {}",
                                auto[i].0,
                                auto[i].1,
                                auto[j].1
                            );
                        }
                    }
                }
            }
        }
    }
}
