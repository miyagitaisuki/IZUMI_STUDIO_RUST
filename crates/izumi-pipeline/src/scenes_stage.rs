//! Bước `scenes` native trong tiến trình (Chặng 8 · PR #135), thay `opencut_ptc.py --stage scenes`.
//!
//! Phạm vi PR này: luồng kịch bản (`<name>.tts.json` -> `<name>.project.json`):
//! - Gọi `opencut import-textts` dựng `<name>.project.json` từ audio/srt/timeline/script.
//! - Nếu có `<name>.visuals.json`: chạy `whisper_sidecar.py` sinh `<name>.words.json` (karaoke),
//!   đồng bộ `custom_scenes`, rồi chạy `node scripts/lesson.ts build ... --captions`.
//! - Gắn chapter markers từ `state["chapters"]` (hoặc phân tích `<name>.script.vi.txt`).
//! - Chạy Engine QC (so từng câu với AivisSpeech `/audio_query` và dạy từ điển `textts`),
//!   cập nhật `<name>.tts.json` (`project`, `markers`, `retry`, `qc.engine`).

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::LazyLock;
use std::time::Duration;

use izumi_media::qc_report::{
    kana_cer, kana_norm, reading, run_whisper_sidecar, surface, QcReportOptions,
};
use regex::Regex;
use serde_json::{json, Value};
use thiserror::Error;
use tokio::process::Command;

use crate::textts::{AddReadingRequest, TexttsClient};
use crate::tts_stage::{env_url, parse_lesson_script, resolve_abs, word_candidates};

const DEFAULT_STAGE_TIMEOUT_MS: u64 = 900_000;
const ENGINE_QC_THRESHOLD: f64 = 0.85;
const AIVIS_TIMEOUT_SECS: u64 = 30;

static LONG_OU_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"([オコソトノモヨロゴゾドボポョ])ウ").expect("regex hằng hợp lệ"));
static LONG_EI_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"([エケセテネメレゲゼデベペ])イ").expect("regex hằng hợp lệ"));

/// Cấu hình chạy bước `scenes` native cho một bài giảng.
#[derive(Debug, Clone)]
pub struct ScenesStageConfig {
    pub lesson_dir: PathBuf,
    pub repo_dir: PathBuf,
    pub node_bin: String,
    pub name: String,
    pub intro_clip: Option<PathBuf>,
    pub outro_clip: Option<PathBuf>,
    pub textts_url: String,
    pub aivis_url: String,
    pub timeout_ms: u64,
    /// Giai đoạn preview: hình nền bài giảng render 1280x720, encode nhanh.
    pub preview: bool,
}

impl ScenesStageConfig {
    /// Tạo cấu hình với URL dịch vụ lấy từ biến môi trường (`TEXTTS_URL`, `AIVIS_URL`).
    pub fn from_env(
        lesson_dir: PathBuf,
        repo_dir: PathBuf,
        node_bin: String,
        name: String,
        intro_clip: Option<PathBuf>,
        outro_clip: Option<PathBuf>,
    ) -> Self {
        Self {
            lesson_dir,
            repo_dir,
            node_bin,
            name,
            intro_clip,
            outro_clip,
            textts_url: env_url("TEXTTS_URL", "http://127.0.0.1:8000"),
            aivis_url: env_url("AIVIS_URL", "http://127.0.0.1:10101"),
            timeout_ms: DEFAULT_STAGE_TIMEOUT_MS,
            preview: false,
        }
    }
}

/// Kết quả sau khi hoàn tất bước `scenes` native.
#[derive(Debug, Clone)]
pub struct ScenesStageOutcome {
    pub state_path: PathBuf,
    pub project_path: PathBuf,
    pub markers: usize,
    pub retry: bool,
    pub engine_ok: Option<bool>,
}

#[derive(Debug, Error)]
pub enum ScenesStageError {
    #[error("thiếu {0}: cần chạy bước tts trước")]
    MissingState(PathBuf),

    #[error("không tìm thấy binary opencut: {0}")]
    MissingOpencut(String),

