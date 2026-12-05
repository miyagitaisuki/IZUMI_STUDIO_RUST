//! Golden 4.3b (PR 1): ca `timelock` trong `tests/golden_lessons/fixtures/vislib_core/timelock/expected.json`
//! (do `tools/gen_vislib_core_golden.py` sinh từ Python, không sửa tay) chạy lại bằng Rust.
//!
//! Chưa phủ (PR 2, sẽ được đếm và in ra): `parse_script_lines`, `load_lesson_dir`, `save_text`, và `manifest_ops`
//! có nguồn khác `direct` (loader đọc file, `from_audio_queries`, `from_script_fallback`, `from_project`,
//! `from_timeline`, `from_audio_manifest`).

use std::path::PathBuf;

use izumi_vislib::timelock::{
    self, AudioManifest, ManifestOptions, TimeInterpolator, Utterance, UtteranceRef, WordRef,
    WordTiming,
};
use izumi_vislib::{PyDict, PyValue, VislibError};

/// Một ca golden đã giải mã.
struct Case {
    id: String,
    func: String,
    args: Vec<PyValue>,
    kwargs: PyDict,
    ok: Option<PyValue>,
    raises: Option<PyDict>,
}

fn expected_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("tests/golden_lessons/fixtures/vislib_core/timelock/expected.json")
}

fn load_cases() -> Vec<Case> {
    let path = expected_path();
    let text =
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("đọc {}: {e}", path.display()));
    let root =
        PyValue::from_json_str(&text).unwrap_or_else(|e| panic!("parse {}: {e}", path.display()));
    let root = root.as_dict().expect("expected.json là object");
    assert_eq!(
        root.get("module").and_then(PyValue::as_str),
        Some("timelock")
    );
    root.get("cases")
        .and_then(PyValue::as_list)
        .expect("có cases")
        .iter()
        .map(|c| {
            let c = c.as_dict().expect("ca là object");
            let str_of = |k: &str| c.get(k).and_then(PyValue::as_str).expect(k).to_owned();
            Case {
                id: str_of("id"),
                func: str_of("fn"),
                args: match c.get("args") {
                    Some(PyValue::List(a)) => a.iter().cloned().map(PyValue::untag).collect(),
                    _ => Vec::new(),
                },
                kwargs: match c.get("kwargs") {
                    Some(PyValue::Dict(d)) => d.clone(), // CLONE_REASON: test đọc một lần, giữ bản sở hữu.
                    _ => PyDict::new(),
                },
                ok: c.get("ok").cloned().map(PyValue::untag), // CLONE_REASON: như trên.
                raises: c.get("raises").and_then(PyValue::as_dict).cloned(), // CLONE_REASON: như trên.
            }
        })
        .collect()
}

/// Ca thuộc phạm vi PR 1 (chạy được bằng API trong bộ nhớ).
fn in_pr1(case: &Case) -> bool {
    match case.func.as_str() {
        "parse_script_lines" | "load_lesson_dir" | "save_text" => false,
        "manifest_ops" => {
            arg(case, 0)
                .and_then(PyValue::as_dict)
                .and_then(|d| d.get("from"))
                .and_then(PyValue::as_str)
                == Some("direct")
        }
        _ => true,
    }
}

fn arg(case: &Case, i: usize) -> Option<&PyValue> {
    case.args.get(i)
}

fn num(v: &PyValue) -> f64 {
    v.as_number().expect("số")
}

fn list_of(v: Option<&PyValue>) -> &[PyValue] {
    v.and_then(PyValue::as_list).unwrap_or(&[])
}

fn str_field<'a>(v: &'a PyValue, key: &str) -> &'a str {
    v.as_dict()
        .and_then(|d| d.get(key))
        .and_then(PyValue::as_str)
        .expect(key)
}

fn f64_or(v: Option<&PyValue>, default: f64) -> f64 {
    v.and_then(PyValue::as_number).unwrap_or(default)
}

fn wt_from(v: &PyValue) -> WordTiming {
    let d = v.as_dict().expect("từ là object");
    WordTiming {
        id: str_field(v, "id").to_owned(),
        text: str_field(v, "text").to_owned(),
        start_s: num(d.get("start_s").expect("start_s")),
        end_s: num(d.get("end_s").expect("end_s")),
        interpolated: d.get("interpolated").is_some_and(PyValue::truthy),
    }
}

