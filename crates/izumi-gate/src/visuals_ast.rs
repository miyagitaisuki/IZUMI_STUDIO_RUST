//! Luật AST của `make_visuals.py` cho gate Coder: port từ `audit_make_visuals` trong
//! `apps/opencut/pipeline/3_gate_coder.py`.
//!
//! Dùng parser Python thật của Ruff (`ruff_python_parser`) để đọc đúng cấu trúc cú pháp, thay cho việc
//! đoán bằng biểu thức chính quy. Gồm:
//! - `CODER_SYNTAX`: lỗi cú pháp (Python dừng ngay với một lỗi, xem `syntax_error`);
//! - `CODER_DIRECTOR_REF`: dòng nhắc tới file chỉ dành cho director (`y-tuong`, `y_tuong`, `doi-chieu`);
//! - `CODER_TIMING`: số thời gian cứng trong tham số thời gian của lời gọi;
//! - `CODER_HEX_COLOR`: mã màu hex cứng trong lời gọi hoặc dict;
//! - `CODER_CHALK_GLYPH`: glyph cấm trong `chalk('write', ...)`.

use std::sync::OnceLock;

use regex::Regex;
use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Expr, ExprCall, ExprDict, Number, UnaryOp};
use ruff_python_parser::parse_module;
use ruff_text_size::Ranged;

/// Tham số thời gian bị cấm nếu truyền số cứng (`_FORBIDDEN_TIMING_KWARGS`).
const FORBIDDEN_TIMING_KWARGS: &[&str] = &[
    "start",
    "end",
    "duration",
    "start_s",
    "end_s",
    "duration_s",
    "at_s",
    "accent_at",
];

/// Một vi phạm tìm được trong `make_visuals.py`.
#[derive(Debug, Clone, PartialEq)]
pub struct AstFinding {
    pub code: &'static str,
    pub line: u32,
    pub message: String,
}

/// Phân tích `make_visuals.py` (đã bỏ BOM).
///
/// `Err` khi lỗi cú pháp: Python khi đó trả về đúng một lỗi và không chạy luật nào khác.
/// `Ok` chứa các vi phạm của các luật AST (không gồm cú pháp).
pub fn audit(source: &str) -> Result<Vec<AstFinding>, AstFinding> {
    let parsed = match parse_module(source) {
        Ok(parsed) => parsed,
        Err(err) => {
            let line = line_of(source, u32::from(err.location.start()));
            return Err(AstFinding {
                code: "CODER_SYNTAX",
                line,
                message: format!("line {line}: SyntaxError: {}", err.error),
            });
        }
    };

    let mut findings = director_ref_findings(source);
    let mut auditor = Auditor {
        source,
        findings: Vec::new(),
    };
    for stmt in &parsed.syntax().body {
        visitor::Visitor::visit_stmt(&mut auditor, stmt);
    }
    findings.extend(auditor.findings);
    findings.sort_by_key(|f| f.line);
    Ok(findings)
}

/// Dòng nhắc tới file director-only. Mỗi dòng một vi phạm, như Python (không phân biệt hoa thường).
fn director_ref_findings(source: &str) -> Vec<AstFinding> {
    py_splitlines(source)
        .filter(|(_, line)| {
            let low = line.to_lowercase();
            low.contains("y-tuong") || low.contains("y_tuong") || low.contains("doi-chieu")
        })
        .map(|(lineno, _)| AstFinding {
            code: "CODER_DIRECTOR_REF",
            line: lineno,
            message: format!(
                "line {lineno}: tham chiếu file director-only (y-tuong/doi-chieu); \
                 coder chỉ dựng theo storyboard.json + build/filtered_api_docs.md"
            ),
        })
        .collect()
}

struct Auditor<'s> {
    source: &'s str,
    findings: Vec<AstFinding>,
}

impl<'a> Visitor<'a> for Auditor<'_> {
    fn visit_expr(&mut self, expr: &'a Expr) {
        match expr {
            Expr::Call(call) => self.check_call(call),
            Expr::Dict(dict) => self.check_dict(dict),
            _ => {}
        }
        visitor::walk_expr(self, expr);
    }
}

