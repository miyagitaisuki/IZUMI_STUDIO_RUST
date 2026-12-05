//! `repr()`, `str()` và `round()` của Python cho [`PyValue`].

use std::borrow::Cow;
use std::fmt::Write as _;

use super::value::PyValue;

/// `str(x)`: chuỗi giữ nguyên (mượn, không cấp phát), giá trị khác dùng [`py_repr`].
pub fn py_str(v: &PyValue) -> Cow<'_, str> {
    match v {
        PyValue::Str(s) => Cow::Borrowed(s),
        other => Cow::Owned(py_repr(other)),
    }
}

/// `str(x or "")`: giá trị "rỗng" (xem [`PyValue::truthy`]) thành `""`.
pub fn py_str_or_empty(v: &PyValue) -> Cow<'_, str> {
    if v.truthy() {
        py_str(v)
    } else {
        Cow::Borrowed("")
    }
}

/// `repr(x)`.
pub fn py_repr(v: &PyValue) -> String {
    let mut out = String::new();
    write_repr(&mut out, v);
    out
}

fn write_repr(out: &mut String, v: &PyValue) {
    match v {
        PyValue::None => out.push_str("None"),
        PyValue::Bool(true) => out.push_str("True"),
        PyValue::Bool(false) => out.push_str("False"),
        PyValue::Int(n) => {
            let _ = write!(out, "{n}");
        }
        PyValue::Float(x) => out.push_str(&py_float_repr(*x)),
        PyValue::Str(s) => out.push_str(&py_repr_str(s)),
        PyValue::List(items) => {
            out.push('[');
            write_items(out, items);
            out.push(']');
        }
        PyValue::Tuple(items) => {
            out.push('(');
            write_items(out, items);
            if items.len() == 1 {
                out.push(',');
            }
            out.push(')');
        }
        PyValue::Dict(d) => {
            out.push('{');
            for (i, (k, val)) in d.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                out.push_str(&py_repr_str(k));
                out.push_str(": ");
                write_repr(out, val);
            }
            out.push('}');
        }
        PyValue::TimePoint(tp) => {
            // `repr` của dataclass: `TimePoint(utterance_id='u04', cue=3, ...)`.
            out.push_str("TimePoint(");
            for (i, (k, val)) in tp.fields().iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                out.push_str(k);
                out.push('=');
                write_repr(out, val);
            }
            out.push(')');
        }
    }
}

fn write_items(out: &mut String, items: &[PyValue]) {
    for (i, item) in items.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        write_repr(out, item);
    }
}

/// `repr(float)`: chữ số ngắn nhất khứ hồi; dạng mũ khi số mũ thập phân < -4 hoặc >= 16 (`1e-05`, `1e+16`).
///
/// Chữ số lấy từ `{:e}` của Rust (cũng là dãy ngắn nhất khứ hồi), rồi xếp theo luật của
/// `float_repr_style = 'short'` trong CPython.
pub fn py_float_repr(x: f64) -> String {
    if x.is_nan() {
        return "nan".to_owned();
    }
    if x.is_infinite() {
        return if x > 0.0 { "inf" } else { "-inf" }.to_owned();
    }
    let sign = if x.is_sign_negative() { "-" } else { "" };
    let sci = format!("{:e}", x.abs());
    let (mantissa, exp) = sci.split_once('e').unwrap_or((sci.as_str(), "0"));
    let exp: i32 = exp.parse().unwrap_or(0);
    let mut digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    half_even_tie(x.abs(), exp, &mut digits);
    let decpt = exp + 1; // x = 0.d1d2... * 10^decpt
    let n = i32::try_from(digits.len()).unwrap_or(i32::MAX);
    let mut out = String::with_capacity(digits.len() + 8);
    out.push_str(sign);
    if !(-3..=16).contains(&decpt) {
        let (first, rest) = digits.split_at(1.min(digits.len()));
        out.push_str(first);
        if !rest.is_empty() {
            out.push('.');
            out.push_str(rest);
        }
        let e = decpt - 1;
        let _ = write!(
            out,
            "e{}{:02}",
            if e < 0 { '-' } else { '+' },
            e.unsigned_abs()
        );
    } else if decpt <= 0 {
        out.push_str("0.");
        for _ in 0..-decpt {
            out.push('0');
        }
        out.push_str(&digits);
    } else if decpt >= n {
        out.push_str(&digits);
        for _ in 0..(decpt - n) {
            out.push('0');
        }
        out.push_str(".0");
    } else {
        let cut = usize::try_from(decpt).unwrap_or(0);
        out.push_str(&digits[..cut]);
        out.push('.');
        out.push_str(&digits[cut..]);
    }
    out
}

