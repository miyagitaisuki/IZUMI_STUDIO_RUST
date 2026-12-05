//! `izumi-vislib`: schema và luật kiểm của `visuals.json` (Chặng 4 · mục 4.1).
//!
//! - [`schema`]: kiểu dữ liệu, khớp `apps/opencut/apps/intro/src/lesson/types.ts`, xuất TypeScript qua ts-rs.
//! - [`validate`]: luật kiểm, mirror `validate.ts` cho các luật không cần ngữ cảnh ngoài file.
//! - [`scan`]: quét một file hoặc cả thư mục `*.visuals.json`.
//! - [`ops`]: kiểu và luật kiểm cấu trúc của `visuals.ops.json` (mục 4.2).
//!
//! Đợt 4.3a: port module nền của `apps/opencut/scripts/vislib/` (mức sàn là **Python**, golden
//! `tests/golden_lessons/fixtures/vislib_core/`):
//!
//! - [`py`]: giá trị kiểu Python ([`PyValue`]/[`PyDict`] giữ thứ tự khóa) và `str`/`repr`/`round`/`strip`.
//! - [`assets_fs`]: trait đọc đĩa ([`AssetFs`]) để test dùng cây giả.
//! - [`presets`]: bảng hằng, `cast`, `resolve_sprite`, `bg_for_outfit` (`presets.py`).
//! - [`profiles`]: `build_project_profile`, `get_project_lane` (`profiles.py`, không YAML).
//! - [`guardrails`]: `validate_visuals` và các luật văn bản (`guardrails.py`). Khác [`validate`] (mirror TS).
//! - [`timepoint`]: `timelock.TimePoint` tối thiểu (dữ liệu + `to_dict`, D6; resolver để 4.3b).
//! - [`boards`]: 13 hàm dựng bảng/cảnh/phấn (`boards.py`), gọi theo tên qua [`boards::call`].
//! - [`effects_menu`]: menu overlay/accent và cảnh báo hiệu ứng của storyboard (`effects_menu.py`).
//! - [`asset_index`]: quét asset trên đĩa và `build/assets.md` (`asset_index.py`).
//! - [`layout_solver`]: bố cục 16:9 và 9:16, đo chữ và auto-split (`layout_solver.py`, Đợt 4.3c PR 1).
//! - [`replay`]: phát lại `visuals.ops.json` (`recorder.py` replay, Đợt 4.4 PR 2).
//! - [`visuals_toml`]: định dạng `visuals.toml` viết tay, dịch sang ops 4.4 rồi phát lại (Đợt 4.5 PR 1).
//! - [`enrichment`]: overlay, nền/sprite mặc định và SFX tự bổ sung cho cảnh (`enrichment.py`, Đợt 4.3c PR 2).

pub mod asset_index;
pub mod assets_fs;
pub mod boards;
pub mod builder;
pub mod effects_menu;
pub mod enrichment;
pub mod error;
pub mod guardrails;
pub mod layout_solver;
pub mod ops;
pub mod presets;
pub mod profiles;
pub mod py;
pub mod replay;
pub mod scan;
pub mod schema;
pub mod timelock;
pub mod timepoint;
pub mod validate;
pub mod visuals_toml;

use std::path::Path;

use serde_json::Value;
use ts_rs::TS;

pub use assets_fs::{AssetFs, RealFs};
pub use error::VislibError;
pub use ops::{parse_ops, validate_ops, Op, OpsFile};
pub use py::{PyDict, PyValue};
pub use schema::VisualsFile;
pub use timepoint::TimePoint;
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
