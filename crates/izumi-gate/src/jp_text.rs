//! Xử lý chữ Nhật/Việt cho luật `text_lines` của gate Director.
//! Port từ `apps/opencut/pipeline/2_gate_director.py` và `apps/opencut/scripts/vislib/guardrails.py`.
//!
//! Crate `regex` không có lookbehind/lookahead, nên các regex Python có lookaround được viết lại thành
//! vòng lặp theo ký tự (có chú thích ở từng hàm).

use std::sync::LazyLock;

use regex::{Captures, Regex};

/// `_RUBY_STRIP`: `{base|rt}` (nhóm 1 = base) hoặc `base{rt}` (nhóm 3 = base).
static RUBY_STRIP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\{([^{}|]+)\|([^{}|]+)\}|([\x{4e00}-\x{9fff}々〆ヶ]+)\{([^}]*)\}")
        .expect("regex hằng hợp lệ")
});
/// `[぀-ヿ]\{[^}]+\}`: kana đứng trước `{...}` (furigana bị gãy).
static BROKEN_FURIGANA: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[\x{3040}-\x{30ff}]\{[^}]+\}").expect("regex hằng hợp lệ"));
/// `_outside_quotes`: `{base|rt}` -> base.
static RUBY_TO_BASE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\{([^{}|]+)\|[^{}]*\}").expect("regex hằng hợp lệ"));
/// `strip_tags`: `{...}`, `[[`, `]]`.
static TAGS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\{[^}]*\}|\[\[|\]\]").expect("regex hằng hợp lệ"));
/// `_QUOTED_RE`: nội dung trong 「」 hoặc 『』.
static QUOTED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"「[^」]*」|『[^』]*』").expect("regex hằng hợp lệ"));
/// `_JP_CHAR_RE`.
static JP_CHAR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[\x{3041}-\x{3096}\x{30a1}-\x{30fa}\x{3400}-\x{4dbf}\x{4e00}-\x{9fff}\x{ff66}-\x{ff9d}\x{3005}]")
        .expect("regex hằng hợp lệ")
});
/// Chữ Latin (có dấu tiếng Việt), khớp `is_vietnamese`.
static LATIN_VI: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[A-Za-zÀ-ỹĐđ]").expect("regex hằng hợp lệ"));

fn is_kanji(c: char) -> bool {
    ('\u{4e00}'..='\u{9fff}').contains(&c) || c == '々'
}

fn is_digit(c: char) -> bool {
    c.is_ascii_digit() || ('\u{ff10}'..='\u{ff19}').contains(&c)
}

/// Python `_strip_furigana`: bỏ furigana và `[[ ]]`, giữ base.
pub fn strip_furigana(text: &str) -> String {
    ruby_bases(text)
        .replace("[[", "")
        .replace("]]", "")
        .trim()
        .to_string()
}

/// Thay mỗi cụm ruby bằng base (tương đương lambda `m.group(1) or m.group(3)` bên Python).
pub fn ruby_bases(text: &str) -> String {
    RUBY_STRIP
        .replace_all(text, |caps: &Captures| {
            caps.get(1)
                .or(caps.get(3))
                .map_or(String::new(), |m| m.as_str().to_string())
        })
        .into_owned()
}

/// Python `_has_unannotated_kanji`: còn Kanji chưa có furigana.
/// Regex gốc `(?<![kanji])[kanji]+(?![kanji{|])`: chỉ xét các đoạn Kanji liên tiếp cực đại
/// mà ký tự ngay sau không phải `{` hoặc `|`.
pub fn has_unannotated_kanji(text: &str) -> bool {
    let cleaned = RUBY_STRIP.replace_all(text, "");
    let chars: Vec<char> = cleaned.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if is_kanji(chars[i]) {
            let mut j = i;
            while j < chars.len() && is_kanji(chars[j]) {
                j += 1;
            }
            if !matches!(chars.get(j), Some('{') | Some('|')) {
                return true;
            }
            i = j;
        } else {
            i += 1;
        }
    }
    false
}

/// Python: `re.findall(r"[぀-ヿ]\{[^}]+\}", line)` khác rỗng.
pub fn has_broken_furigana(text: &str) -> bool {
    BROKEN_FURIGANA.is_match(text)
}

/// Python `_outside_quotes`: chỉ phần chữ hiển thị ngoài 「」.
fn outside_quotes(text: &str) -> String {
    let plain = RUBY_TO_BASE.replace_all(text, "$1");
    let stripped = strip_tags(&plain);
    QUOTED.replace_all(&stripped, "").into_owned()
}

/// Python `strip_tags` (guardrails).
pub fn strip_tags(text: &str) -> String {
    TAGS.replace_all(text, "").trim().to_string()
}

fn japanese_outside_quotes(text: &str) -> bool {
    JP_CHAR.is_match(&outside_quotes(text))
}

/// Python `is_vietnamese`: có chữ Latin và không có chữ Nhật ngoài 「」.
pub fn is_vietnamese(text: &str) -> bool {
    LATIN_VI.is_match(&outside_quotes(text)) && !japanese_outside_quotes(text)
}

/// Python: `plain` của luật bài 4/8 bị đọc thành よっか/ようか.
/// Tương đương `(?<!第)(?:(?<![0-9０-９])[48]|[四八])課` trên chuỗi đã bỏ ruby.
/// Mỗi vị trí `課` được xét với ký tự số ngay trước nó (`X`): X không được đứng sau `第`;
/// nếu X là `4`/`8` thì ký tự trước X không được là chữ số.
pub fn bare_lesson_number(plain: &str) -> bool {
    let chars: Vec<char> = plain.chars().collect();
    for j in 1..chars.len() {
        if chars[j] != '課' {
            continue;
        }
        let x = j - 1;
        let before_x = if x > 0 { Some(chars[x - 1]) } else { None };
        if before_x == Some('第') {
            continue;
        }
        let ok = match chars[x] {
            '4' | '8' => !before_x.is_some_and(is_digit),
            '四' | '八' => true,
            _ => false,
        };
        if ok {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn furigana_helpers() {
        assert_eq!(strip_furigana("漢字{かんじ}です"), "漢字です");
        assert_eq!(strip_furigana("{漢字|かんじ}です"), "漢字です");
        assert!(!has_unannotated_kanji("漢字{かんじ}です"));
        assert!(has_unannotated_kanji("漢字です"));
        assert!(has_broken_furigana("ありがとう{かんじ}"));
    }

    #[test]
    fn vietnamese_vs_japanese() {
        assert!(is_vietnamese("Bài 1: Chào hỏi"));
        assert!(!is_vietnamese("こんにちは"));
        // Nội dung trong 「」 bị bỏ qua khi xét, nên vẫn là tiếng Việt (khớp Python).
        assert!(is_vietnamese("Chào 「こんにちは」"));
    }

    #[test]
    fn lesson_number_rule() {
        assert!(bare_lesson_number("四課"));
        assert!(bare_lesson_number("4課"));
        assert!(bare_lesson_number("8課"));
        assert!(!bare_lesson_number("第四課"));
        assert!(!bare_lesson_number("第4課"));
        assert!(!bare_lesson_number("14課"));
        assert!(!bare_lesson_number("五課"));
    }
}
