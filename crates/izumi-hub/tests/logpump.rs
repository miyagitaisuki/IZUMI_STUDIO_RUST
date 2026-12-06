//! Integration tests porting the 4 log/tail tests from `hub/tests/test_phase0.py` (Chặng 6.2b).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use izumi_hub::logpump::{
    rotated_path, run_logpump, tail_file, tail_with_rotated, LogpumpConfig, RotatingWriter,
    SPAWN_FAILED_EXIT_CODE,
};

static TEMP_SEQ: AtomicU64 = AtomicU64::new(1);

struct TempDir {
    root: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let root = std::env::temp_dir().join(format!("izumi_hub_logpump_{label}_{pid}_{seq}"));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("create temp dir");
        Self { root }
    }

    fn path(&self) -> &Path {
        &self.root
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn python_bin() -> String {
    if let Ok(py) = std::env::var("PYTHON") {
        if !py.is_empty() {
            return py;
        }
    }
    if cfg!(windows) {
        "python".to_string()
    } else {
        "python3".to_string()
    }
}

#[test]
fn writer_rotates_and_keeps_n() {
    let dir = TempDir::new("rotate");
    let log = dir.path().join("a.log");
    let mut writer = RotatingWriter::open(log.clone(), 2048, 3).expect("open rotating writer");
    let padding = "x".repeat(40);
    for i in 0..400 {
        let line = format!("dong {i:04} {padding}\n");
        writer.write_bytes(line.as_bytes()).expect("write line");
    }
    writer.close();

    let mut names: Vec<String> = fs::read_dir(dir.path())
        .expect("read dir")
        .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, vec!["a.log", "a.log.1", "a.log.2", "a.log.3"]);

    let mut all_text = String::new();
    for name in &names {
        let p = dir.path().join(name);
        let meta = fs::metadata(&p).expect("stat");
        assert!(
            meta.len() <= 2048,
            "{name} exceeded 2048 bytes: {}",
            meta.len()
        );
        all_text.push_str(&fs::read_to_string(&p).expect("read rotated file"));
    }

    let main_text = fs::read_to_string(&log).expect("read main log");
    assert!(main_text.contains("dong 0399"));
    assert!(!all_text.contains("dong 0000"));
}

#[tokio::test]
async fn logpump_end_to_end_and_exit_code() {
    let dir = TempDir::new("e2e");
    let log = dir.path().join("svc.log");
    let mut cfg = LogpumpConfig::new(log.clone());
    cfg.max_bytes = 20_000;
    cfg.keep = 2;

    let script = "import sys\nfor i in range(3000): print(f'line {i:05d} ' + 'y'*50)\nsys.exit(7)";
    let cmd = vec![python_bin(), "-c".to_string(), script.to_string()];

    let code = run_logpump(&cfg, &cmd).await.expect("run_logpump");
    assert_eq!(code, 7);
    assert!(rotated_path(&log, 2).exists());
    assert!(!rotated_path(&log, 3).exists());

    let main_text = fs::read_to_string(&log).expect("read svc.log");
    let expected_end = format!("line 02999 {}", "y".repeat(50));
    assert!(
        main_text.trim_end().ends_with(&expected_end),
        "unexpected tail: {:?}",
        main_text.lines().last()
    );
}

#[tokio::test]
async fn logpump_missing_program_returns_127_and_logs_error() {
    let dir = TempDir::new("missing");
    let log = dir.path().join("x.log");
    let cfg = LogpumpConfig::new(log.clone());
    let cmd = vec!["khong-co-chuong-trinh-nay-izumi-test".to_string()];

    let code = run_logpump(&cfg, &cmd).await.expect("run_logpump");
    assert_eq!(code, SPAWN_FAILED_EXIT_CODE);

    let text = fs::read_to_string(&log).expect("read x.log");
    assert!(text.contains("không chạy được"));
}

#[test]
fn tail_reads_from_end_and_previous_file() {
    let dir = TempDir::new("tail");
    let log = dir.path().join("t.log");

    let mut big = String::with_capacity(200_000 * 9);
    for i in 0..200_000 {
        use std::fmt::Write;
        let _ = writeln!(big, "L{i}");
    }
    fs::write(&log, &big).expect("write 200k lines");

    let t0 = Instant::now();
    let last3 = tail_file(&log, 3).expect("tail 3");
    let elapsed = t0.elapsed();
    assert_eq!(last3, vec!["L199997", "L199998", "L199999"]);
    assert!(
        elapsed.as_secs_f64() < 0.2,
        "tail_file took too long: {elapsed:?}"
    );

    assert!(tail_file(&log, 0).expect("tail 0").is_empty());

    fs::write(rotated_path(&log, 1), "cu1\ncu2\n").expect("write t.log.1");
    fs::write(&log, "moi\n").expect("write t.log");
    assert_eq!(
        tail_with_rotated(&log, 3).expect("tail_with_rotated"),
        vec!["cu1", "cu2", "moi"]
    );
}
