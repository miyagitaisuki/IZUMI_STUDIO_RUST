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
use ruff_python_ast::{Expr, ExprCall, ExprDict, Number, Operator, UnaryOp};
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

/// Tên tham số thời gian Rust chặn thêm so với Python (P1 #7: Python chỉ xét đúng danh sách trên).
/// Lý do: `dur=2*60`, `ms=500` là số thời gian cứng dưới tên khác. Chỉ chặn khi giá trị tính được khác 0.
const EXTRA_TIMING_NAMES: &[&str] = &["dur", "ms", "frames", "delay", "seconds", "secs", "millis"];

fn is_timing_name(name: &str) -> bool {
    FORBIDDEN_TIMING_KWARGS.contains(&name)
        || EXTRA_TIMING_NAMES.contains(&name)
        || name.ends_with("_ms")
        || name.ends_with("_sec")
        || name.ends_with("_secs")
        || name.ends_with("_frames")
}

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
    // Cùng một biểu thức có thể bị thấy qua nhiều lời gọi lồng nhau: bỏ bản trùng hoàn toàn.
    // Không gộp theo dòng, vì Python đếm mỗi vi phạm riêng (parity).
    findings.dedup_by(|a, b| a.code == b.code && a.line == b.line && a.message == b.message);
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
            Expr::BinOp(_) | Expr::StringLiteral(_) | Expr::FString(_) => {
                self.check_folded_director_ref(expr)
            }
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

    /// `DIRECTOR_REF` trên chuỗi đã gấp: `"y-"+"tuong"` hoặc chuỗi liền nhau (P1 #8).
    fn check_folded_director_ref(&mut self, expr: &Expr) {
        let Some(text) = const_str(self.source, expr) else {
            return;
        };
        let is_marker = |t: &str| {
            let low = t.to_lowercase();
            low.contains("y-tuong") || low.contains("y_tuong") || low.contains("doi-chieu")
        };
        // Dòng chứa mốc đã được `director_ref_findings` (theo dòng) bắt: không báo lần hai.
        if is_marker(line_containing(
            self.source,
            u32::from(expr.range().start()),
        )) {
            return;
        }
        if is_marker(&text) {
            self.push(
                "CODER_DIRECTOR_REF",
                u32::from(expr.range().start()),
                "tham chiếu file director-only (y-tuong/doi-chieu) ghép từ chuỗi; coder chỉ dựng theo storyboard.json + build/filtered_api_docs.md".to_string(),
            );
        }
    }

    fn check_call(&mut self, call: &ExprCall) {
        let name = call_name(&call.func);

        for kw in &call.arguments.keywords {
            if let Some(arg) = &kw.arg {
                let arg_name = arg.as_str();
                if is_timing_name(arg_name) {
                    if let Some(val) = const_num(&kw.value) {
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
            self.check_hex_in(&kw.value, name, kw.arg.as_ref().map(|a| a.as_str()));
        }

        for arg in &call.arguments.args {
            self.check_hex_in(arg, name, None);
        }

        if name == "chalk" {
            for arg in &call.arguments.args {
                self.check_chalk_arg(arg);
            }
        }
    }

    /// Mã màu hex trong giá trị, kể cả trong list/tuple/set, nối chuỗi và f-string không biến (P1 #6).
    fn check_hex_in(&mut self, expr: &Expr, call: &str, key: Option<&str>) {
        match expr {
            Expr::List(list) => {
                for elt in &list.elts {
                    self.check_hex_in(elt, call, key);
                }
            }
            Expr::Tuple(tuple) => {
                for elt in &tuple.elts {
                    self.check_hex_in(elt, call, key);
                }
            }
            Expr::Set(set) => {
                for elt in &set.elts {
                    self.check_hex_in(elt, call, key);
                }
            }
            _ => {
                if let Some(text) = const_str(self.source, expr) {
                    if is_hex_color(&text) {
                        let message = match key {
                            Some(k) => {
                                format!("hardcoded hex color `{k}='{text}'` in `{call}(...)`")
                            }
                            None => format!("hardcoded hex color `'{text}'` in `{call}(...)`"),
                        };
                        self.push("CODER_HEX_COLOR", u32::from(expr.range().start()), message);
                    }
                }
            }
        }
    }

    /// `chalk('write', '<chữ>')` với glyph cấm trong chữ (`_check_chalk_call`).
    /// P1 #9: không kiểm được (`*args`, chữ là biến, kiểu là biến) thì báo lỗi, không bỏ qua.
    fn check_chalk_arg(&mut self, arg: &Expr) {
        let offset = u32::from(arg.range().start());
        if let Expr::Starred(_) = arg {
            self.push(
                "CODER_CHALK_GLYPH",
                offset,
                "chalk(*args) không kiểm được glyph cấm; truyền tuple ('write', '<chữ>') trực tiếp"
                    .to_string(),
            );
            return;
        }
        let Expr::Tuple(tuple) = arg else {
            self.push(
                "CODER_CHALK_GLYPH",
                offset,
                "chalk(...) nhận đối số không phải tuple literal: không kiểm được glyph cấm"
                    .to_string(),
            );
            return;
        };
        if tuple.elts.len() < 2 {
            return;
        }
        let Some(kind) = const_str(self.source, &tuple.elts[0]) else {
            self.push(
                "CODER_CHALK_GLYPH",
                offset,
                "chalk(...) có kiểu không phải chuỗi hằng: không kiểm được glyph cấm".to_string(),
            );
            return;
        };
        if kind != "write" {
            return;
        }
        let Some(text) = const_str(self.source, &tuple.elts[1]) else {
            self.push(
                "CODER_CHALK_GLYPH",
                offset,
                "chalk('write', ...) có chữ không phải chuỗi hằng: không kiểm được glyph cấm"
                    .to_string(),
            );
            return;
        };
        if banned_chalk_write().is_match(&text) {
            self.push(
                "CODER_CHALK_GLYPH",
                offset,
                format!(
                    "chalk('write', ...) contains banned glyph(s) in '{}'",
                    truncate(&text, 24)
                ),
            );
        }
    }

    fn check_dict(&mut self, dict: &ExprDict) {
        for item in &dict.items {
            if let Some(text) = const_str(self.source, &item.value) {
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

/// Giá trị số của biểu thức hằng: literal, `-1`, `+2.5`, và phép + - * / // trên hằng (`2*60`).
/// `None` nếu có biến hoặc không phải số (bool, chuỗi, complex, chia cho 0...).
fn const_num(expr: &Expr) -> Option<f64> {
    match expr {
        Expr::NumberLiteral(lit) => match &lit.value {
            Number::Int(int) => Some(int.as_i64().map_or(f64::MAX, |v| v as f64)),
            Number::Float(f) => Some(*f),
            Number::Complex { .. } => None,
        },
        Expr::UnaryOp(op) => match op.op {
            UnaryOp::USub => const_num(&op.operand).map(|v| -v),
            UnaryOp::UAdd => const_num(&op.operand),
            _ => None,
        },
        Expr::BinOp(bin) => {
            let l = const_num(&bin.left)?;
            let r = const_num(&bin.right)?;
            match bin.op {
                Operator::Add => Some(l + r),
                Operator::Sub => Some(l - r),
                Operator::Mult => Some(l * r),
                Operator::Div if r != 0.0 => Some(l / r),
                Operator::FloorDiv if r != 0.0 => Some((l / r).floor()),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Chuỗi hằng sau khi gấp: literal, nối liền nhau (đã gộp bởi parser), `+` giữa hai hằng,
/// và f-string không có biến (bỏ phần `{...}`; `{{` là `{`). `None` nếu có biến.
fn const_str(source: &str, expr: &Expr) -> Option<String> {
    match expr {
        Expr::StringLiteral(s) => Some(s.value.to_str().to_string()),
        Expr::FString(f) => {
            let raw = source.get(
                usize::try_from(u32::from(f.range().start())).ok()?
                    ..usize::try_from(u32::from(f.range().end())).ok()?,
            )?;
            Some(fstring_literal_text(raw))
        }
        Expr::BinOp(bin) if matches!(bin.op, Operator::Add) => {
            let l = const_str(source, &bin.left)?;
            let r = const_str(source, &bin.right)?;
            Some(l + &r)
        }
        _ => None,
    }
}

/// Phần chữ của f-string nguồn (`f"..."`): bỏ tiền tố và dấu nháy, bỏ `{biểu_thức}`, giữ chữ.
fn fstring_literal_text(raw: &str) -> String {
    let body = raw.trim_start_matches(|c: char| c.is_ascii_alphabetic());
    let body = body.trim_matches(|c| c == '"' || c == '\'');
    let mut out = String::new();
    let mut depth = 0usize;
    let mut chars = body.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, depth) {
            ('{', 0) if chars.peek() == Some(&'{') => {
                chars.next();
                out.push('{');
            }
            ('{', 0) => depth = 1,
            ('{', _) => depth += 1,
            ('}', d) if d > 0 => depth -= 1,
            (_, 0) => out.push(c),
            _ => {}
        }
    }
    out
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

/// Nội dung dòng chứa vị trí `offset` (byte), không kèm ký tự xuống dòng.
fn line_containing(source: &str, offset: u32) -> &str {
    let end = (offset as usize).min(source.len());
    let start = source[..end].rfind('\n').map_or(0, |i| i + 1);
    let stop = source[end..].find('\n').map_or(source.len(), |i| end + i);
    &source[start..stop]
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

#[cfg(test)]
mod p1_guardrail_tests {
    use super::*;

    fn codes(src: &str) -> Vec<&'static str> {
        audit(src)
            .expect("cú pháp hợp lệ")
            .iter()
            .map(|f| f.code)
            .collect()
    }

    /// P1 #7: số thời gian dạng biểu thức hoặc tên tham số ngoài danh sách Python vẫn bị chặn.
    #[test]
    fn timing_expression_and_extra_names_are_blocked() {
        assert_eq!(codes("L.vn(start=2*60)\n"), vec!["CODER_TIMING"]);
        assert_eq!(codes("L.vn(dur=2*60)\n"), vec!["CODER_TIMING"]);
        assert_eq!(codes("L.vn(start=1+1)\n"), vec!["CODER_TIMING"]);
        assert_eq!(codes("L.vn(ms=500)\n"), vec!["CODER_TIMING"]);
        assert_eq!(codes("L.vn(lead_ms=-300)\n"), vec!["CODER_TIMING"]);
    }

    /// P1 #7: biến không tính được và số 0 không bị chặn (không đổi luật Python).
    #[test]
    fn timing_variables_and_zero_are_allowed() {
        assert!(codes("L.vn(start=t0)\n").is_empty());
        assert!(codes("L.vn(dur=n*2)\n").is_empty());
        assert!(codes("L.vn(start=0*5)\n").is_empty());
    }

    /// P1 #6: mã màu hex lọt qua list, nối chuỗi, f-string không có biến, nay bị chặn.
    #[test]
    fn hex_hidden_in_list_concat_or_fstring_is_blocked() {
        assert_eq!(
            codes("L.vn(colors=[\"#FF0000\"])\n"),
            vec!["CODER_HEX_COLOR"]
        );
        assert_eq!(codes("L.vn(c=\"#FF\" \"0000\")\n"), vec!["CODER_HEX_COLOR"]);
        assert_eq!(codes("L.vn(c=\"#FF\"+\"0000\")\n"), vec!["CODER_HEX_COLOR"]);
        assert_eq!(codes("L.vn(c=f\"#FF0000\")\n"), vec!["CODER_HEX_COLOR"]);
        assert!(codes("L.vn(c=f\"#{x}\")\n").is_empty());
    }

    /// P1 #9: `chalk(*args)` và `chalk(('write', biến))` không kiểm được nên bị chặn.
    #[test]
    fn chalk_unverifiable_write_is_blocked() {
        assert_eq!(codes("chalk(*args)\n"), vec!["CODER_CHALK_GLYPH"]);
        assert_eq!(codes("chalk(('write', txt))\n"), vec!["CODER_CHALK_GLYPH"]);
        assert_eq!(
            codes("chalk(('write', '→'+'x'))\n"),
            vec!["CODER_CHALK_GLYPH"]
        );
        assert!(codes("chalk(('note', txt))\n").is_empty());
    }

    /// P1 #8: `DIRECTOR_REF` ghép bằng nối chuỗi hoặc chuỗi liền nhau nay bị bắt.
    #[test]
    fn director_ref_split_by_concat_is_blocked() {
        assert_eq!(codes("x = \"y-\"+\"tuong\"\n"), vec!["CODER_DIRECTOR_REF"]);
        assert_eq!(codes("x = \"y\" \"-tuong\"\n"), vec!["CODER_DIRECTOR_REF"]);
        assert!(codes("x = \"hello\"+\"world\"\n").is_empty());
    }
}

/// Bộ quét lời gọi (độ phủ) bằng AST, bỏ qua nhánh chết có điều kiện hằng (P1 #10).
/// `None` khi lỗi cú pháp. Đếm giống `coverage.rs` (tên gọi, số cảnh, custom_scene), nhưng không đếm
/// lời gọi trong thân `if False:`, `if 0:`, `while False:`, hoặc nhánh `else` của `if True:`.
pub fn call_scan(source: &str) -> Option<crate::coverage::CallScan> {
    let parsed = parse_module(source).ok()?;
    let mut scanner = CallScanner {
        scan: crate::coverage::CallScan::default(),
    };
    for stmt in &parsed.syntax().body {
        scanner.visit_stmt(stmt);
    }
    Some(scanner.scan)
}

/// Giá trị đúng/sai của điều kiện hằng; `None` nếu không tính được (biến, biểu thức phức tạp).
fn const_truth(expr: &Expr) -> Option<bool> {
    match expr {
        Expr::BooleanLiteral(b) => Some(b.value),
        Expr::NoneLiteral(_) => Some(false),
        Expr::NumberLiteral(_) => const_num(expr).map(|v| v != 0.0),
        _ => None,
    }
}

struct CallScanner {
    scan: crate::coverage::CallScan,
}

impl CallScanner {
    fn visit_body(&mut self, body: &[ruff_python_ast::Stmt]) {
        for stmt in body {
            self.visit_stmt(stmt);
        }
    }
}

impl<'a> Visitor<'a> for CallScanner {
    fn visit_stmt(&mut self, stmt: &'a ruff_python_ast::Stmt) {
        use ruff_python_ast::Stmt;
        match stmt {
            Stmt::If(node) => {
                // Chuỗi if/elif/else: nhánh sau một nhánh đúng hằng thì là nhánh chết.
                self.visit_expr(&node.test);
                let mut dead = false;
                let truth = const_truth(&node.test);
                if truth != Some(false) {
                    self.visit_body(&node.body);
                }
                if truth == Some(true) {
                    dead = true;
                }
                for clause in &node.elif_else_clauses {
                    if let Some(test) = &clause.test {
                        self.visit_expr(test);
                    }
                    if dead {
                        continue;
                    }
                    let clause_truth = clause.test.as_ref().and_then(const_truth);
                    let is_else = clause.test.is_none();
                    if clause.test.is_some() && clause_truth == Some(false) {
                        continue;
                    }
                    self.visit_body(&clause.body);
                    if is_else || clause_truth == Some(true) {
                        dead = true;
                    }
                }
            }
            Stmt::While(node) => {
                self.visit_expr(&node.test);
                if const_truth(&node.test) != Some(false) {
                    self.visit_body(&node.body);
                }
                self.visit_body(&node.orelse);
            }
            _ => visitor::walk_stmt(self, stmt),
        }
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        if let Expr::Call(call) = expr {
            let name = call_name(&call.func);
            if !name.is_empty() {
                self.scan.called.insert(name.to_string());
            }
            if matches!(call.func.as_ref(), Expr::Attribute(_)) {
                if SCENE_BUILDERS_FOR_SCAN.contains(&name) {
                    self.scan.scene_calls += 1;
                }
                if name == "custom_scene" {
                    self.scan.custom_scene_calls += 1;
                }
            }
        }
        visitor::walk_expr(self, expr);
    }
}

/// Cùng danh sách với `coverage::SCENE_BUILDERS` (Python `_SCENE_BUILDER_METHODS`).
const SCENE_BUILDERS_FOR_SCAN: &[&str] = &["vn", "conv", "practice", "dialogue", "custom_scene"];

#[cfg(test)]
mod dead_branch_scan_tests {
    use super::*;

    fn scan(src: &str) -> crate::coverage::CallScan {
        call_scan(src).expect("cú pháp hợp lệ")
    }

    /// P1 #10: `if False:` là nhánh chết, lời gọi bên trong không được tính độ phủ.
    #[test]
    fn if_false_body_is_not_counted() {
        let s = scan("if False:\n    L.vn()\n");
        assert_eq!(s.scene_calls, 0);
        assert!(!s.called.contains("vn"));
    }

    #[test]
    fn if_zero_body_is_not_counted() {
        assert_eq!(scan("if 0:\n    L.conv()\n").scene_calls, 0);
    }

    #[test]
    fn else_of_if_true_is_dead() {
        let s = scan("if True:\n    L.vn()\nelse:\n    L.conv()\n");
        assert_eq!(s.scene_calls, 1, "chỉ nhánh True đếm");
        assert!(!s.called.contains("conv"));
    }

    #[test]
    fn while_false_body_is_dead() {
        assert_eq!(scan("while False:\n    L.practice()\n").scene_calls, 0);
    }

    /// Điều kiện không tính được (biến) thì cả hai nhánh vẫn được đếm, không đoán.
    #[test]
    fn unknown_condition_counts_both_branches() {
        let s = scan("if flag:\n    L.vn()\nelse:\n    L.conv()\n");
        assert_eq!(s.scene_calls, 2);
    }

    /// Ca cũ không đổi: lời gọi bình thường vẫn đếm đúng.
    #[test]
    fn normal_calls_still_counted() {
        let s = scan("L.vn()\nL.custom_scene()\nhelper()\n");
        assert_eq!(s.scene_calls, 2);
        assert_eq!(s.custom_scene_calls, 1);
        assert!(s.called.contains("helper"));
    }
}
