//! Phép toán Python trên dãy/dict mà `boards` cần: `iter(x)`, unpack tuple, `x[i]`, `dict.update`, `float(x)`.
//!
//! Lỗi mô phỏng đúng **loại** ngoại lệ Python (D2). Thông điệp `ValueError` giữ chữ Python khi chữ đó ổn định
//! giữa các phiên bản (golden so từng ký tự); unpack dùng chữ của Python 3.12 (golden chỉ so loại, chữ đổi ở 3.14).

use std::borrow::Cow;

use super::fmt::py_repr_str;
use super::text::py_strip;
use super::value::{PyDict, PyValue};
use crate::error::VislibError;

/// `list(x)`: list/tuple mượn nguyên; chuỗi thành từng ký tự; dict thành danh sách khóa.
///
/// Ownership: mượn `value`; chỉ cấp phát khi phải tách chuỗi/dict. Complexity: O(n).
///
/// # Errors
///
/// [`VislibError::PyTypeError`] (`TypeError`) khi `value` không lặp được (`None`, số, `bool`, `TimePoint`).
pub fn py_iter(value: &PyValue) -> Result<Cow<'_, [PyValue]>, VislibError> {
    match value {
        PyValue::List(items) | PyValue::Tuple(items) => Ok(Cow::Borrowed(items.as_slice())),
        PyValue::Str(s) => Ok(Cow::Owned(
            s.chars().map(|c| PyValue::Str(c.to_string())).collect(),
        )),
        PyValue::Dict(d) => Ok(Cow::Owned(d.keys().map(PyValue::from).collect())),
        other => Err(VislibError::type_error(format!(
            "'{}' object is not iterable",
            other.type_name()
        ))),
    }
}

/// `a, b, c = value`: đúng `n` phần tử.
///
/// # Errors
///
/// `TypeError` khi không lặp được; `ValueError` khi số phần tử khác `n`.
pub fn unpack_exact(value: &PyValue, n: usize) -> Result<Cow<'_, [PyValue]>, VislibError> {
    let items = py_iter(value)?;
    match items.len() {
        got if got < n => Err(VislibError::PyValueError(format!(
            "not enough values to unpack (expected {n}, got {got})"
        ))),
        got if got > n => Err(VislibError::PyValueError(format!(
            "too many values to unpack (expected {n})"
        ))),
        _ => Ok(items),
    }
}

/// `a, b, *rest = value`: ít nhất `n` phần tử; trả mọi phần tử (`rest` là phần sau `n`).
///
/// # Errors
///
/// `TypeError` khi không lặp được; `ValueError` khi ít hơn `n` phần tử.
pub fn unpack_at_least(value: &PyValue, n: usize) -> Result<Cow<'_, [PyValue]>, VislibError> {
    let items = py_iter(value)?;
    if items.len() < n {
        return Err(VislibError::PyValueError(format!(
            "not enough values to unpack (expected at least {n}, got {})",
            items.len()
        )));
    }
    Ok(items)
}

/// `value[i]` với `i >= 0`.
///
/// # Errors
///
/// `IndexError` khi vượt độ dài (list/tuple/chuỗi); `KeyError(i)` trên dict (khóa luôn là chuỗi nên không bao
/// giờ trùng số nguyên); `TypeError` trên kiểu không lấy chỉ số được.
pub fn py_index(value: &PyValue, i: usize) -> Result<Cow<'_, PyValue>, VislibError> {
    match value {
        PyValue::List(items) | PyValue::Tuple(items) => {
            items.get(i).map(Cow::Borrowed).ok_or_else(|| {
                VislibError::index_error(format!("{} index out of range", value.type_name()))
            })
        }
        PyValue::Str(s) => s
            .chars()
            .nth(i)
            .map(|c| Cow::Owned(PyValue::Str(c.to_string())))
            .ok_or_else(|| VislibError::index_error("string index out of range")),
        PyValue::Dict(_) => Err(VislibError::PyKeyError(i.to_string())),
        other => Err(VislibError::type_error(format!(
            "'{}' object is not subscriptable",
            other.type_name()
        ))),
    }
}

