use std::sync::OnceLock;

use oxc::allocator::Allocator;
use oxc::ast::ast::{
    Argument, CallExpression, ComputedMemberExpression, ExportAllDeclaration,
    ExportFromDeclaration, Expression, IdentifierReference, ImportDeclaration, ImportExpression,
    JSXAttribute, JSXAttributeName, JSXElement, JSXElementName, JSXExpressionContainer, JSXText,
    StaticMemberExpression, StringLiteral, TemplateLiteral,
};
use oxc::ast_visit::{walk, Visit};
use oxc::parser::Parser;
use oxc::span::SourceType;
use regex::Regex;

use crate::hash::strip_bom;
use crate::report::GateViolation;

const FORBIDDEN_IDENTIFIERS: &[&str] = &[
    "eval",
    "Function",
    "fetch",
    "XMLHttpRequest",
    "dangerouslySetInnerHTML",
];

const FORBIDDEN_GLOBAL_PROPS: &[&str] = &["eval", "Function", "fetch", "open", "cookie"];

fn furigana_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        let pat = concat!(
            r"[\u{4E00}-\u{9FFF}\u{3400}-\u{4DBF}々〆ヵヶ]",
            r"\{[\u{3040}-\u{309F}\u{30A0}-\u{30FF}ー]+\}"
        );
        // expect: `pat` là hằng ghép từ literal; chỉ lỗi nếu sửa sai mẫu và test tsx_ast phủ hàm này.
        Regex::new(pat).expect("valid furigana regex")
    })
}

fn offset_to_line_col(source: &str, offset: u32) -> (u32, u32) {
    let target = usize::try_from(offset).unwrap_or(0).min(source.len());
    let mut line: u32 = 1;
    let mut col: u32 = 1;
    for (idx, ch) in source.char_indices() {
        if idx >= target {
            break;
        }
        if ch == '\n' {
            line += 1;
            col = 1;
        } else {
            col += 1;
        }
    }
    (line, col)
}

/// Cùng quy tắc với `_is_allowed_tsx_import` của Python: react, remotion và @remotion/*,
/// và custom-kit / sketch-kit (có hoặc không đường dẫn tương đối, có hoặc không đuôi .ts/.tsx).
/// Không cho phép file tương đối tùy ý (`./helper`) hay tên trần (`CustomSceneShell`) như bản cũ.
fn is_import_allowed(specifier: &str) -> bool {
    if specifier == "react" || specifier.starts_with("react/") {
        return true;
    }
    if specifier == "remotion" || specifier.starts_with("@remotion/") {
        return true;
    }
    let slashed = specifier.replace('\\', "/");
    let without_ts = slashed.strip_suffix(".ts").unwrap_or(&slashed);
    let norm = without_ts.strip_suffix(".tsx").unwrap_or(without_ts);
    matches!(norm, "custom-kit" | "sketch-kit")
        || norm.ends_with("/custom-kit")
        || norm.ends_with("/sketch-kit")
}

struct TsxVisitor<'src> {
    file: String,
    source: &'src str,
    violations: Vec<GateViolation>,
    in_ruby_text_depth: usize,
    in_parse_ruby_depth: usize,
    in_jsx_expr_depth: usize,
    uses_ruby_helper: bool,
    deferred_string_furigana: Vec<(u32, String)>,
}

impl<'src> TsxVisitor<'src> {
    fn push_error(
        &mut self,
        code: &str,
        offset: u32,
        message: impl Into<String>,
        hint: Option<&str>,
    ) {
        let (line, col) = offset_to_line_col(self.source, offset);
        self.violations.push(GateViolation::error(
            code,
            Some(self.file.clone()), // CLONE_REASON: GateViolation sở hữu tên file; self chỉ được mượn (&mut self)
            Some(line),
            Some(col),
            message,
            hint,
        ));
    }

    fn check_import_source(&mut self, specifier: &str, offset: u32) {
        if !is_import_allowed(specifier) {
            self.push_error(
                "CODER_UNSAFE_IMPORT",
                offset,
                format!("Import '{specifier}' is not in the Gate 3 allowlist"),
                Some("Only react, remotion, ./custom-kit, ./sketch-kit, and local scene helpers"),
            );
        }
    }

