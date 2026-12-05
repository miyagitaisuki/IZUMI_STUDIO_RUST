//! Golden `izumi-vislib::builder` (Chặng 4 · 4.4 PR 1): mọi ca trong
//! `tests/golden_lessons/fixtures/vislib_builder/cases.json` (sinh bởi `tools/gen_vislib_builder_golden.py`)
//! phải khớp byte với Python sau `dumps_indent2`. Lỗi Python phải tái hiện đúng loại lỗi.
//!
//! Đọc golden bằng [`PyValue`] (giữ thứ tự khoá), không bằng `serde_json::Value` (sắp khoá theo bảng chữ cái).

use std::path::{Path, PathBuf};

use izumi_vislib::builder::{
    AccentAt, AnchorArg, CompileOpts, ConvArgs, CueRef, KeyRef, Lesson, TriggerArg, VnArgs,
};
use izumi_vislib::presets::{outfits, PresetsState};
use izumi_vislib::timelock::manifest::{ManifestOptions, UtteranceRef};
use izumi_vislib::timelock::{dumps_indent2, AudioManifest, Utterance};
use izumi_vislib::{AssetFs, PyValue, RealFs, TimePoint, VislibError};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden_lessons/fixtures")
}

fn get<'a>(v: &'a PyValue, key: &str) -> Option<&'a PyValue> {
    v.as_dict().and_then(|d| d.get(key))
}

fn text(v: &PyValue) -> &str {
    v.as_str().expect("chuỗi")
}

fn int(v: &PyValue) -> i64 {
    match v {
        PyValue::Int(i) => *i,
        other => panic!("cần int, được {other:?}"),
    }
}

fn float(v: &PyValue) -> f64 {
    match v {
        PyValue::Float(f) => *f,
        PyValue::Int(i) => *i as f64,
        other => panic!("cần số, được {other:?}"),
    }
}

fn items(v: &PyValue) -> &[PyValue] {
    v.as_list().expect("danh sách")
}

fn cue_of(v: &PyValue) -> Option<CueRef> {
    match v {
        PyValue::None => None,
        PyValue::Int(i) => Some(CueRef::Orig(*i)),
        PyValue::Str(s) => Some(CueRef::Uid(s.clone())), // CLONE_REASON: `CueRef` sở hữu mã câu.
        other => panic!("cue không hợp lệ: {other:?}"),
    }
}

fn uref(v: &PyValue) -> UtteranceRef {
    UtteranceRef::Id(text(v).to_owned()) // CLONE_REASON: `UtteranceRef` sở hữu mã câu.
}

fn timepoint_of(v: &PyValue, lesson: &Lesson<'_>) -> TimePoint {
    let at = get(v, "$at").and_then(PyValue::as_list).expect("$at");
    lesson.audio.at(&uref(&at[0]), float(&at[1])).expect("at")
}

fn anchor_of(v: &PyValue) -> AnchorArg {
    let span = get(v, "$span").and_then(PyValue::as_list).expect("$span");
    AnchorArg::Pair(uref(&span[0]), uref(&span[1]))
}

fn pairs_of(v: &PyValue) -> Vec<(KeyRef, PyValue)> {
    let pairs = get(v, "$pairs").and_then(PyValue::as_list).expect("$pairs");
    pairs
        .iter()
        .map(|p| {
            let pair = p.as_list().expect("cặp");
            let k = match &pair[0] {
                PyValue::Int(i) => KeyRef::Orig(*i),
                PyValue::Str(s) => KeyRef::Uid(s.clone()), // CLONE_REASON: khoá sở hữu mã câu.
                other => panic!("khoá không hợp lệ: {other:?}"),
            };
            (k, pair[1].clone()) // CLONE_REASON: giá trị thô của golden.
        })
        .collect()
}

fn accent_at_of(v: &PyValue, lesson: &Lesson<'_>) -> AccentAt {
    if get(v, "$at").is_some() {
        AccentAt::Point(timepoint_of(v, lesson))
    } else {
        AccentAt::Raw(v.clone()) // CLONE_REASON: giá trị thô của golden.
    }
}

fn run_vn(lesson: &Lesson<'_>, call: &PyValue) -> Result<PyValue, VislibError> {
    let args = get(call, "args").map_or(&[][..], items);
    let kw = get(call, "kwargs");
    let kwarg = |k: &str| kw.and_then(|d| get(d, k));
    let mut a = VnArgs {
        cue: args.first().and_then(cue_of),
        until: args.get(1).and_then(cue_of),
        ..VnArgs::default()
    };
    if let Some(s) = kwarg("sprite") {
        a.sprite = s.as_str().map(str::to_owned);
    }
    if let Some(v) = kwarg("danmaku") {
        a.danmaku = pairs_of(v);
    }
    if let Some(v) = kwarg("bubbles") {
        a.bubbles = pairs_of(v);
    }
    if let Some(v) = kwarg("accent") {
        a.accent = Some(v.clone()); // CLONE_REASON: giá trị thô của golden.
    }
    if let Some(v) = kwarg("hide_sprite") {
        a.hide_sprite = matches!(v, PyValue::Bool(true));
    }
    if let Some(v) = kwarg("board") {
        a.board = Some(v.clone()); // CLONE_REASON: giá trị thô của golden.
    }
    if let Some(v) = kwarg("ink") {
        a.ink = Some(v.clone()); // CLONE_REASON: giá trị thô của golden.
    }
    if let Some(v) = kwarg("anchor") {
        a.anchor = Some(anchor_of(v));
    }
    if let Some(v) = kwarg("trigger_line_cut") {
        a.trigger_line_cut = Some(TriggerArg::Point(timepoint_of(v, lesson)));
    }
    lesson.vn(&a)
}

