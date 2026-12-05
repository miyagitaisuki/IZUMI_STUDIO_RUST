//! Ghi `AudioManifest` ra JSON đúng như `json.dumps(..., ensure_ascii=False, indent=2) + "\n"` của Python
//! (`timelock.py`, `AudioManifest.save`).

use std::path::{Path, PathBuf};

use crate::error::VislibError;
use crate::py::{py_float_repr, PyValue};

use super::AudioManifest;

/// `json.dumps(value, ensure_ascii=False, indent=2)`.
///
/// # Errors
///
/// [`VislibError::Unsupported`] cho NaN/Infinity (Python ghi `NaN`, Rust từ chối theo D7) và cho kiểu không phải JSON.
pub fn dumps_indent2(value: &PyValue) -> Result<String, VislibError> {
    let mut out = String::new();
    write_value(value, 0, &mut out)?;
    Ok(out)
}

fn push_indent(level: usize, out: &mut String) {
    for _ in 0..level {
        out.push_str("  ");
    }
}

fn write_string(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

fn write_value(value: &PyValue, level: usize, out: &mut String) -> Result<(), VislibError> {
    match value {
        PyValue::None => out.push_str("null"),
        PyValue::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        PyValue::Int(i) => out.push_str(&i.to_string()),
        PyValue::Float(f) => {
            if !f.is_finite() {
                return Err(VislibError::unsupported("NaN/Infinity khi ghi JSON (D7)"));
            }
            out.push_str(&py_float_repr(*f));
        }
        PyValue::Str(s) => write_string(s, out),
        PyValue::List(items) | PyValue::Tuple(items) => {
            if items.is_empty() {
                out.push_str("[]");
                return Ok(());
            }
            out.push_str("[\n");
            for (i, item) in items.iter().enumerate() {
                push_indent(level + 1, out);
                write_value(item, level + 1, out)?;
                out.push_str(if i + 1 < items.len() { ",\n" } else { "\n" });
            }
            push_indent(level, out);
            out.push(']');
        }
        PyValue::Dict(d) => {
            if d.is_empty() {
                out.push_str("{}");
                return Ok(());
            }
            out.push_str("{\n");
            let n = d.len();
            for (i, (k, v)) in d.iter().enumerate() {
                push_indent(level + 1, out);
                write_string(k, out);
                out.push_str(": ");
                write_value(v, level + 1, out)?;
                out.push_str(if i + 1 < n { ",\n" } else { "\n" });
            }
            push_indent(level, out);
            out.push('}');
        }
        PyValue::TimePoint(_) => {
            return Err(VislibError::unsupported("TimePoint không phải kiểu JSON"));
        }
    }
    Ok(())
}

impl AudioManifest {
    /// Chuỗi JSON của manifest, đúng byte với Python (kèm `\n` cuối).
    ///
    /// # Errors
    ///
    /// Như [`dumps_indent2`].
    pub fn to_json_text(&self) -> Result<String, VislibError> {
        Ok(dumps_indent2(&PyValue::Dict(self.to_dict()))? + "\n")
    }

    /// `save(path)`: tạo thư mục cha rồi ghi file; trả đường dẫn đã ghi.
    ///
    /// # Errors
    ///
    /// [`VislibError::Io`] khi không tạo được thư mục hoặc ghi file.
    pub fn save(&self, path: &Path) -> Result<PathBuf, VislibError> {
        let text = self.to_json_text()?;
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|source| VislibError::Io {
                    path: parent.to_path_buf(),
                    source,
                })?;
            }
        }
        std::fs::write(path, text.as_bytes()).map_err(|source| VislibError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        Ok(path.to_path_buf())
    }
}