    fn check_raw_furigana(&mut self, text: &str, offset: u32, in_jsx_render: bool) {
        if self.in_ruby_text_depth > 0 || self.in_parse_ruby_depth > 0 {
            return;
        }
        if let Some(m) = furigana_regex().find(text) {
            if in_jsx_render || self.in_jsx_expr_depth > 0 {
                self.push_error(
                    "CODER_RAW_FURIGANA",
                    offset,
                    format!("Raw furigana '{}' leaked outside <RubyText />", m.as_str()),
                    Some("Render Japanese ruby text using <RubyText text=\"...\" />"),
                );
            } else {
                self.deferred_string_furigana
                    .push((offset, m.as_str().to_string()));
            }
        }
    }
}

impl<'a> Visit<'a> for TsxVisitor<'_> {
    fn visit_import_declaration(&mut self, it: &ImportDeclaration<'a>) {
        if let Some(spec) = it.source.value.as_str() {
            self.check_import_source(spec, it.source.span.start);
        }
        walk::walk_import_declaration(self, it);
    }

    fn visit_export_from_declaration(&mut self, it: &ExportFromDeclaration<'a>) {
        if let Some(spec) = it.source.value.as_str() {
            self.check_import_source(spec, it.source.span.start);
        }
        walk::walk_export_from_declaration(self, it);
    }

    fn visit_export_all_declaration(&mut self, it: &ExportAllDeclaration<'a>) {
        if let Some(spec) = it.source.value.as_str() {
            self.check_import_source(spec, it.source.span.start);
        }
        walk::walk_export_all_declaration(self, it);
    }

    fn visit_import_expression(&mut self, it: &ImportExpression<'a>) {
        self.push_error(
            "CODER_DYNAMIC_IMPORT",
            it.span.start,
            "Dynamic import() is forbidden in custom scenes",
            Some("Use static allowlisted ES imports at top of file"),
        );
        walk::walk_import_expression(self, it);
    }

    fn visit_call_expression(&mut self, it: &CallExpression<'a>) {
        let mut is_parse_ruby = false;
        if let Expression::Identifier(ident) = &it.callee {
            let name = ident.name.as_str();
            if name == "require" {
                self.push_error(
                    "CODER_UNSAFE_REQUIRE",
                    it.span.start,
                    "CommonJS require() is forbidden in custom scenes",
                    Some("Remove require() and use allowlisted static imports"),
                );
            } else if name == "parseRuby" {
                self.uses_ruby_helper = true;
                is_parse_ruby = true;
            }
        }

        if is_parse_ruby {
            self.in_parse_ruby_depth += 1;
            walk::walk_call_expression(self, it);
            self.in_parse_ruby_depth -= 1;
        } else {
            walk::walk_call_expression(self, it);
        }
    }

    fn visit_identifier_reference(&mut self, it: &IdentifierReference<'a>) {
        let name = it.name.as_str();
        if FORBIDDEN_IDENTIFIERS.contains(&name) {
            self.push_error(
                "CODER_UNSAFE_API",
                it.span.start,
                format!("Forbidden unsafe identifier '{name}' used in custom scene"),
                Some("Remove network/eval/unsafe DOM APIs from Remotion scenes"),
            );
        }
        walk::walk_identifier_reference(self, it);
    }

    fn visit_static_member_expression(&mut self, it: &StaticMemberExpression<'a>) {
        if let Expression::Identifier(obj) = &it.object {
            let obj_name = obj.name.as_str();
            let prop_name = it.property.name.as_str();
            let is_global_obj = matches!(obj_name, "window" | "globalThis" | "document");
            if is_global_obj && FORBIDDEN_GLOBAL_PROPS.contains(&prop_name) {
                self.push_error(
                    "CODER_UNSAFE_API",
                    it.span.start,
                    format!("Forbidden global property access '{obj_name}.{prop_name}'"),
                    Some("Avoid direct browser/global side-effect APIs"),
                );
            }
        }
        walk::walk_static_member_expression(self, it);
    }

    fn visit_computed_member_expression(&mut self, it: &ComputedMemberExpression<'a>) {
        if let Expression::Identifier(obj) = &it.object {
            let obj_name = obj.name.as_str();
            if matches!(obj_name, "window" | "globalThis" | "document") {
                if let Expression::StringLiteral(lit) = &it.expression {
                    if let Some(key) = lit.value.as_str() {
                        if FORBIDDEN_GLOBAL_PROPS.contains(&key) {
                            self.push_error(
                                "CODER_UNSAFE_API",
                                it.span.start,
                                format!("Forbidden computed global access '{obj_name}[\"{key}\"]'"),
                                Some("Avoid dynamic access to unsafe global APIs"),
                            );
                        }
                    }
                }
            }
        }
        walk::walk_computed_member_expression(self, it);
    }

    fn visit_jsx_attribute(&mut self, it: &JSXAttribute<'a>) {
        if let JSXAttributeName::Identifier(id) = &it.name {
            if id.name.as_str() == "dangerouslySetInnerHTML" {
                self.push_error(
                    "CODER_UNSAFE_API",
                    it.span.start,
                    "Forbidden JSX attribute 'dangerouslySetInnerHTML' used in custom scene",
                    Some("Render safe React/JSX elements instead of raw HTML injection"),
                );
            }
        }
        walk::walk_jsx_attribute(self, it);
    }

    fn visit_jsx_element(&mut self, it: &JSXElement<'a>) {
        let is_ruby = match &it.opening_element.name {
            JSXElementName::Identifier(id) => id.name.as_str() == "RubyText",
            JSXElementName::IdentifierReference(id) => id.name.as_str() == "RubyText",
            _ => false,
        };
        if is_ruby {
            self.uses_ruby_helper = true;
            self.in_ruby_text_depth += 1;
            walk::walk_jsx_element(self, it);
            self.in_ruby_text_depth -= 1;
        } else {
            walk::walk_jsx_element(self, it);
        }
    }

    fn visit_jsx_expression_container(&mut self, it: &JSXExpressionContainer<'a>) {
        self.in_jsx_expr_depth += 1;
        walk::walk_jsx_expression_container(self, it);
        self.in_jsx_expr_depth -= 1;
    }

    fn visit_jsx_text(&mut self, it: &JSXText<'a>) {
        self.check_raw_furigana(it.value.as_str(), it.span.start, true);
        walk::walk_jsx_text(self, it);
    }

    fn visit_string_literal(&mut self, it: &StringLiteral<'a>) {
        if let Some(val) = it.value.as_str() {
            self.check_raw_furigana(val, it.span.start, false);
        }
        walk::walk_string_literal(self, it);
    }

    fn visit_template_literal(&mut self, it: &TemplateLiteral<'a>) {
        for quasi in &it.quasis {
            self.check_raw_furigana(quasi.value.raw.as_str(), quasi.span.start, false);
        }
        walk::walk_template_literal(self, it);
    }
}