fn run_call(
    lesson: &Lesson<'_>,
    call: &PyValue,
    results: &[Option<PyValue>],
) -> Result<PyValue, VislibError> {
    let m = text(get(call, "m").expect("m"));
    let args = get(call, "args").map_or(&[][..], items);
    let kw = get(call, "kwargs");
    let kwarg = |k: &str| kw.and_then(|d| get(d, k));
    let str_arg = |i: usize| text(&args[i]).to_owned(); // CLONE_REASON: tham số chuỗi của hàm dựng.
    match m {
        "N" => lesson.n(int(&args[0])).map(PyValue::Int),
        "E" => lesson.e(int(&args[0])).map(PyValue::Int),
        "vn" => run_vn(lesson, call),
        "practice" => {
            let anchor = kwarg("anchor").map(anchor_of);
            let options = kwarg("options").map_or_else(Vec::new, |v| items(v).to_vec()); // CLONE_REASON: giá trị thô.
            lesson.practice(
                args.first().and_then(cue_of).as_ref(),
                args.get(1).and_then(cue_of).as_ref(),
                kwarg("question").map_or("", text),
                options,
                kwarg("answer").cloned().unwrap_or(PyValue::Int(0)), // CLONE_REASON: giá trị thô.
                kwarg("explain").map_or("", text),
                kwarg("delay").cloned().unwrap_or(PyValue::Int(1)), // CLONE_REASON: giá trị thô.
                kwarg("title").map_or("Trắc nghiệm", text),
                kwarg("think").cloned().unwrap_or(PyValue::Int(5)), // CLONE_REASON: giá trị thô.
                anchor.as_ref(),
            )
        }
        "dialogue" => {
            let anchor = kwarg("anchor").map(anchor_of);
            lesson.dialogue(
                args.first().and_then(cue_of).as_ref(),
                args.get(1).and_then(cue_of).as_ref(),
                kwarg("background").cloned(), // CLONE_REASON: giá trị thô.
                kwarg("title").map(text),
                "bubbles",
                matches!(kwarg("hide_sprite"), Some(PyValue::Bool(true))),
                anchor.as_ref(),
            )
        }
        "conv" => {
            let PyValue::Dict(d) = &args[0] else {
                panic!("conv cần dict")
            };
            let opts = ConvArgs {
                cue: args.get(1).and_then(cue_of),
                until: args.get(2).and_then(cue_of),
                anchor: kwarg("anchor").map(anchor_of),
                ink: kwarg("ink").cloned(), // CLONE_REASON: giá trị thô.
                accent_at: kwarg("accent_at").map(|v| accent_at_of(v, lesson)),
                hide_sprite: matches!(kwarg("hide_sprite"), Some(PyValue::Bool(true))),
                ..ConvArgs::default()
            };
            lesson.conv(d.clone(), &opts) // CLONE_REASON: `conv` nhận dict sở hữu và sửa nó.
        }
        "intro" => lesson.intro(
            &str_arg(0),
            &str_arg(1),
            &str_arg(2),
            &str_arg(3),
            kwarg("sprite").map_or("wave.png", text),
            kwarg("video_bg").map_or(izumi_vislib::presets::DEFAULT_INTRO_BG, text),
        ),
        "outro" => lesson.outro(
            &str_arg(0),
            &str_arg(1),
            &str_arg(2),
            &str_arg(3),
            kwarg("sprite").map_or("cheer.png", text),
            kwarg("video_bg").map_or(izumi_vislib::presets::DEFAULT_OUTRO_BG, text),
        ),
        "compile" => {
            let scenes: Vec<PyValue> = items(&args[0])
                .iter()
                .map(|r| {
                    let k = int(get(r, "$result").expect("$result")) as usize;
                    results[k].clone().unwrap_or(PyValue::None) // CLONE_REASON: kết quả trước đó của ca.
                })
                .collect();
            let opts = CompileOpts {
                aspect: kwarg("aspect").map_or("16:9", text).to_owned(),
                ..CompileOpts::default()
            };
            lesson.compile(&PyValue::List(scenes), &opts)
        }
        other => panic!("lời gọi chưa có trong golden: {other}"),
    }
}

