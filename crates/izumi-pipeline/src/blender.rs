//! Dựng shot Blender native (Chặng 3 · Mục 3.4).
//!
//! Port có kiểm chứng của `_shot_key` / `_shot_is_current` / vòng lặp shot trong `apps/opencut/pipeline/4_build.py`:
//! - **Khóa nội dung (v2):** băm spec + mã `packages/izumi_blender/**/*.py` + NỘI DUNG tài sản mà spec trỏ tới.
//!   Không dùng mtime hay đường dẫn tuyệt đối. Golden: `tests/parity_blender` (sinh bởi `tools/gen_blender_key_golden.py`).
//! - **Cache:** `scene_cache` với khóa `blender:<khóa>`. Chỉ bỏ qua shot khi file mp4 còn trên đĩa VÀ cache trùng đường dẫn.
//!   Kiểm cache TRƯỚC khi xin lease, nên shot đã có cache không giữ GPU vô ích.
//! - **Lease theo lô (B2):** một lease `GpuLeaseGuard` cho cả chuỗi shot cần dựng (xin lười: khi gặp shot đầu tiên
//!   chưa có cache). Hub offline thì chạy không lease (cùng hành vi `4_build.py`). Busy thì dừng.
//! - **Lỗi (D1):** một shot lỗi dừng cả chuỗi, shot đó không được ghi cache.
//! - **Timeout:** quá `timeout` thì diệt cả cây tiến trình (Windows: `taskkill /T`).
//!
//! Khác biệt có chủ đích (chặt hơn Python, xem README mục 3.4 · INTENTIONAL_STRICTNESS):
//! cache khóa nội dung + kiểm tồn tại file; lease giữ cho cả lô; lỗi shot là lỗi cứng.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use izumi_db::{DbError, IzumiDb};
use serde_json::Value;
use sha2::{Digest, Sha256};
use thiserror::Error;
use tokio::process::{Child, Command};

use crate::lease_guard::{acquire_gpu_or_fallback, GpuLeaseGuard, LeaseError};
use crate::plan::find_blender_shots;

/// Tiền tố khóa `scene_cache` cho shot Blender (dùng chung bảng với imeji, không cần migration).
pub const CACHE_PREFIX: &str = "blender:";
/// Tên người giữ lease, khớp mục đích "render" của `4_build.py` nhưng phân biệt để dễ theo dõi ở hub.
pub const HOLDER: &str = "blender_shots";
/// Timeout mỗi shot (giây), cùng mức `_step_timeout_s` của Python cho bước blender.
pub const DEFAULT_TIMEOUT_SEC: u64 = 2400;
/// Đệm TTL lease thêm vào tổng thời gian ước tính của lô.
const LEASE_MARGIN_SEC: u64 = 600;
/// Khoảng TTL mà hub chấp nhận (`MIN_TTL_SEC`/`MAX_TTL_SEC` của izumi-hub); ngoài khoảng này hub trả 400.
const LEASE_TTL_MIN_SEC: u64 = 10;
const LEASE_TTL_MAX_SEC: u64 = 3600;
/// Phiên bản công thức khóa. Đổi công thức thì đổi chuỗi này (và golden) cùng lúc.
pub const SHOT_KEY_VERSION: &[u8] = b"izumi-blender-shot-v2\n";