pub fn check_tsx_source(file_label: &str, raw_source: &str) -> Vec<GateViolation> {
    let source = strip_bom(raw_source);
    let allocator = Allocator::default();
    let ret = Parser::new(&allocator, source, SourceType::tsx()).parse();

    let mut violations = Vec::new();
    for err in &ret.diagnostics {
        let offset = err
            .labels
            .as_ref()
            .first()
            .map(|label| label.offset())
            .unwrap_or(0);
        let (line, col) = offset_to_line_col(source, offset);
        violations.push(GateViolation::error(
            "CODER_TSX_SYNTAX",
            Some(file_label.to_string()),
            Some(line),
            Some(col),
            format!("TSX syntax error: {err}"),
            Some("Fix TypeScript/JSX syntax before running Gate 3"),
        ));
    }

    let mut visitor = TsxVisitor {
        file: file_label.to_string(),
        source,
        violations,
        in_ruby_text_depth: 0,
        in_parse_ruby_depth: 0,
        in_jsx_expr_depth: 0,
        uses_ruby_helper: false,
        deferred_string_furigana: Vec::new(),
    };
    visitor.visit_program(&ret.program);
    if !visitor.uses_ruby_helper {
        let deferred = std::mem::take(&mut visitor.deferred_string_furigana);
        for (offset, matched) in deferred {
            visitor.push_error(
                "CODER_RAW_FURIGANA",
                offset,
                format!("Raw furigana '{matched}' found in file without <RubyText />"),
                Some("Render Japanese ruby text using <RubyText text=\"...\" />"),
            );
        }
    }
    visitor.violations
}