impl Auditor<'_> {
    fn push(&mut self, code: &'static str, offset: u32, message: String) {
        let line = line_of(self.source, offset);
        self.findings.push(AstFinding {
            code,
            line,
            message: format!("line {line}: {message}"),
        });
    }

    fn check_call(&mut self, call: &ExprCall) {
        let name = call_name(&call.func);

        for kw in &call.arguments.keywords {
            if let Some(arg) = &kw.arg {
                let arg_name = arg.as_str();
                if FORBIDDEN_TIMING_KWARGS.contains(&arg_name) {
                    if let Some(val) = numeric_value(&kw.value) {
                        // Python: luôn cấm duration; các tham số còn lại cấm nếu khác 0.
                        if matches!(arg_name, "duration" | "duration_s") || val != 0.0 {
                            self.push(
                                "CODER_TIMING",
                                u32::from(kw.range.start()),
                                format!(
                                    "hardcoded numeric timing `{arg_name}={val}` in `{name}(...)`"
                                ),
                            );
                        }
                    }
                }
            }
            if let Some(text) = str_literal(&kw.value) {
                if is_hex_color(&text) {
                    let key = kw.arg.as_ref().map_or("**", |a| a.as_str());
                    self.push(
                        "CODER_HEX_COLOR",
                        u32::from(kw.range.start()),
                        format!("hardcoded hex color `{key}='{text}'` in `{name}(...)`"),
                    );
                }
            }
        }

        for arg in &call.arguments.args {
            if let Some(text) = str_literal(arg) {
                if is_hex_color(&text) {
                    self.push(
                        "CODER_HEX_COLOR",
                        u32::from(arg.range().start()),
                        format!("hardcoded hex color `'{text}'` in `{name}(...)`"),
                    );
                }
            }
        }

        if name == "chalk" {
            for arg in &call.arguments.args {
                self.check_chalk_arg(arg);
            }
        }
    }

    /// `chalk('write', '<chữ>')` với glyph cấm trong chữ (`_check_chalk_call`).
    fn check_chalk_arg(&mut self, arg: &Expr) {
        let Expr::Tuple(tuple) = arg else { return };
        if tuple.elts.len() < 2 {
            return;
        }
        let kind = str_literal(&tuple.elts[0]);
        let text = str_literal(&tuple.elts[1]);
        if let (Some(kind), Some(text)) = (kind, text) {
            if kind == "write" && banned_chalk_write().is_match(&text) {
                self.push(
                    "CODER_CHALK_GLYPH",
                    u32::from(arg.range().start()),
                    format!(
                        "chalk('write', ...) contains banned glyph(s) in '{}'",
                        truncate(&text, 24)
                    ),
                );
            }
        }
    }

    fn check_dict(&mut self, dict: &ExprDict) {
        for item in &dict.items {
            if let Some(text) = str_literal(&item.value) {
                if is_hex_color(&text) {
                    self.push(
                        "CODER_HEX_COLOR",
                        u32::from(item.value.range().start()),
                        format!("hardcoded hex color `'{text}'` in dict value — use theme tones"),
                    );
                }
            }
        }
    }
}

/// Tên lời gọi: `f(...)` -> `f`, `obj.f(...)` -> `f`, còn lại rỗng (như `_call_name` của Python).
fn call_name(func: &Expr) -> &str {
    match func {
        Expr::Name(name) => name.id.as_str(),
        Expr::Attribute(attr) => attr.attr.as_str(),
        _ => "",
    }
}

/// Giá trị số của literal (kể cả `-1`, `+2.5`). `None` nếu không phải số thực (bool, chuỗi, complex...).
fn numeric_value(expr: &Expr) -> Option<f64> {
    match expr {
        Expr::NumberLiteral(lit) => match &lit.value {
            Number::Int(int) => Some(int.as_i64().map_or(f64::MAX, |v| v as f64)),
            Number::Float(f) => Some(*f),
            Number::Complex { .. } => None,
        },
        Expr::UnaryOp(op) => match op.op {
            UnaryOp::USub => numeric_value(&op.operand).map(|v| -v),
            UnaryOp::UAdd => numeric_value(&op.operand),
            _ => None,
        },
        _ => None,
    }
}

