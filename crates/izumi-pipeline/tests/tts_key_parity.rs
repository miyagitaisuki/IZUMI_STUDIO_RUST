//! Parity khóa cache tts (Chặng 3 · 3.2): `tts_key` phải khớp golden do `scripts/tts_cache_key.py` sinh ra
//! (`python tools/gen_tts_key_golden.py`). Golden không được sửa tay: lệch thì sửa Rust, không sửa golden.

use std::fs;
use std::path::{Path, PathBuf};

use izumi_pipeline::tts::tts_key;
use serde_json::Value;

fn read_json(path: &Path) -> Value {
    let text = fs::read_to_string(path).unwrap_or_else(|e| panic!("đọc {}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("JSON {}: {e}", path.display()))
}

#[test]
fn tts_key_matches_python_golden_on_every_case() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("parity_tts");
    let mut cases: Vec<PathBuf> = fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("đọc {}: {e}", dir.display()))
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir())
        .collect();
    cases.sort();
    assert!(!cases.is_empty(), "không có ca parity tts nào");

    for case in cases {
        let name = case
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let body = read_json(&case.join("body.json"));
        let readings = read_json(&case.join("readings.json"));
        let got = tts_key(&body, &readings["readings"], &readings["aivis_dict"]);
        let golden = read_json(&case.join("expected").join("key.json"));
        assert_eq!(
            got,
            golden["key"].as_str().expect("key.json thiếu trường key"),
            "[{name}] khóa Rust lệch golden Python"
        );
    }
}
