//! Xử lý chuỗi theo đúng Python 3 (`str.isspace`, `strip`, `split`, `len`, `lower`).

/// `str.isspace()` của Python cho một ký tự.
///
/// Python coi là khoảng trắng mọi ký tự có thuộc tính bidi WS/B/S hoặc nhóm Zs. Tập đó bằng `White_Space`
/// của Unicode (Rust [`char::is_whitespace`]) cộng thêm bốn ký tự phân tách `\x1c`–`\x1f`.
#[inline]
pub fn py_isspace(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

/// `s.strip()` không đối số. Trả lát cắt mượn, không cấp phát.
pub fn py_strip(s: &str) -> &str {
    s.trim_matches(py_isspace)
}

/// `s.split()` không đối số: tách theo chuỗi khoảng trắng liên tiếp, bỏ phần rỗng.
pub fn py_split(s: &str) -> Vec<&str> {
    s.split(py_isspace)
        .filter(|part| !part.is_empty())
        .collect()
}

/// `len(s)`: số code point (không phải số byte).
#[inline]
pub fn py_len(s: &str) -> usize {
    s.chars().count()
}

/// `s.lower()` (Unicode đầy đủ, gồm sigma cuối từ).
pub fn py_lower(s: &str) -> String {
    s.to_lowercase()
}

/// `s[:n]`: `n` code point đầu tiên.
pub fn py_prefix_chars(s: &str, n: usize) -> &str {
    match s.char_indices().nth(n) {
        Some((idx, _)) => &s[..idx],
        None => s,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_handles_information_separators_like_python() {
        assert_eq!(py_strip("\u{1c} a \u{1f}"), "a");
        assert_eq!(py_strip("\u{200b}x"), "\u{200b}x");
        assert_eq!(py_strip(""), "");
    }

    #[test]
    fn split_drops_empty_parts() {
        assert_eq!(
            py_split("  a  b\u{3000}c\u{1c}d\n"),
            vec!["a", "b", "c", "d"]
        );
        assert!(py_split("   ").is_empty());
    }

    #[test]
    fn prefix_counts_code_points() {
        assert_eq!(py_prefix_chars("日本語です", 2), "日本");
        assert_eq!(py_prefix_chars("ab", 30), "ab");
        assert_eq!(py_len("😀a"), 2);
    }
}