/// Module Node builtin bị cấm. Python báo kép (lỗi import + lỗi API), bản này giữ nguyên cách báo đó.
const NODE_BUILTINS: &[&str] = &["fs", "path", "os", "http", "https", "net", "child_process"];
/// API mà gate Python cấm nhưng bản oxc chưa có (`setTimeout(`, `WebSocket`...).
const EXTRA_FORBIDDEN_CALLS: &[&str] = &["setTimeout", "setInterval", "requestAnimationFrame"];
const EXTRA_FORBIDDEN_IDENTIFIERS: &[&str] = &["WebSocket", "child_process"];

/// Pass oxc bổ sung cho các luật Python có mà `check_tsx_source` chưa có:
/// - `CODER_TSX_API`: API bị cấm còn thiếu, và module Node builtin báo kép như Python;
/// - `CODER_TSX_STRUCTURE`: phải thật sự gọi `useVideoConfig()` và có `data-audit-role=` trên JSX.
///   Kiểm bằng AST nên chú thích hay chuỗi chứa chữ đó không được tính (chặt hơn substring của Python).
pub fn check_tsx_gate_extras(file_label: &str, raw_source: &str) -> Vec<GateViolation> {
    let source = strip_bom(raw_source);
    let allocator = Allocator::default();
    let ret = Parser::new(&allocator, source, SourceType::tsx()).parse();

    let mut visitor = ExtrasVisitor {
        file: file_label.to_string(),
        source,
        violations: Vec::new(),
        has_use_video_config: false,
        has_audit_role: false,
    };
    visitor.visit_program(&ret.program);

    if !visitor.has_use_video_config {
        visitor.push(
            "CODER_TSX_STRUCTURE",
            0,
            "must call `useVideoConfig()` for responsive 16:9 / 9:16 layout",
        );
    }
    if !visitor.has_audit_role {
        visitor.push(
            "CODER_TSX_STRUCTURE",
            0,
            "must include at least one `data-audit-role=` attribute",
        );
    }
    visitor.violations
}

struct ExtrasVisitor<'src> {
    file: String,
    source: &'src str,
    violations: Vec<GateViolation>,
    has_use_video_config: bool,
    has_audit_role: bool,
}

impl ExtrasVisitor<'_> {
    fn push(&mut self, code: &str, offset: u32, message: &str) {
        let (line, col) = offset_to_line_col(self.source, offset);
        self.violations.push(GateViolation::error(
            code,
            Some(self.file.clone()), // CLONE_REASON: GateViolation sở hữu tên file; self chỉ được mượn
            Some(line),
            Some(col),
            message,
            Some("Sửa theo luật gate Coder (xem docs/LO-TRINH-RUST.md)"),
        ));
    }

    /// Module bị cấm: `node:*` báo một lần cho tiền tố, và thêm một lần nếu là module builtin.
    fn check_module(&mut self, spec: &str, offset: u32) {
        if let Some(bare) = spec.strip_prefix("node:") {
            self.push("CODER_TSX_API", offset, "forbidden API/pattern `node:*`");
            if NODE_BUILTINS.contains(&bare) {
                self.push(
                    "CODER_TSX_API",
                    offset,
                    &format!("forbidden API/pattern `{bare}`"),
                );
            }
        } else if NODE_BUILTINS.contains(&spec) {
            self.push(
                "CODER_TSX_API",
                offset,
                &format!("forbidden API/pattern `{spec}`"),
            );
        }
    }
}

