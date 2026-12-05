//! Golden Chặng 4 · 4.3c PR 2: `tests/golden_lessons/fixtures/vislib_enrichment/expected.json`
//! (do `tools/gen_vislib_enrichment_golden.py` sinh từ Python, không sửa tay) chạy lại bằng `enrichment`.
//!
//! - Ca có `rust_expect: unsupported:D-A`: Rust phải trả `Unsupported`.
//! - Ca `ok`: kết quả phải bằng Python tuyệt đối (cấu trúc, kiểu số, thứ tự khóa).
//! - Ca `raises`: cùng loại ngoại lệ; thông điệp so từng ký tự khi golden có (`ValueError`/`KeyError`).
//! - `SFX_KINDS` trong golden phải bằng hằng của Rust (chống lệch khi Python đổi danh sách).

use std::path::{Path, PathBuf};

use izumi_vislib::assets_fs::RealFs;
use izumi_vislib::enrichment::{self as en, EnrichAudio, SpriteCtx, Utterance};
use izumi_vislib::presets::{outfits, PresetsState};
use izumi_vislib::py::py_str;
use izumi_vislib::{PyDict, PyValue, VislibError};

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden_lessons/fixtures")
}

fn load_root() -> PyDict {
    let path = fixture_dir().join("vislib_enrichment/expected.json");
    let text =
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("đọc {}: {e}", path.display()));
    match PyValue::from_json_str(&text) {
        Ok(PyValue::Dict(d)) => d,
        Ok(_) => panic!("expected.json phải là object"),
        Err(e) => panic!("parse {}: {e}", path.display()),
    }
}

/// Audio giả với hợp đồng list Python: chỉ số âm đếm từ cuối, ngoài biên là `None` (Python: `IndexError`).
struct FakeAudio(Vec<Utterance>);

impl EnrichAudio for FakeAudio {
    fn utterance(&self, i: i64) -> Option<Utterance> {
        let n = self.0.len() as i64;
        let idx = if i < 0 { i + n } else { i };
        if idx < 0 || idx >= n {
            None
        } else {
            Some(self.0[idx as usize].clone())
        }
    }
}

fn build_audio(v: Option<&PyValue>) -> Option<FakeAudio> {
    let d = v?.as_dict()?;
    let items = d.get("$fake_audio")?.as_list()?;
    Some(FakeAudio(
        items
            .iter()
            .map(|pair| {
                let p = pair.as_list().expect("cặp audio");
                Utterance {
                    id: p[0].as_str().expect("id audio").to_owned(),
                    start_s: p[1].as_number().expect("start_s audio"),
                }
            })
            .collect(),
    ))
}

fn kw<'a>(kwargs: &'a PyDict, k: &str) -> Option<&'a PyValue> {
    kwargs.get(k)
}

fn kw_int(kwargs: &PyDict, k: &str, default: i64) -> i64 {
    kw(kwargs, k)
        .and_then(PyValue::as_int_or_bool)
        .unwrap_or(default)
}

fn kw_str<'a>(kwargs: &'a PyDict, k: &str, default: &'a str) -> &'a str {
    kw(kwargs, k).and_then(PyValue::as_str).unwrap_or(default)
}

fn opt_str(v: Option<String>) -> PyValue {
    v.map_or(PyValue::None, PyValue::Str)
}

fn run(
    func: &str,
    args: &[PyValue],
    kwargs: &PyDict,
    ctx: &SpriteCtx<'_>,
) -> Result<PyValue, VislibError> {
    let audio = build_audio(kw(kwargs, "audio"));
    let audio_ref: Option<&dyn EnrichAudio> = audio.as_ref().map(|a| a as &dyn EnrichAudio);
    match func {
        "enrich_scene" => en::enrich_scene(
            &args[0],
            kw_int(kwargs, "index", 0),
            kw_str(kwargs, "outfit", "izumi_teacher"),
            audio_ref,
            ctx,
        ),
        "enrich_scenes" => en::enrich_scenes(
            &args[0],
            kw_str(kwargs, "outfit", "izumi_teacher"),
            audio_ref,
            ctx,
        ),
        "_round3" => Ok(PyValue::Float(en::round3_value(&args[0])?)),
        "_line_offset_s" => Ok(PyValue::Float(en::line_offset_s(
            &args[0],
            kw_int(kwargs, "line_idx", 0),
            audio_ref,
        )?)),
        "_utterance_for_line" => Ok(opt_str(en::utterance_for_line(
            &args[0],
            kw_int(kwargs, "line_idx", 0),
            audio_ref,
        )?)),
        "_append_sfx" => {
            let mut list = args[0]
                .as_list()
                .map(<[PyValue]>::to_vec)
                .unwrap_or_default();
            let at_s = kw(kwargs, "at_s").cloned().unwrap_or(PyValue::None);
            let kind = py_str(kw(kwargs, "kind").unwrap_or(&PyValue::None)).into_owned();
            let uid = kw(kwargs, "utterance_id");
            let dur = kw(kwargs, "duration_s").filter(|v| !v.is_none());
            let at_reveal = kw(kwargs, "at_reveal").is_some_and(PyValue::truthy);
            en::append_sfx(&mut list, &kind, &at_s, uid, dur, at_reveal)?;
            Ok(PyValue::List(list))
        }
        other => panic!("hàm golden không biết: {other}"),
    }
}