fn utt_from(v: &PyValue) -> Utterance {
    let d = v.as_dict().expect("câu là object");
    let cue = d.get("cue").and_then(PyValue::as_int_strict).expect("cue");
    let text_or = |k: &str, default: &str| {
        d.get(k)
            .and_then(PyValue::as_str)
            .unwrap_or(default)
            .to_owned()
    };
    Utterance {
        id: str_field(v, "id").to_owned(),
        line_id: text_or("line_id", "L001"),
        cue,
        orig_cue: d
            .get("orig_cue")
            .and_then(PyValue::as_int_strict)
            .unwrap_or(cue),
        role: text_or("role", "1"),
        start_s: num(d.get("start_s").expect("start_s")),
        end_s: num(d.get("end_s").expect("end_s")),
        text: text_or("text", ""),
        vi: text_or("vi", ""),
        words: list_of(d.get("words")).iter().map(wt_from).collect(),
        moras: list_of(d.get("moras")).iter().map(wt_from).collect(),
    }
}

fn dict_list(items: impl Iterator<Item = PyDict>) -> PyValue {
    PyValue::List(items.map(PyValue::Dict).collect())
}

fn interp_out(it: &TimeInterpolator, probes: &[PyValue]) -> PyValue {
    let mut d = PyDict::new();
    d.insert(
        "xs",
        PyValue::List(it.xs.iter().map(|x| PyValue::Float(*x)).collect()),
    );
    d.insert(
        "ys",
        PyValue::List(it.ys.iter().map(|y| PyValue::Float(*y)).collect()),
    );
    d.insert(
        "values",
        PyValue::List(
            probes
                .iter()
                .map(|p| PyValue::Float(it.interpolate(num(p))))
                .collect(),
        ),
    );
    PyValue::Dict(d)
}

/// `_exc` của generator: `type` luôn có; `message` chỉ cho ValueError và KeyError.
fn exc_dict(e: &VislibError) -> PyDict {
    let mut d = PyDict::new();
    let ty = e.py_exception_type().unwrap_or("Unsupported");
    d.insert("type", PyValue::Str(ty.to_owned()));
    if ty == "ValueError" || ty == "KeyError" {
        d.insert("message", PyValue::Str(e.to_string()));
    }
    d
}

/// `_outcome`: `{"ok": v}` hoặc `{"raises": {...}}`.
fn outcome(r: Result<PyValue, VislibError>) -> PyValue {
    let mut d = PyDict::new();
    match r {
        Ok(v) => d.insert("ok", v),
        Err(e) => d.insert("raises", PyValue::Dict(exc_dict(&e))),
    }
    PyValue::Dict(d)
}

fn uref(v: &PyValue) -> UtteranceRef {
    match v {
        PyValue::Str(s) => UtteranceRef::Id(s.clone()), // CLONE_REASON: `UtteranceRef` sở hữu chuỗi.
        other => UtteranceRef::Cue(other.as_int_strict().expect("uid là str hoặc int")),
    }
}

fn uref_opt(op: &PyValue, key: &str) -> Option<UtteranceRef> {
    op.as_dict()
        .and_then(|d| d.get(key))
        .filter(|v| !v.is_none())
        .map(uref)
}

fn word_ref(v: &PyValue) -> WordRef {
    match v {
        PyValue::Str(s) => WordRef::Text(s.clone()), // CLONE_REASON: `WordRef` sở hữu chuỗi.
        other => WordRef::Index(other.as_int_strict().expect("word_ref là str hoặc int")),
    }
}

fn op_field<'a>(op: &'a PyValue, key: &str) -> Option<&'a PyValue> {
    op.as_dict().and_then(|d| d.get(key))
}