/// Nội dung chuỗi nếu biểu thức là chuỗi literal (kể cả nối chuỗi liền nhau).
fn str_literal(expr: &Expr) -> Option<String> {
    match expr {
        Expr::StringLiteral(s) => Some(s.value.to_str().to_string()),
        _ => None,
    }
}

fn hex_color_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^#(?:[0-9a-fA-F]{3}|[0-9a-fA-F]{6}|[0-9a-fA-F]{8})$")
            .expect("regex mã màu hex hợp lệ")
    })
}

fn is_hex_color(text: &str) -> bool {
    hex_color_regex().is_match(text.trim())
}

fn banned_chalk_write() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"[→←↑↓①-⑳\x{ff65}-\x{ff9f}]").expect("regex glyph chalk hợp lệ"))
}

/// Số dòng (1-based) của vị trí `offset` (byte) trong `source`.
fn line_of(source: &str, offset: u32) -> u32 {
    let end = (offset as usize).min(source.len());
    let newlines = source.as_bytes()[..end]
        .iter()
        .filter(|&&b| b == b'\n')
        .count();
    u32::try_from(newlines + 1).unwrap_or(u32::MAX)
}

/// Tách dòng giống `str.splitlines()` của Python: `\n`, `\r`, `\r\n`, `\v`, `\f`, `\x1c`-`\x1e`,
/// `\x85`, ` `, ` `. Trả về (số dòng 1-based, nội dung dòng).
fn py_splitlines(source: &str) -> impl Iterator<Item = (u32, &str)> {
    let mut lines = Vec::new();
    let mut start = 0usize;
    let mut iter = source.char_indices().peekable();
    while let Some((i, ch)) = iter.next() {
        let is_break = matches!(
            ch,
            '\n' | '\r'
                | '\u{0b}'
                | '\u{0c}'
                | '\u{1c}'
                | '\u{1d}'
                | '\u{1e}'
                | '\u{85}'
                | '\u{2028}'
                | '\u{2029}'
        );
        if !is_break {
            continue;
        }
        lines.push(&source[start..i]);
        let mut next = i + ch.len_utf8();
        if ch == '\r' {
            if let Some(&(j, '\n')) = iter.peek() {
                iter.next();
                next = j + 1;
            }
        }
        start = next;
    }
    if start < source.len() {
        lines.push(&source[start..]);
    }
    lines
        .into_iter()
        .enumerate()
        .map(|(idx, line)| (u32::try_from(idx + 1).unwrap_or(u32::MAX), line))
}

fn truncate(text: &str, max_chars: usize) -> String {
    text.chars().take(max_chars).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splitlines_matches_python_breaks() {
        let lines: Vec<_> = py_splitlines("a\r\nb\u{2028}c\nd").collect();
        assert_eq!(lines, vec![(1, "a"), (2, "b"), (3, "c"), (4, "d")]);
    }

    #[test]
    fn hex_color_needs_exact_shape() {
        assert!(is_hex_color("#FF0000"));
        assert!(is_hex_color(" #abc "));
        assert!(!is_hex_color("#GG0000"));
        assert!(!is_hex_color("#12345"));
    }

    #[test]
    fn timing_zero_is_allowed_except_duration() {
        let ok = audit("L.vn(start=0)\n").expect("cú pháp hợp lệ");
        assert!(ok.iter().all(|f| f.code != "CODER_TIMING"));
        let bad = audit("L.vn(duration=0)\n").expect("cú pháp hợp lệ");
        assert_eq!(bad.iter().filter(|f| f.code == "CODER_TIMING").count(), 1);
    }

    #[test]
    fn syntax_error_is_reported_alone() {
        let err = audit("def (:\n").expect_err("phải lỗi cú pháp");
        assert_eq!(err.code, "CODER_SYNTAX");
    }
}
