//! Báo cáo QC bài giảng bằng Rust (`izumi media qc-report`):
//! chấm CER phát âm từ `whisper_sidecar.py` (JSON-only), đọc `layout_report.json` (DOM audit),
//! và áp dụng circuit breaker chống lặp sửa vô hạn.
//!
//! Mọi bước lỗi hoặc thiếu dữ liệu đều fail-closed vào `unchecked` (`status = FAILED`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tokio::process::Command;

use crate::MediaError;

/// Ngưỡng CER mặc định trên Katakana chuẩn hóa (khớp `lesson_qc.py`).
pub const DEFAULT_CER_THRESHOLD: f64 = 0.25;
/// Câu dài (>= 25 mora) siết ngưỡng CER chặt hơn để bắt lỗi đọc nhầm kanji.
const LONG_SENTENCE_MORA: usize = 25;
const LONG_SENTENCE_CER_THRESHOLD: f64 = 0.15;
/// Số lần thất bại tối đa cho cùng một lỗi trước khi mở circuit breaker.
const RETRY_BUDGET: usize = 3;

pub const DEFAULT_WHISPER_MODEL: &str = "large-v3-turbo";
pub const DEFAULT_WHISPER_COMPUTE: &str = "int8";
pub const DEFAULT_WHISPER_DEVICE: &str = "cpu";
pub const DEFAULT_WHISPER_TIMEOUT_MS: u64 = 600_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum QcStatus {
    Passed,
    Failed,
    Quarantine,
}

