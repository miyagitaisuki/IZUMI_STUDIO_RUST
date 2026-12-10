//! Dịch `visuals.toml` viết tay (Chặng 4 · mục 4.5 PR 1) và so từng byte với `expected/` của bộ golden 4.4.
//!
//! Hermetic như `vislib_ops_replay.rs`: tài nguyên từ `assets.json` (dựng [`FakeAssets`]).

use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};

use izumi_vislib::assets_fs::AssetFs;
use izumi_vislib::visuals_toml::build;

/// Thư mục gốc các ca 4.4 (kịch bản, `expected/`, `custom_scenes/`).
fn vislib_ops_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden_lessons/fixtures/vislib_ops")
}

/// Thư mục gốc các file `visuals.toml` viết tay.
fn toml_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden_lessons/fixtures/visuals_toml")
}

fn fixtures_root() -> PathBuf {
    vislib_ops_root()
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

/// Các ca đã viết tay sang `visuals.toml` (PR 1: không có boards).
const CASES: &[&str] = &[
    "synth-01-basic",
    "synth-03-tuple-dict-intro-outro",
    "synth-04-audio-custom-short",
    "biz-mail-ch4-2",
];

/// So byte có chuẩn hoá CRLF → LF.
fn normalize(text: &str) -> String {
    text.replace("\r\n", "\n")
}

#[test]
fn handwritten_visuals_toml_matches_python_expected_bytes() {
    let fake = fake_assets();
    let public = virtual_public();
    for name in CASES {
        let lesson_dir = vislib_ops_root().join(name);
        let text = std::fs::read_to_string(toml_root().join(name).join("visuals.toml"))
            .expect("đọc visuals.toml");
        let report = build(&text, &lesson_dir, name, &public, &fake)
            .unwrap_or_else(|err| panic!("{name}: dịch thất bại: {err}"));
        assert!(report.mismatch.is_none(), "{name}: {:?}", report.mismatch);
        assert!(!report.files.is_empty(), "{name}: không có file đầu ra");
        for file in &report.files {
            let expected = std::fs::read_to_string(lesson_dir.join("expected").join(&file.name))
                .unwrap_or_else(|err| panic!("{name}: thiếu expected/{}: {err}", file.name));
            assert_eq!(
                normalize(&file.text),
                normalize(&expected),
                "{name}: {} lệch bản Python",
                file.name
            );
        }
    }
}

#[test]
fn bad_visuals_toml_is_rejected_with_prefix() {
    let fake = fake_assets();
    let public = virtual_public();
    let lesson_dir = vislib_ops_root().join("synth-03-tuple-dict-intro-outro");
    let cases = [
        (
            "schema = \"x\"
",
            "schema",
        ),
        (
            "schema = \"izumi.visuals.toml/1\"
extra = 1
",
            "khoá lạ",
        ),
        (
            "schema = \"izumi.visuals.toml/1\"
[[scene]]
call = \"vn\"
cue = 0
bg = \"KHONG_CO\"
",
            "không có trong BG",
        ),
        (
            "schema = \"izumi.visuals.toml/1\"
[[scene]]
call = \"vn\"
until = 1
",
            "until cần đi kèm cue",
        ),
        (
            "schema = \"izumi.visuals.toml/1\"
[[scene]]
call = \"board\"
",
            "không hỗ trợ",
        ),
        (
            "schema = \"izumi.visuals.toml/1\"
[[scene]]
call = \"vn\"
cue = 0
d = 1979-05-27
",
            "ngày giờ",
        ),
    ];
    for (text, want) in cases {
        let err = build(
            text,
            &lesson_dir,
            "synth-03-tuple-dict-intro-outro",
            &public,
            &fake,
        )
        .expect_err("phải từ chối");
        let msg = err.to_string();
        assert!(msg.contains("visuals.toml"), "thiếu tiền tố: {msg}");
        assert!(msg.contains(want), "{want:?} không có trong {msg:?}");
    }
}

/// Mọi hàm của `boards` dịch được qua đường chung `{ fn = ..., args = [...] }`; tên lạ bị từ chối.
#[test]
fn every_board_function_is_accepted_and_unknown_is_rejected() {
    for name in izumi_vislib::boards::FUNCTIONS {
        let text = format!(
            "schema = \"izumi.visuals.toml/1\"
[[scene]]
call = \"vn\"
cue = 0
board = {{ fn = \"{name}\", args = [] }}
"
        );
        izumi_vislib::visuals_toml::to_ops(&text, "x")
            .unwrap_or_else(|err| panic!("{name}: {err}"));
    }
    let err = izumi_vislib::visuals_toml::to_ops(
        "schema = \"izumi.visuals.toml/1\"
[[scene]]
call = \"vn\"
cue = 0
board = { fn = \"nope\" }
",
        "x",
    )
    .expect_err("tên lạ phải bị từ chối");
    assert!(err.to_string().contains("không có trong boards"), "{err}");
}

/// `id` là nhãn cảnh ở mọi `call`; `conv` nhận `overlay`/`accent`; `dialogue` nhận `overlay` và `bg`.
#[test]
fn scene_id_and_overlay_are_accepted_on_builtin_calls() {
    let fake = fake_assets();
    let lesson_dir = vislib_ops_root().join("synth-03-tuple-dict-intro-outro");
    let text = r#"
schema = "izumi.visuals.toml/1"
outfit = "izumi_teacher"

[[scene]]
id = "s01"
call = "conv"
cue = 0
until = 1
overlay = { kind = "impact_flash" }
accent = "badge_exclaim"
data = { fn = "title_card", args = ["Mở bài"], kwargs = { background = "scenes/background/hook.webp" } }

[[scene]]
id = "s02"
call = "dialogue"
cue = 2
until = 3
bg = "CLASS"
overlay = { kind = "washi_paper" }

[[scene]]
id = "s03"
call = "vn"
cue = 4
until = 5
bg = "DESK"
sprite = "happy.png"
"#;
    let report = build(
        text,
        &lesson_dir,
        "synth-03-tuple-dict-intro-outro",
        &virtual_public(),
        &fake,
    )
    .expect("dịch được");
    assert_eq!(report.mismatch, None);
    let output: String = report.files.iter().map(|f| f.text.as_str()).collect();
    assert!(output.contains("washi_paper"), "dialogue giữ overlay");
    assert!(output.contains("impact_flash"), "conv giữ overlay");
    assert!(output.contains("hook.webp"), "title_card giữ background");
}