/// `d.update(other)`: `other` là dict (gộp) hoặc dãy các cặp `(khóa, giá trị)`.
///
/// Ownership: mượn `other`, sao giá trị vào `d`. Khóa phải là chuỗi: `PyDict` chỉ giữ khóa chuỗi (D1).
///
/// # Errors
///
/// `TypeError` (không lặp được, phần tử không phải dãy, khóa không băm được), `ValueError` (phần tử không đúng
/// 2 giá trị, chữ như Python), [`VislibError::Unsupported`] khi khóa băm được nhưng không phải chuỗi (D7).
pub fn dict_update(d: &mut PyDict, other: &PyValue) -> Result<(), VislibError> {
    if let PyValue::Dict(src) = other {
        for (k, v) in src.iter() {
            d.insert(k, owned(v));
        }
        return Ok(());
    }
    for (idx, element) in py_iter(other)?.iter().enumerate() {
        let pair = py_iter(element).map_err(|_| {
            VislibError::type_error(format!(
                "cannot convert dictionary update sequence element #{idx} to a sequence"
            ))
        })?;
        let [key, val] = pair.as_ref() else {
            return Err(VislibError::PyValueError(format!(
                "dictionary update sequence element #{idx} has length {}; 2 is required",
                pair.len()
            )));
        };
        match key {
            PyValue::Str(k) => d.insert(k.as_str(), owned(val)),
            k if !k.is_hashable() => {
                return Err(VislibError::type_error(format!(
                    "unhashable type: '{}'",
                    k.type_name()
                )));
            }
            k => {
                return Err(VislibError::unsupported(format!(
                    "khóa dict kiểu {} trong dict.update",
                    k.type_name()
                )));
            }
        }
    }
    Ok(())
}

/// Bản sao sở hữu của một giá trị đầu vào.
pub(crate) fn owned(v: &PyValue) -> PyValue {
    // CLONE_REASON: hàm Python đặt chính đối tượng đầu vào vào kết quả; Rust trả cây sở hữu mới vì đầu vào
    // chỉ được mượn (R5) và kết quả sống lâu hơn lời gọi.
    v.clone()
}

/// `float(x)`.
///
/// Chuỗi: bỏ khoảng trắng hai đầu kiểu Python, cho phép `_` giữa hai chữ số, `inf`/`nan` không phân biệt hoa
/// thường. Chữ số Unicode ngoài ASCII (Python nhận `"４"`) là [`VislibError::Unsupported`] (D7).
///
/// # Errors
///
/// `ValueError` với chữ Python (`could not convert string to float: '...'`) khi chuỗi không phải số;
/// `TypeError` với `None`/list/dict/tuple/`TimePoint`.
pub fn py_float(value: &PyValue) -> Result<f64, VislibError> {
    match value {
        PyValue::Float(x) => Ok(*x),
        // Ép i64 -> f64 làm tròn về số gần nhất (chẵn khi hoà), như `float(int)` của Python.
        PyValue::Int(n) => Ok(*n as f64),
        PyValue::Bool(b) => Ok(f64::from(u8::from(*b))),
        PyValue::Str(s) => parse_float(s),
        other => Err(VislibError::type_error(format!(
            "float() argument must be a string or a real number, not '{}'",
            other.type_name()
        ))),
    }
}