    #[error("lỗi file {path}: {reason}")]
    Io { path: PathBuf, reason: String },

    #[error("lỗi JSON {context}: {reason}")]
    Json { context: String, reason: String },

    #[error("lỗi chạy {program}: {reason}")]
    Subprocess { program: String, reason: String },

    #[error("lỗi whisper sidecar: {0}")]
    Whisper(String),

    #[error("lỗi chương bài học: {0}")]
    Chapter(String),

    #[error("lỗi QBank: {0}")]
    Qbank(String),
}

fn io_err(path: &Path, source: std::io::Error) -> ScenesStageError {
    ScenesStageError::Io {
        path: path.to_path_buf(),
        reason: source.to_string(),
    }
}

fn missing_file_err(path: &Path, label: &str) -> ScenesStageError {
    ScenesStageError::Io {
        path: path.to_path_buf(),
        reason: format!("không tìm thấy {label}"),
    }
}

fn read_json_value(path: &Path, context: &str) -> Result<Value, ScenesStageError> {
    let raw = fs::read_to_string(path).map_err(|e| io_err(path, e))?;
    let clean = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
    serde_json::from_str::<Value>(clean).map_err(|e| ScenesStageError::Json {
        context: context.to_string(),
        reason: e.to_string(),
    })
}

fn write_json_atomic(path: &Path, val: &Value, context: &str) -> Result<(), ScenesStageError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| io_err(parent, e))?;
    }
    let mut text = serde_json::to_string_pretty(val).map_err(|e| ScenesStageError::Json {
        context: context.to_string(),
        reason: e.to_string(),
    })?;
    text.push('\n');
    let mut tmp_os = path.as_os_str().to_os_string();
    tmp_os.push(format!(".{}.tmp", std::process::id()));
    let tmp = PathBuf::from(tmp_os);
    fs::write(&tmp, text).map_err(|e| io_err(&tmp, e))?;
    if let Err(err) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(io_err(path, err));
    }
    Ok(())
}

fn opencut_bin_names() -> &'static [&'static str] {
    if cfg!(windows) {
        &["opencut.exe", "opencut"]
    } else {
        &["opencut", "opencut.exe"]
    }
}

fn find_in_path(names: &[&str], path_var: Option<&std::ffi::OsStr>) -> Option<PathBuf> {
    let pv = path_var?;
    for dir in std::env::split_paths(pv) {
        for name in names {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn find_opencut_with_env(
    repo_dir: &Path,
    env_bin: Option<&str>,
    path_var: Option<&std::ffi::OsStr>,
) -> Result<PathBuf, ScenesStageError> {
    let names = opencut_bin_names();
    if let Some(raw) = env_bin {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            let p = PathBuf::from(trimmed);
            if trimmed.contains('/') || trimmed.contains('\\') {
                if p.is_file() {
                    return Ok(p);
                }
                return Err(ScenesStageError::MissingOpencut(format!(
                    "OPENCUT_BIN={trimmed} không tồn tại"
                )));
            }
            if let Some(found) = find_in_path(&[trimmed], path_var) {
                return Ok(found);
            }
            return Err(ScenesStageError::MissingOpencut(format!(
                "OPENCUT_BIN={trimmed} không có trong PATH"
            )));
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for name in names {
                let candidate = dir.join(name);
                if candidate.is_file() {
                    return Ok(candidate);
                }
            }
        }
    }
    if let Some(found) = find_in_path(names, path_var) {
        return Ok(found);
    }
    let abs_repo = resolve_abs(repo_dir);
    let mut roots = Vec::new();
    if let Some(cargo_root) = abs_repo.parent().and_then(|p| p.parent()) {
        roots.push(cargo_root.to_path_buf());
    }
    roots.push(abs_repo);
    for root in roots {
        for profile in ["release", "debug"] {
            for name in names {
                let candidate = root.join("target").join(profile).join(name);
                if candidate.is_file() {
                    return Ok(candidate);
                }
            }
        }
    }
    Err(ScenesStageError::MissingOpencut(
        "hãy build `cargo build -p opencut-cli` hoặc đặt OPENCUT_BIN".to_string(),
    ))
}

/// Tìm binary `opencut`: `OPENCUT_BIN` -> cạnh `current_exe` -> `PATH` -> `target/`.
pub fn find_opencut(repo_dir: &Path) -> Result<PathBuf, ScenesStageError> {
    let env_bin = std::env::var("OPENCUT_BIN").ok();
    let path_var = std::env::var_os("PATH");
    find_opencut_with_env(repo_dir, env_bin.as_deref(), path_var.as_deref())
}

async fn run_cmd_checked(
    program: &str,
    args: &[String],
    cwd: Option<&Path>,
    timeout_ms: u64,
) -> Result<(), ScenesStageError> {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    let limit = Duration::from_millis(timeout_ms.max(10_000));
    let output = tokio::time::timeout(limit, cmd.output())
        .await
        .map_err(|_| ScenesStageError::Subprocess {
            program: program.to_string(),
            reason: format!("quá hạn {timeout_ms}ms"),
        })?
        .map_err(|e| ScenesStageError::Subprocess {
            program: program.to_string(),
            reason: e.to_string(),
        })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let reason = if stderr.is_empty() { stdout } else { stderr };
        return Err(ScenesStageError::Subprocess {
            program: program.to_string(),
            reason,
        });
    }
    Ok(())
}

fn state_str<'a>(state: &'a Value, key: &str) -> Result<&'a str, ScenesStageError> {
    state
        .get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| ScenesStageError::Json {
            context: "tts.json".to_string(),
            reason: format!("thiếu trường chuỗi `{key}`"),
        })
}