fn tracker_call(tr: &timelock::VoiceoverTracker, c: &PyValue) -> Result<PyValue, VislibError> {
    let name = str_field(c, "call");
    Ok(match name {
        "duration" => PyValue::Float(tr.duration),
        "time_of_bookmark" => PyValue::Float(tr.time_of_bookmark(str_field(c, "mark"))?),
        "time_until_bookmark" => PyValue::Float(
            tr.time_until_bookmark(str_field(c, "mark"), f64_or(op_field(c, "from_s"), 0.0))?,
        ),
        "remaining" => PyValue::Float(tr.get_remaining_duration(
            f64_or(op_field(c, "elapsed_s"), 0.0),
            f64_or(op_field(c, "buff"), 0.0),
        )),
        "point_at_bookmark" => PyValue::Dict(
            tr.point_at_bookmark(str_field(c, "mark"), f64_or(op_field(c, "offset_s"), 0.0))?
                .to_dict(None),
        ),
        "point_at_text" => PyValue::Dict(
            tr.point_at_text(str_field(c, "text"), f64_or(op_field(c, "offset_s"), 0.0))
                .to_dict(None),
        ),
        "bookmarks" => PyValue::List(
            tr.bookmark_times
                .keys()
                .map(|k| PyValue::Str(k.clone())) // CLONE_REASON: `PyValue` sở hữu chuỗi.
                .collect(),
        ),
        other => panic!("lời gọi tracker lạ: {other}"),
    })
}

fn manifest_op(man: &AudioManifest, op: &PyValue) -> Result<PyValue, VislibError> {
    let uid = || uref(op_field(op, "uid").expect("uid"));
    Ok(match str_field(op, "op") {
        "at" => PyValue::Dict(
            man.at(&uid(), f64_or(op_field(op, "offset_s"), 0.0))?
                .to_dict(None),
        ),
        "utterance" => PyValue::Dict(man.utterance(&uid())?.to_dict()),
        "span" => PyValue::Dict(
            man.span(
                &uref(op_field(op, "start").expect("start")),
                uref_opt(op, "end").as_ref(),
            )?
            .to_dict(),
        ),
        "word" => PyValue::Dict(
            man.word(
                &uid(),
                &word_ref(op_field(op, "word_ref").expect("word_ref")),
            )?
            .to_dict(None),
        ),
        "manifest_to_dict" => PyValue::Dict(man.to_dict()),
        "track" => {
            let tr = man.track(
                &uref(op_field(op, "start").expect("start")),
                uref_opt(op, "end").as_ref(),
            )?;
            let calls = list_of(op_field(op, "calls"));
            PyValue::List(
                calls
                    .iter()
                    .map(|c| outcome(tracker_call(&tr, c)))
                    .collect(),
            )
        }
        other => panic!("thao tác manifest lạ: {other}"),
    })
}

fn manifest_ops(case: &Case) -> Result<PyValue, VislibError> {
    let src = arg(case, 0).expect("nguồn");
    let utterances: Vec<Utterance> = list_of(src.as_dict().and_then(|d| d.get("utterances")))
        .iter()
        .map(utt_from)
        .collect();
    let d = src.as_dict().expect("nguồn là object");
    let by_old: Vec<(i64, Vec<i64>)> = match d.get("by_old").and_then(PyValue::as_dict) {
        Some(m) => m
            .iter()
            .map(|(k, v)| {
                let key = k.parse::<i64>().expect("khóa by_old là số nguyên");
                let cues = list_of(Some(v))
                    .iter()
                    .map(|c| c.as_int_strict().expect("cue"))
                    .collect();
                (key, cues)
            })
            .collect(),
        None => Vec::new(),
    };
    let opts = ManifestOptions {
        lesson: d
            .get("lesson")
            .and_then(PyValue::as_str)
            .unwrap_or("")
            .to_owned(),
        duration_s: d.get("duration_s").and_then(PyValue::as_number),
        body_offset_s: f64_or(d.get("body_offset_s"), 0.0),
        resolved: d.get("resolved").is_none_or(PyValue::truthy),
        by_old,
        ..ManifestOptions::default()
    };
    let man = AudioManifest::new(utterances, opts);
    Ok(PyValue::List(
        list_of(arg(case, 1))
            .iter()
            .map(|op| outcome(manifest_op(&man, op)))
            .collect(),
    ))
}

