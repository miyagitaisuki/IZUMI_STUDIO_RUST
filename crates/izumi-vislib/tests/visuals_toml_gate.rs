//! Gate `visuals.toml` (Chặng 4 · mục 4.5 PR 1): lỗi dịch và luật `validate_visuals` đều chặn.
//!
//! Đĩa giả chấp nhận mọi đường dẫn (không đọc máy); kiểm tra tài nguyên thật nằm ở bộ golden của `izumi-vislib`.

use std::io;
use std::path::{Path, PathBuf};

use izumi_vislib::assets_fs::AssetFs;
use izumi_vislib::visuals_toml::check as check_visuals_toml;

/// Đĩa giả: mọi đường dẫn đều tồn tại, thư mục rỗng.
struct AnyFs;

impl AssetFs for AnyFs {
    fn exists(&self, _path: &Path) -> bool {
        true
    }

    fn is_dir(&self, _path: &Path) -> bool {
        true
    }

    fn list_dir(&self, _path: &Path) -> io::Result<Vec<String>> {
        Ok(Vec::new())
    }
}

fn vislib_ops_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden_lessons/fixtures/vislib_ops")
}

fn toml_of(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden_lessons/fixtures/visuals_toml")
        .join(name)
        .join("visuals.toml");
    std::fs::read_to_string(path).expect("đọc visuals.toml")
}

#[test]
fn handwritten_synth_03_passes_the_gate() {
    let name = "synth-03-tuple-dict-intro-outro";
    let findings = check_visuals_toml(
        &toml_of(name),
        &vislib_ops_root().join(name),
        name,
        &PathBuf::from("fake-public"),
        "creative",
        &AnyFs,
    );
    assert!(findings.errors.is_empty(), "{name}: {:?}", findings.errors);
}

/// `synth-04` là ca dựng builder, không phải bài hợp lệ: grammar có một mục `parts`, và
/// `validate_visuals` (cùng luật với `guardrails.py:220`) chặn đúng lỗi đó. Golden 4.4 không đổi.
#[test]
fn handwritten_synth_04_is_blocked_only_by_the_python_parts_rule() {
    let name = "synth-04-audio-custom-short";
    let findings = check_visuals_toml(
        &toml_of(name),
        &vislib_ops_root().join(name),
        name,
        &PathBuf::from("fake-public"),
        "creative",
        &AnyFs,
    );
    assert_eq!(
        findings.errors,
        vec![format!(
            "{name}.short.visuals.json: scenes[0] (grammar): parts needs at least 2 items"
        )]
    );
}

#[test]
fn translation_error_blocks_the_gate() {
    let public = PathBuf::from("fake-public");
    let text = "schema = \"izumi.visuals.toml/1\"\n[[scene]]\ncall = \"vn\"\ncue = 0\nzz = 1\n";
    let findings = check_visuals_toml(
        text,
        &vislib_ops_root().join("synth-03-tuple-dict-intro-outro"),
        "synth-03-tuple-dict-intro-outro",
        &public,
        "creative",
        &AnyFs,
    );
    assert_eq!(findings.errors.len(), 1, "{:?}", findings.errors);
    assert!(
        findings.errors[0].contains("khoá lạ"),
        "{:?}",
        findings.errors
    );
}

/// `synth-01` và bài thật `biz-mail-ch4-2` đi qua đúng gate (lane `creative`).
#[test]
fn handwritten_synth_01_and_biz_mail_pass_the_gate() {
    for name in ["synth-01-basic", "biz-mail-ch4-2"] {
        let findings = check_visuals_toml(
            &toml_of(name),
            &vislib_ops_root().join(name),
            name,
            &PathBuf::from("fake-public"),
            "creative",
            &AnyFs,
        );
        assert!(findings.errors.is_empty(), "{name}: {:?}", findings.errors);
    }
}
