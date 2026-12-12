//! Làm sạch văn bản cho TTS và căn chỉnh (`timelock.py`: `clean_text_for_tts`, ruby, bookmark, katakana).
//!
//! `\s` của Python (str) khớp mọi ký tự `str.isspace()`, gồm `\x1c`–`\x1f`; regex của Rust viết tường minh
//! `[\s\x{1c}-\x{1f}]` để giữ đúng tập đó.

use std::borrow::Cow;
use std::sync::LazyLock;

use regex::Regex;

use crate::py::{py_len, py_strip};

/// `\s` của Python cho `str`.
const WS: &str = r"[\s\x{1c}-\x{1f}]";

static PIPE_RUBY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\{([^{}|]+)\|([^{}|]+)\}").expect("regex hằng hợp lệ"));
static RUBY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"([\x{4e00}-\x{9fff}\x{3005}]+)\{([^}]+)\}").expect("regex hằng hợp lệ")
});
static BOOKMARK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r#"<bookmark{WS}+mark{WS}*={WS}*['"]([^'"]+)['"]{WS}*/?>"#
    ))
    .expect("regex hằng hợp lệ")
});

/// Ô trống điền từ `（　）`, `( )`, `（）` — AivisSpeech nuốt dấu ngoặc, chỉ để lại
/// khoảng lặng ~0,1 s nên người nghe tưởng câu đã đủ; thay bằng dấu lặng dài.
static BLANK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[（(][\s\u{3000}]*[）)]").expect("regex hằng hợp lệ"));

/// Dấu lặng thay cho ô trống khi gửi engine (đo thật: nghỉ 0,42–0,70 s thay vì 0,1 s).
pub const BLANK_PAUSE: &str = "………";


/// `_normalize_ruby_syntax`: `{kanji|reading}` thành `kanji{reading}`.
fn normalize_ruby(text: &str) -> Cow<'_, str> {
    PIPE_RUBY.replace_all(text, |c: &regex::Captures<'_>| {
        format!("{}{{{}}}", &c[1], &c[2])
    })
}

/// Bỏ `[[`/`]]` (đánh dấu highlight).
fn drop_highlight(text: &str) -> String {
    text.replace("[[", "").replace("]]", "")
}

