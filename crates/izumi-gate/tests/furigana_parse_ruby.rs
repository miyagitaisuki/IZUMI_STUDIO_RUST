//! Ghim hành vi furigana thô với `parseRuby` (ca parity 04). Quyết định: giữ logic oxc.
//! Khi file dùng `parseRuby` (hoặc `<RubyText />`), chuỗi có furigana thô được coi là đã
//! được helper render, không cảnh báo giả. Khi không có helper, furigana thô vẫn bị chặn.
//! Không nới: bản Python (regex) cảnh báo ca 04 nhưng không chặn; Rust giữ nguyên hành vi này có chủ đích.

use izumi_gate::tsx_ast::check_tsx_source;

fn raw_furigana_codes(src: &str) -> usize {
    check_tsx_source("custom_scenes/Ruby.tsx", src)
        .iter()
        .filter(|v| v.code == "CODER_RAW_FURIGANA")
        .count()
}

#[test]
fn parse_ruby_helper_renders_raw_furigana_data_without_warning() {
    // Đúng mẫu ca parity 04: dữ liệu có `勉強{べんきょう}`, render qua parseRuby.
    let src = r#"import { parseRuby } from "./custom-kit";
const DATA = [{ jp: "勉強{べんきょう}" }];
export const Ruby = () => <div>{parseRuby(DATA[0].jp)}</div>;
"#;
    assert_eq!(raw_furigana_codes(src), 0);
}

#[test]
fn raw_furigana_in_jsx_without_helper_is_blocked() {
    // Trong JSX, `勉強{べんきょう}` viết trần là biểu thức JS, không phải chữ. Dạng rò rỉ thật
    // là chuỗi furigana nằm trong biểu thức `{"..."}` mà không có helper.
    let src = r#"export const Leak = () => <div>{"勉強{べんきょう}"}</div>;
"#;
    assert!(raw_furigana_codes(src) >= 1);
}

#[test]
fn raw_furigana_string_without_helper_is_blocked() {
    let src = r#"const DATA = [{ jp: "勉強{べんきょう}" }];
export const Leak = () => <div>{DATA[0].jp}</div>;
"#;
    assert!(raw_furigana_codes(src) >= 1);
}
