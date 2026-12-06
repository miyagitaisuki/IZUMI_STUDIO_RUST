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
pub mod plan_file;
pub mod store;
pub mod timeline;

pub use canonical::canonical_json;
pub use fingerprint::renderer_fingerprint;
pub use hash::{scene_hash, CustomSources, SceneHashInput, LEGACY_RENDERER_VERSION};
pub use plan::{partition_frames, plan_render, PlanOptions, PlannedScene, RenderPlan};
pub use plan_file::{
    build_plan_file, custom_sources_for, read_plan_file, verify_plan_file, write_plan_atomic,
    PlanFileError, ScenePlanEntry, ScenePlanFile, PLAN_SCHEMA_VERSION,
};
pub use store::{PruneReport, SceneClipStore, StoreError};
pub use timeline::{
    body_range, keyword_of, partition_frames_ts, plan_scenes, plan_timeline, round_ms,
    total_frames_of, Segment, TimelineError, TimelineInput,
};
