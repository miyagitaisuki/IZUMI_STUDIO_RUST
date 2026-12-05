//! Luật độ phủ storyboard của gate Coder: mọi thành phần đã duyệt phải được gọi, và số lời gọi cảnh
//! không được ít hơn số cảnh (`COVERAGE_COMPONENT`, `COVERAGE_COUNT`).
//!
//! Port phần "storyboard coverage" của `apps/opencut/pipeline/3_gate_coder.py` (`audit_make_visuals`).
//! Python đếm bằng AST. Ở đây dùng tokenizer thư viện chuẩn: bỏ qua chú thích, chuỗi và `def`/`class`,
//! chỉ tính lời gọi `X.name(...)` (dạng thuộc tính) cho số cảnh. Parity với golden Python giữ độ chính xác này.
//!
//! Giới hạn đã biết: lời gọi nằm trong biểu thức `{...}` của f-string không được đếm (AST Python có đếm).
//! Ca parity hiện chưa có f-string như vậy.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use serde_json::Value;

use crate::approval::approval_violation;
use crate::hash::strip_bom;

/// Các hàm dựng cảnh được đếm vào số cảnh (`_SCENE_BUILDER_METHODS` trong Python).
const SCENE_BUILDERS: &[&str] = &["vn", "conv", "practice", "dialogue", "custom_scene"];

/// Một vi phạm độ phủ: mã ổn định (`COVERAGE_COMPONENT` hoặc `COVERAGE_COUNT`) và thông điệp.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoverageViolation {
    pub code: &'static str,
    pub message: String,
}

/// Kết quả quét lời gọi của `make_visuals.py`.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct CallScan {
    /// Tên mọi hàm được gọi (`f(...)` và `X.f(...)`), tương đương `called_funcs` của Python.
    pub called: BTreeSet<String>,
    /// Số lời gọi dạng thuộc tính tới hàm dựng cảnh, tương đương `scene_calls` của Python.
    pub scene_calls: usize,
    /// Số lời gọi dạng thuộc tính `X.custom_scene(...)`, tương đương `custom_scene_calls` của Python.
    pub custom_scene_calls: usize,
    /// Có `import scripts.vislib[...]` hoặc `from scripts.vislib[...] import ...` (cấu trúc, `has_vislib_import`).
    pub vislib_import: bool,
}

#[derive(Clone, PartialEq)]
enum Last {
    None,
    Dot,
    Ident(String),
    Other,
}

fn is_ident_start(c: char) -> bool {
    c == '_' || c.is_alphabetic()
}

fn is_ident_char(c: char) -> bool {
    c == '_' || c.is_alphanumeric()
}

/// Bỏ qua chuỗi bắt đầu tại `i` (dấu nháy). Trả về chỉ số sau chuỗi. Xử lý nháy ba và escape.
fn skip_string(chars: &[char], i: usize) -> usize {
    let quote = chars[i];
    let triple = i + 2 < chars.len() && chars[i + 1] == quote && chars[i + 2] == quote;
    let mut j = if triple { i + 3 } else { i + 1 };
    while j < chars.len() {
        match chars[j] {
            '\\' => j += 2,
            c if c == quote => {
                if !triple {
                    return j + 1;
                }
                if j + 2 < chars.len() && chars[j + 1] == quote && chars[j + 2] == quote {
                    return j + 3;
                }
                j += 1;
            }
            '\n' if !triple => return j + 1,
            _ => j += 1,
        }
    }
    chars.len()
}

/// Module của dòng `import`/`from` (nếu đúng cú pháp import) và vị trí cuối dòng.
///
/// `from` chỉ là import khi cùng dòng có `import` sau tên module, nên `yield from gen()` không bị nhầm.
fn import_line(chars: &[char], start: usize, keyword: &str) -> Option<(Vec<String>, usize)> {
    let end = chars[start..]
        .iter()
        .position(|&c| c == '\n')
        .map_or(chars.len(), |p| start + p);
    let line: String = chars[start..end].iter().collect();
    let modules = if keyword == "from" {
        let rest = line.trim_start();
        let module = leading_dotted(rest);
        let after = rest[module.len()..].trim_start();
        if module.is_empty() || !after.starts_with("import") {
            return None;
        }
        vec![module]
    } else {
        let names: Vec<String> = line
            .split(',')
            .map(|part| leading_dotted(part.trim_start()))
            .filter(|name| !name.is_empty())
            .collect();
        if names.is_empty() {
            return None;
        }
        names
    };
    Some((modules, end))
}

/// Tên dạng `a.b.c` ở đầu chuỗi (bỏ phần sau khoảng trắng, `as`, `(`, `#`...).
fn leading_dotted(text: &str) -> String {
    text.chars()
        .take_while(|c| is_ident_char(*c) || *c == '.')
        .collect()
}

fn is_vislib_module(module: &str) -> bool {
    module == "scripts.vislib" || module.starts_with("scripts.vislib.")
}

