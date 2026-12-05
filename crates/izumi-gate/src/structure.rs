//! Luật cấu trúc `make_visuals.py` của gate Coder: phải import `scripts.vislib`, khởi tạo `Lesson(...)`,
//! và gọi `save(...)` (`CODER_VISLIB_IMPORT`, `CODER_LESSON_INIT`, `CODER_SAVE_CALL`).
//!
//! Port ba kiểm tra cuối của `audit_make_visuals` trong `apps/opencut/pipeline/3_gate_coder.py`.
//! Python kiểm trên AST và coi bất kỳ lời gọi nào tên `Lesson`/`save` là đủ (dạng `X.save(...)` cũng vậy);
//! Rust dùng `scan_calls` cùng ngữ nghĩa đó. Giới hạn: file có lỗi cú pháp Python trả về sớm chỉ với
//! `SyntaxError`, còn Rust không parse nên vẫn kiểm cấu trúc (ca như vậy chưa có trong parity).

use crate::coverage::scan_calls;

/// Một vi phạm cấu trúc: mã (đã có tiền tố `CODER_`) và thông điệp giống Python.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructureViolation {
    pub code: &'static str,
    pub message: &'static str,
}

/// Vi phạm cấu trúc của nội dung `make_visuals.py`, theo thứ tự Python.
pub fn structure_violations(source: &str) -> Vec<StructureViolation> {
    let scan = scan_calls(source);
    let mut out = Vec::new();
    if !scan.vislib_import {
        out.push(StructureViolation {
            code: "CODER_VISLIB_IMPORT",
            message: "missing mandatory import from `scripts.vislib` (e.g. `from scripts.vislib import *`)",
        });
    }
    if !scan.called.contains("Lesson") {
        out.push(StructureViolation {
            code: "CODER_LESSON_INIT",
            message: "missing `Lesson(__file__, ...)` initialization",
        });
    }
    if !scan.called.contains("save") {
        out.push(StructureViolation {
            code: "CODER_SAVE_CALL",
            message: "missing `L.save(scenes, check=True, strict=True)` call",
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn has_import(source: &str) -> bool {
        !structure_violations(source)
            .iter()
            .any(|v| v.code == "CODER_VISLIB_IMPORT")
    }

    #[test]
    fn plain_and_submodule_and_alias_imports_count() {
        assert!(has_import("from scripts.vislib import *\n"));
        assert!(has_import("from scripts.vislib.core import *\n"));
        assert!(has_import("import scripts.vislib.theme as T\n"));
        assert!(has_import("import os, scripts.vislib as V\n"));
    }

    #[test]
    fn comments_strings_and_yield_from_do_not_count() {
        assert!(!has_import("# from scripts.vislib import *\n"));
        assert!(!has_import("text = 'from scripts.vislib import *'\n"));
        assert!(!has_import("def f():\n    yield from scripts_helper()\n"));
        assert!(!has_import("from foo import scripts.vislib\n"));
    }

    #[test]
    fn missing_lesson_and_save_are_reported_in_python_order() {
        let codes: Vec<&str> = structure_violations("x = 1\n")
            .iter()
            .map(|v| v.code)
            .collect();
        assert_eq!(
            codes,
            [
                "CODER_VISLIB_IMPORT",
                "CODER_LESSON_INIT",
                "CODER_SAVE_CALL"
            ]
        );
    }
}
