//! Hành vi vòng shot Blender native (Chặng 3 · 3.4) với Blender GIẢ (shell script), không cần GPU.
//! Chỉ chạy trên Unix; Windows dùng Blender thật trên máy thầy (xem README mục 3.4).

#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use izumi_db::IzumiDb;
use izumi_pipeline::blender::{
    run_shots, shot_key, shot_output, BlenderShotsConfig, BlenderShotsError, ShotStatus,
    CACHE_PREFIX,
};

/// Giả lập `blender -b -P shot.py -- --spec S --out O`: ghi mp4 giả, ghi tên spec vào log, lỗi nếu tên có `boom`.
const STUB: &str = r#"#!/bin/sh
spec=""; out=""
while [ $# -gt 0 ]; do
  case "$1" in
    --spec) spec="$2" ;;
    --out) out="$2" ;;
  esac
  shift
done
if [ -n "$IZUMI_STUB_LOG" ]; then echo "$spec" >> "$IZUMI_STUB_LOG"; fi
case "$spec" in *boom*) echo "boom" >&2; exit 7 ;; esac
[ -n "$out" ] || exit 3
mkdir -p "$(dirname "$out")"
printf 'fake-mp4' > "$out"
echo 'IZUMI_RESULT {"ok": true}'
"#;

const LESSON: &str = "demo";

struct Fixture {
    root: PathBuf,
    lesson: PathBuf,
    stub: PathBuf,
    log: PathBuf,
}

