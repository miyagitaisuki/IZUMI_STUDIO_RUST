//! `parse_script_lines_for_manifest`: đọc `[role] text // vi` từ kịch bản dịch (`timelock.py`).

use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

use crate::error::VislibError;
use crate::py::{py_strip, PyDict, PyValue};

/// `\s` của Python cho `str`, cộng U+3000 như `[\s　]` trong mẫu gốc.
const WS: &str = r"[\s\x{1c}-\x{1f}\x{3000}]";

static ROLE_LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(r"^\[?(\p{{Nd}}+)\]?{WS}+(.*)$")).expect("regex hằng hợp lệ")
});

/// Parse nội dung kịch bản đã đọc (đã bỏ BOM). Python đọc file với universal newlines: `\r\n` và `\r` thành `\n`.
pub fn parse_script_text(text: &str) -> Vec<PyDict> {
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut out = Vec::new();
    for raw in normalized.split('\n') {
        let line = py_strip(raw);
        if line.is_empty()
            || line.starts_with('#')
            || line.starts_with("[pause")
            || line.starts_with("[sfx")
            || line.starts_with("[bgm")
        {
            continue;
        }
        let Some(caps) = ROLE_LINE.captures(line) else {
            continue;
        };
        let role = caps[1].to_owned();
        let body = &caps[2];
        let (text_part, vi_part) = match body.split_once(" // ") {
            Some((t, v)) => (t, v),
            None => (body, ""),
        };
        let mut d = PyDict::new();
        d.insert("role", PyValue::Str(role));
        d.insert("text", PyValue::Str(py_strip(text_part).to_owned()));
        d.insert("vi", PyValue::Str(py_strip(vi_part).to_owned()));
        out.push(d);
    }
    out
}

/// `parse_script_lines_for_manifest(path)`: file không tồn tại thì trả danh sách rỗng.
///
/// # Errors
///
/// [`VislibError::Io`] khi file tồn tại nhưng không đọc được.
pub fn parse_script_lines_for_manifest(path: &Path) -> Result<Vec<PyDict>, VislibError> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    let bytes = std::fs::read(path).map_err(|source| VislibError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    let text = decode_utf8_sig(&bytes)?;
    Ok(parse_script_text(text))
}

/// `open(encoding="utf-8-sig")`: bỏ BOM; byte không phải UTF-8 thì báo `ValueError` (Python: `UnicodeDecodeError`).
pub(crate) fn decode_utf8_sig(bytes: &[u8]) -> Result<&str, VislibError> {
    let text = std::str::from_utf8(bytes)
        .map_err(|e| VislibError::PyValueError(format!("'utf-8' codec can't decode: {e}")))?;
    Ok(text.strip_prefix('\u{feff}').unwrap_or(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_utf8_file_is_value_error_not_lossy() {
        let dir = std::env::temp_dir().join(format!("vislib_script_utf8_{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("tạo thư mục tạm");
        let path = dir.join("bad.txt");
        std::fs::write(&path, [b'[', b'1', b']', b' ', 0xff, 0xfe, b'x']).expect("ghi file");
        let err = parse_script_lines_for_manifest(&path).err();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(err.and_then(|e| e.py_exception_type()), Some("ValueError"));
    }

    #[test]
    fn bom_is_stripped_before_parsing() {
        let text = decode_utf8_sig("\u{feff}[1] あ".as_bytes()).expect("utf-8 hợp lệ");
        assert_eq!(parse_script_text(text).len(), 1);
    }
}