/// `clean_text_for_tts`: bỏ bookmark và highlight, giữ kanji (bỏ furigana) rồi strip.
pub fn clean_text_for_tts(text: &str) -> String {
    let normalized = normalize_ruby(text);
    let no_bm = BOOKMARK.replace_all(&normalized, "");
    let no_hl = drop_highlight(&no_bm);
    let plain = RUBY.replace_all(&no_hl, |c: &regex::Captures<'_>| c[1].to_owned());
    py_strip(&plain).to_owned()
}

/// `_plain_text`: văn bản bề mặt để đếm ký tự.
pub fn plain_text(text: &str) -> String {
    clean_text_for_tts(text)
}

/// Chuỗi thật sự gửi engine đọc: như [`clean_text_for_tts`] nhưng ô trống điền từ
/// `（　）` đổi thành [`BLANK_PAUSE`] để người học nghe ra chỗ trống.
pub fn engine_spoken_text(text: &str) -> String {
    let cleaned = clean_text_for_tts(text);
    BLANK.replace_all(&cleaned, BLANK_PAUSE).into_owned()
}

/// `_reading_text`: thay `kanji{reading}` bằng cách đọc, bỏ bookmark và highlight.
pub fn reading_text(text: &str) -> String {
    let normalized = normalize_ruby(text);
    let no_bm = BOOKMARK.replace_all(&normalized, "");
    let no_hl = drop_highlight(&no_bm);
    let reading = RUBY.replace_all(&no_hl, |c: &regex::Captures<'_>| c[2].to_owned());
    py_strip(&reading).to_owned()
}

/// `_to_katakana`: hiragana `ぁ`–`ゖ` thành katakana (cộng `0x60`).
pub fn to_katakana(text: &str) -> String {
    text.chars()
        .map(|c| {
            if ('ぁ'..='ゖ').contains(&c) {
                char::from_u32(c as u32 + 0x60).unwrap_or(c)
            } else {
                c
            }
        })
        .collect()
}

/// Kết quả của `_strip_bookmarks`: văn bản đã bỏ tag bookmark, và vị trí từng mark theo cả hai cách đếm.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StrippedBookmarks {
    /// Văn bản không còn tag `<bookmark .../>` (ruby và highlight còn nguyên).
    pub text: String,
    /// Vị trí mark theo chữ bề mặt, theo thứ tự xuất hiện lần đầu.
    pub plain_marks: Vec<(String, usize)>,
    /// Vị trí mark theo kana đọc, theo thứ tự xuất hiện lần đầu.
    pub reading_marks: Vec<(String, usize)>,
}

/// Gán `dict[key] = value` của Python: khóa đã có thì giữ vị trí cũ, đổi giá trị.
fn set_ordered(map: &mut Vec<(String, usize)>, key: &str, value: usize) {
    match map.iter_mut().find(|(k, _)| k == key) {
        Some(slot) => slot.1 = value,
        None => map.push((key.to_owned(), value)),
    }
}

/// `_strip_bookmarks`: tách tag bookmark và ghi vị trí theo ký tự (đếm code point như `len()` của Python).
pub fn strip_bookmarks(text: &str) -> StrippedBookmarks {
    let raw = normalize_ruby(text);
    let mut out = StrippedBookmarks::default();
    let mut plain_len = 0usize;
    let mut reading_len = 0usize;
    let mut last = 0usize;
    for caps in BOOKMARK.captures_iter(&raw) {
        let whole = caps.get(0).map_or(0..0, |m| m.range());
        let seg = &raw[last..whole.start];
        out.text.push_str(seg);
        let bare = drop_highlight(seg);
        let plain_seg = RUBY.replace_all(&bare, |c: &regex::Captures<'_>| c[1].to_owned());
        let reading_seg = RUBY.replace_all(&bare, |c: &regex::Captures<'_>| c[2].to_owned());
        plain_len += py_len(&plain_seg);
        reading_len += py_len(&reading_seg);
        let name = &caps[1];
        set_ordered(&mut out.plain_marks, name, plain_len);
        set_ordered(&mut out.reading_marks, name, reading_len);
        last = whole.end;
    }
    out.text.push_str(&raw[last..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_drops_ruby_reading_and_tags() {
        assert_eq!(
            clean_text_for_tts("{食|た}べる 承{うけたまわ}"),
            "食べる 承"
        );
        assert_eq!(clean_text_for_tts("[[猫]]<bookmark mark='m1'/>"), "猫");
    }

    #[test]
    fn reading_uses_kana_of_ruby() {
        assert_eq!(reading_text("承{うけたまわ}"), "うけたまわ");
    }

    #[test]
    fn bookmarks_counted_in_code_points() {
        let s = strip_bookmarks("承{うけ}<bookmark mark='a'/>x");
        assert_eq!(s.plain_marks, vec![("a".to_owned(), 1)]);
        assert_eq!(s.reading_marks, vec![("a".to_owned(), 2)]);
        assert_eq!(s.text, "承{うけ}x");
    }

    #[test]
    fn katakana_maps_hiragana_block_only() {
        assert_eq!(to_katakana("ぁあ"), "ァア");
        assert_eq!(to_katakana("漢a"), "漢a");
    }

    #[test]
    fn engine_spoken_text_turns_blank_slot_into_pause() {
        // Ô trống điền từ: engine phải nhận dấu lặng dài, không nhận ngoặc rỗng.
        assert_eq!(
            engine_spoken_text("台風{たいふう}の接近{せっきん}に（　）、沿岸部では高波に警戒が必要だ。"),
            "台風の接近に………、沿岸部では高波に警戒が必要だ。"
        );
        for blank in ["( )", "(　)", "（）"] {
            assert_eq!(
                engine_spoken_text(&format!("雨が{blank}次第、被害の確認を始めます。")),
                "雨が………次第、被害の確認を始めます。"
            );
        }
        // Ngoặc có chữ thật và dấu lặng tác giả tự viết phải giữ nguyên.
        assert_eq!(engine_spoken_text("はい(笑)。"), "はい(笑)。");
        assert_eq!(engine_spoken_text("そう……ですか"), "そう……ですか");
    }
}
