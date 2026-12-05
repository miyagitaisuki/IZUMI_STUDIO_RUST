//! Golden 4.3b: mọi ca `timelock` trong `tests/golden_lessons/fixtures/vislib_core/timelock/expected.json`
//! (do `tools/gen_vislib_core_golden.py` sinh từ Python, không sửa tay) chạy lại bằng Rust.
//!
//! PR 1: hàm thuần, `VoiceoverTracker`, `AudioManifest` trong bộ nhớ. PR 2: `from_audio_queries`,
//! `from_script_fallback`, các loader đọc file, `save` và `parse_script_lines_for_manifest`.

use std::path::{Path, PathBuf};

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

/// `_resolve_cue_range`: chỉ `str` và `int` (không `bool`) là tham chiếu hợp lệ; còn lại là `TypeError`.
fn uref(v: &PyValue) -> Result<UtteranceRef, VislibError> {
    match v {
        PyValue::Str(s) => Ok(UtteranceRef::Id(s.clone())), // CLONE_REASON: `UtteranceRef` sở hữu chuỗi.
        PyValue::Int(i) => Ok(UtteranceRef::Cue(*i)),
        other => Err(VislibError::PyTypeError {
            py_type: "TypeError",
            context: format!("Unsupported utterance reference: {}", other.type_name()),
        }),
    }
}

