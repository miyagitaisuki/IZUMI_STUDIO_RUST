//! Cache cảnh theo băm nội dung (Mục 5.3): port `scripts/scene_cache.py`.
//!
//! - `canonical`: JSON chuẩn hoá giống Python (số thực, khóa đã sắp xếp).
//! - `hash`: băm cảnh, băm âm thanh, vân tay cảnh.
//! - `plan`: kế hoạch hit/miss theo cảnh và tỷ lệ frame phải render lại.
//! - `store`: kho clip trên đĩa và bảng `scene_cache` của izumi-db.
//!
//! Đối chiếu với `tests/scene_cache_parity/golden.json` (sinh bởi `tools/gen_scene_cache_golden.py`).

pub mod canonical;
pub mod fingerprint;
pub mod hash;
pub mod plan;
pub mod store;

pub use canonical::canonical_json;
pub use hash::{scene_hash, CustomSources, SceneHashInput, LEGACY_RENDERER_VERSION};
pub use plan::{partition_frames, plan_render, PlanOptions, PlannedScene, RenderPlan};
pub use store::{PruneReport, SceneClipStore, StoreError};