fn parse_float(original: &str) -> Result<f64, VislibError> {
    let fail = || {
        VislibError::PyValueError(format!(
            "could not convert string to float: {}",
            py_repr_str(original)
        ))
    };
    let s = py_strip(original);
    if !s.is_ascii() {
        return Err(VislibError::unsupported(format!(
            "float() trên chuỗi có ký tự ngoài ASCII: {}",
            py_repr_str(original)
        )));
    }
    let mut digits = String::with_capacity(s.len());
    let bytes = s.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        if b == b'_' {
            let prev_digit = i
                .checked_sub(1)
                .and_then(|p| bytes.get(p))
                .is_some_and(u8::is_ascii_digit);
            let next_digit = bytes.get(i + 1).is_some_and(u8::is_ascii_digit);
            if !(prev_digit && next_digit) {
                return Err(fail());
            }
        } else {
            digits.push(char::from(b));
        }
    }
    // Ngữ pháp `str::parse::<f64>` của Rust trùng Python trên ASCII: dấu, `1.`, `.5`, `1e5`, `inf`, `nan`.
    digits.parse::<f64>().map_err(|_| fail())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(x: &str) -> PyValue {
        PyValue::from(x)
    }

    #[test]
    fn iter_str_and_dict() {
        assert_eq!(py_iter(&s("ab")).unwrap().as_ref(), [s("a"), s("b")]);
        let d: PyDict = [("k", PyValue::Int(1))].into_iter().collect();
        assert_eq!(py_iter(&PyValue::Dict(d)).unwrap().as_ref(), [s("k")]);
        assert!(py_iter(&PyValue::None).is_err());
    }

    #[test]
    fn unpack_counts() {
        let t = PyValue::Tuple(vec![s("a"), s("b")]);
        assert!(unpack_exact(&t, 2).is_ok());
        assert_eq!(
            unpack_exact(&t, 3).unwrap_err().py_exception_type(),
            Some("ValueError")
        );
        assert!(unpack_exact(&t, 1).is_err());
        assert!(unpack_at_least(&t, 1).is_ok());
        assert!(unpack_at_least(&PyValue::Tuple(vec![]), 1).is_err());
    }

    #[test]
    fn index_kinds() {
        assert_eq!(py_index(&s("日本"), 1).unwrap().as_ref(), &s("本"));
        assert_eq!(
            py_index(&s("a"), 1).unwrap_err().py_exception_type(),
            Some("IndexError")
        );
        let err = py_index(&PyValue::Dict(PyDict::new()), 0).unwrap_err();
        assert_eq!(
            (err.py_exception_type(), err.to_string().as_str()),
            (Some("KeyError"), "0")
        );
        assert_eq!(
            py_index(&PyValue::Int(1), 0)
                .unwrap_err()
                .py_exception_type(),
            Some("TypeError")
        );
    }

    #[test]
    fn update_pairs_and_errors() {
        let mut d = PyDict::new();
        dict_update(&mut d, &s("ab")).unwrap_err();
        dict_update(&mut d, &PyValue::List(vec![s("ab")])).unwrap();
        assert_eq!(d.get("a"), Some(&s("b")));
        let err = dict_update(&mut d, &s("abc")).unwrap_err();
        assert_eq!(
            err.to_string(),
            "dictionary update sequence element #0 has length 1; 2 is required"
        );
        let int_key = PyValue::List(vec![PyValue::Tuple(vec![PyValue::Int(1), s("x")])]);
        assert!(matches!(
            dict_update(&mut d, &int_key),
            Err(VislibError::Unsupported { .. })
        ));
    }

    #[test]
    fn float_parsing_like_python() {
        assert_eq!(py_float(&s(" 1_0 ")).unwrap(), 10.0);
        assert_eq!(py_float(&s("-.5")).unwrap(), -0.5);
        assert_eq!(py_float(&s("1E2")).unwrap(), 100.0);
        assert!(py_float(&s("-InFiNiTy")).unwrap().is_infinite());
        assert!(py_float(&s("nan")).unwrap().is_nan());
        assert_eq!(
            py_float(&s("1__0")).unwrap_err().to_string(),
            "could not convert string to float: '1__0'"
        );
        assert!(py_float(&s("_1")).is_err());
        assert!(py_float(&s("")).is_err());
        assert!(py_float(&s("0x10")).is_err());
        assert!(matches!(
            py_float(&s("４")),
            Err(VislibError::Unsupported { .. })
        ));
        assert_eq!(py_float(&PyValue::Bool(true)).unwrap(), 1.0);
        assert!(py_float(&PyValue::None).is_err());
    }
}