fn uref_opt(op: &PyValue, key: &str) -> Result<Option<UtteranceRef>, VislibError> {
    match op
        .as_dict()
        .and_then(|d| d.get(key))
        .filter(|v| !v.is_none())
    {
        Some(v) => uref(v).map(Some),
        None => Ok(None),
    }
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
            man.at(&uid()?, f64_or(op_field(op, "offset_s"), 0.0))?
                .to_dict(None),
        ),
        "utterance" => PyValue::Dict(man.utterance(&uid()?)?.to_dict()),
        "span" => PyValue::Dict(
            man.span(
                &uref(op_field(op, "start").expect("start"))?,
                uref_opt(op, "end")?.as_ref(),
            )?
            .to_dict(),
        ),
        "word" => PyValue::Dict(
            man.word(
                &uid()?,
                &word_ref(op_field(op, "word_ref").expect("word_ref")),
            )?
            .to_dict(None),
        ),
        "manifest_to_dict" => PyValue::Dict(man.to_dict()),
        "track" => {
            let tr = man.track(
                &uref(op_field(op, "start").expect("start"))?,
                uref_opt(op, "end")?.as_ref(),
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

/// Thư mục tạm riêng cho một ca, xóa khi hết phạm vi.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("vislib_tl_{}_{n}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("tạo thư mục tạm");
        Scratch(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// `_write` của harness: chuỗi ghi nguyên văn, giá trị khác ghi JSON (không thụt lề).
fn write_input(root: &Path, rel: &str, value: &PyValue) -> PathBuf {
    let path = root.join(rel);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("tạo thư mục");
    }
    let text = match value {
        PyValue::Str(s) => s.clone(),
        other => timelock::dumps_indent2(other).expect("JSON đầu vào"),
    };
    std::fs::write(&path, text.as_bytes()).expect("ghi đầu vào");
    path
}

fn by_old_of(v: Option<&PyValue>) -> Vec<(i64, Vec<i64>)> {
    match v.and_then(PyValue::as_dict) {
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
    }
}

fn opt_lines(v: Option<&PyValue>) -> Option<&[PyValue]> {
    v.filter(|x| !x.is_none()).and_then(PyValue::as_list)
}

/// `_build_manifest` của harness: dựng manifest từ một nguồn, ghi file phụ trợ vào `root`.
fn build_manifest(src: &PyValue, root: &Path) -> Result<AudioManifest, VislibError> {
    let d = src.as_dict().expect("nguồn là object");
    let lines = opt_lines(d.get("lines"));
    let by_old = by_old_of(d.get("by_old"));
    let lesson = d.get("lesson").and_then(PyValue::as_str).unwrap_or("");
    let present = |k: &str| d.get(k).filter(|v| !v.is_none());
    match str_field(src, "from") {
        "queries" => AudioManifest::from_audio_queries(
            list_of(d.get("queries")),
            lines,
            &by_old,
            timelock::QueryTiming {
                same_speaker_gap_s: f64_or(d.get("same_speaker_gap_s"), 0.4),
                turn_gap_s: f64_or(d.get("turn_gap_s"), 0.8),
                initial_offset_s: f64_or(d.get("initial_offset_s"), 0.0),
            },
            lesson,
        ),
        "script" => AudioManifest::from_script_fallback(lines.unwrap_or(&[]), &by_old, lesson),
        "project" => {
            let proj = write_input(root, "p.project.json", d.get("project").expect("project"));
            let words = present("words").map(|w| write_input(root, "w.words.json", w));
            AudioManifest::from_project(&proj, lines, &by_old, words.as_deref())
        }
        "timeline" => {
            let tl = write_input(
                root,
                "x.timeline.json",
                d.get("timeline").expect("timeline"),
            );
            if let Some(aq) = present("audio_queries") {
                write_input(root, "x.audio_queries.json", aq);
            }
            let words = present("words").map(|w| write_input(root, "x.words.json", w));
            AudioManifest::from_timeline(&tl, lines, &by_old, words.as_deref(), lesson)
        }
        "audio_manifest" => {
            let path = write_input(
                root,
                "x.audio_manifest.json",
                d.get("manifest").expect("manifest"),
            );
            AudioManifest::from_audio_manifest(&path, &by_old)
        }
        "direct" => {
            let utts = list_of(d.get("utterances")).iter().map(utt_from).collect();
            Ok(AudioManifest::new(
                utts,
                ManifestOptions {
                    lesson: lesson.to_owned(),
                    duration_s: present("duration_s").and_then(PyValue::as_number),
                    body_offset_s: f64_or(d.get("body_offset_s"), 0.0),
                    resolved: d.get("resolved").is_none_or(PyValue::truthy),
                    by_old,
                    ..ManifestOptions::default()
                },
            ))
        }
        other => panic!("nguồn manifest lạ: {other}"),
    }
}

fn manifest_ops(case: &Case) -> Result<PyValue, VislibError> {
    let src = arg(case, 0).expect("nguồn");
    let scratch = Scratch::new();
    let man = build_manifest(src, &scratch.0)?;
    Ok(PyValue::List(
        list_of(arg(case, 1))
            .iter()
            .map(|op| outcome(manifest_op(&man, op)))
            .collect(),
    ))
}

fn save_text(case: &Case) -> Result<PyValue, VislibError> {
    let scratch = Scratch::new();
    let man = build_manifest(arg(case, 0).expect("nguồn"), &scratch.0)?;
    let out = man.save(&scratch.0.join("sub").join("out.json"))?;
    let text = std::fs::read_to_string(out).expect("đọc file đã ghi");
    Ok(PyValue::Str(text.replace("\r\n", "\n")))
}

fn load_lesson_dir(case: &Case) -> Result<PyValue, VislibError> {
    let files = arg(case, 0).and_then(PyValue::as_dict).expect("files");
    let name = arg(case, 1).and_then(PyValue::as_str).expect("name");
    let scratch = Scratch::new();
    let root = &scratch.0;
    for (rel, content) in files.iter() {
        let value = match (rel == format!("{name}.tts.json"), content) {
            (true, PyValue::Dict(tts)) => {
                let mut fixed = PyDict::new();
                for (k, v) in tts.iter() {
                    let v = match (k, v.as_str()) {
                        ("timeline", Some(t)) if t.starts_with("$LESSON/") => PyValue::Str(
                            root.join(&t["$LESSON/".len()..])
                                .to_string_lossy()
                                .into_owned(),
                        ),
                        _ => v.clone(), // CLONE_REASON: dựng dict mới để thay đường dẫn.
                    };
                    fixed.insert(k, v);
                }
                PyValue::Dict(fixed)
            }
            _ => content.clone(), // CLONE_REASON: giữ nguyên nội dung đầu vào để ghi.
        };
        write_input(root, rel, &value);
    }
    let lines = opt_lines(arg(case, 2));
    let by_old = by_old_of(arg(case, 3));
    let man = AudioManifest::from_lesson_dir(root, name, lines, &by_old)?;
    let mut out = PyDict::new();
    out.insert("result", PyValue::Dict(man.to_dict()));
    let source = man.source_path.as_ref().and_then(|p| {
        Path::new(p)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
    });
    out.insert("source", source.map_or(PyValue::None, PyValue::Str));
    Ok(PyValue::Dict(out))
}

fn parse_script(case: &Case) -> Result<PyValue, VislibError> {
    let text = arg(case, 0).and_then(PyValue::as_str).expect("text");
    let scratch = Scratch::new();
    let path = write_input(&scratch.0, "s.txt", &PyValue::Str(text.to_owned()));
    let lines = timelock::parse_script_lines_for_manifest(&path)?;
    Ok(dict_list(lines.into_iter()))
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
        "save_text" => save_text(case),
        "load_lesson_dir" => load_lesson_dir(case),
        "parse_script_lines" => parse_script(case),
        other => panic!("timelock: hàm lạ {other}"),
    }
}

#[test]
fn timelock_golden() {
    let cases = load_cases();
    let mut failures = Vec::new();
    let mut ran = 0usize;
    for case in &cases {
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
    eprintln!("timelock golden: chạy {ran} ca");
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
