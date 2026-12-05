//! Phát lại 16 ca golden `tests/golden_lessons/fixtures/vislib_ops/` (Chặng 4 · mục 4.4 PR 2).
//!
//! Hermetic: tài nguyên đọc từ `assets.json` (dựng [`FakeAssets`]), không đọc `apps/intro/public` của máy.
//! Mỗi ca chép thư mục đầu vào sang thư mục tạm, phát lại, rồi so từng byte với `expected/`.

use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};

use izumi_vislib::assets_fs::AssetFs;
use izumi_vislib::replay::{audio_from_lesson_dir, replay, ReplayInput, ReplayReport};
use izumi_vislib::{guardrails, presets, PyValue};

/// Thư mục gốc của ca golden, tính từ `crates/izumi-vislib`.
fn fixtures_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden_lessons/fixtures/vislib_ops")
}

/// Thư mục `public` ảo: không tồn tại trên đĩa, chỉ có trong [`FakeAssets`].
fn virtual_public() -> PathBuf {
    PathBuf::from("fake-public")
}

/// Đĩa giả dựng từ `assets.json`: có thư mục cha của mọi tệp, và chính thư mục `public`.
struct FakeAssets {
    files: BTreeSet<PathBuf>,
    dirs: BTreeSet<PathBuf>,
}

impl FakeAssets {
    fn from_manifest(public: &Path, rels: &[String]) -> Self {
        let mut files = BTreeSet::new();
        let mut dirs = BTreeSet::new();
        dirs.insert(public.to_path_buf()); // CLONE_REASON: tập sở hữu đường dẫn.
        for rel in rels {
            let p = public.join(rel);
            let mut parent = p.parent();
            while let Some(d) = parent {
                if d.starts_with(public) {
                    dirs.insert(d.to_path_buf()); // CLONE_REASON: như trên.
                }
                parent = d.parent();
            }
            files.insert(p);
        }
        Self { files, dirs }
    }
}

impl AssetFs for FakeAssets {
    fn exists(&self, path: &Path) -> bool {
        self.files.contains(path) || self.dirs.contains(path)
    }

    fn is_dir(&self, path: &Path) -> bool {
        self.dirs.contains(path)
    }

    fn list_dir(&self, path: &Path) -> io::Result<Vec<String>> {
        if !self.dirs.contains(path) {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                path.display().to_string(),
            ));
        }
        let mut names = Vec::new();
        for p in self.files.iter().chain(self.dirs.iter()) {
            if p.parent() == Some(path) {
                if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                    names.push(name.to_owned()); // CLONE_REASON: kết quả sở hữu tên.
                }
            }
        }
        names.sort();
        names.dedup();
        Ok(names)
    }
}

/// Đọc `assets.json` và dựng đĩa giả cho thư mục `public` ảo.
fn fake_assets() -> FakeAssets {
    let text =
        std::fs::read_to_string(fixtures_root().join("assets.json")).expect("đọc assets.json");
    let doc: serde_json::Value = serde_json::from_str(&text).expect("assets.json là JSON");
    let rels: Vec<String> = doc["files"]
        .as_array()
        .expect("assets.json có mảng files")
        .iter()
        .map(|v| v.as_str().expect("tên tệp là chuỗi").to_owned()) // CLONE_REASON: danh sách sở hữu chuỗi.
        .collect();
    FakeAssets::from_manifest(&virtual_public(), &rels)
}

/// Các ca: thư mục con của `vislib_ops/`, trừ `_public` và file phụ.
fn cases() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(fixtures_root())
        .expect("đọc thư mục fixtures")
        .filter_map(|e| {
            let e = e.ok()?;
            if !e.file_type().ok()?.is_dir() {
                return None;
            }
            let name = e.file_name().into_string().ok()?;
            (!name.starts_with('_')).then_some(name)
        })
        .collect();
    names.sort();
    names
}

/// Sao chép thư mục ca (trừ `expected/`) sang `dst`, để phát lại không chạm fixture.
fn copy_case(src: &Path, dst: &Path) {
    let _ = std::fs::remove_dir_all(dst);
    std::fs::create_dir_all(dst).expect("tạo thư mục làm việc");
    for entry in std::fs::read_dir(src).expect("đọc ca") {
        let entry = entry.expect("mục ca");
        let name = entry.file_name();
        if name == "expected" {
            continue;
        }
        let from = entry.path();
        let to = dst.join(&name);
        if from.is_dir() {
            copy_case(&from, &to);
        } else {
            std::fs::copy(&from, &to).expect("chép tệp ca");
        }
    }
}

fn read_ops(case_dir: &Path, name: &str) -> PyValue {
    let text = std::fs::read_to_string(case_dir.join(format!("{name}.visuals.ops.json")))
        .expect("đọc ops");
    PyValue::from_json_str(&text).expect("ops là JSON hợp lệ")
}

