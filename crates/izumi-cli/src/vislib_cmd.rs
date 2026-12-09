//! `izumi vislib`: kiểm và xuất schema `visuals.json` (Chặng 4 · mục 4.1).

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::Subcommand;
use izumi_vislib::asset_index;
use izumi_vislib::replay::{audio_from_lesson_dir, replay, ReplayInput};
use izumi_vislib::scan::{check_path, FileReport};
use izumi_vislib::{export_typescript_types, guardrails, presets, PyValue, RealFs, SKIPPED_RULES};

#[derive(Debug, Subcommand)]
pub enum VislibCommands {
    /// Kiểm `visuals.json`: một file, hoặc cả thư mục (quét đệ quy `*.visuals.json`)
    Validate {
        /// File `.visuals.json` hoặc thư mục, ví dụ `lessons/`
        path: PathBuf,

        /// Xuất báo cáo JSON ra stdout
        #[arg(long)]
        json: bool,

        /// Coi cảnh báo và khóa lạ là lỗi
        #[arg(long)]
        strict: bool,
    },
    /// Xuất TypeScript bindings của schema vislib (ts-rs)
    ExportTs {
        /// Thư mục đích, ví dụ `apps/opencut/apps/intro/src/types/generated/vislib`
        #[arg(long)]
        out: PathBuf,
    },
    /// Phát lại `visuals.ops.json` trong thư mục làm việc và so byte với bản ghi (Chặng 4 · 4.4)
    Replay {
        /// File `<bài>.visuals.ops.json`
        ops: PathBuf,

        /// Thư mục làm việc: chứa `<bài>/` với đầu vào đã chép sẵn (kịch bản, splits, words)
        work: PathBuf,

        /// Thư mục `public` của intro (nơi có `izumi-vn/` và `lottie/`)
        #[arg(long, default_value = "apps/opencut/apps/intro/public")]
        public_dir: PathBuf,
    },
    /// Sinh chỉ mục tài sản Markdown (thay `tools/gen_assets_md.py`)
    Assets {
        /// File đích (bỏ trống để in ra stdout)
        #[arg(long)]
        out: Option<PathBuf>,

        /// Thư mục gốc repo (chứa `apps/opencut/apps/intro/public`)
        #[arg(long, default_value = ".")]
        repo_root: PathBuf,
    },
}

pub fn run_vislib_command(command: VislibCommands) -> ExitCode {
    match command {
        VislibCommands::Validate { path, json, strict } => validate_command(&path, json, strict),
        VislibCommands::Replay {
            ops,
            work,
            public_dir,
        } => replay_command(&ops, &work, &public_dir),
        VislibCommands::ExportTs { out } => match export_typescript_types(&out) {
            Ok(()) => {
                println!("Đã xuất TypeScript vào {}", out.display());
                ExitCode::from(0)
            }
            Err(err) => {
                eprintln!("{err}");
                ExitCode::from(2)
            }
        },
        VislibCommands::Assets { out, repo_root } => assets_command(&repo_root, out.as_deref()),
    }
}

fn assets_command(repo_root: &Path, out: Option<&Path>) -> ExitCode {
    let md = match asset_index::markdown(repo_root) {
        Ok(text) => text,
        Err(err) => {
            eprintln!("Không tạo được chỉ mục tài sản: {err}");
            return ExitCode::from(2);
        }
    };
    if let Some(dest) = out {
        if let Some(parent) = dest.parent() {
            if !parent.as_os_str().is_empty() {
                if let Err(err) = std::fs::create_dir_all(parent) {
                    eprintln!("Không tạo được thư mục {}: {err}", parent.display());
                    return ExitCode::from(2);
                }
            }
        }
        if let Err(err) = std::fs::write(dest, md.as_bytes()) {
            eprintln!("Không ghi được {}: {err}", dest.display());
            return ExitCode::from(2);
        }
        println!("Đã ghi chỉ mục tài sản vào {}", dest.display());
    } else {
        print!("{md}");
    }
    ExitCode::from(0)
}

/// Mã thoát: 0 = đạt, 1 = có file lỗi (hoặc cảnh báo khi `--strict`), 2 = lỗi I/O hoặc không có file.
fn validate_command(path: &Path, json: bool, strict: bool) -> ExitCode {
    let reports = match check_path(path) {
        Ok(reports) => reports,
        Err(err) => {
            eprintln!("{err}");
            return ExitCode::from(2);
        }
    };
    if reports.is_empty() {
        eprintln!(
            "Không tìm thấy file *.visuals.json trong {}",
            path.display()
        );
        return ExitCode::from(2);
    }

    if json {
        match serde_json::to_string_pretty(&reports) {
            Ok(out) => println!("{out}"),
            Err(err) => {
                eprintln!("Không xuất được JSON: {err}");
                return ExitCode::from(2);
            }
        }
    } else {
        print_human(&reports, strict);
    }

    let failed = reports.iter().any(|f| is_failure(f, strict));
    ExitCode::from(if failed { 1 } else { 0 })
}

fn is_failure(file: &FileReport, strict: bool) -> bool {
    match (&file.parse_error, &file.report) {
        (Some(_), _) => true,
        (None, Some(report)) => {
            !report.errors.is_empty()
                || (strict && (!report.warnings.is_empty() || !report.unknown_keys.is_empty()))
        }
        (None, None) => true,
    }
}

