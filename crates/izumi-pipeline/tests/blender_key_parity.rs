//! Parity khóa shot Blender (Chặng 3 · 3.4): `shot_key` phải khớp golden do `_shot_key` của Python sinh ra
//! (`python tools/gen_blender_key_golden.py`). Golden không được sửa tay: lệch thì sửa Rust, không sửa golden.

use std::fs;
use std::path::{Path, PathBuf};

use izumi_pipeline::blender::shot_key;

#[test]
fn shot_key_matches_python_golden_on_every_case() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("parity_blender");
    let mut cases: Vec<PathBuf> = fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("đọc {}: {e}", dir.display()))
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir())
        .collect();
    cases.sort();
    assert!(!cases.is_empty(), "không có ca parity blender nào");

    for case in cases {
        let name = case
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let root = case.join("root");
        let spec = root.join("apps/opencut/lessons/demo/blender_shots/s1.json");
        let got = shot_key(&spec, &root).unwrap_or_else(|e| panic!("[{name}] shot_key: {e}"));
        let golden: serde_json::Value = serde_json::from_str(
            &fs::read_to_string(case.join("expected").join("key.json"))
                .unwrap_or_else(|e| panic!("[{name}] đọc key.json: {e}")),
        )
        .unwrap_or_else(|e| panic!("[{name}] JSON key.json: {e}"));
        assert_eq!(
            got,
            golden["key"].as_str().expect("key.json thiếu trường key"),
            "[{name}] khóa Rust lệch golden Python"
        );
    }
}