/// Quét lời gọi trong mã Python. Không chạy mã; chỉ tokenizer thô.
pub fn scan_calls(source: &str) -> CallScan {
    let chars: Vec<char> = source.chars().collect();
    let mut scan = CallScan::default();
    let mut last = Last::None;
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i];
        if c == '#' {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            last = Last::Other;
        } else if c == '"' || c == '\'' {
            i = skip_string(&chars, i);
            last = Last::Other;
        } else if c == '.' {
            last = Last::Dot;
            i += 1;
        } else if is_ident_start(c) {
            let start = i;
            while i < chars.len() && is_ident_char(chars[i]) {
                i += 1;
            }
            let name: String = chars[start..i].iter().collect();
            if (name == "from" || name == "import") && last != Last::Dot {
                if let Some((modules, eol)) = import_line(&chars, i, &name) {
                    if modules.iter().any(|m| is_vislib_module(m)) {
                        scan.vislib_import = true;
                    }
                    // Bỏ qua phần còn lại của dòng import (tên, alias) để không đếm nhầm.
                    i = eol;
                    last = Last::Other;
                    continue;
                }
            }
            let mut k = i;
            while k < chars.len() && chars[k].is_whitespace() {
                k += 1;
            }
            let is_call = k < chars.len() && chars[k] == '(';
            let after_def = matches!(&last, Last::Ident(prev) if prev == "def" || prev == "class");
            if is_call && !after_def {
                scan.called.insert(name.clone());
                let is_attr = last == Last::Dot;
                if is_attr && SCENE_BUILDERS.contains(&name.as_str()) {
                    scan.scene_calls += 1;
                }
                if is_attr && name == "custom_scene" {
                    scan.custom_scene_calls += 1;
                }
            }
            last = Last::Ident(name);
        } else {
            if !c.is_whitespace() {
                last = Last::Other;
            }
            i += 1;
        }
    }
    scan
}

/// Đọc JSON, trả về `None` nếu không đọc được (như `except (OSError, ValueError)` của Python).
fn read_json(path: &Path) -> Option<Value> {
    let raw = fs::read_to_string(path).ok()?;
    serde_json::from_str(strip_bom(&raw)).ok()
}

/// Thành phần đã duyệt và số cảnh kỳ vọng, theo đúng thứ tự ưu tiên của Python.
fn expected(lesson_dir: &Path) -> (Vec<String>, usize) {
    let mut approved: Vec<String> = Vec::new();
    let mut expected_scene_count = 0usize;

    // Hash hợp lệ thì lấy từ file duyệt (như `elif approval:`).
    if approval_violation(lesson_dir).is_none() {
        if let Some(data) = read_json(&lesson_dir.join("build").join(".approved_hash")) {
            approved = data
                .get("approved_components")
                .and_then(Value::as_array)
                .map(|items| {
                    items
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            expected_scene_count = data
                .get("scene_count")
                .and_then(Value::as_u64)
                .and_then(|n| usize::try_from(n).ok())
                .unwrap_or(0);
        }
    }

    // Không có thành phần từ file duyệt thì lấy từ storyboard.json (như `if not approved_components`).
    if approved.is_empty() {
        if let Some(raw) = read_json(&lesson_dir.join("storyboard.json")) {
            let scenes = raw
                .get("scenes")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            expected_scene_count = scenes.len();
            let set: BTreeSet<String> = scenes
                .iter()
                .filter_map(|s| s.get("main_component").and_then(Value::as_str))
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect();
            approved = set.into_iter().collect();
        }
    }
    (approved, expected_scene_count)
}

/// Vi phạm độ phủ của bài. Chỉ kiểm khi có `storyboard.json` và `make_visuals.py`, như Python.
pub fn coverage_violations(lesson_dir: &Path) -> Vec<CoverageViolation> {
    if !lesson_dir.join("storyboard.json").exists() {
        return Vec::new();
    }
    let Ok(source) = fs::read_to_string(lesson_dir.join("make_visuals.py")) else {
        return Vec::new();
    };
    let clean = strip_bom(&source);
    // Độ phủ đếm bằng AST, bỏ nhánh chết có điều kiện hằng (P1 #10). `vislib_import` vẫn lấy từ bộ quét
    // token. Nếu AST không đọc được (cú pháp lỗi) thì dùng bộ quét token như cũ.
    let mut scan = scan_calls(clean);
    if let Some(ast) = crate::visuals_ast::call_scan(clean) {
        scan.called = ast.called;
        scan.scene_calls = ast.scene_calls;
        scan.custom_scene_calls = ast.custom_scene_calls;
    }
    let (approved, expected_scene_count) = expected(lesson_dir);

    let mut out = Vec::new();
    for comp in &approved {
        if !scan.called.contains(comp) {
            out.push(CoverageViolation {
                code: "COVERAGE_COMPONENT",
                message: format!(
                    "storyboard coverage: approved component `{comp}` is never called in `make_visuals.py`"
                ),
            });
        }
    }
    if expected_scene_count > 0 && scan.scene_calls < expected_scene_count {
        out.push(CoverageViolation {
            code: "COVERAGE_COUNT",
            message: format!(
                "storyboard coverage: found {} scene call(s) (`L.vn`/`L.conv`/`L.practice`/`L.dialogue`), but storyboard requires at least {expected_scene_count} scene(s)",
                scan.scene_calls
            ),
        });
    }
    out
}