async fn run_import_textts(
    cfg: &ScenesStageConfig,
    state: &Value,
    project_path: &Path,
) -> Result<(), ScenesStageError> {
    let opencut = find_opencut(&cfg.repo_dir)?;
    let audio = state_str(state, "audio")?;
    let srt = state_str(state, "srt")?;
    let timeline = state_str(state, "timeline")?;
    let translated = state_str(state, "translated")?;
    let title = state_str(state, "title")?;

    let mut args = vec![
        "import-textts".to_string(),
        audio.to_string(),
        "--srt".to_string(),
        srt.to_string(),
        "--timeline".to_string(),
        timeline.to_string(),
        "--script".to_string(),
        translated.to_string(),
        "--title".to_string(),
        title.to_string(),
        "-o".to_string(),
        project_path.display().to_string(),
    ];
    if let Some(intro) = &cfg.intro_clip {
        if !intro.is_file() {
            return Err(missing_file_err(intro, "intro clip"));
        }
        args.push("--intro".to_string());
        args.push(intro.display().to_string());
    }
    if let Some(outro) = &cfg.outro_clip {
        if !outro.is_file() {
            return Err(missing_file_err(outro, "outro clip"));
        }
        args.push("--outro".to_string());
        args.push(outro.display().to_string());
    }
    let prog = opencut.display().to_string();
    run_cmd_checked(&prog, &args, None, cfg.timeout_ms).await
}

