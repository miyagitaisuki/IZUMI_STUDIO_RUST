//! Kiểm `visuals.ops.json` (Chặng 4 · mục 4.2): kho golden, luật kiểm, và drift với `recorder.py`.
//!
//! Golden trong `tests/golden_lessons/fixtures/vislib_ops/<ca>/` do `tools/gen_vislib_ops_golden.py` sinh
//! từ chính bộ ghi Python. Không sửa tay. Test `#[ignore]` đọc kho bài thật qua `IZUMI_OPS_GOLDEN_DIR`.

use std::path::{Path, PathBuf};

use izumi_vislib::ops::{ENV_KEYS, OPS_SCHEMA, OP_KINDS};
use izumi_vislib::{parse_ops, validate_ops, Op, OpsFile};

const RECORDER_PY: &str = "apps/opencut/scripts/vislib/recorder.py";

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Mọi file `<ca>/<ca>.visuals.ops.json` trong một thư mục gốc chứa các ca.
fn ops_files_under(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let Ok(entries) = std::fs::read_dir(root) else {
        return found;
    };
    for entry in entries.flatten() {
        let case = entry.path();
        if !case.is_dir() {
            continue;
        }
        let Ok(files) = std::fs::read_dir(&case) else {
            continue;
        };
        for file in files.flatten() {
            let path = file.path();
            if path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.ends_with(".visuals.ops.json"))
            {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

fn fixture_files() -> Vec<PathBuf> {
    ops_files_under(&repo_root().join("tests/golden_lessons/fixtures/vislib_ops"))
}

fn load(path: &Path) -> OpsFile {
    let text =
        std::fs::read_to_string(path).unwrap_or_else(|e| panic!("đọc {}: {e}", path.display()));
    parse_ops(&text).unwrap_or_else(|e| panic!("{} phải parse được: {e}", path.display()))
}

#[test]
fn fixtures_exist_and_cover_every_op_kind() {
    let files = fixture_files();
    assert!(files.len() >= 5, "thiếu ca golden: {}", files.len());
    let mut seen: Vec<&str> = Vec::new();
    for path in &files {
        for op in &load(path).ops {
            if !seen.contains(&op.kind()) {
                seen.push(op.kind());
            }
        }
    }
    for kind in OP_KINDS {
        assert!(seen.contains(kind), "không ca nào có op {kind}");
    }
}

#[test]
fn every_fixture_is_structurally_valid_and_complete() {
    for path in fixture_files() {
        let file = load(&path);
        assert_eq!(file.schema, OPS_SCHEMA, "{}", path.display());
        assert!(
            file.complete,
            "{} ghi chưa đầy đủ: {:?}",
            path.display(),
            file.issues
        );
        let issues = validate_ops(&file);
        assert!(issues.is_empty(), "{}: {issues:?}", path.display());
    }
}

#[test]
fn raising_fixture_records_the_error_on_its_call() {
    let path = fixture_files()
        .into_iter()
        .find(|p| p.to_string_lossy().contains("synth-05-raises"))
        .expect("có ca synth-05-raises");
    let file = load(&path);
    assert_eq!(file.raised.as_deref(), Some("KeyError"));
    let raised_calls = file
        .ops
        .iter()
        .filter(|op| {
            matches!(
                op,
                Op::Call {
                    raises: Some(_),
                    ..
                }
            )
        })
        .count();
    assert_eq!(raised_calls, 1);
}

/// Drift: hằng số Rust phải khớp `recorder.py`. Đổi một bên mà quên bên kia thì đỏ ở đây.
#[test]
fn constants_match_recorder_py() {
    let text = std::fs::read_to_string(repo_root().join(RECORDER_PY)).expect("đọc recorder.py");
    assert_eq!(py_string(&text, "SCHEMA"), vec![OPS_SCHEMA.to_string()]);
    assert_eq!(
        py_tuple(&text, "OP_KINDS"),
        OP_KINDS.iter().map(|s| s.to_string()).collect::<Vec<_>>()
    );
    assert_eq!(
        py_tuple(&text, "ENV_KEYS"),
        ENV_KEYS.iter().map(|s| s.to_string()).collect::<Vec<_>>()
    );
}

fn py_line<'a>(text: &'a str, name: &str) -> &'a str {
    let prefix = format!("{name} = ");
    text.lines()
        .find(|l| l.starts_with(&prefix))
        .unwrap_or_else(|| panic!("recorder.py thiếu {name}"))
}

fn py_string(text: &str, name: &str) -> Vec<String> {
    let line = py_line(text, name);
    vec![line
        .split('"')
        .nth(1)
        .expect("chuỗi trong recorder.py")
        .to_string()]
}

fn py_tuple(text: &str, name: &str) -> Vec<String> {
    py_line(text, name)
        .split('"')
        .skip(1)
        .step_by(2)
        .map(str::to_string)
        .collect()
}

fn doc(ops: &str) -> String {
    format!(
        r#"{{"schema":"{OPS_SCHEMA}","recorder":{{"vislib_sha256":"{h}","python":"3.15.2"}},
        "lesson":{{"name":"t","file":"make_visuals.py"}},"env":{{"OPENCUT_SHORT":null}},
        "inputs":[],"ops":[{ops}],"outputs":[],"raised":null,"complete":true,"issues":[]}}"#,
        h = "a".repeat(64)
    )
}

