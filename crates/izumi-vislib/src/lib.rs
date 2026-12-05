//! `izumi-vislib`: schema và luật kiểm của `visuals.json` (Chặng 4 · mục 4.1).
//!
//! - [`schema`]: kiểu dữ liệu, khớp `apps/opencut/apps/intro/src/lesson/types.ts`, xuất TypeScript qua ts-rs.
//! - [`validate`]: luật kiểm, mirror `validate.ts` cho các luật không cần ngữ cảnh ngoài file.
//! - [`scan`]: quét một file hoặc cả thư mục `*.visuals.json`.
//! - [`ops`]: kiểu và luật kiểm cấu trúc của `visuals.ops.json` (mục 4.2).

pub mod error;
pub mod ops;
pub mod scan;
pub mod schema;
pub mod validate;

use std::path::Path;

use serde_json::Value;
use ts_rs::TS;

pub use error::VislibError;
pub use ops::{parse_ops, validate_ops, Op, OpsFile};
pub use schema::VisualsFile;
pub use validate::{Report, SKIPPED_RULES};

/// Parse một file `visuals.json`, trả về cả kiểu đã gõ và `Value` gốc (để tìm khóa lạ).
///
/// Ownership: nhận `&str` mượn, không giữ gì. Allocation: hai lần parse (kiểu và `Value`);
/// chọn vậy để tránh `clone()` một cây JSON lớn. Complexity: O(độ dài văn bản).
pub fn parse_visuals(text: &str) -> Result<(VisualsFile, Value), serde_json::Error> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let file: VisualsFile = serde_json::from_str(text)?;
    let raw: Value = serde_json::from_str(text)?;
    Ok((file, raw))
}

/// Xuất TypeScript bindings của schema vào `out_dir` (ts-rs, R-schema của Chặng 4).
pub fn export_typescript_types(out_dir: &Path) -> Result<(), VislibError> {
    std::fs::create_dir_all(out_dir).map_err(|source| VislibError::Io {
        path: out_dir.to_path_buf(),
        source,
    })?;
    VisualsFile::export_all_to(out_dir)?;
    Ok(())
}