async fn apply_visuals_native(
    cfg: &ScenesStageConfig,
    state: &Value,
    project_path: &Path,
    visuals_path: &Path,
) -> Result<(), ScenesStageError> {
    let audio_str = state_str(state, "audio")?;
    let raw_audio = Path::new(audio_str);
    let audio_path = if raw_audio.is_relative() && !raw_audio.is_file() {
        cfg.lesson_dir.join(raw_audio)
    } else {
        raw_audio.to_path_buf()
    };
    let mut qc_opts = QcReportOptions::new(project_path.to_path_buf());
    qc_opts.whisper_sidecar = Some(cfg.repo_dir.join("scripts").join("whisper_sidecar.py"));
    qc_opts.timeout_ms = cfg.timeout_ms.min(600_000);

    let started = std::time::Instant::now();
    let words = run_whisper_sidecar(&audio_path, &qc_opts)
        .await
        .map_err(|e| ScenesStageError::Whisper(e.to_string()))?;
    tracing::warn!(secs = started.elapsed().as_secs(), "[time] whisper");
    let words_path = cfg.lesson_dir.join(format!("{}.words.json", cfg.name));
    let words_val = serde_json::to_value(&words).map_err(|e| ScenesStageError::Json {
        context: "words.json".to_string(),
        reason: e.to_string(),
    })?;
    write_json_atomic(&words_path, &words_val, "words.json")?;

    let intro_app = cfg.repo_dir.join("apps").join("intro");
    let lesson_ts = intro_app.join("scripts").join("lesson.ts");
    if !lesson_ts.is_file() {
        return Err(missing_file_err(&lesson_ts, "scripts/lesson.ts"));
    }
    crate::runner::sync_custom_scenes(&cfg.lesson_dir, &intro_app)
        .map_err(|e| io_err(&intro_app, e))?;

    let abs_visuals = resolve_abs(visuals_path);
    let abs_project = resolve_abs(project_path);
    let mut args = vec![
        "scripts/lesson.ts".to_string(),
        "build".to_string(),
        abs_visuals.display().to_string(),
        abs_project.display().to_string(),
        "--captions".to_string(),
    ];
    if cfg.preview {
        args.push("--preview-quality".to_string());
    }
    let started = std::time::Instant::now();
    run_cmd_checked(&cfg.node_bin, &args, Some(&intro_app), cfg.timeout_ms).await?;
    tracing::warn!(
        secs = started.elapsed().as_secs(),
        "[time] render bài giảng"
    );
    Ok(())
}

fn parse_chapters_from_state(state: &Value) -> Vec<(String, usize)> {
    let Some(arr) = state.get("chapters").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let Some(pair) = item.as_array() else {
            continue;
        };
        if pair.len() != 2 {
            continue;
        }
        let Some(title) = pair[0].as_str() else {
            continue;
        };
        let Some(line) = pair[1].as_u64().and_then(|v| usize::try_from(v).ok()) else {
            continue;
        };
        out.push((title.to_string(), line));
    }
    out
}

/// Gắn marker chương vào `<name>.project.json`, xoá `intro` ở 0:00 và sắp theo thời gian.
pub fn add_chapter_markers(
    project_path: &Path,
    chapters: &[(String, usize)],
) -> Result<usize, ScenesStageError> {
    if chapters.is_empty() {
        return Ok(0);
    }
    let mut project = read_json_value(project_path, "project.json")?;
    let cues = project
        .get("subtitles")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    let mut markers = project
        .get("markers")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    markers.retain(|m| {
        let is_chapter = m.get("kind").and_then(Value::as_str) == Some("chapter");
        let is_zero = m.get("time").and_then(Value::as_f64) == Some(0.0);
        let is_intro = m
            .get("label")
            .and_then(Value::as_str)
            .is_some_and(|s| s.eq_ignore_ascii_case("intro"));
        !(is_chapter && is_zero && is_intro)
    });

    for (n, (title, first_line)) in chapters.iter().enumerate() {
        if *first_line >= cues.len() {
            return Err(ScenesStageError::Chapter(format!(
                "chương '{title}' bắt đầu ở dòng {first_line}, nhưng project chỉ có {} subtitles",
                cues.len()
            )));
        }
        let start = cues[*first_line]
            .get("start")
            .and_then(Value::as_f64)
            .ok_or_else(|| {
                ScenesStageError::Chapter(format!("subtitle[{first_line}] thiếu trường `start`"))
            })?;
        let time = if n == 0 {
            0.0
        } else {
            (start * 1000.0).round() / 1000.0
        };
        markers.push(json!({
            "time": time,
            "kind": "chapter",
            "label": title,
        }));
    }

    markers.sort_by(|a, b| {
        let ta = a.get("time").and_then(Value::as_f64).unwrap_or(0.0);
        let tb = b.get("time").and_then(Value::as_f64).unwrap_or(0.0);
        ta.total_cmp(&tb)
    });

    let obj = project
        .as_object_mut()
        .ok_or_else(|| ScenesStageError::Json {
            context: "project.json".to_string(),
            reason: "gốc JSON không phải object".to_string(),
        })?;
    obj.insert("markers".to_string(), Value::Array(markers));
    write_json_atomic(project_path, &project, "project.json")?;
    Ok(chapters.len())
}