impl QcStatus {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Passed => "PASSED",
            Self::Failed => "FAILED",
            Self::Quarantine => "QUARANTINE",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WhisperWord {
    pub text: String,
    pub start: f64,
    pub end: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PronSuspect {
    pub line: usize,
    pub score: f64,
    pub cer: f64,
    pub threshold_cer: f64,
    pub mora_count: usize,
    pub mixed_script: bool,
    pub written: String,
    pub expected_kana: String,
    pub heard: String,
    pub heard_kana: String,
    pub display: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct QcIssue {
    pub issue_id: String,
    pub scene_id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub field: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heard: Option<String>,
    pub metrics: Value,
    pub suggestion: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct QcReport {
    pub status: QcStatus,
    pub ok: bool,
    pub state_hash: String,
    pub circuit: &'static str,
    pub circuit_reason: Option<String>,
    pub attempts_recorded: usize,
    pub checks: BTreeMap<String, Value>,
    pub unchecked: Vec<String>,
    pub issues: Vec<QcIssue>,
    pub warnings: Vec<Value>,
}

impl QcReport {
    #[must_use]
    pub fn passed(&self) -> bool {
        self.status == QcStatus::Passed
    }
}

#[derive(Debug, Clone)]
pub struct QcReportOptions {
    pub project_path: PathBuf,
    pub words_path: Option<PathBuf>,
    pub dom_report: Option<PathBuf>,
    pub transcribe: bool,
    pub whisper_sidecar: Option<PathBuf>,
    pub python_exe: Option<PathBuf>,
    pub model: String,
    pub compute_type: String,
    pub device: String,
    pub cer_threshold: f64,
    pub timeout_ms: u64,
}

impl QcReportOptions {
    #[must_use]
    pub fn new(project_path: PathBuf) -> Self {
        Self {
            project_path,
            words_path: None,
            dom_report: None,
            transcribe: false,
            whisper_sidecar: None,
            python_exe: None,
            model: std::env::var("OPENCUT_WHISPER_MODEL")
                .unwrap_or_else(|_| DEFAULT_WHISPER_MODEL.to_string()),
            compute_type: std::env::var("OPENCUT_WHISPER_COMPUTE")
                .unwrap_or_else(|_| DEFAULT_WHISPER_COMPUTE.to_string()),
            device: std::env::var("OPENCUT_WHISPER_DEVICE")
                .unwrap_or_else(|_| DEFAULT_WHISPER_DEVICE.to_string()),
            cer_threshold: DEFAULT_CER_THRESHOLD,
            timeout_ms: DEFAULT_WHISPER_TIMEOUT_MS,
        }
    }
}

fn is_kanji(c: char) -> bool {
    ('\u{4e00}'..='\u{9fff}').contains(&c) || c == '々'
}

fn is_ja_char(c: char) -> bool {
    ('\u{3041}'..='\u{3096}').contains(&c)
        || ('\u{30a1}'..='\u{30f6}').contains(&c)
        || is_kanji(c)
        || c == 'ー'
        || c == '・'
}

fn is_small_kana(c: char) -> bool {
    matches!(
        c,
        'ャ' | 'ュ' | 'ョ' | 'ァ' | 'ィ' | 'ゥ' | 'ェ' | 'ォ' | 'ヮ' | 'ヵ' | 'ヶ'
    )
}

fn is_punct_or_space(c: char) -> bool {
    c.is_whitespace()
        || matches!(
            c,
            '、' | '。'
                | '，'
                | '．'
                | ','
                | '.'
                | '!'
                | '?'
                | '！'
                | '？'
                | '「'
                | '」'
                | '『'
                | '』'
                | '（'
                | '）'
                | '('
                | ')'
                | '・'
                | '-'
                | 'ー'
                | '〜'
                | '~'
                | '\''
                | '"'
        )
}

/// Chữ số ASCII hoặc full-width.
fn is_digit(c: char) -> bool {
    c.is_ascii_digit() || ('０'..='９').contains(&c)
}

/// Bỏ qua cụm chữ số bắt đầu tại `i`, trả về vị trí sau cụm.
fn skip_digits(chars: &[char], mut i: usize) -> usize {
    while i < chars.len() && is_digit(chars[i]) {
        i += 1;
    }
    i
}

/// Điểm bắt đầu token chú âm tính từ `i`: `漢字`, `3問`, `第1問` — tức chữ số (và `第`)
/// đứng ngay trước chữ Hán thuộc cùng token, khớp cách `textts` đọc `第1問{だいいちもん}`.
fn token_start_after_digits(chars: &[char], i: usize) -> usize {
    let mut j = i;
    if chars[j] == '第' && chars.get(j + 1).is_some_and(|c| is_digit(*c)) {
        j += 1;
    }
    skip_digits(chars, j)
}

/// Chuyển chú thích furigana `漢字{かな}` thành phần đọc `かな` (hoặc giữ bề mặt `漢字`).
fn transform_ruby(text: &str, keep_reading: bool) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let k_start = token_start_after_digits(&chars, i);
        if k_start < chars.len() && is_kanji(chars[k_start]) {
            let mut j = k_start;
            while j < chars.len() && is_kanji(chars[j]) {
                j += 1;
            }
            let k_end = j;
            let ruby_end = (chars.get(j) == Some(&'{'))
                .then(|| chars[j + 1..].iter().position(|&c| c == '}'))
                .flatten()
                .filter(|&rel| rel > 0)
                .map(|rel| j + 1 + rel);
            if let Some(r_end) = ruby_end {
                let slice = if keep_reading {
                    &chars[j + 1..r_end]
                } else {
                    &chars[i..k_end]
                };
                out.extend(slice.iter());
                i = r_end + 1;
                continue;
            }
            out.extend(chars[i..k_end].iter());
            i = k_end;
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// Dòng còn chữ Hán nào **chưa** chú âm (`漢字{かな}`) không.
///
/// Tách token y như [`transform_ruby`] để không tố oan `第1問{だいいちもん}`: chữ Hán
/// đứng sau `第`/chữ số vẫn thuộc token đã chú âm.
#[must_use]
pub fn has_unannotated_kanji(line: &str) -> bool {
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let k_start = token_start_after_digits(&chars, i);
        if k_start < chars.len() && is_kanji(chars[k_start]) {
            let mut j = k_start;
            while j < chars.len() && is_kanji(chars[j]) {
                j += 1;
            }
            if chars.get(j) != Some(&'{') {
                return true;
            }
            i = j;
            continue;
        }
        i += 1;
    }
    false
}


/// Trích phần đọc furigana (`漢字{かな}` -> `かな`).
#[must_use]
pub fn reading(text: &str) -> String {
    transform_ruby(text, true)
}

/// Trích phần chữ hiển thị (`漢字{かな}` -> `漢字`).
#[must_use]
pub fn surface(text: &str) -> String {
    transform_ruby(text, false)
}

/// Lọc chỉ giữ các cụm tiếng Nhật; cờ thứ hai là `true` nếu câu có lẫn chữ Latin/Việt.
#[must_use]
pub fn extract_japanese_only(text: &str) -> (String, bool) {
    let mut ja = String::new();
    let mut has_non_ja = false;
    for c in text.chars() {
        if is_ja_char(c) {
            ja.push(c);
        } else if c.is_ascii_alphabetic() || ('\u{00c0}'..='\u{1ef9}').contains(&c) {
            has_non_ja = true;
        }
    }
    let has_mixed_script = has_non_ja && !ja.is_empty();
    (ja, has_mixed_script)
}

/// Chuẩn hóa chuỗi sang Katakana bỏ dấu câu/khoảng trắng để tính CER.
#[must_use]
pub fn kana_norm(text: &str) -> String {
    text.chars()
        .filter(|c| !is_punct_or_space(*c))
        .map(|c| {
            if ('\u{3041}'..='\u{3096}').contains(&c) {
                char::from_u32(c as u32 + 0x60).unwrap_or(c)
            } else {
                c
            }
        })
        .collect()
}

/// Đếm số mora (bỏ các kana nhỏ ghép âm `ャュョァィゥェォヮヵヶ`).
#[must_use]
pub fn count_moras(katakana: &str) -> usize {
    katakana.chars().filter(|c| !is_small_kana(*c)).count()
}

fn levenshtein(a: &str, b: &str) -> usize {
    let av: Vec<char> = a.chars().collect();
    let bv: Vec<char> = b.chars().collect();
    if av == bv {
        return 0;
    }
    if av.is_empty() {
        return bv.len();
    }
    if bv.is_empty() {
        return av.len();
    }
    let mut prev: Vec<usize> = (0..=bv.len()).collect();
    let mut curr = vec![0usize; bv.len() + 1];
    for (i, &ca) in av.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &cb) in bv.iter().enumerate() {
            let cost = usize::from(ca != cb);
            let del = prev[j + 1] + 1;
            let ins = curr[j] + 1;
            let sub = prev[j] + cost;
            curr[j + 1] = del.min(ins).min(sub);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[bv.len()]
}

/// Tính CER trên Katakana chuẩn hóa (`0.0` khớp tuyệt đối, `1.0` lệch hoàn toàn).
#[must_use]
pub fn kana_cer(expected_kana: &str, heard_kana: &str) -> f64 {
    let ref_k = kana_norm(expected_kana);
    let hyp_k = kana_norm(heard_kana);
    let ref_len = ref_k.chars().count();
    if ref_len == 0 {
        return if hyp_k.is_empty() { 0.0 } else { 1.0 };
    }
    if hyp_k.is_empty() {
        return 1.0;
    }
    let dist = levenshtein(&ref_k, &hyp_k);
    (dist as f64 / ref_len as f64).min(1.0)
}

fn adaptive_cer_limit(mora_n: usize, base: f64) -> f64 {
    if (1..=5).contains(&mora_n) {
        let one_mora = ((1.0 / mora_n as f64) * 1000.0).round() / 1000.0;
        base.max(one_mora)
    } else if mora_n >= LONG_SENTENCE_MORA {
        base.min(LONG_SENTENCE_CER_THRESHOLD)
    } else {
        base
    }
}

fn round_n(value: f64, places: u32) -> f64 {
    let factor = 10_f64.powi(places as i32);
    (value * factor).round() / factor
}

fn strip_project_suffix(file_name: &str) -> &str {
    file_name
        .strip_suffix(".project.json")
        .or_else(|| file_name.strip_suffix(".json"))
        .unwrap_or(file_name)
}

fn sibling_with_suffix(project_path: &Path, suffix: &str) -> PathBuf {
    let name = project_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "lesson".to_string());
    let stem = strip_project_suffix(&name);
    project_path.with_file_name(format!("{stem}{suffix}"))
}

fn body_clip(project: &Value) -> Option<&Value> {
    project
        .get("audio")
        .and_then(|a| a.as_array())
        .and_then(|clips| {
            clips
                .iter()
                .find(|c| c.get("kind").and_then(Value::as_str) == Some("body"))
                .or_else(|| clips.first())
        })
}

fn body_offset(project: &Value) -> f64 {
    body_clip(project)
        .and_then(|c| c.get("start"))
        .and_then(Value::as_f64)
        .unwrap_or(0.0)
}

fn compute_state_hash(project: &Value) -> String {
    let pairs: Vec<(String, String)> = project
        .get("subtitles")
        .and_then(Value::as_array)
        .map(|subs| {
            subs.iter()
                .map(|c| {
                    let text = c
                        .get("text")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let role = c
                        .get("role")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    (text, role)
                })
                .collect()
        })
        .unwrap_or_default();
    let payload = serde_json::to_string(&pairs).unwrap_or_default();
    let digest = Sha256::digest(payload.as_bytes());
    let full = hex::encode(digest);
    full.chars().take(16).collect()
}

fn issue_key(issue: &QcIssue) -> String {
    format!("{}|{}|{}", issue.kind, issue.scene_id, issue.field)
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct HistoryFile {
    runs: Vec<HistoryRun>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct HistoryRun {
    state: String,
    status: String,
    issue_keys: Vec<String>,
}

struct CircuitOutcome {
    state_hash: String,
    circuit: &'static str,
    circuit_reason: Option<String>,
    attempts_recorded: usize,
}

async fn update_circuit(
    project_path: &Path,
    project: &Value,
    issues: &[QcIssue],
    has_unchecked: bool,
) -> Result<CircuitOutcome, MediaError> {
    let history_path = sibling_with_suffix(project_path, ".qc-history.json");
    let mut history: HistoryFile = if history_path.is_file() {
        let raw = tokio::fs::read_to_string(&history_path)
            .await
            .map_err(|source| MediaError::Io {
                path: history_path.display().to_string(),
                source,
            })?;
        serde_json::from_str(&raw).unwrap_or_default()
    } else {
        HistoryFile::default()
    };

    let current = compute_state_hash(project);
    let keys: Vec<String> = issues.iter().map(issue_key).collect();
    let previous = history.runs.last().map(|r| r.state.as_str());

    let repeats = !issues.is_empty()
        && previous != Some(current.as_str())
        && history
            .runs
            .iter()
            .any(|r| r.state == current && r.status == "FAILED");

    let unique_keys: BTreeSet<&str> = keys.iter().map(String::as_str).collect();
    let mut spent: Vec<&str> = unique_keys
        .into_iter()
        .filter(|k| {
            history
                .runs
                .iter()
                .filter(|r| r.issue_keys.iter().any(|rk| rk == k))
                .count()
                >= RETRY_BUDGET
        })
        .collect();
    spent.sort_unstable();

    let reason = if repeats {
        Some(
            "this state of the lesson already failed earlier: the edits are going back and forth"
                .to_string(),
        )
    } else if !spent.is_empty() {
        Some(format!("retry budget used up for: {}", spent.join(", ")))
    } else {
        None
    };

    let status_str = if issues.is_empty() && !has_unchecked {
        "PASSED"
    } else {
        "FAILED"
    };
    if previous != Some(current.as_str()) {
        history.runs.push(HistoryRun {
            // CLONE_REASON: HistoryRun owns state while current returns in CircuitOutcome.
            state: current.clone(),
            status: status_str.to_string(),
            issue_keys: keys,
        });
        let body = serde_json::to_string_pretty(&history)
            .map_err(|e| MediaError::InvalidProbe(e.to_string()))?;
        tokio::fs::write(&history_path, body + "\n")
            .await
            .map_err(|source| MediaError::Io {
                path: history_path.display().to_string(),
                source,
            })?;
    }

    Ok(CircuitOutcome {
        state_hash: current,
        circuit: if reason.is_some() { "OPEN" } else { "CLOSED" },
        circuit_reason: reason,
        attempts_recorded: history.runs.len(),
    })
}

/// Gọi `whisper_sidecar.py` với timeout cứng và trả danh sách từ có timestamp.
///
/// # Errors
/// Lỗi thiếu script/file audio, tiến trình timeout, thoát khác 0, hoặc JSON đầu ra không hợp lệ.
pub async fn run_whisper_sidecar(
    audio_path: &Path,
    opts: &QcReportOptions,
) -> Result<Vec<WhisperWord>, MediaError> {
    if !audio_path.is_file() {
        return Err(MediaError::MissingFile(audio_path.display().to_string()));
    }
    let sidecar = opts
        .whisper_sidecar
        .as_deref()
        .unwrap_or_else(|| Path::new("apps/opencut/scripts/whisper_sidecar.py"));
    if !sidecar.is_file() {
        return Err(MediaError::MissingFile(sidecar.display().to_string()));
    }
    let python = whisper_python(opts.python_exe.as_deref(), sidecar, |key| {
        std::env::var(key).ok()
    });

    let dll_dirs = nvidia_dll_dirs(Path::new(&python));
    // Biến môi trường là lựa chọn tường minh; không đặt thì thử CUDA khi venv có DLL NVIDIA.
    let explicit = std::env::var_os("OPENCUT_WHISPER_DEVICE").is_some();
    if !explicit && opts.device == DEFAULT_WHISPER_DEVICE && !dll_dirs.is_empty() {
        let cuda = ("cuda", "float16");
        match sidecar_once(&python, sidecar, audio_path, opts, cuda, &dll_dirs).await {
            Ok(words) => return Ok(words),
            Err(err @ MediaError::CommandFailed { .. }) => {
                tracing::warn!(%err, "whisper CUDA lỗi; chạy lại trên CPU");
            }
            Err(err) => return Err(err),
        }
    }
    let choice = (opts.device.as_str(), opts.compute_type.as_str());
    sidecar_once(&python, sidecar, audio_path, opts, choice, &dll_dirs).await
}

/// Python chạy sidecar: tuỳ chọn tường minh → `IZUMI_NLP_PYTHON` → `OPENCUT_NLP_PYTHON` →
/// `.venv` của `OpenCut` (cạnh thư mục `scripts/`, như `scripts/python_env.py`) → `python` trên PATH.
fn whisper_python(
    explicit: Option<&Path>,
    sidecar: &Path,
    env: impl Fn(&str) -> Option<String>,
) -> String {
    if let Some(path) = explicit {
        return path.display().to_string();
    }
    if let Some(value) = ["IZUMI_NLP_PYTHON", "OPENCUT_NLP_PYTHON"]
        .into_iter()
        .find_map(|key| env(key).filter(|v| !v.trim().is_empty()))
    {
        return value;
    }
    sidecar
        .parent()
        .and_then(Path::parent)
        .map(venv_python)
        .filter(|p| p.is_file())
        .map_or_else(|| "python".to_string(), |p| p.display().to_string())
}

fn venv_python(root: &Path) -> PathBuf {
    let (dir, exe) = if cfg!(windows) {
        ("Scripts", "python.exe")
    } else {
        ("bin", "python")
    };
    root.join(".venv").join(dir).join(exe)
}

/// Các thư mục `<venv>/Lib/site-packages/nvidia/*/bin` cạnh `python` (CTranslate2 tìm DLL qua `PATH`).
fn nvidia_dll_dirs(python: &Path) -> Vec<PathBuf> {
    let Some(venv) = python.parent().and_then(Path::parent) else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(venv.join("Lib").join("site-packages").join("nvidia"))
    else {
        return Vec::new();
    };
    let mut dirs: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path().join("bin"))
        .filter(|bin| bin.is_dir())
        .collect();
    dirs.sort();
    dirs
}

async fn sidecar_once(
    python: &str,
    sidecar: &Path,
    audio_path: &Path,
    opts: &QcReportOptions,
    (device, compute_type): (&str, &str),
    dll_dirs: &[PathBuf],
) -> Result<Vec<WhisperWord>, MediaError> {
    let mut cmd = Command::new(python);
    if !dll_dirs.is_empty() {
        let old = std::env::var_os("PATH").unwrap_or_default();
        let paths = dll_dirs.iter().cloned().chain(std::env::split_paths(&old));
        if let Ok(joined) = std::env::join_paths(paths) {
            cmd.env("PATH", joined);
        }
    }
    cmd.args([
        sidecar.display().to_string(),
        "--audio".to_string(),
        audio_path.display().to_string(),
        "--model".to_string(),
        // CLONE_REASON: Command::args takes owned Vec/array of String arguments.
        opts.model.clone(),
        "--compute-type".to_string(),
        compute_type.to_string(),
        "--device".to_string(),
        device.to_string(),
    ])
    .env("PYTHONIOENCODING", "utf-8")
    .env("PYTHONUTF8", "1")
    .stdin(Stdio::null())
    .kill_on_drop(true);

    let output = tokio::time::timeout(Duration::from_millis(opts.timeout_ms), cmd.output())
        .await
        .map_err(|_| MediaError::Timeout {
            // CLONE_REASON: MediaError::Timeout owns the program name string.
            program: python.to_string(),
            timeout_ms: opts.timeout_ms,
        })?
        .map_err(|source| MediaError::Spawn {
            // CLONE_REASON: MediaError::Spawn owns the program name string.
            program: python.to_string(),
            source,
        })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(MediaError::CommandFailed {
            program: python.to_string(),
            status: output.status.to_string(),
            stderr,
        });
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    serde_json::from_str::<Vec<WhisperWord>>(stdout.trim())
        .map_err(|e| MediaError::InvalidProbe(format!("whisper_sidecar invalid JSON: {e}")))
}

fn grade_pron_words(
    project: &Value,
    heard: &[WhisperWord],
    opts: &QcReportOptions,
) -> (Value, Vec<PronSuspect>) {
    let offset = body_offset(project);
    let empty: Vec<Value> = Vec::new();
    let cues = project
        .get("subtitles")
        .and_then(Value::as_array)
        .unwrap_or(&empty);

    let mut skipped_non_ja = 0usize;
    let mut suspects = Vec::new();

    for (idx, cue) in cues.iter().enumerate() {
        let text = cue.get("text").and_then(Value::as_str).unwrap_or("");
        let start = cue.get("start").and_then(Value::as_f64).unwrap_or(0.0);
        let end = cue.get("end").and_then(Value::as_f64).unwrap_or(start);
        let lo = start - offset - 0.3;
        let hi = end - offset + 0.3;

        let said: String = heard
            .iter()
            .filter(|w| {
                let mid = (w.start + w.end) / 2.0;
                mid >= lo && mid <= hi
            })
            .map(|w| w.text.as_str())
            .collect();

        let (exp_ja, exp_mixed) = extract_japanese_only(&reading(text));
        if exp_ja.is_empty() {
            skipped_non_ja += 1;
            continue;
        }
        let (hrd_ja, _) = extract_japanese_only(&said);
        let exp_k = kana_norm(&exp_ja);
        if exp_k.is_empty() {
            continue;
        }
        let hrd_k = kana_norm(&hrd_ja);
        let mora_n = count_moras(&exp_k);
        let cer = kana_cer(&exp_k, &hrd_k);
        let score = round_n((1.0 - cer).max(0.0), 2);
        let limit = adaptive_cer_limit(mora_n, opts.cer_threshold);

        if cer > limit {
            suspects.push(PronSuspect {
                line: idx,
                score,
                cer: round_n(cer, 3),
                threshold_cer: limit,
                mora_count: mora_n,
                mixed_script: exp_mixed,
                written: surface(text),
                expected_kana: exp_k,
                heard: if hrd_ja.is_empty() {
                    "(nothing)".to_string()
                } else {
                    hrd_ja
                },
                heard_kana: if hrd_k.is_empty() {
                    "(nothing)".to_string()
                } else {
                    hrd_k
                },
                display: text.to_string(),
            });
        }
    }

    let summary = json!({
        "ok": suspects.is_empty(),
        "engine": "faster-whisper",
        "model": opts.model,
        "compute_type": opts.compute_type,
        "cer_threshold": opts.cer_threshold,
        "total": cues.len(),
        "skipped_non_ja": skipped_non_ja,
        "error": Value::Null,
    });
    (summary, suspects)
}

async fn evaluate_pron(project: &Value, opts: &QcReportOptions) -> (Value, Vec<PronSuspect>, bool) {
    let words_path = opts
        .words_path
        .as_ref()
        .map(PathBuf::from)
        .unwrap_or_else(|| sibling_with_suffix(&opts.project_path, ".words.json"));

    let heard = if opts.transcribe || !words_path.is_file() {
        if !opts.transcribe {
            let err = format!(
                "{} not found (pass --transcribe to run whisper_sidecar.py)",
                words_path.display()
            );
            return (
                json!({ "ok": Value::Null, "total": 0, "error": err }),
                Vec::new(),
                true,
            );
        }
        let audio_rel = body_clip(project)
            .and_then(|c| c.get("path"))
            .and_then(Value::as_str);
        let Some(rel) = audio_rel else {
            return (
                json!({
                    "ok": Value::Null,
                    "total": 0,
                    "error": "project has no audio clip for faster-whisper"
                }),
                Vec::new(),
                true,
            );
        };
        let rel_path = Path::new(rel);
        let audio_path = if rel_path.is_absolute() {
            rel_path.to_path_buf()
        } else {
            opts.project_path
                .parent()
                .unwrap_or_else(|| Path::new("."))
                .join(rel_path)
        };
        match run_whisper_sidecar(&audio_path, opts).await {
            Ok(words) => {
                if let Ok(body) = serde_json::to_string_pretty(&words) {
                    let mut tmp_os = words_path.as_os_str().to_os_string();
                    tmp_os.push(format!(".{}.tmp", std::process::id()));
                    let tmp = PathBuf::from(tmp_os);
                    if tokio::fs::write(&tmp, body + "\n").await.is_ok()
                        && tokio::fs::rename(&tmp, &words_path).await.is_err()
                    {
                        let _ = tokio::fs::remove_file(&tmp).await;
                    }
                }
                words
            }
            Err(err) => {
                return (
                    json!({ "ok": Value::Null, "total": 0, "error": err.to_string() }),
                    Vec::new(),
                    true,
                );
            }
        }
    } else {
        match tokio::fs::read_to_string(&words_path).await {
            Ok(raw) => {
                let clean = raw.trim_start_matches('\u{feff}');
                match serde_json::from_str::<Vec<WhisperWord>>(clean) {
                    Ok(words) => words,
                    Err(err) => {
                        return (
                            json!({
                                "ok": Value::Null,
                                "total": 0,
                                "error": format!(
                                    "invalid words JSON {}: {err}",
                                    words_path.display()
                                )
                            }),
                            Vec::new(),
                            true,
                        );
                    }
                }
            }
            Err(err) => {
                return (
                    json!({
                        "ok": Value::Null,
                        "total": 0,
                        "error": format!("cannot read {}: {err}", words_path.display())
                    }),
                    Vec::new(),
                    true,
                );
            }
        }
    };

    let (summary, suspects) = grade_pron_words(project, &heard, opts);
    (summary, suspects, false)
}

async fn evaluate_dom_layout(report_path: &Path) -> (Value, Vec<Value>, bool) {
    if !report_path.is_file() {
        return (
            json!({
                "ok": Value::Null,
                "total": 0,
                "error": format!("{} not found", report_path.display())
            }),
            Vec::new(),
            true,
        );
    }
    let raw_text = match tokio::fs::read_to_string(report_path).await {
        Ok(t) => t,
        Err(err) => {
            return (
                json!({ "ok": Value::Null, "total": 0, "error": err.to_string() }),
                Vec::new(),
                true,
            );
        }
    };
    let clean = raw_text.trim_start_matches('\u{feff}');
    let parsed: Value = match serde_json::from_str(clean) {
        Ok(v) => v,
        Err(err) => {
            return (
                json!({
                    "ok": Value::Null,
                    "total": 0,
                    "error": format!("invalid DOM report JSON: {err}")
                }),
                Vec::new(),
                true,
            );
        }
    };

    let Some(scenes) = parsed.get("scenes").and_then(Value::as_array) else {
        return (
            json!({
                "ok": Value::Null,
                "total": 0,
                "error": "invalid DOM report: missing 'scenes' array"
            }),
            Vec::new(),
            true,
        );
    };
    let mut violations = Vec::new();
    for sc in scenes {
        let sc_idx = sc.get("scene_index").and_then(Value::as_u64).unwrap_or(0);
        let template = sc
            .get("template")
            .and_then(Value::as_str)
            .unwrap_or("scene");
        if let Some(vs) = sc.get("violations").and_then(Value::as_array) {
            for v in vs {
                // CLONE_REASON: owned Map needed to attach scene_index and template.
                let mut item = v.as_object().cloned().unwrap_or_default();
                item.insert("scene_index".to_string(), json!(sc_idx));
                item.insert("template".to_string(), json!(template));
                violations.push(Value::Object(item));
            }
        }
    }

    let err_count = parsed
        .get("summary")
        .and_then(|s| s.get("error_count"))
        .and_then(Value::as_u64)
        .unwrap_or_else(|| {
            violations
                .iter()
                .filter(|v| v.get("severity").and_then(Value::as_str) == Some("error"))
                .count() as u64
        });
    let warn_count = parsed
        .get("summary")
        .and_then(|s| s.get("warning_count"))
        .and_then(Value::as_u64)
        .unwrap_or_else(|| {
            violations
                .iter()
                .filter(|v| v.get("severity").and_then(Value::as_str) == Some("warning"))
                .count() as u64
        });
    let total = parsed
        .get("summary")
        .and_then(|s| s.get("total_scenes"))
        .and_then(Value::as_u64)
        .unwrap_or(scenes.len() as u64);

    let summary = json!({
        "ok": err_count == 0,
        "total": total,
        "error_count": err_count,
        "warning_count": warn_count,
        "aspect": parsed.get("aspect").and_then(Value::as_str).unwrap_or("16:9"),
        "error": Value::Null,
    });
    (summary, violations, false)
}

/// Tạo báo cáo QC tổng hợp (`PASSED` / `FAILED` / `QUARANTINE`) cho một bài giảng.
///
/// # Errors
/// Thiếu hoặc không đọc được file `project.json`, hoặc không ghi được file lịch sử/báo cáo.
pub async fn build_qc_report(
    opts: &QcReportOptions,
    out_path: Option<&Path>,
) -> Result<QcReport, MediaError> {
    if !opts.cer_threshold.is_finite() || !(0.0..=1.0).contains(&opts.cer_threshold) {
        return Err(MediaError::InvalidProbe(format!(
            "invalid cer_threshold (must be 0.0..=1.0): {}",
            opts.cer_threshold
        )));
    }
    if !opts.project_path.is_file() {
        return Err(MediaError::MissingFile(
            opts.project_path.display().to_string(),
        ));
    }
    let raw_proj = tokio::fs::read_to_string(&opts.project_path)
        .await
        .map_err(|source| MediaError::Io {
            path: opts.project_path.display().to_string(),
            source,
        })?;
    let clean_proj = raw_proj.trim_start_matches('\u{feff}');
    let project: Value = serde_json::from_str(clean_proj)
        .map_err(|e| MediaError::InvalidProbe(format!("invalid project JSON: {e}")))?;
    if !project.is_object() {
        return Err(MediaError::InvalidProbe(
            "invalid project JSON: root must be an object".to_string(),
        ));
    }

    let mut checks = BTreeMap::new();
    let mut unchecked = Vec::new();
    let mut issues = Vec::new();
    let mut next_id = 0usize;

    let (pron_summary, pron_suspects, pron_unchecked) = evaluate_pron(&project, opts).await;
    checks.insert("pron".to_string(), pron_summary);
    if pron_unchecked {
        unchecked.push("pron".to_string());
    }
    for s in pron_suspects {
        next_id += 1;
        issues.push(QcIssue {
            issue_id: format!("err_{next_id:02}"),
            scene_id: format!("cue_{:03}", s.line),
            kind: "HEARD_MISMATCH".to_string(),
            field: format!("subtitles[{}].text", s.line),
            heard: Some(s.heard),
            metrics: json!({
                "cer": s.cer,
                "threshold_cer": s.threshold_cer,
                "similarity": s.score,
                "mora_count": s.mora_count,
            }),
            suggestion: "check kanji readings of this line and verify with audio".to_string(),
        });
    }

    if let Some(dom_path) = opts.dom_report.as_deref() {
        let (dom_summary, violations, dom_unchecked) = evaluate_dom_layout(dom_path).await;
        let dom_failed = dom_summary.get("ok") == Some(&json!(false));
        checks.insert("dom_layout".to_string(), dom_summary);
        let mut dom_issues = 0usize;
        for v in violations {
            if v.get("severity").and_then(Value::as_str) != Some("error") {
                continue;
            }
            next_id += 1;
            dom_issues += 1;
            let sc_idx = v.get("scene_index").and_then(Value::as_u64).unwrap_or(0);
            let tpl = v.get("template").and_then(Value::as_str).unwrap_or("scene");
            let code = v
                .get("code")
                .and_then(Value::as_str)
                .unwrap_or("LAYOUT_ERROR");
            let field = v
                .get("element_id")
                .or_else(|| v.get("role"))
                .and_then(Value::as_str)
                .unwrap_or("dom")
                .to_string();
            let suggestion = v
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("adjust layout font_scale or enable auto_split for this scene")
                .to_string();
            issues.push(QcIssue {
                issue_id: format!("err_{next_id:02}"),
                scene_id: format!("scene_{:02}_{tpl}", sc_idx + 1),
                kind: format!("DOM_{code}"),
                field,
                heard: None,
                metrics: json!({
                    "rect": v.get("rect").unwrap_or(&Value::Null),
                    "overflow_px": v.get("overflow_px").unwrap_or(&Value::Null),
                    "region": v.get("region").unwrap_or(&Value::Null),
                }),
                suggestion,
            });
        }
        if dom_unchecked || (dom_failed && dom_issues == 0) {
            unchecked.push("dom_layout".to_string());
        }
    }

    let circuit =
        update_circuit(&opts.project_path, &project, &issues, !unchecked.is_empty()).await?;
    let status = if circuit.circuit == "OPEN" {
        QcStatus::Quarantine
    } else if !issues.is_empty() || !unchecked.is_empty() {
        QcStatus::Failed
    } else {
        QcStatus::Passed
    };

    let report = QcReport {
        status,
        ok: status == QcStatus::Passed,
        state_hash: circuit.state_hash,
        circuit: circuit.circuit,
        circuit_reason: circuit.circuit_reason,
        attempts_recorded: circuit.attempts_recorded,
        checks,
        unchecked,
        issues,
        warnings: Vec::new(),
    };

    if let Some(dest) = out_path {
        if let Some(parent) = dest.parent().filter(|p| !p.as_os_str().is_empty()) {
            tokio::fs::create_dir_all(parent)
                .await
                .map_err(|source| MediaError::Io {
                    path: parent.display().to_string(),
                    source,
                })?;
        }
        let body = serde_json::to_string_pretty(&report)
            .map_err(|e| MediaError::InvalidProbe(e.to_string()))?;
        tokio::fs::write(dest, body + "\n")
            .await
            .map_err(|source| MediaError::Io {
                path: dest.display().to_string(),
                source,
            })?;
    }

    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn tmp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("izumi_qc_report_{tag}_{nanos}"));
        std::fs::create_dir_all(&dir).expect("mkdir");
        dir
    }

    #[test]
    fn reading_and_surface_strip_ruby_annotations() {
        assert_eq!(
            reading("友達{ともだち}の結婚式{けっこんしき}"),
            "ともだちのけっこんしき"
        );
        assert_eq!(
            surface("友達{ともだち}の結婚式{けっこんしき}"),
            "友達の結婚式"
        );
    }

    #[test]
    fn reading_keeps_digits_in_ruby_token() {
        // `第1問{だいいちもん}`: kana đã đọc cả `第1` nên phần đọc không còn `第1`.
        assert_eq!(reading("第1問{だいいちもん}。"), "だいいちもん。");
        assert_eq!(surface("第1問{だいいちもん}。"), "第1問。");
        assert_eq!(reading("3問{さんもん}です"), "さんもんです");
        assert_eq!(surface("3問{さんもん}です"), "3問です");
        // Chữ số không có chú âm vẫn giữ nguyên.
        assert_eq!(reading("2026年{にせんにじゅうろくねん}"), "にせんにじゅうろくねん");
        assert_eq!(surface("2026年{にせんにじゅうろくねん}"), "2026年");
        assert_eq!(reading("30秒"), "30秒");
    }

    #[test]
    fn unannotated_kanji_ignores_digit_prefixed_tokens() {
        assert!(!has_unannotated_kanji(
            "第1問{だいいちもん}。「台風{たいふう}の接近{せっきん}に（　）、沿岸部{えんがんぶ}だ」。"
        ));
        assert!(has_unannotated_kanji("第1問{だいいちもん}。必要な対策"));
        assert!(has_unannotated_kanji("台風の接近に警戒が必要です"));
        assert!(!has_unannotated_kanji("これはkanaだけです。"));
    }

    #[test]
    fn kana_cer_and_mora_thresholds_match_python() {
        assert_eq!(kana_norm("こんにちは、世界！"), "コンニチハ世界");
        assert_eq!(count_moras("キョウ"), 2);
        assert_eq!(kana_cer("こんにちは", "コンニチハ"), 0.0);
        assert!((kana_cer("コンニチハ", "コンバンハ") - 0.4).abs() < 1e-6);
        assert_eq!(adaptive_cer_limit(3, 0.25), 0.333);
        assert_eq!(adaptive_cer_limit(25, 0.25), 0.15);
    }

    #[tokio::test]
    async fn missing_words_without_transcribe_fails_closed_as_unchecked() {
        let dir = tmp_dir("unchecked");
        let proj = dir.join("demo.project.json");
        std::fs::write(
            &proj,
            r#"{"subtitles":[{"text":"こんにちは","start":0.0,"end":1.0}]}"#,
        )
        .expect("write project");
        let opts = QcReportOptions::new(proj);
        let rep = build_qc_report(&opts, None).await.expect("report");
        assert_eq!(rep.status, QcStatus::Failed);
        assert!(!rep.passed());
        assert_eq!(rep.unchecked, vec!["pron".to_string()]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn pron_matching_passes_on_matching_kana_and_flags_mismatch() {
        let dir = tmp_dir("pron");
        let proj = dir.join("demo.project.json");
        let words = dir.join("demo.words.json");
        std::fs::write(
            &proj,
            r#"{"subtitles":[{"text":"今日{きょう}は天気{てんき}です","start":0.0,"end":2.0}]}"#,
        )
        .expect("write project");
        std::fs::write(
            &words,
            r#"[{"text":"きょうは","start":0.1,"end":0.8},{"text":"てんきです","start":0.9,"end":1.8}]"#,
        )
        .expect("write words");

        let opts = QcReportOptions::new(proj.clone());
        let ok_rep = build_qc_report(&opts, None).await.expect("ok report");
        assert_eq!(ok_rep.status, QcStatus::Passed);
        assert!(ok_rep.issues.is_empty());

        std::fs::write(
            &words,
            r#"[{"text":"ぜんぜんちがう","start":0.1,"end":1.8}]"#,
        )
        .expect("write bad words");
        let bad_rep = build_qc_report(&opts, None).await.expect("bad report");
        assert_eq!(bad_rep.status, QcStatus::Failed);
        assert_eq!(bad_rep.issues.len(), 1);
        assert_eq!(bad_rep.issues[0].kind, "HEARD_MISMATCH");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn dom_layout_errors_fail_and_missing_dom_is_unchecked() {
        let dir = tmp_dir("dom");
        let proj = dir.join("demo.project.json");
        let words = dir.join("demo.words.json");
        let dom = dir.join("layout_report.json");
        std::fs::write(&proj, r#"{"subtitles":[]}"#).expect("write project");
        std::fs::write(&words, "[]").expect("write words");

        let mut opts = QcReportOptions::new(proj.clone());
        opts.dom_report = Some(dom.clone());
        let missing_rep = build_qc_report(&opts, None).await.expect("missing dom");
        assert_eq!(missing_rep.status, QcStatus::Failed);
        assert_eq!(missing_rep.unchecked, vec!["dom_layout".to_string()]);

        std::fs::write(
            &dom,
            "\u{feff}{\"summary\":{\"total_scenes\":1,\"error_count\":1,\"warning_count\":0},\
             \"scenes\":[{\"scene_index\":0,\"template\":\"Practice\",\"violations\":[\
             {\"severity\":\"error\",\"code\":\"TEXT_CLIPPED\",\"element_id\":\"q1\",\
             \"message\":\"clipped\"}]}]}",
        )
        .expect("write dom");
        let bad_rep = build_qc_report(&opts, None).await.expect("bad dom");
        assert_eq!(bad_rep.status, QcStatus::Failed);
        assert_eq!(bad_rep.issues.len(), 1);
        assert_eq!(bad_rep.issues[0].kind, "DOM_TEXT_CLIPPED");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn circuit_breaker_opens_on_oscillation() {
        let dir = tmp_dir("circuit");
        let proj = dir.join("demo.project.json");
        let words = dir.join("demo.words.json");
        std::fs::write(&words, r#"[{"text":"ちがう","start":0.2,"end":0.8}]"#)
            .expect("write words");

        let opts = QcReportOptions::new(proj.clone());
        std::fs::write(
            &proj,
            r#"{"subtitles":[{"text":"おはようございます","start":0.0,"end":1.0}]}"#,
        )
        .expect("state A");
        let r1 = build_qc_report(&opts, None).await.expect("r1");
        assert_eq!(r1.status, QcStatus::Failed);

        std::fs::write(
            &proj,
            r#"{"subtitles":[{"text":"こんばんはみなさん","start":0.0,"end":1.0}]}"#,
        )
        .expect("state B");
        let r2 = build_qc_report(&opts, None).await.expect("r2");
        assert_eq!(r2.status, QcStatus::Failed);

        std::fs::write(
            &proj,
            r#"{"subtitles":[{"text":"おはようございます","start":0.0,"end":1.0}]}"#,
        )
        .expect("state A again");
        let r3 = build_qc_report(&opts, None).await.expect("r3");
        assert_eq!(r3.status, QcStatus::Quarantine);
        assert_eq!(r3.circuit, "OPEN");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn invalid_cer_threshold_and_malformed_dom_fail_closed() {
        let dir = tmp_dir("fail_closed");
        let proj = dir.join("demo.project.json");
        let words = dir.join("demo.words.json");
        let dom = dir.join("layout_report.json");
        std::fs::write(&proj, r#"{"subtitles":[]}"#).expect("write project");
        std::fs::write(&words, "[]").expect("write words");
        std::fs::write(&dom, "{}").expect("write empty dom");

        let mut bad_cer = QcReportOptions::new(proj.clone());
        bad_cer.cer_threshold = f64::NAN;
        assert!(build_qc_report(&bad_cer, None).await.is_err());

        let mut bad_dom = QcReportOptions::new(proj);
        bad_dom.dom_report = Some(dom);
        let rep = build_qc_report(&bad_dom, None)
            .await
            .expect("malformed dom");
        assert_eq!(rep.status, QcStatus::Failed);
        assert_eq!(rep.unchecked, vec!["dom_layout".to_string()]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn whisper_python_prefers_explicit_then_env_then_venv() {
        let root = tmp_dir("whisper-python");
        let sidecar = root.join("scripts").join("whisper_sidecar.py");
        let no_env = |_: &str| None;
        assert_eq!(whisper_python(None, &sidecar, no_env), "python");

        let venv = venv_python(&root);
        std::fs::create_dir_all(venv.parent().expect("thư mục venv")).expect("tạo venv giả");
        std::fs::write(&venv, b"").expect("ghi python giả");
        assert_eq!(
            whisper_python(None, &sidecar, no_env),
            venv.display().to_string()
        );

        let env = |key: &str| (key == "OPENCUT_NLP_PYTHON").then(|| "custom-py".to_string());
        assert_eq!(whisper_python(None, &sidecar, env), "custom-py");
        let explicit = Path::new("explicit-py");
        assert_eq!(whisper_python(Some(explicit), &sidecar, env), "explicit-py");
        let _ = std::fs::remove_dir_all(&root);
    }
}