fn setup(tag: &str, shots: &[&str]) -> Fixture {
    let root = std::env::temp_dir().join(format!("izumi_blend_{tag}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let package = root.join("packages").join("izumi_blender");
    fs::create_dir_all(&package).expect("mkdir package");
    let real_cli = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("packages")
        .join("izumi_blender")
        .join("cli.py");
    fs::copy(&real_cli, package.join("cli.py")).expect("copy cli.py thật");

    let lesson = root
        .join("apps")
        .join("opencut")
        .join("lessons")
        .join(LESSON);
    let specs = lesson.join("blender_shots");
    fs::create_dir_all(&specs).expect("mkdir blender_shots");
    fs::create_dir_all(lesson.join("assets")).expect("mkdir assets");
    fs::write(lesson.join("assets").join("bg.png"), "BG-v1\n").expect("write bg");
    for name in shots {
        let spec = format!(
            "{{\"name\": \"{name}\", \"duration\": 3, \"background\": {{\"image\": \"../assets/bg.png\"}}}}\n"
        );
        fs::write(specs.join(format!("{name}.json")), spec).expect("write spec");
    }

    let stub = root.join("fake_blender.sh");
    fs::write(&stub, STUB).expect("write stub");
    fs::set_permissions(&stub, fs::Permissions::from_mode(0o755)).expect("chmod stub");
    let log = root.join("stub.log");
    Fixture {
        root,
        lesson,
        stub,
        log,
    }
}

fn config(fx: &Fixture) -> BlenderShotsConfig {
    let mut cfg = BlenderShotsConfig::new(&fx.root, "http://127.0.0.1:1");
    cfg.python_bin = "python3".to_string();
    cfg.blender_bin = Some(fx.stub.display().to_string());
    cfg.env = vec![("IZUMI_STUB_LOG".to_string(), fx.log.display().to_string())];
    cfg.timeout = Duration::from_secs(60);
    cfg
}

fn launches(fx: &Fixture) -> usize {
    fs::read_to_string(&fx.log)
        .map(|s| s.lines().count())
        .unwrap_or(0)
}

fn spec_path(fx: &Fixture, stem: &str) -> PathBuf {
    fx.lesson.join("blender_shots").join(format!("{stem}.json"))
}

#[tokio::test(flavor = "multi_thread")]
async fn renders_then_serves_from_cache_without_relaunch() {
    let fx = setup("cache", &["a_one", "b_two"]);
    let db = IzumiDb::open_in_memory().expect("db");
    let cfg = config(&fx);

    let first = run_shots(&fx.lesson, &cfg, &db).await.expect("lượt 1");
    let statuses: Vec<ShotStatus> = first.shots.iter().map(|s| s.status).collect();
    assert_eq!(statuses, vec![ShotStatus::Rendered, ShotStatus::Rendered]);
    assert_eq!(launches(&fx), 2);

    let second = run_shots(&fx.lesson, &cfg, &db).await.expect("lượt 2");
    let statuses: Vec<ShotStatus> = second.shots.iter().map(|s| s.status).collect();
    assert_eq!(statuses, vec![ShotStatus::Cached, ShotStatus::Cached]);
    assert_eq!(
        launches(&fx),
        2,
        "shot đã cache không được khởi chạy Blender lần nữa"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn touching_asset_does_not_invalidate_cache() {
    let fx = setup("touch", &["a_one"]);
    let db = IzumiDb::open_in_memory().expect("db");
    let cfg = config(&fx);
    run_shots(&fx.lesson, &cfg, &db).await.expect("lượt 1");

    // Đổi mtime nhưng giữ nguyên nội dung: khóa băm nội dung không được đổi.
    let bg = fx.lesson.join("assets").join("bg.png");
    let future = SystemTime::now() + Duration::from_secs(3600);
    fs::OpenOptions::new()
        .write(true)
        .open(&bg)
        .expect("mở bg")
        .set_modified(future)
        .expect("set mtime");

    let again = run_shots(&fx.lesson, &cfg, &db).await.expect("lượt 2");
    assert_eq!(again.shots[0].status, ShotStatus::Cached);
    assert_eq!(launches(&fx), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn changing_asset_content_rebuilds_the_shot() {
    let fx = setup("content", &["a_one"]);
    let db = IzumiDb::open_in_memory().expect("db");
    let cfg = config(&fx);
    run_shots(&fx.lesson, &cfg, &db).await.expect("lượt 1");

    fs::write(fx.lesson.join("assets").join("bg.png"), "BG-v2\n").expect("sửa bg");
    let again = run_shots(&fx.lesson, &cfg, &db).await.expect("lượt 2");
    assert_eq!(again.shots[0].status, ShotStatus::Rendered);
    assert_eq!(launches(&fx), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn failing_shot_stops_batch_and_is_not_cached() {
    // Sắp theo tên file: a_boom chạy trước, lỗi, nên b_ok không được chạy.
    let fx = setup("fail", &["a_boom", "b_ok"]);
    let db = IzumiDb::open_in_memory().expect("db");
    let cfg = config(&fx);

    let err = run_shots(&fx.lesson, &cfg, &db)
        .await
        .expect_err("phải lỗi");
    match err {
        BlenderShotsError::ShotFailed { stem, code } => {
            assert_eq!(stem, "a_boom");
            // cli.py thoát 1 khi Blender không in IZUMI_RESULT (stub thoát 7 nhưng không in kết quả).
            assert_eq!(code, Some(1));
        }
        other => panic!("lỗi không đúng: {other}"),
    }
    assert_eq!(launches(&fx), 1, "lỗi một shot phải dừng cả lô (D1)");

    let key = shot_key(&spec_path(&fx, "a_boom"), &fx.root).expect("khóa");
    let cached = db
        .get_scene_cache(&format!("{CACHE_PREFIX}{key}"))
        .expect("đọc cache");
    assert!(cached.is_none(), "shot lỗi không được ghi cache");
    assert!(!shot_output(&fx.root, LESSON, "a_boom").exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn dry_run_plans_without_launching_blender() {
    let fx = setup("dry", &["a_one", "b_two"]);
    let db = IzumiDb::open_in_memory().expect("db");
    let mut cfg = config(&fx);
    cfg.dry_run = true;

    let out = run_shots(&fx.lesson, &cfg, &db).await.expect("dry-run");
    assert!(out.shots.iter().all(|s| s.status == ShotStatus::Planned));
    assert_eq!(launches(&fx), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn hub_offline_runs_shots_without_lease() {
    // config() trỏ hub vào cổng không có ai nghe: phải chạy tiếp theo đường fallback không lease.
    let fx = setup("offline", &["a_one"]);
    let db = IzumiDb::open_in_memory().expect("db");
    let out = run_shots(&fx.lesson, &config(&fx), &db)
        .await
        .expect("hub tắt vẫn phải dựng được");
    assert_eq!(out.shots[0].status, ShotStatus::Rendered);
}