impl<'a> Visit<'a> for ExtrasVisitor<'_> {
    fn visit_import_declaration(&mut self, it: &ImportDeclaration<'a>) {
        if let Some(spec) = it.source.value.as_str() {
            self.check_module(spec, it.source.span.start);
        }
        walk::walk_import_declaration(self, it);
    }

    fn visit_export_from_declaration(&mut self, it: &ExportFromDeclaration<'a>) {
        if let Some(spec) = it.source.value.as_str() {
            self.check_module(spec, it.source.span.start);
        }
        walk::walk_export_from_declaration(self, it);
    }

    fn visit_call_expression(&mut self, it: &CallExpression<'a>) {
        if let Expression::Identifier(callee) = &it.callee {
            let name = callee.name.as_str();
            if name == "useVideoConfig" {
                self.has_use_video_config = true;
            }
            if EXTRA_FORBIDDEN_CALLS.contains(&name) {
                self.push(
                    "CODER_TSX_API",
                    it.span.start,
                    &format!("forbidden API/pattern `{name}(`"),
                );
            }
            if name == "require" {
                if let Some(Argument::StringLiteral(lit)) = it.arguments.first() {
                    if let Some(spec) = lit.value.as_str() {
                        self.check_module(spec, it.span.start);
                    }
                }
            }
        }
        walk::walk_call_expression(self, it);
    }

    fn visit_identifier_reference(&mut self, it: &IdentifierReference<'a>) {
        let name = it.name.as_str();
        if EXTRA_FORBIDDEN_IDENTIFIERS.contains(&name) {
            self.push(
                "CODER_TSX_API",
                it.span.start,
                &format!("forbidden API/pattern `{name}`"),
            );
        }
        walk::walk_identifier_reference(self, it);
    }

    fn visit_static_member_expression(&mut self, it: &StaticMemberExpression<'a>) {
        if let Expression::Identifier(obj) = &it.object {
            if obj.name.as_str() == "Math" && it.property.name.as_str() == "random" {
                self.push(
                    "CODER_TSX_API",
                    it.span.start,
                    "forbidden API/pattern `Math.random(`",
                );
            }
        }
        walk::walk_static_member_expression(self, it);
    }

    fn visit_jsx_attribute(&mut self, it: &JSXAttribute<'a>) {
        if let JSXAttributeName::Identifier(id) = &it.name {
            if id.name.as_str() == "data-audit-role" {
                self.has_audit_role = true;
            }
        }
        walk::walk_jsx_attribute(self, it);
    }
}

#[cfg(test)]
mod custom_scene_shell_guard_tests {
    use super::*;
    use crate::report::Severity;

    fn unsafe_import_count(src: &str) -> usize {
        check_tsx_source("custom_scenes/Probe.tsx", src)
            .iter()
            .filter(|v| v.code == "CODER_UNSAFE_IMPORT" && v.severity == Severity::Error)
            .count()
    }

    /// F1 (bất biến vĩnh viễn): tên trần `CustomSceneShell` KHÔNG được import, mọi dạng cú pháp.
    /// Python `_is_allowed_tsx_import` chỉ cho react, remotion, @remotion/*, custom-kit, sketch-kit.
    /// Commit 13bd67a từng thêm `CustomSceneShell` vào allowlist; test này chặn việc đó tái diễn.
    #[test]
    fn default_named_namespace_and_side_effect_imports_of_custom_scene_shell_are_blocked() {
        let cases = [
            "import X from 'CustomSceneShell';\n",
            "import { CustomSceneShell } from 'CustomSceneShell';\n",
            "import * as X from 'CustomSceneShell';\n",
            "import 'CustomSceneShell';\n",
        ];
        for src in cases {
            assert!(
                unsafe_import_count(src) >= 1,
                "phải chặn import CustomSceneShell trong: {src:?}"
            );
        }
    }

    /// Kiểm đối chứng: custom-kit vẫn được phép, nên test trên không chỉ đúng vì allowlist rỗng.
    #[test]
    fn custom_kit_import_is_still_allowed() {
        assert_eq!(
            unsafe_import_count("import { Shell } from 'custom-kit';\n"),
            0,
            "custom-kit phải được phép như Python"
        );
    }
}
