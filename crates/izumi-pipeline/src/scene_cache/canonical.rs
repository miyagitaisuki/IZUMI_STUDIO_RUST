//! JSON chuẩn hoá giống hệt `json.dumps(_normalize_for_json(v), sort_keys=True,
//! separators=(",", ":"), ensure_ascii=False)` của `apps/opencut/scripts/scene_cache.py`.
//!
//! Quy tắc số (đã chốt, Mục 5.3 quyết định 4):
//! - số thực có giá trị nguyên (kể cả `-0.0`) ghi thành số nguyên đầy đủ chữ số, như `int(x)` trong Python;
//! - số thực khác thì ghi theo `repr(float)` của Python: chữ số ngắn nhất, dạng mũ khi `exp < -4` (`1e-07`, `1.5e-05`).

use serde_json::{Map, Value};

/// Chuỗi JSON chuẩn hoá của `value`, dùng làm đầu vào SHA-256.
pub fn canonical_json(value: &Value) -> String {
    let mut out = String::new();
    write_value(value, &mut out);
    out
}

fn write_value(value: &Value, out: &mut String) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(true) => out.push_str("true"),
        Value::Bool(false) => out.push_str("false"),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                out.push_str(&i.to_string());
            } else if let Some(u) = n.as_u64() {
                out.push_str(&u.to_string());
            } else if let Some(f) = n.as_f64() {
                write_float(f, out);
            }
        }
        Value::String(s) => write_string(s, out),
        Value::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_value(item, out);
            }
            out.push(']');
        }
        Value::Object(map) => write_object(map, out),
    }
}

fn write_object(map: &Map<String, Value>, out: &mut String) {
    let mut keys: Vec<&String> = map.keys().collect();
    // Python sắp theo code point; `str` của Rust so theo byte UTF-8, hai cách cho cùng thứ tự.
    keys.sort();
    out.push('{');
    for (i, key) in keys.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        write_string(key, out);
        out.push(':');
        write_value(&map[key.as_str()], out);
    }
    out.push('}');
}

/// Chuỗi như `json.dumps(ensure_ascii=False)`: chỉ thoát `"`, `\` và ký tự điều khiển.
fn write_string(s: &str, out: &mut String) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

/// `float` của Python sau `_normalize_for_json`, rồi `json.dumps`.
pub fn write_float(f: f64, out: &mut String) {
    if f.is_nan() {
        out.push_str("NaN");
    } else if f.is_infinite() {
        out.push_str(if f > 0.0 { "Infinity" } else { "-Infinity" });
    } else if f == 0.0 {
        // `int(-0.0)` là 0 trong Python.
        out.push('0');
    } else if f.fract() == 0.0 {
        // `int(f)`: đủ chữ số thập phân chính xác của số nguyên nhị phân (Rust `{:.0}` cho cùng kết quả).
        out.push_str(&format!("{f:.0}"));
    } else {
        out.push_str(&python_repr(f));
    }
}

/// `repr(f)` của Python cho số thực khác 0 và không nguyên.
fn python_repr(f: f64) -> String {
    // `{:e}` của Rust cho chữ số ngắn nhất đảm bảo khứ hồi, như `repr`.
    let sci = format!("{:e}", f.abs());
    let (mantissa, exp_text) = sci.split_once('e').unwrap_or((sci.as_str(), "0"));
    let exp: i32 = exp_text.parse().unwrap_or(0);
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    let decpt = exp + 1;
    let sign = if f < 0.0 { "-" } else { "" };
    let body = if (-4..16).contains(&exp) {
        if decpt <= 0 {
            format!("0.{}{}", "0".repeat((-decpt) as usize), digits)
        } else if (decpt as usize) >= digits.len() {
            format!("{}{}", digits, "0".repeat(decpt as usize - digits.len()))
        } else {
            let (whole, frac) = digits.split_at(decpt as usize);
            format!("{whole}.{frac}")
        }
    } else {
        let (first, rest) = digits.split_at(1);
        let frac = if rest.is_empty() {
            String::new()
        } else {
            format!(".{rest}")
        };
        let exp_sign = if exp < 0 { "-" } else { "+" };
        format!("{first}{frac}e{exp_sign}{:02}", exp.abs())
    };
    format!("{sign}{body}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floats_follow_python_repr() {
        let cases = [
            (0.1, "0.1"),
            (2.0, "2"),
            (-0.0, "0"),
            (1e-7, "1e-07"),
            (1e16, "10000000000000000"),
            (1.5e-5, "1.5e-05"),
            (0.0001, "0.0001"),
            (0.30000000000000004, "0.30000000000000004"),
            (-3.75, "-3.75"),
            (123456789.125, "123456789.125"),
        ];
        for (value, expected) in cases {
            let mut out = String::new();
            write_float(value, &mut out);
            assert_eq!(out, expected, "float {value:?}");
        }
    }

    #[test]
    fn keys_are_sorted_and_compact() {
        let v: Value = serde_json::json!({"b": [1, null, true], "a": "x\ny"});
        assert_eq!(canonical_json(&v), r#"{"a":"x\ny","b":[1,null,true]}"#);
    }
}
