//! Luật hash duyệt của gate Coder: `build/.approved_hash` phải khớp SHA256 của `storyboard.json`.
//!
//! Port `check_approved_hash` trong `apps/opencut/pipeline/3_gate_coder.py`. Khác `hash::sha256_normalized`
//! (chuẩn hoá BOM/CRLF cho script), Python băm **byte thô** của `storyboard.json`, nên ở đây cũng băm byte thô.
//! Chỉ kiểm khi `storyboard.json` tồn tại, như Python (`if sb_path.exists()`).

use std::fs;
use std::path::Path;

use sha2::{Digest, Sha256};

/// Đường dẫn tương đối của file duyệt trong thư mục bài.
pub const APPROVAL_FILE: &str = "build/.approved_hash";

/// Trả về lý do vi phạm nếu hash duyệt không hợp lệ; `None` nếu hợp lệ hoặc không có `storyboard.json`.
pub fn approval_violation(lesson_dir: &Path) -> Option<String> {
    let storyboard = lesson_dir.join("storyboard.json");
    if !storyboard.exists() {
        return None;
    }
    let hash_path = lesson_dir.join(APPROVAL_FILE);
    if !hash_path.exists() {
        return Some(format!(
            "approval gate: missing {APPROVAL_FILE} — run `python pipeline/2_gate_director.py` first"
        ));
    }
    let raw = match fs::read_to_string(&hash_path) {
        Ok(raw) => raw,
        Err(err) => return Some(format!("approval gate: corrupt {APPROVAL_FILE}: {err}")),
    };
    let data: serde_json::Value = match serde_json::from_str(&raw) {
        Ok(value) => value,
        Err(err) => return Some(format!("approval gate: corrupt {APPROVAL_FILE}: {err}")),
    };
    let bytes = match fs::read(&storyboard) {
        Ok(bytes) => bytes,
        Err(err) => return Some(format!("approval gate: cannot read storyboard.json: {err}")),
    };
    let actual = hex::encode(Sha256::digest(&bytes));
    let expected = data.get("storyboard_sha256").and_then(|v| v.as_str());
    if expected == Some(actual.as_str()) {
        None
    } else {
        // chars() thay vì cắt byte: giá trị JSON bất kỳ không được làm panic khi cắt sai ranh giới ký tự.
        let shown: String = expected.unwrap_or("<thiếu>").chars().take(12).collect();
        Some(format!(
            "approval gate: storyboard.json changed since approval (expected {shown}, got {}) — re-run `python pipeline/2_gate_director.py`",
            &actual[..12]
        ))
    }
}