/// Khóa băm nội dung của một shot. Phải cho đúng kết quả với `_shot_key(spec, root=...)` trong Python.
///
/// `root` là gốc repo Izumi (chứa `packages/` và `apps/`). Tài sản được tìm theo thứ tự:
/// thư mục chứa spec, `apps/opencut`, rồi `root`; file không tồn tại thì bị bỏ qua (như Python).
pub fn shot_key(spec: &Path, root: &Path) -> io::Result<String> {
    let spec_bytes = fs::read(spec)?;
    let mut digest = Sha256::new();
    digest.update(SHOT_KEY_VERSION);
    digest.update(b"spec\0");
    digest.update(&spec_bytes);

    let package = root.join("packages").join("izumi_blender");
    let mut sources = Vec::new();
    collect_py_files(&package, &mut sources)?;
    // Sắp theo chuỗi POSIX tương đối, khớp `sorted(..., key=as_posix())` ở Python.
    sources.sort_by_key(|p| rel_posix(p, &package));
    for source in &sources {
        digest.update(b"py\0");
        digest.update(rel_posix(source, &package).as_bytes());
        digest.update(b"\0");
        digest.update(fs::read(source)?);
        digest.update(b"\0");
    }

    let spec_value: Value = serde_json::from_slice(&spec_bytes)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("spec JSON: {e}")))?;
    let mut strings = Vec::new();
    collect_strings(&spec_value, &mut strings);

    let spec_dir = spec.parent().unwrap_or(root);
    let opencut = root.join("apps").join("opencut");
    // BTreeMap: thứ tự theo byte UTF-8, khớp `sorted()` của Python trên str.
    let mut assets: BTreeMap<String, String> = BTreeMap::new();
    for text in strings {
        for base in [spec_dir, opencut.as_path(), root] {
            let path = base.join(text);
            if path.is_file() {
                // Python: OSError khi đọc thì dừng dò base và bỏ qua tài sản này (không ghi lỗi).
                if let Ok(bytes) = fs::read(&path) {
                    assets.insert(text.to_string(), hex::encode(Sha256::digest(&bytes)));
                }
                break;
            }
        }
    }
    for (text, sha) in &assets {
        digest.update(b"asset\0");
        digest.update(text.as_bytes());
        digest.update(b"\0");
        digest.update(sha.as_bytes());
        digest.update(b"\0");
    }
    Ok(hex::encode(digest.finalize()))
}

fn rel_posix(path: &Path, base: &Path) -> String {
    path.strip_prefix(base)
        .unwrap_or(path)
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

fn collect_py_files(dir: &Path, out: &mut Vec<PathBuf>) -> io::Result<()> {
    let Ok(entries) = fs::read_dir(dir) else {
        // Python rglob trên thư mục không tồn tại: không có file nào.
        return Ok(());
    };
    for entry in entries {
        let path = entry?.path();
        if path.is_dir() {
            collect_py_files(&path, out)?;
        } else if path.extension().and_then(|e| e.to_str()) == Some("py") && path.is_file() {
            out.push(path);
        }
    }
    Ok(())
}

fn collect_strings<'a>(value: &'a Value, out: &mut Vec<&'a str>) {
    match value {
        Value::Object(map) => map.values().for_each(|v| collect_strings(v, out)),
        Value::Array(items) => items.iter().for_each(|v| collect_strings(v, out)),
        Value::String(s) => out.push(s),
        _ => {}
    }
}

/// Cấu hình chạy một lô shot.
#[derive(Debug, Clone)]
pub struct BlenderShotsConfig {
    /// Gốc repo Izumi.
    pub root: PathBuf,
    /// Lệnh Python chạy `packages/izumi_blender/cli.py`.
    pub python_bin: String,
    /// Đường dẫn Blender tường minh (tương đương biến `BLENDER_BIN`); `None` thì cli.py tự tìm.
    pub blender_bin: Option<String>,
    /// Biến môi trường thêm cho tiến trình con (dùng trong test để kiểm tra số lần gọi).
    pub env: Vec<(String, String)>,
    /// URL hub để xin lease GPU.
    pub hub_url: String,
    /// Không dựng, chỉ xác định shot nào cần dựng.
    pub dry_run: bool,
    /// Timeout mỗi shot.
    pub timeout: Duration,
    /// File nhận nối tiếp stdout và stderr của tiến trình con; `None` thì kế thừa của tiến trình cha.
    pub log_path: Option<PathBuf>,
    /// Thư mục làm việc của tiến trình con; `None` thì kế thừa của tiến trình cha.
    pub cwd: Option<PathBuf>,
}

impl BlenderShotsConfig {
    pub fn new(root: impl Into<PathBuf>, hub_url: impl Into<String>) -> Self {
        Self {
            root: root.into(),
            python_bin: "python".to_string(),
            blender_bin: None,
            env: Vec::new(),
            hub_url: hub_url.into(),
            dry_run: false,
            timeout: Duration::from_secs(DEFAULT_TIMEOUT_SEC),
            log_path: None,
            cwd: None,
        }
    }
}