/// Khi giá trị thật nằm **đúng giữa** hai dãy ngắn nhất cùng độ dài, Rust `{:e}` chọn dãy lớn hơn còn
/// `dtoa` của CPython chọn dãy có chữ số cuối chẵn (vd `-745043703919501.25` → Python `...501.2`).
/// Hàm này đổi `digits` (dãy của `{:e}`, số mũ `exp`) sang dãy Python chọn.
fn half_even_tie(abs: f64, exp: i32, digits: &mut String) {
    let n = digits.len();
    let Some(last) = digits.bytes().last().map(|b| b - b'0') else {
        return;
    };
    if n < 2 || last % 2 == 0 {
        return;
    }
    // Khai triển thập phân chính xác của `abs` (f64 có tối đa 767 chữ số có nghĩa).
    let exact = format!("{abs:.800e}");
    let Some((exact_mantissa, exact_exp)) = exact.split_once('e') else {
        return;
    };
    if exact_exp.parse::<i32>().ok() != Some(exp) {
        return;
    }
    let exact_digits: String = exact_mantissa
        .chars()
        .filter(char::is_ascii_digit)
        .collect();
    for neighbour in [last.checked_sub(1), (last < 9).then_some(last + 1)]
        .into_iter()
        .flatten()
    {
        let low = last.min(neighbour);
        // Điểm giữa = (n-1 chữ số chung) + chữ số nhỏ hơn + "5", phần sau toàn số 0.
        let mid = format!("{}{low}5", &digits[..n - 1]);
        let is_tie =
            exact_digits.starts_with(&mid) && exact_digits[mid.len()..].bytes().all(|b| b == b'0');
        if !is_tie {
            continue;
        }
        let candidate = format!("{}{neighbour}", &digits[..n - 1]);
        let as_float = format!("{}.{}e{exp}", &candidate[..1], &candidate[1..]).parse::<f64>();
        if as_float.ok() == Some(abs) {
            *digits = candidate;
            return;
        }
    }
}

/// `repr(str)`: chọn nháy `'` (hoặc `"` khi chuỗi có `'` mà không có `"`), thoát ký tự không in được.
///
/// Bảng "không in được" (`is_printable`) phủ Cc/Cf/Co/Zl/Zp/Zs của các ký tự đã gán; ký tự chưa gán (Cn)
/// có thể lệch Python (quyết định D7).
pub fn py_repr_str(s: &str) -> String {
    let quote = if s.contains('\'') && !s.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut out = String::with_capacity(s.len() + 2);
    out.push(quote);
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c if is_printable(c) => out.push(c),
            c => {
                let code = u32::from(c);
                let _ = if code <= 0xff {
                    write!(out, "\\x{code:02x}")
                } else if code <= 0xffff {
                    write!(out, "\\u{code:04x}")
                } else {
                    write!(out, "\\U{code:08x}")
                };
            }
        }
    }
    out.push(quote);
    out
}