fn apply_readings_longest_first(text: &str, keys_desc: &[(&str, &str)]) -> String {
    let mut out = text.to_string();
    for &(word, rd) in keys_desc {
        if !word.is_empty() {
            out = out.replace(word, rd);
        }
    }
    out
}

/// Chuẩn hóa âm đọc khớp `lesson_qc.kana_norm` (trợ từ は/へ/を và trường âm エイ/オウ/ー).
fn engine_kana_norm(text: &str) -> String {
    let base = kana_norm(text)
        .replace('ヘ', "エ")
        .replace('ハ', "ワ")
        .replace('ヲ', "オ")
        .replace('ー', "");
    let ou = LONG_OU_RE.replace_all(&base, "${1}オ");
    LONG_EI_RE.replace_all(&ou, "${1}エ").into_owned()
}

fn extract_said_moras(query: &Value) -> Option<String> {
    let phrases = query.get("accent_phrases")?.as_array()?;
    let mut said = String::new();
    for ap in phrases {
        let moras = ap.get("moras")?.as_array()?;
        for m in moras {
            if let Some(t) = m.get("text").and_then(Value::as_str) {
                said.push_str(t);
            }
        }
    }
    Some(said)
}

fn role_voice<'a>(voices: &'a Value, cue: &Value) -> Option<&'a str> {
    let role_str = match cue.get("role") {
        // CLONE_REASON: chuẩn hóa role từ String hoặc Number sang String để tra cứu
        Some(Value::String(s)) if !s.is_empty() => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => "1".to_string(),
    };
    voices
        .get(&role_str)
        .or_else(|| voices.get("1"))
        .and_then(|v| v.get("voice"))
        .and_then(Value::as_str)
}