fn print_human(reports: &[FileReport], strict: bool) {
    let total = reports.len();
    let parsed = reports.iter().filter(|f| f.parse_error.is_none()).count();
    let mut errors = 0usize;
    let mut warnings = 0usize;
    let mut unknown = 0usize;

    for file in reports {
        match (&file.parse_error, &file.report) {
            (Some(err), _) => {
                println!("[PARSE] {}: {err}", file.path);
            }
            (None, Some(report)) => {
                errors += report.errors.len();
                warnings += report.warnings.len();
                unknown += report.unknown_keys.len();
                for msg in &report.errors {
                    println!("[ERR ] {}: {msg}", file.path);
                }
                for msg in &report.warnings {
                    println!("[WARN] {msg}");
                }
                for msg in &report.unknown_keys {
                    println!("[KEY ] {msg}");
                }
            }
            (None, None) => {}
        }
    }

    let verdict = if reports.iter().any(|f| is_failure(f, strict)) {
        "KHÔNG ĐẠT"
    } else {
        "ĐẠT"
    };
    println!(
        "vislib validate: {verdict} — {total} file, parse OK {parsed}/{total}, {errors} lỗi, {warnings} cảnh báo, {unknown} khóa lạ{}",
        if strict { " (strict)" } else { "" }
    );
    println!(
        "Chưa kiểm ở đợt 1 (cần ngữ cảnh ngoài file): {}.",
        SKIPPED_RULES.join("; ")
    );
}

/// Mã thoát: 0 = khớp toàn bộ, 1 = lệch op hoặc file đầu ra, 2 = lỗi đọc/ghi hoặc ops sai.
fn replay_command(ops: &Path, work: &Path, public_dir: &Path) -> ExitCode {
    let text = match std::fs::read_to_string(ops) {
        Ok(t) => t,
        Err(err) => {
            eprintln!("không đọc được {}: {err}", ops.display());
            return ExitCode::from(2);
        }
    };
    let doc = match PyValue::from_json_str(&text) {
        Ok(d) => d,
        Err(err) => {
            eprintln!("ops không phải JSON: {err}");
            return ExitCode::from(2);
        }
    };
    let name = match doc
        .as_dict()
        .and_then(|d| d.get("lesson"))
        .and_then(PyValue::as_dict)
        .and_then(|l| l.get("name"))
        .and_then(PyValue::as_str)
    {
        Some(n) => n.to_owned(),
        None => {
            eprintln!("ops thiếu lesson.name");
            return ExitCode::from(2);
        }
    };
    let lesson_dir = work.join(&name);
    let script_text = read_optional(&lesson_dir.join(format!("{name}.script.vi.txt")));
    let splits = match read_optional(&lesson_dir.join("splits.json")) {
        s if s.is_empty() => Vec::new(),
        s => match PyValue::from_json_str(&s) {
            Ok(PyValue::List(items)) => items.iter().filter_map(PyValue::as_int_strict).collect(),
            _ => {
                eprintln!("splits.json không phải danh sách số");
                return ExitCode::from(2);
            }
        },
    };
    let root = match std::path::absolute(&lesson_dir) {
        Ok(p) => p,
        Err(err) => {
            eprintln!("không xác định được đường dẫn tuyệt đối: {err}");
            return ExitCode::from(2);
        }
    };
    let outfits = match presets::outfits(&RealFs, &public_dir.join("izumi-vn")) {
        Ok(v) => v,
        Err(err) => {
            eprintln!("{err}");
            return ExitCode::from(2);
        }
    };
    let accents = match guardrails::accents(&RealFs, &public_dir.join("lottie")) {
        Ok(v) => v,
        Err(err) => {
            eprintln!("{err}");
            return ExitCode::from(2);
        }
    };
    let load_audio = audio_from_lesson_dir(root.clone(), name.clone()); // CLONE_REASON: hàm nạp giữ đường dẫn riêng.
    let input = ReplayInput {
        lesson_dir: root.clone(), // CLONE_REASON: thư mục neo `$lesson_path`.
        script_text,
        splits,
        outfits,
        accents,
        public_dir: public_dir.to_path_buf(), // CLONE_REASON: đường dẫn sở hữu.
        fs: &RealFs,
        load_audio: &load_audio,
    };
    let report = match replay(&doc, &input) {
        Ok(r) => r,
        Err(err) => {
            eprintln!("phát lại thất bại: {err}");
            return ExitCode::from(2);
        }
    };
    for file in &report.files {
        if let Err(err) = std::fs::create_dir_all(&lesson_dir)
            .and_then(|()| std::fs::write(lesson_dir.join(&file.name), file.text.as_bytes()))
        {
            eprintln!("không ghi được {}: {err}", file.name);
            return ExitCode::from(2);
        }
    }
    let outputs: Vec<serde_json::Value> = report
        .outputs
        .iter()
        .map(|o| {
            serde_json::json!({
                "path": o.path,
                "expected": o.expected,
                "actual": o.actual,
                "ok": o.ok,
            })
        })
        .collect();
    let json = serde_json::json!({
        "lesson": report.lesson,
        "ops": report.ops,
        "mismatch": report.mismatch,
        "outputs": outputs,
        "ok": report.ok,
    });
    match serde_json::to_string_pretty(&json) {
        Ok(out) => println!("{out}"),
        Err(err) => {
            eprintln!("không xuất được JSON: {err}");
            return ExitCode::from(2);
        }
    }
    ExitCode::from(if report.ok { 0 } else { 1 })
}

fn read_optional(path: &Path) -> String {
    std::fs::read_to_string(path)
        .map(|t| t.strip_prefix('\u{feff}').map(str::to_owned).unwrap_or(t))
        .unwrap_or_default()
}
