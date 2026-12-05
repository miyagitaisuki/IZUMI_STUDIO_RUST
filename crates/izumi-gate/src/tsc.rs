//! Luật `tsc --noEmit` cho `custom_scenes/*.tsx` của gate Coder (`CODER_TSX_TSC`).
//!
//! Port `_run_tsc_on_custom_scenes` trong `apps/opencut/pipeline/3_gate_coder.py`: ghi một tsconfig tạm
//! (kế thừa `apps/opencut/apps/intro/tsconfig.json`, thêm paths cho custom-kit / sketch-kit), chạy
//! `bun x tsc --noEmit -p <cấu hình>` với cwd là thư mục intro, rồi xoá cấu hình tạm.
//! Golden: `crates/izumi-gate/tests/parity_coder_py/golden_tsc.json`.

use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

/// Giới hạn thời gian của một lần chạy tsc (như `timeout=60` của Python).
pub const TSC_TIMEOUT: Duration = Duration::from_secs(60);
/// Số ký tự tối đa của đầu ra tsc đưa vào thông điệp lỗi (như `out[:1200]` của Python).
const OUTPUT_LIMIT: usize = 1200;
const CFG_NAME: &str = ".tsconfig.custom_gate.json";
const INTRO_REL: &str = "apps/opencut/apps/intro";

/// Chạy tsc cho các `tsx_files` của bài. `None` nếu tsc pass; `Some(thông điệp)` nếu fail hoặc không chạy được.
pub fn custom_scenes_tsc_error(lesson_dir: &Path, tsx_files: &[PathBuf]) -> Option<String> {
    let lesson = abs_or_same(lesson_dir);
    let Some(intro) = find_intro_dir(&lesson) else {
        return Some(format!(
            "failed to run tsc: không tìm thấy {INTRO_REL}/tsconfig.json quanh {}",
            lesson.display()
        ));
    };

    let build_dir = lesson.join("build");
    if let Err(err) = fs::create_dir_all(&build_dir) {
        return Some(format!("failed to run tsc: {err}"));
    }
    let cfg_path = build_dir.join(CFG_NAME);
    let cfg = tsconfig_json(&intro, tsx_files);
    let text = match serde_json::to_string_pretty(&cfg) {
        Ok(text) => text,
        Err(err) => return Some(format!("failed to run tsc: {err}")),
    };
    if let Err(err) = fs::write(&cfg_path, text) {
        return Some(format!("failed to run tsc: {err}"));
    }

    let outcome = run_tsc(&intro, &cfg_path);
    // Như `finally: tmp_cfg.unlink(missing_ok=True)` của Python.
    let _ = fs::remove_file(&cfg_path);

    match outcome {
        Ok((true, _)) => None,
        Ok((false, output)) => Some(format!(
            "tsc --noEmit failed for custom_scenes:\n{}",
            truncate_chars(&output, OUTPUT_LIMIT)
        )),
        Err(err) => Some(format!("failed to run tsc: {err}")),
    }
}

/// Đi lên từ thư mục bài đến khi gặp `apps/opencut/apps/intro/tsconfig.json`.
fn find_intro_dir(lesson: &Path) -> Option<PathBuf> {
    lesson
        .ancestors()
        .map(|dir| dir.join(INTRO_REL))
        .find(|candidate| candidate.join("tsconfig.json").is_file())
}

/// Nội dung tsconfig tạm, giống dict `cfg` của Python.
fn tsconfig_json(intro: &Path, tsx_files: &[PathBuf]) -> Value {
    let mut include = d_ts_files(intro);
    include.extend(tsx_files.iter().map(|p| path_text(&abs_or_same(p))));
    let custom_kit = intro.join("src").join("lesson").join("custom-kit.ts");
    let sketch_kit = intro.join("src").join("lesson").join("sketch-kit.tsx");
    json!({
        "extends": path_text(&intro.join("tsconfig.json")),
        "compilerOptions": {
            "noEmit": true,
            "baseUrl": path_text(intro),
            "paths": {
                "custom-kit": [path_text(&custom_kit)],
                "@lesson/custom-kit": [path_text(&custom_kit)],
                "sketch-kit": [path_text(&sketch_kit)],
                "@lesson/sketch-kit": [path_text(&sketch_kit)],
            },
        },
        "include": include,
    })
}

/// `src/types/*.d.ts` (không đệ quy, sắp xếp), như `glob("*.d.ts")` của Python.
fn d_ts_files(intro: &Path) -> Vec<String> {
    let dir = intro.join("src").join("types");
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut names: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.ends_with(".d.ts"))
        })
        .collect();
    names.sort();
    names.iter().map(|p| path_text(p)).collect()
}