/// Kiểm tra từng câu thoại với AivisSpeech `/audio_query` và dạy từ điển `textts` khi lệch.
pub async fn run_engine_qc(
    client: &TexttsClient,
    project_path: &Path,
    voices_path: &Path,
    aivis_url: &str,
) -> Result<Value, ScenesStageError> {
    let before_res = client.readings().await.map(|r| r.readings);
    let before = match &before_res {
        Ok(map) => map,
        Err(err) => {
            tracing::warn!(error = %err, "không lấy được readings từ textts trước engine QC");
            &BTreeMap::new()
        }
    };
    let project = read_json_value(project_path, "project.json")?;
    let voices = if voices_path.is_file() {
        read_json_value(voices_path, "lesson_voices.json")?
    } else {
        json!({})
    };

    let mut keys_desc: Vec<(&str, &str)> = before
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    keys_desc.sort_by_key(|a| std::cmp::Reverse(a.0.chars().count()));

    let cues = project
        .get("subtitles")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    let http = reqwest::Client::new();
    let endpoint = format!("{}/audio_query", aivis_url.trim_end_matches('/'));
    let mut suspects: Vec<String> = Vec::new();

    for cue in &cues {
        let Some(voice) = role_voice(&voices, cue) else {
            continue;
        };
        let Some(cue_text) = cue.get("text").and_then(Value::as_str) else {
            continue;
        };
        let spoken = apply_readings_longest_first(&surface(cue_text), &keys_desc);
        let resp = match http
            .post(&endpoint)
            .query(&[("text", spoken.as_str()), ("speaker", voice)])
            .timeout(Duration::from_secs(AIVIS_TIMEOUT_SECS))
            .send()
            .await
        {
            Ok(r) if r.status().is_success() => r,
            _ => {
                return Ok(json!({
                    "ok": Value::Null,
                    "note": "AivisSpeech did not answer; engine check skipped",
                    "retry": false,
                }));
            }
        };
        let Ok(query) = resp.json::<Value>().await else {
            return Ok(json!({
                "ok": Value::Null,
                "note": "AivisSpeech did not answer; engine check skipped",
                "retry": false,
            }));
        };
        let Some(said) = extract_said_moras(&query) else {
            return Ok(json!({
                "ok": Value::Null,
                "note": "AivisSpeech returned invalid audio_query JSON; engine check skipped",
                "retry": false,
            }));
        };
        let want = apply_readings_longest_first(&reading(cue_text), &keys_desc);
        let cer = kana_cer(&engine_kana_norm(&want), &engine_kana_norm(&said));
        let score = (1.0 - cer).clamp(0.0, 1.0);
        if score < ENGINE_QC_THRESHOLD {
            suspects.push(cue_text.to_string());
        }
    }

    if suspects.is_empty() {
        return Ok(json!({
            "ok": true,
            "retry": false,
            "readings_added": [],
        }));
    }

    let mut seen: HashSet<(String, String)> = HashSet::new();
    let mut taught_any = false;
    for display in &suspects {
        for (word, kana) in word_candidates(display) {
            // CLONE_REASON: khóa HashSet và AddReadingRequest sở hữu cặp (word, kana)
            if !seen.insert((word.clone(), kana.clone())) {
                continue;
            }
            let req = AddReadingRequest {
                word,
                reading: kana,
                accent: None,
            };
            match client.add_reading(&req).await {
                Ok(_) => taught_any = true,
                Err(err) => {
                    tracing::warn!(error = %err, "không thêm được reading vào textts từ engine QC");
                }
            }
        }
    }

    let (retry, readings_added) = match (&before_res, client.readings().await) {
        (Ok(prev), Ok(after_resp)) => {
            let added: Vec<String> = after_resp
                .readings
                .keys()
                .filter(|k| !prev.contains_key(*k))
                .cloned()
                .collect();
            (after_resp.readings != *prev, added)
        }
        (Err(_), Ok(_)) => (taught_any, Vec::new()),
        (_, Err(err)) => {
            tracing::warn!(error = %err, "không lấy được readings từ textts sau engine QC");
            (false, Vec::new())
        }
    };

    Ok(json!({
        "ok": false,
        "retry": retry,
        "readings_added": readings_added,
    }))
}