fn check_constants(root: &PyDict) {
    let c = root
        .get("constants")
        .and_then(PyValue::as_dict)
        .expect("expected.json có constants");
    let want: Vec<&str> = c
        .get("SFX_KINDS")
        .and_then(PyValue::as_list)
        .expect("thiếu SFX_KINDS")
        .iter()
        .map(|v| v.as_str().expect("SFX_KINDS là chuỗi"))
        .collect();
    assert_eq!(want, en::SFX_KINDS.to_vec(), "SFX_KINDS lệch Python");
}

#[test]
fn enrichment_golden_matches_python() {
    let root = load_root();
    check_constants(&root);
    let cases = root
        .get("cases")
        .and_then(PyValue::as_list)
        .expect("expected.json có cases");
    assert!(cases.len() >= 1000, "golden quá ít ca: {}", cases.len());

    let state = PresetsState::default();
    let real_outfit_dir = fixture_dir().join("../../../apps/opencut/apps/intro/public/izumi-vn");
    let outfit_list = outfits(&RealFs, &real_outfit_dir).expect("đọc danh sách trang phục");
    let public_dir = fixture_dir().join("vislib_core/_public");
    let ctx = SpriteCtx {
        presets: &state,
        outfits: &outfit_list,
        fs: &RealFs,
        public_dir: &public_dir,
    };

    let mut failures: Vec<String> = Vec::new();
    let mut n_da = 0usize;
    for case in cases {
        let c = case.as_dict().expect("ca là object");
        let id = c
            .get("id")
            .and_then(PyValue::as_str)
            .unwrap_or("?")
            .to_owned();
        let func = c
            .get("fn")
            .and_then(PyValue::as_str)
            .expect("fn")
            .to_owned();
        let args = c
            .get("args")
            .and_then(PyValue::as_list)
            .map(<[PyValue]>::to_vec)
            .unwrap_or_default();
        let kwargs = c
            .get("kwargs")
            .and_then(PyValue::as_dict)
            .cloned()
            .unwrap_or_default();
        let expect_da = c.get("rust_expect").and_then(PyValue::as_str) == Some("unsupported:D-A");
        let got = run(&func, &args, &kwargs, &ctx);

        if expect_da {
            n_da += 1;
            if !matches!(got, Err(VislibError::Unsupported { .. })) {
                failures.push(format!("{id}: kỳ vọng Unsupported (D-A), được {got:?}"));
            }
            continue;
        }
        if let Some(raises) = c.get("raises").and_then(PyValue::as_dict) {
            let want_type = raises.get("type").and_then(PyValue::as_str).unwrap_or("");
            match got {
                Err(e) => {
                    if e.py_exception_type() != Some(want_type) {
                        failures.push(format!("{id}: kỳ vọng {want_type}, được {e}"));
                    } else if let Some(msg) = raises.get("message").and_then(PyValue::as_str) {
                        if let VislibError::PyValueError(got_msg)
                        | VislibError::PyKeyError(got_msg) = &e
                        {
                            if got_msg != msg {
                                failures.push(format!("{id}: thông điệp {got_msg:?} != {msg:?}"));
                            }
                        }
                    }
                }
                Ok(v) => failures.push(format!("{id}: kỳ vọng {want_type}, được {v:?}")),
            }
            continue;
        }
        let want = c.get("ok").expect("ca ok có trường ok");
        match got {
            Ok(v) if &v == want => {}
            Ok(v) => failures.push(format!(
                "{id}: khác Python\n  rust: {v:?}\n  py:   {want:?}"
            )),
            Err(e) => failures.push(format!("{id}: lỗi {e}, Python trả kết quả")),
        }
    }
    assert!(n_da > 0, "không có ca D-A nào: golden đổi?");
    assert!(
        failures.is_empty(),
        "{} ca lệch (trong {}):\n{}",
        failures.len(),
        cases.len(),
        failures
            .iter()
            .take(20)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}