/// Đường dẫn mp4 đích của một shot, khớp `_shot_output` trong Python.
pub fn shot_output(root: &Path, lesson_name: &str, stem: &str) -> PathBuf {
    root.join("apps")
        .join("opencut")
        .join("apps")
        .join("intro")
        .join("public")
        .join("blender-shots")
        .join(lesson_name)
        .join(format!("{stem}.mp4"))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShotStatus {
    /// Đã có cache hợp lệ: không dựng, không xin lease.
    Cached,
    /// Vừa dựng xong và đã ghi cache.
    Rendered,
    /// Chỉ kế hoạch (dry-run): sẽ dựng.
    Planned,
}

#[derive(Debug, Clone)]
pub struct ShotRecord {
    pub stem: String,
    pub status: ShotStatus,
    pub key: String,
    pub output: PathBuf,
}

#[derive(Debug, Clone, Default)]
pub struct BlenderShotsOutcome {
    pub shots: Vec<ShotRecord>,
}

#[derive(Debug, Error)]
pub enum BlenderShotsError {
    #[error("không đọc được file mô tả shot {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },

    #[error("không chạy được cli.py cho shot '{stem}': {source}")]
    Spawn {
        stem: String,
        #[source]
        source: io::Error,
    },

    #[error(transparent)]
    Lease(#[from] LeaseError),

    #[error("shot '{stem}' lỗi (exit {code:?}), dừng cả lô; shot này không được ghi cache")]
    ShotFailed { stem: String, code: Option<i32> },

    #[error("shot '{stem}' quá {secs} giây, đã diệt tiến trình")]
    Timeout { stem: String, secs: u64 },

    #[error("shot '{stem}' chạy xong nhưng không có file {path}")]
    MissingOutput { stem: String, path: PathBuf },

    #[error(transparent)]
    Db(#[from] DbError),
}

/// Chạy cả lô shot của một bài. Trả về trạng thái từng shot theo thứ tự tên file.
pub async fn run_shots(
    lesson_dir: &Path,
    cfg: &BlenderShotsConfig,
    db: &IzumiDb,
) -> Result<BlenderShotsOutcome, BlenderShotsError> {
    let lesson_name = lesson_dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let specs = find_blender_shots(lesson_dir);
    let mut lease: Option<GpuLeaseGuard> = None;
    let result = run_batch(&lesson_name, &specs, cfg, db, &mut lease).await;
    // Trả lease trên mọi đường thoát (kể cả lỗi). Drop cũng có chốt chặn, nhưng release tường minh.
    if let Some(guard) = lease.take() {
        let _ = guard.release().await;
    }
    result
}

/// Chạy một shot đơn lẻ qua cùng cơ chế cache (`scene_cache`) và GPU lease của [`run_shots`].
pub async fn run_one_shot(
    lesson_dir: &Path,
    spec: &Path,
    cfg: &BlenderShotsConfig,
    db: &IzumiDb,
) -> Result<ShotRecord, BlenderShotsError> {
    let lesson_name = lesson_dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let specs = [spec.to_path_buf()];
    let mut lease: Option<GpuLeaseGuard> = None;
    let result = run_batch(&lesson_name, &specs, cfg, db, &mut lease).await;
    if let Some(guard) = lease.take() {
        let _ = guard.release().await;
    }
    let mut outcome = result?;
    let Some(record) = outcome.shots.pop() else {
        return Err(BlenderShotsError::MissingOutput {
            stem: spec
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "shot".to_string()),
            path: spec.to_path_buf(),
        });
    };
    Ok(record)
}

async fn run_batch(
    lesson_name: &str,
    specs: &[PathBuf],
    cfg: &BlenderShotsConfig,
    db: &IzumiDb,
    lease: &mut Option<GpuLeaseGuard>,
) -> Result<BlenderShotsOutcome, BlenderShotsError> {
    let ttl = batch_lease_ttl(cfg.timeout, specs.len());
    let mut lease_attempted = false;
    let mut outcome = BlenderShotsOutcome::default();

    for spec in specs {
        let stem = spec
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "shot".to_string());
        let key = shot_key(spec, &cfg.root).map_err(|source| BlenderShotsError::Io {
            // CLONE_REASON: BlenderShotsError sở hữu đường dẫn để báo lỗi, spec vẫn được dùng sau đó
            path: spec.clone(),
            source,
        })?;
        let output = shot_output(&cfg.root, lesson_name, &stem);
        let cache_key = format!("{CACHE_PREFIX}{key}");

        // Kiểm cache TRƯỚC khi xin lease.
        if output.is_file() {
            if let Some(entry) = db.get_scene_cache(&cache_key)? {
                if entry.output_path == output.display().to_string() {
                    let key_prefix = &key[..key.len().min(12)];
                    tracing::info!(
                        target: "izumi_pipeline::cache",
                        layer = "blender",
                        %key_prefix,
                        hit = true,
                        saved_ms_est = entry.render_duration_ms.max(0) as u64,
                        "blender shot cache hit"
                    );
                    outcome.shots.push(ShotRecord {
                        stem,
                        status: ShotStatus::Cached,
                        key,
                        output,
                    });
                    continue;
                }
            }
        }

        if cfg.dry_run {
            outcome.shots.push(ShotRecord {
                stem,
                status: ShotStatus::Planned,
                key,
                output,
            });
            continue;
        }

        // Xin lease một lần cho cả lô, khi gặp shot đầu tiên cần dựng.
        if !lease_attempted {
            lease_attempted = true;
            *lease = acquire_gpu_or_fallback(&cfg.hub_url, None, HOLDER, ttl, 0).await?;
        }

        let render_started = Instant::now();
        render_one(spec, &stem, &output, cfg).await?;
        let render_ms = i64::try_from(render_started.elapsed().as_millis()).unwrap_or(i64::MAX);
        db.put_scene_cache_timed(
            &cache_key,
            lesson_name,
            &key,
            &output.display().to_string(),
            render_ms,
        )?;
        let key_prefix = &key[..key.len().min(12)];
        tracing::info!(
            target: "izumi_pipeline::cache",
            layer = "blender",
            %key_prefix,
            hit = false,
            saved_ms_est = 0u64,
            render_ms,
            "blender shot cache miss"
        );
        outcome.shots.push(ShotRecord {
            stem,
            status: ShotStatus::Rendered,
            key,
            output,
        });
    }
    Ok(outcome)
}

/// TTL lease cho cả lô: mỗi shot tối đa `timeout`, cộng đệm, kẹp trong khoảng hub chấp nhận.
fn batch_lease_ttl(timeout: Duration, shots: usize) -> u64 {
    let shots = u64::try_from(shots.max(1)).unwrap_or(u64::MAX);
    timeout
        .as_secs()
        .max(1)
        .saturating_mul(shots)
        .saturating_add(LEASE_MARGIN_SEC)
        .clamp(LEASE_TTL_MIN_SEC, LEASE_TTL_MAX_SEC)
}

async fn render_one(
    spec: &Path,
    stem: &str,
    output: &Path,
    cfg: &BlenderShotsConfig,
) -> Result<(), BlenderShotsError> {
    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent).map_err(|source| BlenderShotsError::Io {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    let cli = cfg
        .root
        .join("packages")
        .join("izumi_blender")
        .join("cli.py");
    let timeout_secs = cfg.timeout.as_secs().max(1);

    // Đổi `cwd` thì đường dẫn tương đối phải được neo vào thư mục của tiến trình cha trước.
    let child_path = |path: &Path| -> Result<PathBuf, BlenderShotsError> {
        if cfg.cwd.is_none() {
            return Ok(path.to_path_buf());
        }
        std::path::absolute(path).map_err(|source| BlenderShotsError::Io {
            path: path.to_path_buf(),
            source,
        })
    };

    let mut cmd = Command::new(&cfg.python_bin);
    cmd.arg(child_path(&cli)?)
        .arg("shot")
        .arg("--spec")
        .arg(child_path(spec)?)
        .arg("--out")
        .arg(child_path(output)?)
        .arg("--timeout")
        .arg(timeout_secs.to_string())
        .kill_on_drop(true);
    if let Some(dir) = &cfg.cwd {
        cmd.current_dir(dir);
    }
    if let Some(log_path) = &cfg.log_path {
        // Ghi thẳng vào file (không qua pipe) nên output lớn không gây deadlock và còn lại khi bị diệt.
        let open_error = |source| BlenderShotsError::Io {
            // CLONE_REASON: BlenderShotsError sở hữu đường dẫn log để báo lỗi
            path: log_path.clone(),
            source,
        };
        let stdout = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log_path)
            .map_err(open_error)?;
        let stderr = stdout.try_clone().map_err(open_error)?;
        cmd.stdout(stdout)
            .stderr(stderr)
            .env("PYTHONUNBUFFERED", "1")
            .env("PYTHONIOENCODING", "utf-8");
    }
    if let Some(bin) = &cfg.blender_bin {
        cmd.env("BLENDER_BIN", bin);
    }
    for (name, value) in &cfg.env {
        cmd.env(name, value);
    }

    let mut child = cmd.spawn().map_err(|source| BlenderShotsError::Spawn {
        stem: stem.to_string(),
        source,
    })?;
    let pid = child.id();
    let status = match tokio::time::timeout(cfg.timeout, child.wait()).await {
        Ok(waited) => waited.map_err(|source| BlenderShotsError::Spawn {
            stem: stem.to_string(),
            source,
        })?,
        Err(_) => {
            kill_tree(pid, &mut child).await;
            return Err(BlenderShotsError::Timeout {
                stem: stem.to_string(),
                secs: timeout_secs,
            });
        }
    };
    if !status.success() {
        return Err(BlenderShotsError::ShotFailed {
            stem: stem.to_string(),
            code: status.code(),
        });
    }
    if !output.is_file() {
        return Err(BlenderShotsError::MissingOutput {
            stem: stem.to_string(),
            path: output.to_path_buf(),
        });
    }
    Ok(())
}

/// Diệt cả cây tiến trình (Blender là con của cli.py). Windows dùng `taskkill /T`, nơi khác diệt tiến trình trực tiếp.
async fn kill_tree(pid: Option<u32>, child: &mut Child) {
    #[cfg(windows)]
    if let Some(pid) = pid {
        let _ = Command::new("taskkill")
            .args(["/T", "/F", "/PID", &pid.to_string()])
            .status()
            .await;
    }
    #[cfg(not(windows))]
    let _ = pid;
    let _ = child.start_kill();
    let _ = child.wait().await;
}

#[cfg(test)]
mod single_shot_tests {
    use super::*;

    #[test]
    fn batch_lease_ttl_stays_within_hub_limits() {
        let per_shot = Duration::from_secs(DEFAULT_TIMEOUT_SEC);
        assert_eq!(batch_lease_ttl(per_shot, 1), 3000);
        assert_eq!(batch_lease_ttl(per_shot, 2), 3600);
        assert_eq!(batch_lease_ttl(per_shot, usize::MAX), 3600);
        assert_eq!(batch_lease_ttl(Duration::ZERO, 0), 601);
    }

    #[tokio::test]
    async fn run_one_shot_hits_cache_without_spawning_python() {
        let dir_name = format!("izumi_blender_one_shot_{}", std::process::id());
        let root = std::env::temp_dir().join(dir_name);
        let lesson = root.join("lessons").join("demo");
        let blender_dir = lesson.join("blender_shots");
        let _ = fs::remove_dir_all(&root);
        assert!(fs::create_dir_all(&blender_dir).is_ok());

        let spec = blender_dir.join("shot_a.json");
        assert!(fs::write(&spec, r#"{"camera":"wide"}"#).is_ok());

        let key = shot_key(&spec, &root).expect("shot_key");
        let output = shot_output(&root, "demo", "shot_a");
        if let Some(parent) = output.parent() {
            assert!(fs::create_dir_all(parent).is_ok());
        }
        assert!(fs::write(&output, b"fake-mp4").is_ok());

        let db = IzumiDb::open(&root.join("cache.db")).expect("open db");
        let cache_key = format!("{CACHE_PREFIX}{key}");
        db.put_scene_cache(&cache_key, "demo", &key, &output.display().to_string())
            .expect("put cache");

        let mut cfg = BlenderShotsConfig::new(&root, "http://127.0.0.1:1");
        cfg.python_bin = "nonexistent-python-binary-for-test".to_string();

        let rec = run_one_shot(&lesson, &spec, &cfg, &db)
            .await
            .expect("cached shot should succeed without spawning");
        assert_eq!(rec.stem, "shot_a");
        assert_eq!(rec.status, ShotStatus::Cached);
        assert_eq!(rec.output, output);

        let _ = fs::remove_dir_all(&root);
    }
}