/// Chạy trọn gói bước `scenes` native và cập nhật `<name>.tts.json`.
pub async fn run_scenes_stage(
    cfg: &ScenesStageConfig,
) -> Result<ScenesStageOutcome, ScenesStageError> {
    let state_path = cfg.lesson_dir.join(format!("{}.tts.json", cfg.name));
    if !state_path.is_file() {
        return Err(ScenesStageError::MissingState(state_path));
    }
    let mut state = read_json_value(&state_path, "tts.json")?;
    let project_path = cfg.lesson_dir.join(format!("{}.project.json", cfg.name));

    run_import_textts(cfg, &state, &project_path).await?;

    let visuals_path = cfg.lesson_dir.join(format!("{}.visuals.json", cfg.name));
    if visuals_path.is_file() {
        apply_visuals_native(cfg, &state, &project_path, &visuals_path).await?;
    }

    let mut chapters = parse_chapters_from_state(&state);
    if chapters.is_empty() {
        let script_path = cfg.lesson_dir.join(format!("{}.script.vi.txt", cfg.name));
        if script_path.is_file() {
            let parsed = parse_lesson_script(&script_path)
                .map_err(|e| ScenesStageError::Chapter(e.to_string()))?;
            if !parsed.chapters.is_empty() {
                let ch_json: Vec<Value> =
                    parsed.chapters.iter().map(|(t, l)| json!([t, l])).collect();
                if let Some(obj) = state.as_object_mut() {
                    obj.insert("chapters".to_string(), Value::Array(ch_json));
                }
                chapters = parsed.chapters;
            }
        }
    }
    let mut markers = 0usize;
    if let Some(questions) = state.get("questions").and_then(Value::as_array) {
        if !questions.is_empty() {
            let starts: Vec<usize> = state
                .get("starts")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_u64().and_then(|n| usize::try_from(n).ok()))
                        .collect()
                })
                .unwrap_or_default();
            markers += crate::qbank::add_question_markers(&project_path, questions, &starts)
                .map_err(|e| ScenesStageError::Qbank(e.to_string()))?;
        }
    }
    markers += add_chapter_markers(&project_path, &chapters)?;

    let client = TexttsClient::new(&cfg.textts_url);
    let voices_path = cfg.repo_dir.join("scripts").join("lesson_voices.json");
    let engine_qc = run_engine_qc(&client, &project_path, &voices_path, &cfg.aivis_url).await?;
    let engine_retry = engine_qc
        .get("retry")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let engine_ok = engine_qc.get("ok").and_then(Value::as_bool);

    if let Some(obj) = state.as_object_mut() {
        let mut qc = obj
            .get("qc")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        qc.insert("engine".to_string(), engine_qc);
        obj.insert("qc".to_string(), Value::Object(qc));
        obj.insert(
            "project".to_string(),
            json!(project_path.display().to_string()),
        );
        obj.insert("markers".to_string(), json!(markers));
        obj.insert("retry".to_string(), json!(engine_retry));
    }
    write_json_atomic(&state_path, &state, "tts.json")?;

    Ok(ScenesStageOutcome {
        state_path,
        project_path,
        markers,
        retry: engine_retry,
        engine_ok,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{extract::State, routing::get, routing::post, Json, Router};
    use std::sync::{Arc, Mutex};

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("izumi_scenes_{tag}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn find_opencut_resolves_target_profile_binary() {
        let root = temp_dir("find_opencut");
        let repo_dir = root.join("apps").join("opencut");
        let bin_dir = root.join("target").join("release");
        fs::create_dir_all(&repo_dir).expect("mkdir repo");
        fs::create_dir_all(&bin_dir).expect("mkdir target");
        let bin_name = if cfg!(windows) {
            "opencut.exe"
        } else {
            "opencut"
        };
        let bin_path = bin_dir.join(bin_name);
        fs::write(&bin_path, "stub").expect("write stub");

        let found = find_opencut_with_env(&repo_dir, None, None).expect("found in target");
        assert_eq!(found.file_name().and_then(|s| s.to_str()), Some(bin_name));

        let missing = find_opencut_with_env(&repo_dir, Some("/nonexistent/opencut"), None);
        assert!(matches!(missing, Err(ScenesStageError::MissingOpencut(_))));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn engine_kana_norm_matches_particles_and_long_vowels() {
        assert_eq!(engine_kana_norm("きょうは"), engine_kana_norm("キョオワ"));
        assert_eq!(
            engine_kana_norm("せんせいへ"),
            engine_kana_norm("センセエエ")
        );
        assert_eq!(engine_kana_norm("みずを"), engine_kana_norm("ミズオ"));
    }

    #[test]
    fn add_chapter_markers_replaces_default_intro_and_sorts() {
        let dir = temp_dir("chapters");
        let proj = dir.join("lesson.project.json");
        let payload = json!({
            "subtitles": [
                {"start": 1.25, "text": "a"},
                {"start": 12.3456, "text": "b"}
            ],
            "markers": [
                {"time": 0.0, "kind": "chapter", "label": "intro"},
                {"time": 5.0, "kind": "note", "label": "keep"}
            ]
        });
        write_json_atomic(&proj, &payload, "project.json").expect("write project");

        let count = add_chapter_markers(
            &proj,
            &[("Mở đầu".to_string(), 0), ("Ngữ pháp".to_string(), 1)],
        )
        .expect("add chapters");
        assert_eq!(count, 2);

        let updated = read_json_value(&proj, "project.json").expect("read updated");
        let markers = updated["markers"].as_array().expect("markers array");
        assert_eq!(markers.len(), 3);
        assert_eq!(markers[0]["label"], "Mở đầu");
        assert_eq!(markers[0]["time"], 0.0);
        assert_eq!(markers[1]["label"], "keep");
        assert_eq!(markers[2]["label"], "Ngữ pháp");
        assert_eq!(markers[2]["time"], 12.346);

        let bad = add_chapter_markers(&proj, &[("Lỗi".to_string(), 9)]);
        assert!(matches!(bad, Err(ScenesStageError::Chapter(_))));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn apply_readings_longest_first_replaces_correctly() {
        let keys = [("日本語", "にほんご"), ("日本", "にほん")];
        let out = apply_readings_longest_first("日本語と日本", &keys);
        assert_eq!(out, "にほんごとにほん");
    }

    #[tokio::test]
    async fn run_engine_qc_skips_when_aivis_unreachable() {
        let dir = temp_dir("engine_offline");
        let proj = dir.join("lesson.project.json");
        let voices = dir.join("lesson_voices.json");
        write_json_atomic(
            &proj,
            &json!({"subtitles": [{"role": "1", "text": "今日{きょう}は"}]}),
            "project.json",
        )
        .expect("write project");
        write_json_atomic(&voices, &json!({"1": {"voice": "100"}}), "voices.json")
            .expect("write voices");

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let dead_addr = listener.local_addr().expect("local addr");
        drop(listener);

        let client = TexttsClient::new(format!("http://{dead_addr}"));
        let qc = run_engine_qc(&client, &proj, &voices, &format!("http://{dead_addr}"))
            .await
            .expect("skip offline");
        assert_eq!(qc["ok"], Value::Null);
        assert_eq!(qc["retry"], Value::Bool(false));
        let _ = fs::remove_dir_all(&dir);
    }

    #[derive(Clone, Default)]
    struct MockState {
        readings: Arc<Mutex<BTreeMap<String, String>>>,
    }

    #[tokio::test]
    async fn run_engine_qc_teaches_readings_and_sets_retry() {
        let dir = temp_dir("engine_teach");
        let proj = dir.join("lesson.project.json");
        let voices = dir.join("lesson_voices.json");
        write_json_atomic(
            &proj,
            &json!({"subtitles": [{"role": "1", "text": "三{みっ}つ目{め}です"}]}),
            "project.json",
        )
        .expect("write project");
        write_json_atomic(&voices, &json!({"1": {"voice": "100"}}), "voices.json")
            .expect("write voices");

        let state = MockState::default();
        let app = Router::new()
            .route(
                "/api/v1/readings",
                get(|State(st): State<MockState>| async move {
                    let map = st.readings.lock().expect("lock").clone();
                    Json(json!({ "ok": true, "readings": map }))
                })
                .post(
                    |State(st): State<MockState>, Json(body): Json<Value>| async move {
                        let w = body["word"].as_str().unwrap_or_default().to_string();
                        let r = body["reading"].as_str().unwrap_or_default().to_string();
                        st.readings
                            .lock()
                            .expect("lock")
                            .insert(w.clone(), r.clone());
                        Json(json!({ "ok": true, "word": w, "reading": r }))
                    },
                ),
            )
            .route(
                "/audio_query",
                post(|| async {
                    Json(json!({
                        "accent_phrases": [
                            {"moras": [{"text": "サ"}, {"text": "ン"}, {"text": "メ"}]}
                        ]
                    }))
                }),
            )
            .with_state(state);

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let addr = listener.local_addr().expect("addr");
        let handle = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let base = format!("http://{addr}");
        let client = TexttsClient::new(&base);
        let qc = run_engine_qc(&client, &proj, &voices, &base)
            .await
            .expect("engine qc");
        assert_eq!(qc["ok"], Value::Bool(false));
        assert_eq!(qc["retry"], Value::Bool(true));
        let added = qc["readings_added"].as_array().expect("readings_added");
        assert!(!added.is_empty());

        handle.abort();
        let _ = fs::remove_dir_all(&dir);
    }
}