/// Chạy `bun x tsc --noEmit -p <cfg>`. Trả `(pass, đầu ra stdout+stderr đã strip)`.
///
/// Không dùng vòng lặp `sleep`: hai luồng đọc pipe gửi kết quả qua channel, luồng chính chờ theo
/// deadline bằng `recv_timeout`. Khi tsc thoát, pipe đóng nên cả hai đầu ra xong ngay.
fn run_tsc(intro: &Path, cfg: &Path) -> Result<(bool, String), String> {
    let mut child = spawn_tsc(intro, cfg)?;
    let out_rx = capture(child.stdout.take());
    let err_rx = capture(child.stderr.take());

    let deadline = Instant::now() + TSC_TIMEOUT;
    let out = collect(&out_rx, deadline);
    let err = collect(&err_rx, deadline);
    let (Some(out), Some(err)) = (out, err) else {
        let _ = child.kill();
        let _ = child.wait();
        return Err(format!("timeout after {}s", TSC_TIMEOUT.as_secs()));
    };

    let status = child.wait().map_err(|e| e.to_string())?;
    let combined = format!("{out}\n{err}").trim().to_string();
    Ok((status.success(), combined))
}

/// Thử `bun` trên PATH, rồi `~/.proto/bin/bun` (như `_bun_exe()` của Python).
fn spawn_tsc(intro: &Path, cfg: &Path) -> Result<Child, String> {
    let args = ["x", "tsc", "--noEmit", "-p"];
    let spawn = |program: &Path| {
        Command::new(program)
            .args(args)
            .arg(cfg)
            .current_dir(intro)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
    };
    match spawn(Path::new("bun")) {
        Ok(child) => Ok(child),
        Err(first) => {
            let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"));
            let fallback = home.map(|h| PathBuf::from(h).join(".proto").join("bin").join("bun"));
            match fallback.filter(|p| p.is_file()) {
                Some(path) => spawn(&path).map_err(|e| e.to_string()),
                None => Err(first.to_string()),
            }
        }
    }
}

/// Đọc hết một pipe trong luồng riêng, gửi nội dung qua channel. `None` (không có pipe) coi như rỗng.
fn capture<R: Read + Send + 'static>(pipe: Option<R>) -> Receiver<String> {
    let (tx, rx) = mpsc::channel();
    match pipe {
        Some(mut reader) => {
            thread::spawn(move || {
                let mut buf = Vec::new();
                let _ = reader.read_to_end(&mut buf);
                let _ = tx.send(String::from_utf8_lossy(&buf).into_owned());
            });
        }
        None => {
            let _ = tx.send(String::new());
        }
    }
    rx
}

/// Lấy kết quả của một pipe trước deadline. `None` nếu hết giờ.
fn collect(rx: &Receiver<String>, deadline: Instant) -> Option<String> {
    rx.recv_timeout(deadline.saturating_duration_since(Instant::now()))
        .ok()
}

/// Đường dẫn tuyệt đối và đã rút gọn `.`/`..` (như `Path.resolve()` của Python). Không đụng hệ thống tệp,
/// nên kết quả tsc không phụ thuộc cách người gọi viết đường dẫn.
fn abs_or_same(path: &Path) -> PathBuf {
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    normalize_lexically(&absolute)
}

fn normalize_lexically(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push("..");
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn path_text(path: &Path) -> String {
    path.display().to_string()
}

fn truncate_chars(text: &str, limit: usize) -> String {
    text.chars().take(limit).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncate_counts_chars_not_bytes() {
        assert_eq!(truncate_chars("ăâđ", 2), "ăâ");
        assert_eq!(truncate_chars("abc", 10), "abc");
    }

    #[test]
    fn normalize_removes_parent_segments() {
        let p = Path::new("/repo/crates/izumi-pipeline/../izumi-gate/./tests");
        assert_eq!(
            normalize_lexically(p),
            PathBuf::from("/repo/crates/izumi-gate/tests")
        );
    }

    #[test]
    fn intro_dir_is_found_from_nested_lesson() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let lesson = root.join("crates/izumi-gate/tests/parity_coder_py/19_tsc_valid");
        let found = find_intro_dir(&abs_or_same(&lesson)).expect("tìm thấy intro từ repo");
        assert!(found.ends_with("apps/opencut/apps/intro"));
    }
}