#[test]
fn unknown_key_is_rejected_by_the_parser() {
    let text =
        doc(r#"{"id":1,"kind":"ctor","fn":"m:C","args":[],"kwargs":{},"result":null,"extra":1}"#);
    assert!(parse_ops(&text).is_err());
}

#[test]
fn unknown_kind_is_rejected_by_the_parser() {
    let text = doc(r#"{"id":1,"kind":"teleport","fn":"m:C","args":[],"kwargs":{},"result":null}"#);
    assert!(parse_ops(&text).is_err());
}

#[test]
fn forward_ref_and_bad_ids_are_reported() {
    let text = doc(
        r#"{"id":1,"kind":"call","fn":"m:f","args":[{"$ref":1}],"kwargs":{},"result":null},
           {"id":3,"kind":"call","fn":"m:g","args":[{"$ref":9}],"kwargs":{},"result":null}"#,
    );
    let issues = validate_ops(&parse_ops(&text).expect("parse"));
    assert!(
        issues.iter().any(|i| i.contains("op 1 tham chiếu $ref 1")),
        "{issues:?}"
    );
    assert!(issues.iter().any(|i| i.contains("có id 3")), "{issues:?}");
    assert!(
        issues.iter().any(|i| i.contains("op 3 tham chiếu $ref 9")),
        "{issues:?}"
    );
}

#[test]
fn raised_call_with_result_is_reported() {
    let text = doc(
        r#"{"id":1,"kind":"call","fn":"m:f","args":[],"kwargs":{},"result":1,"raises":"KeyError"}"#,
    );
    let issues = validate_ops(&parse_ops(&text).expect("parse"));
    assert!(
        issues.iter().any(|i| i.contains("vừa ném lỗi")),
        "{issues:?}"
    );
}

#[test]
fn output_must_point_to_a_call_and_hash_must_be_sha256() {
    let text = doc(r#"{"id":1,"kind":"ctor","fn":"m:C","args":[],"kwargs":{},"result":null}"#)
        .replace(
            r#""outputs":[]"#,
            r#""outputs":[{"path":"x.json","sha256":"zz","op":1}]"#,
        );
    let issues = validate_ops(&parse_ops(&text).expect("parse"));
    assert!(
        issues.iter().any(|i| i.contains("không phải call")),
        "{issues:?}"
    );
    assert!(
        issues.iter().any(|i| i.contains("không phải SHA-256")),
        "{issues:?}"
    );
}

/// Kho bài thật (sau khi chạy `tools/record_vislib_ops.py`): đặt `IZUMI_OPS_GOLDEN_DIR` rồi `--ignored`.
#[test]
#[ignore = "cần IZUMI_OPS_GOLDEN_DIR trỏ tới thư mục báo cáo khảo sát"]
fn real_lessons_ops_are_structurally_valid() {
    let Some(dir) = std::env::var_os("IZUMI_OPS_GOLDEN_DIR") else {
        panic!("đặt IZUMI_OPS_GOLDEN_DIR");
    };
    let files = ops_files_under(Path::new(&dir));
    assert!(
        !files.is_empty(),
        "không có ops nào trong {}",
        Path::new(&dir).display()
    );
    for path in files {
        let issues = validate_ops(&load(&path));
        assert!(issues.is_empty(), "{}: {issues:?}", path.display());
    }
}
