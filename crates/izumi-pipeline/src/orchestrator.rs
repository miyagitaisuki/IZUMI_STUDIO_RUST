use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use izumi_db::IzumiDb;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

use crate::clients::{ClientError, HubLeaseClient, PipelineConfig};
use crate::schema::{SceneBundle, SchemaError};

#[derive(Debug, Error)]
pub enum PipelineError {
    #[error("gate check failed with {errors} errors")]
    GateFailed { errors: usize },

    #[error("schema error: {0}")]
    Schema(#[from] SchemaError),

    #[error("database error: {0}")]
    Db(#[from] izumi_db::DbError),

    #[error("client error: {0}")]
    Client(#[from] ClientError),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("blocking build task failed: {0}")]
    Join(#[from] tokio::task::JoinError),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildSummary {
    pub job_id: String,
    pub lesson_code: String,
    pub dry_run: bool,
    pub bundle_output: String,
    pub scene_count: usize,
    pub status: String,
}

/// Kết quả bước chuẩn bị đồng bộ (gate, nạp bundle, ghi job, ghi file).
struct PreparedBuild {
    job_id: String,
    lesson_code: String,
    bundle_output: PathBuf,
    scene_count: usize,
}

/// Ghi `build/scene_bundle.json` (JSON đẹp) và trả về đường dẫn file đã ghi.
///
/// Ownership: mượn `lesson_dir` và `bundle`. Borrowing: bất biến cả hai.
/// Allocation: chuỗi JSON đẹp và `PathBuf`. Clone: không. Complexity: O(kích thước bundle).
fn write_bundle(lesson_dir: &Path, bundle: &SceneBundle) -> Result<PathBuf, PipelineError> {
    let build_dir = lesson_dir.join("build");
    fs::create_dir_all(&build_dir)?;
    let bundle_out = build_dir.join("scene_bundle.json");
    let pretty = serde_json::to_string_pretty(bundle).map_err(SchemaError::Json)?;
    fs::write(&bundle_out, pretty)?;
    Ok(bundle_out)
}

/// Phần việc chặn luồng: đọc/ghi file, parse TSX trong gate và SQLite.
///
/// Ownership: mượn bất biến `lesson_dir` và `db`; trả về `PreparedBuild` sở hữu dữ liệu.
/// Borrowing: `&Path`, `&IzumiDb`. Allocation: `SceneBundle`, chuỗi JSON đẹp, `PathBuf`, `String`.
/// Clone: không. Complexity: O(kích thước thư mục bài + kích thước bundle).
fn prepare_build(lesson_dir: &Path, db: &IzumiDb) -> Result<PreparedBuild, PipelineError> {
    let gate_report = izumi_gate::run_all_gates(lesson_dir, false, None);
    if !gate_report.passed {
        return Err(PipelineError::GateFailed {
            errors: gate_report.error_count,
        });
    }

    let bundle_src = lesson_dir.join("scene_bundle.json");
    let bundle = SceneBundle::load_from_file(&bundle_src)?;

    let job_id = Uuid::new_v4().to_string();
    db.create_job(&job_id, &bundle.lesson_code, "building", None)?;

    // Từ đây job đã tồn tại: mọi lỗi ghi file phải đánh dấu job `failed`, không để kẹt `building`.
    let bundle_out = match write_bundle(lesson_dir, &bundle) {
        Ok(path) => path,
        Err(err) => {
            // Lỗi ghi gốc quan trọng hơn lỗi cập nhật trạng thái, nên bỏ qua lỗi cập nhật.
            let _ = db.update_job_status(&job_id, "failed", Some(&err.to_string()));
            return Err(err);
        }
    };

    Ok(PreparedBuild {
        job_id,
        scene_count: bundle.scenes.len(),
        lesson_code: bundle.lesson_code,
        bundle_output: bundle_out,
    })
}

/// Cập nhật trạng thái job mà không chặn runtime async (SQLite là I/O đồng bộ).
///
/// Ownership: `job_id`/`error_msg` được chuyển vào task chặn luồng. Borrowing: `db` là `Arc`
/// dùng chung. Allocation: một `String` cho `job_id` (cần `'static` cho `spawn_blocking`).
/// Clone: một `Arc::clone` (đếm tham chiếu, không sao chép dữ liệu). Complexity: O(1).
async fn set_job_status(
    db: &Arc<IzumiDb>,
    job_id: &str,
    status: &'static str,
    error_msg: Option<String>,
) -> Result<(), PipelineError> {
    let db = Arc::clone(db); // CLONE_REASON: spawn_blocking cần dữ liệu 'static; Arc chỉ tăng bộ đếm
    let job_id = job_id.to_string(); // spawn_blocking cần sở hữu chuỗi 'static
    tokio::task::spawn_blocking(move || {
        db.update_job_status(&job_id, status, error_msg.as_deref())
    })
    .await??;
    Ok(())
}

/// Chạy một lượt build cho một bài học.
///
/// Hiện chỉ là khung: gate, kiểm bundle, ghi job, xin/nhả GPU lease. Chưa gọi TTS/ComfyUI/Remotion.
///
/// `spawn_blocking` được dùng vì gate (đọc file, parse TSX), SQLite và ghi file đều là I/O chặn
/// luồng; chạy thẳng trong `async fn` sẽ khóa worker của tokio. Task luôn được `await` ngay nên
/// không có task chạy ngầm bị bỏ quên.
///
/// Ownership: `db` là `Arc` dùng chung (caller vẫn giữ bản của mình); `lesson_dir` được mượn.
/// Borrowing: `&Path`, `&PipelineConfig`. Allocation: `PathBuf` sao chép cho task chặn luồng.
/// Clone: một `Arc::clone`. Complexity: O(kích thước bài) cho bước chuẩn bị, còn lại O(1).
pub async fn run_build(
    lesson_dir: &Path,
    cfg: &PipelineConfig,
    db: Arc<IzumiDb>,
    dry_run: bool,
) -> Result<BuildSummary, PipelineError> {
    let prepared = {
        let dir = lesson_dir.to_path_buf(); // spawn_blocking cần sở hữu đường dẫn 'static
        let db = Arc::clone(&db); // CLONE_REASON: task chặn luồng cần 'static; Arc chỉ tăng bộ đếm
        tokio::task::spawn_blocking(move || prepare_build(&dir, &db)).await??
    };

    if !dry_run {
        let lease_client = HubLeaseClient::new(&cfg.hub_url);
        let lease_id = match lease_client.acquire("izumi_pipeline", 600, 0).await {
            Ok(id) => id,
            Err(err) => {
                // Lỗi gốc (lease) quan trọng hơn lỗi ghi trạng thái, nên bỏ qua lỗi ghi ở đây.
                let _ =
                    set_job_status(&db, &prepared.job_id, "failed", Some(err.to_string())).await;
                return Err(PipelineError::Client(err));
            }
        };
        tracing::info!(%lease_id, lesson = %prepared.lesson_code, "Acquired GPU lease for build");
        // Nhả lease là best-effort: lease tự hết hạn theo TTL nếu hub không phản hồi.
        let _ = lease_client.release(&lease_id).await;
    }

    let final_status = if dry_run { "dry_run_ok" } else { "skeleton_ok" };
    set_job_status(&db, &prepared.job_id, final_status, None).await?;

    Ok(BuildSummary {
        job_id: prepared.job_id,
        lesson_code: prepared.lesson_code,
        dry_run,
        bundle_output: prepared.bundle_output.display().to_string(),
        scene_count: prepared.scene_count,
        status: final_status.to_string(),
    })
}