/// Đầu vào phát lại của một ca (đọc đầu vào đã chép trong `work`).
fn run_case(name: &str, work: &Path, ops: &PyValue, fake: &FakeAssets) -> ReplayReport {
    let public = virtual_public();
    let script_text = std::fs::read_to_string(work.join(format!("{name}.script.vi.txt")))
        .map(|t| t.strip_prefix('\u{feff}').map(str::to_owned).unwrap_or(t))
        .unwrap_or_default();
    let splits = match std::fs::read_to_string(work.join("splits.json")) {
        Ok(text) => match PyValue::from_json_str(&text).expect("splits.json") {
            PyValue::List(items) => items.iter().filter_map(PyValue::as_int_strict).collect(),
            _ => Vec::new(),
        },
        Err(_) => Vec::new(),
    };
    let outfits = presets::outfits(fake, &public.join("izumi-vn")).expect("outfits");
    let accents = guardrails::accents(fake, &public.join("lottie")).expect("accents");
    // `work` là thư mục ca đã chép (chứa kịch bản, custom_scenes/...): cũng là gốc bài.
    let load_audio = audio_from_lesson_dir(work.to_path_buf(), name.to_owned()); // CLONE_REASON: gốc bài sở hữu đường dẫn.
    let input = ReplayInput {
        lesson_dir: work.to_path_buf(), // CLONE_REASON: như trên.
        script_text,
        splits,
        outfits,
        accents,
        public_dir: public,
        fs: fake,
        load_audio: &load_audio,
    };
    replay(ops, &input).expect("replay không lỗi cấu trúc")
}

/// So byte có chuẩn hoá CRLF → LF (checkout Windows và Linux cho cùng kết quả).
fn normalize(text: &str) -> String {
    text.replace("\r\n", "\n")
}

#[test]
fn all_golden_cases_replay_byte_exact() {
    let fake = fake_assets();
    let root = fixtures_root();
    let work_root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("vislib-ops-replay");
    let mut failures = Vec::new();
    for name in cases() {
        let src = root.join(&name);
        let work = work_root.join(&name);
        copy_case(&src, &work);
        let ops = read_ops(&src, &name);
        let report = run_case(&name, &work, &ops, &fake);
        let ops_count = match ops.as_dict().and_then(|d| d.get("ops")) {
            Some(PyValue::List(items)) => items.len(),
            _ => 0,
        };
        if report.mismatch.is_some() || report.ops != ops_count {
            failures.push(format!(
                "{name}: {:?} (ops {}/{ops_count})",
                report.mismatch, report.ops
            ));
            continue;
        }
        let expected_dir = src.join("expected");
        if expected_dir.is_dir() {
            for entry in std::fs::read_dir(&expected_dir).expect("đọc expected") {
                let entry = entry.expect("mục expected");
                let file_name = entry.file_name().into_string().expect("tên UTF-8");
                let want = normalize(&std::fs::read_to_string(entry.path()).expect("đọc golden"));
                match report.files.iter().find(|f| f.name == file_name) {
                    Some(got) if normalize(&got.text) == want => {}
                    Some(_) => failures.push(format!("{name}/{file_name}: nội dung khác golden")),
                    None => failures.push(format!("{name}/{file_name}: không được ghi")),
                }
            }
        }
        if !report.outputs.iter().all(|o| o.ok) {
            failures.push(format!(
                "{name}: sha256 đầu ra không khớp {:?}",
                report.outputs
            ));
        }
    }
    assert!(failures.is_empty(), "ca lệch:\n{}", failures.join("\n"));
}

#[test]
fn synth_05_raises_replays_same_exception_kind() {
    let fake = fake_assets();
    let name = "synth-05-raises";
    let src = fixtures_root().join(name);
    let work = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("vislib-ops-replay")
        .join(name);
    copy_case(&src, &work);
    let ops = read_ops(&src, name);
    let report = run_case(name, &work, &ops, &fake);
    assert_eq!(report.mismatch, None, "ca raises phải khớp kiểu lỗi");
    assert_eq!(report.ops, 3, "cả ba op đều được phát lại");
    assert!(report.ok, "không có file đầu ra cho ca raises");
}

#[test]
fn tampered_output_hash_is_reported_as_mismatch() {
    let fake = fake_assets();
    let name = "synth-01-basic";
    let src = fixtures_root().join(name);
    let work = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("vislib-ops-replay-tamper")
        .join(name);
    copy_case(&src, &work);
    let mut ops = read_ops(&src, name);
    if let PyValue::Dict(d) = &mut ops {
        if let Some(PyValue::List(outs)) = d.get_mut("outputs") {
            if let Some(PyValue::Dict(first)) = outs.first_mut() {
                first.insert("sha256", PyValue::Str("0".repeat(64)));
            }
        }
    }
    let report = run_case(name, &work, &ops, &fake);
    assert!(!report.ok, "sha256 bị sửa phải làm báo cáo không ok");
    assert!(!report.outputs[0].ok);
}