fn raised_matches(kind: &str, err: &VislibError) -> bool {
    match (kind, err) {
        ("KeyError", VislibError::PyKeyError(_)) => true,
        ("ValueError", VislibError::PyValueError(_)) => true,
        ("TypeError", VislibError::PyTypeError { py_type, .. }) => *py_type == "TypeError",
        ("IndexError", VislibError::PyTypeError { py_type, .. }) => *py_type == "IndexError",
        _ => false,
    }
}

fn utterance_of(u: &PyValue) -> Utterance {
    Utterance {
        id: text(get(u, "id").expect("id")).to_owned(),
        line_id: text(get(u, "line_id").expect("line_id")).to_owned(),
        cue: int(get(u, "cue").expect("cue")),
        orig_cue: int(get(u, "orig_cue").expect("orig_cue")),
        role: text(get(u, "role").expect("role")).to_owned(),
        start_s: float(get(u, "start_s").expect("start_s")),
        end_s: float(get(u, "end_s").expect("end_s")),
        text: text(get(u, "text").expect("text")).to_owned(),
        vi: text(get(u, "vi").expect("vi")).to_owned(),
        words: Vec::new(),
        moras: Vec::new(),
    }
}

#[test]
fn builder_cases_match_python_golden() {
    let raw =
        std::fs::read_to_string(fixtures().join("vislib_builder/cases.json")).expect("đọc golden");
    let doc = PyValue::from_json_str(&raw).expect("golden JSON").untag();
    let public = fixtures().join("vislib_core/_public");
    let fs = RealFs;
    let outfit_list = outfits(&fs, &public.join("izumi-vn")).expect("outfits");
    let mut failures: Vec<String> = Vec::new();

    for case in items(get(&doc, "cases").expect("cases")) {
        let name = text(get(case, "name").expect("name")).to_owned(); // CLONE_REASON: tên ca dùng trong báo lỗi.
        let utterances: Vec<Utterance> = items(get(case, "utterances").expect("utterances"))
            .iter()
            .map(utterance_of)
            .collect();
        let by_old: Vec<(i64, Vec<i64>)> = utterances
            .iter()
            .map(|u| (u.orig_cue, vec![u.cue]))
            .collect();
        let manifest = AudioManifest::new(
            utterances,
            ManifestOptions {
                lesson: name.clone(), // CLONE_REASON: `ManifestOptions` sở hữu tên bài.
                by_old,
                ..ManifestOptions::default()
            },
        );
        let splits: Vec<i64> = get(case, "splits")
            .and_then(PyValue::as_list)
            .map(|xs| xs.iter().map(int).collect())
            .unwrap_or_default();
        let lesson = Lesson::new(
            &name,
            text(get(case, "script").expect("script")),
            &splits,
            text(get(case, "outfit").expect("outfit")),
            outfit_list.clone(), // CLONE_REASON: mỗi ca cần danh sách trang phục riêng.
            PresetsState::default(),
            public.clone(),
            manifest,
            &fs as &dyn AssetFs,
        )
        .expect("dựng Lesson");

        let calls = items(get(case, "calls").expect("calls"));
        let expected = items(get(case, "expected").expect("expected"));
        let mut results: Vec<Option<PyValue>> = Vec::new();
        for (idx, (call, exp)) in calls.iter().zip(expected.iter()).enumerate() {
            let out = run_call(&lesson, call, &results);
            let want_raise = get(exp, "raises").map(text);
            let want_json = get(exp, "json").map(text);
            match (out, want_raise, want_json) {
                (Ok(v), None, Some(want)) => {
                    let got = dumps_indent2(&v).expect("dumps");
                    if got != want {
                        let g: Vec<&str> = got.lines().collect();
                        let w: Vec<&str> = want.lines().collect();
                        let at = g
                            .iter()
                            .zip(w.iter())
                            .position(|(a, b)| a != b)
                            .unwrap_or(g.len().min(w.len()));
                        failures.push(format!(
                            "{name}#{idx}: dòng {}\n  rust:   {:?}\n  python: {:?}",
                            at + 1,
                            g.get(at),
                            w.get(at)
                        ));
                    }
                    results.push(Some(v));
                }
                (Err(e), Some(kind), _) => {
                    if !raised_matches(kind, &e) {
                        failures.push(format!("{name}#{idx}: mong {kind}, được {e}"));
                    }
                    results.push(None);
                }
                (Ok(_), Some(kind), _) => {
                    failures.push(format!(
                        "{name}#{idx}: Python ném {kind} nhưng Rust không lỗi"
                    ));
                    results.push(None);
                }
                (Err(e), None, _) => {
                    failures.push(format!("{name}#{idx}: Rust lỗi {e} nhưng Python không lỗi"));
                    results.push(None);
                }
                _ => failures.push(format!("{name}#{idx}: golden thiếu kết quả")),
            }
        }
    }
    assert!(
        failures.is_empty(),
        "lệch golden builder:\n{}",
        failures.join("\n")
    );
}