fn run(case: &Case) -> Result<PyValue, VislibError> {
    let text = |i: usize| arg(case, i).and_then(PyValue::as_str).unwrap_or("");
    match case.func.as_str() {
        "clean_text_for_tts" => Ok(PyValue::Str(timelock::clean_text_for_tts(text(0)))),
        "normalize_utterance_index" => Ok(match arg(case, 0) {
            // Python: bool -> None; int -> chính nó (không qua regex); chuỗi -> parse như `u01`/`L001`.
            Some(PyValue::Bool(_)) => PyValue::None,
            Some(PyValue::Int(i)) => PyValue::Int(*i),
            _ => match timelock::normalize_utterance_index(text(0))? {
                Some(i) => PyValue::Int(i),
                None => PyValue::None,
            },
        }),
        "audio_query_duration" => Ok(PyValue::Float(timelock::audio_query_duration(
            arg(case, 0).expect("aq"),
        )?)),
        "mora_timings" | "moras_from_audio_query" => {
            let aq = arg(case, 0).expect("aq");
            let start = f64_or(case.kwargs.get("utterance_start_s").or(arg(case, 1)), 0.0);
            let timings = if case.func == "mora_timings" {
                timelock::mora_timings_from_audio_query(aq, start)?
            } else {
                timelock::moras_from_audio_query(aq, start)?
            };
            Ok(dict_list(timings.iter().map(WordTiming::to_dict)))
        }
        "interpolator" => {
            let boundaries: Vec<WordTiming> = list_of(arg(case, 1)).iter().map(wt_from).collect();
            let it = TimeInterpolator::from_boundaries(
                text(0),
                &boundaries,
                num(arg(case, 2).expect("start_s")),
                num(arg(case, 3).expect("end_s")),
                arg(case, 4).is_some_and(PyValue::truthy),
            );
            Ok(interp_out(&it, list_of(arg(case, 5))))
        }
        "interpolator_raw" => {
            let xs: Vec<f64> = list_of(arg(case, 0)).iter().map(num).collect();
            let ys: Vec<f64> = list_of(arg(case, 1)).iter().map(num).collect();
            let it = TimeInterpolator::new(xs, ys);
            Ok(interp_out(&it, list_of(arg(case, 2))))
        }
        "interpolate_words" => {
            let u = utt_from(arg(case, 0).expect("câu"));
            Ok(dict_list(
                timelock::interpolate_words(&u)
                    .iter()
                    .map(WordTiming::to_dict),
            ))
        }
        "attach_words" => {
            let mut utts: Vec<Utterance> = list_of(arg(case, 0)).iter().map(utt_from).collect();
            let words = list_of(arg(case, 1));
            timelock::attach_words(&mut utts, words)?;
            Ok(dict_list(utts.iter().map(Utterance::to_dict)))
        }
        "manifest_ops" => manifest_ops(case),
        other => panic!("timelock: hàm lạ {other}"),
    }
}

#[test]
fn timelock_golden() {
    let cases = load_cases();
    let mut failures = Vec::new();
    let mut ran = 0usize;
    let mut skipped = 0usize;
    for case in &cases {
        if !in_pr1(case) {
            skipped += 1;
            continue;
        }
        ran += 1;
        let got = run(case);
        match (&case.ok, &case.raises, got) {
            (Some(want), _, Ok(got)) if *want == got => {}
            (Some(want), _, got) => failures.push(format!(
                "{} ({}): muốn {want:?}\n    được {got:?}",
                case.id, case.func
            )),
            (None, Some(raises), Err(err)) => {
                let want_type = raises.get("type").and_then(PyValue::as_str);
                let want_msg = raises.get("message").and_then(PyValue::as_str);
                let type_ok = err.py_exception_type() == want_type;
                let msg_ok = want_msg.is_none_or(|m| m == err.to_string());
                if !(type_ok && msg_ok) {
                    failures.push(format!(
                        "{} ({}): muốn {want_type:?} {want_msg:?}, được {:?} {err}",
                        case.id,
                        case.func,
                        err.py_exception_type()
                    ));
                }
            }
            (None, Some(raises), Ok(got)) => failures.push(format!(
                "{} ({}): Python ném {raises:?}, Rust trả {got:?}",
                case.id, case.func
            )),
            (None, None, _) => failures.push(format!("{}: ca thiếu ok/raises", case.id)),
        }
    }
    eprintln!("timelock golden: chạy {ran} ca, bỏ qua {skipped} ca thuộc PR 2");
    assert!(ran > 0, "không có ca PR 1 nào");
    assert!(
        failures.is_empty(),
        "timelock: lệch {}/{} ca:\n{}",
        failures.len(),
        ran,
        failures
            .iter()
            .take(30)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}