/// `str.isprintable()` cho một ký tự (xấp xỉ theo nhóm Unicode, xem [`py_repr_str`]).
fn is_printable(c: char) -> bool {
    let code = u32::from(c);
    if c == ' ' {
        return true;
    }
    const NOT_PRINTABLE: &[(u32, u32)] = &[
        (0x00, 0x1f),
        (0x7f, 0xa0),
        (0xad, 0xad),
        (0x600, 0x605),
        (0x61c, 0x61c),
        (0x6dd, 0x6dd),
        (0x70f, 0x70f),
        (0x890, 0x891),
        (0x8e2, 0x8e2),
        (0x1680, 0x1680),
        (0x180e, 0x180e),
        (0x2000, 0x200f),
        (0x2028, 0x202f),
        (0x205f, 0x2064),
        (0x2066, 0x206f),
        (0x3000, 0x3000),
        (0xd800, 0xf8ff),
        (0xfdd0, 0xfdef),
        (0xfeff, 0xfeff),
        (0xfff9, 0xfffb),
        (0x110bd, 0x110bd),
        (0x110cd, 0x110cd),
        (0x13430, 0x1343f),
        (0x1bca0, 0x1bca3),
        (0x1d173, 0x1d17a),
        (0xe0001, 0xe0001),
        (0xe0020, 0xe007f),
        (0xf0000, 0x10ffff),
    ];
    if code & 0xfffe == 0xfffe {
        return false;
    }
    !NOT_PRINTABLE
        .iter()
        .any(|&(lo, hi)| (lo..=hi).contains(&code))
}

/// `round(x, ndigits)` cho `float`: làm tròn đúng trên giá trị nhị phân, nửa về chẵn.
///
/// Dùng định dạng có độ chính xác của Rust (chính xác tuyệt đối) rồi parse lại, như CPython
/// (`_Py_dg_dtoa` mode 3 + `strtod`). Golden `py/expected.json` (`round3`) kiểm từng ca.
pub fn py_round(x: f64, ndigits: usize) -> f64 {
    if !x.is_finite() {
        return x;
    }
    format!("{x:.ndigits$}").parse().unwrap_or(x)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn float_repr_matches_python_forms() {
        assert_eq!(py_float_repr(1.0), "1.0");
        assert_eq!(py_float_repr(-0.0), "-0.0");
        assert_eq!(py_float_repr(0.0001), "0.0001");
        assert_eq!(py_float_repr(1e-5), "1e-05");
        // Hoà đúng giữa: Python làm tròn nửa-chẵn, Rust `{:e}` làm tròn lên.
        // Giá trị `...x.25` biểu diễn chính xác trong f64; viết dạng chuỗi vì clippy coi literal là "thừa chữ số".
        for (exact, python) in [
            ("-745043703919501.25", "-745043703919501.2"),
            ("564758729857177.25", "564758729857177.2"),
            ("1014695409020365.25", "1014695409020365.2"),
        ] {
            let x: f64 = exact.parse().expect("số hợp lệ");
            assert_eq!(py_float_repr(x), python);
        }
        assert_eq!(py_float_repr(1e15), "1000000000000000.0");
        assert_eq!(py_float_repr(1e16), "1e+16");
        assert_eq!(py_float_repr(1.5e300), "1.5e+300");
        assert_eq!(py_float_repr(0.1 + 0.2), "0.30000000000000004");
    }

    #[test]
    fn str_repr_picks_quote_and_escapes() {
        assert_eq!(py_repr_str("it's"), "\"it's\"");
        assert_eq!(py_repr_str("it's \"x\""), "'it\\'s \"x\"'");
        assert_eq!(py_repr_str("a\u{0}\u{200b}"), "'a\\x00\\u200b'");
        assert_eq!(py_repr_str("日本"), "'日本'");
    }

    #[test]
    fn tuple_repr_has_trailing_comma_for_one_item() {
        assert_eq!(py_repr(&PyValue::Tuple(vec![PyValue::Int(1)])), "(1,)");
        assert_eq!(py_repr(&PyValue::Tuple(vec![])), "()");
    }
}
