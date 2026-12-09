//! Bước `tts` native trong tiến trình (Chặng 8 · PR #134), thay `opencut_ptc.py --stage tts`.
//!
//! Phạm vi PR này: luồng kịch bản bài giảng (`<name>.script.vi.txt`):
//! - Tách kịch bản sạch (`<name>.script.txt`), kịch bản giữ dịch (`<name>.import.txt`) và chương.
//! - Kiểm tra khớp cảnh (`node scripts/lesson.ts check`) khi có `<name>.visuals.json`.
//! - Gọi `tts::run_dialogue` + vòng QC nghe lại (`check-audio` có cache `<name>.qc-lines.json`
//!   và tự dạy từ điển `/api/v1/readings`, tối đa 2 lượt).
//! - Dựng `<name>.audio_queries.json` (tùy chọn khi AivisSpeech trả lời)
//!   và `<name>.audio_manifest.json`
//!   qua `izumi_vislib::timelock`.
//! - Ghi `<name>.tts.json` giữ nguyên schema (gồm `questions: []`, `starts: []` cho PR QBank sau).

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::LazyLock;
use std::time::Duration;

use izumi_db::IzumiDb;
use izumi_vislib::timelock::{
    build_audio_manifest_from_timeline, clean_text_for_tts, mora_timings_from_audio_query,
    moras_from_audio_query, parse_script_lines_for_manifest,
};
use izumi_vislib::PyValue;
use regex::Regex;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use thiserror::Error;
use tokio::process::Command;

use crate::assets2b::project_db_path;
use crate::clients::ClientError;
use crate::textts::{AddReadingRequest, CheckAudioRequest, TexttsClient};
use crate::tts::{run_dialogue, TtsConfig, TtsError, TtsOutcome};

const DEFAULT_QC_THRESHOLD: f64 = 0.9;
const DEFAULT_MAX_ATTEMPTS: usize = 2;
const DEFAULT_STAGE_TIMEOUT_MS: u64 = 600_000;

static SPEECH_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*\[?\d+\]?[\s\u{3000}]*\S").expect("regex hằng hợp lệ"));
static QBANK_RUBY_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\{([^{}|]+)\|([^{}|]+)\}").expect("regex hằng hợp lệ"));
static BOOKMARK_TAG_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"<bookmark\s+mark\s*=\s*['"][^'"]+['"]\s*/?>"#).expect("regex hằng hợp lệ")
});
static SINGLE_HASH_CHAPTER_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^#\s*(?:Chặng|Phần|Chương|Bước|Section|Chapter|第\s*\d+|\d+[\.\):：])\b")
        .expect("regex hằng hợp lệ")
});
static RUBY_BRACE_OR_PUNCT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\{[^}]*\}|[。、！？「」『』・\s]").expect("regex hằng hợp lệ"));
static RUBY_PAIR_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"([一-鿿々]+)\{([^}]+)\}").expect("regex hằng hợp lệ"));

/// Cấu hình chạy bước `tts` native cho một bài giảng.
#[derive(Debug, Clone)]
pub struct TtsStageConfig {
    pub lesson_dir: PathBuf,
    pub repo_dir: PathBuf,
    pub node_bin: String,
    pub name: String,
    pub title: String,
    pub level: String,
    pub hub_url: String,
    pub textts_url: String,
    pub aivis_url: String,
    pub timeout_ms: u64,
}

impl TtsStageConfig {
    /// Tạo cấu hình với URL dịch vụ lấy từ biến môi trường (`TEXTTS_URL`, `AIVIS_URL`).
    pub fn from_env(
        lesson_dir: PathBuf,
        repo_dir: PathBuf,
        node_bin: String,
        name: String,
        title: String,
        level: String,
        hub_url: String,
    ) -> Self {
        Self {
            lesson_dir,
            repo_dir,
            node_bin,
            name,
            title,
            level,
            hub_url,
            textts_url: env_url("TEXTTS_URL", "http://127.0.0.1:8000"),
            aivis_url: env_url("AIVIS_URL", "http://127.0.0.1:10101"),
            timeout_ms: DEFAULT_STAGE_TIMEOUT_MS,
        }
    }
}

pub(crate) fn env_url(var: &str, default: &str) -> String {
    std::env::var(var)
        .ok()
        .map(|s| s.trim().trim_end_matches('/').to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| default.to_string())
}

/// Kết quả phân tích `<name>.script.vi.txt`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedLessonScript {
    pub plain: String,
    pub translated: String,
    pub chapters: Vec<(String, usize)>,
}

/// Kết quả sau khi hoàn tất bước `tts` native.
#[derive(Debug, Clone)]
pub struct TtsStageOutcome {
    pub state_path: PathBuf,
    pub audio_path: PathBuf,
    pub srt_path: PathBuf,
    pub timeline_path: PathBuf,
    pub manifest_path: Option<PathBuf>,
    pub qc_ok: Option<bool>,
}

#[derive(Debug, Error)]
pub enum TtsStageError {
    #[error("không tìm thấy kịch bản: {0}")]
    MissingScript(PathBuf),

    #[error("{0}: không có câu thoại nào")]
    NoSpokenLines(PathBuf),

    #[error("lỗi file {path}: {reason}")]
    Io { path: PathBuf, reason: String },

    #[error("lỗi JSON {context}: {reason}")]
    Json { context: String, reason: String },

    #[error("cảnh không khớp kịch bản:\n{0}")]
    SceneCheck(String),

    #[error("textts preflight thất bại tại {url}: {reason}")]
    Preflight { url: String, reason: String },

    #[error("lỗi tổng hợp TTS: {0}")]
    Tts(#[from] TtsError),

    #[error("lỗi gọi textts ({context}): {source}")]
    Client {
        context: String,
        #[source]
        source: ClientError,
    },

    #[error("textts check-audio lệch số câu: kiểm {checked}, kịch bản có {expected}")]
    CheckAudioCountMismatch { checked: usize, expected: usize },

    #[error("lỗi cơ sở dữ liệu: {0}")]
    Db(#[from] izumi_db::DbError),
}

fn io_err(path: &Path, source: std::io::Error) -> TtsStageError {
    TtsStageError::Io {
        path: path.to_path_buf(),
        reason: source.to_string(),
    }
}

pub(crate) fn is_speech(line: &str) -> bool {
    SPEECH_RE.is_match(line) && !line.trim_start().starts_with("[pause")
}

pub(crate) fn to_textts_ruby(text: &str) -> String {
    QBANK_RUBY_RE.replace_all(text, "$1{$2}").into_owned()
}

fn strip_bookmarks_and_ruby(text: &str) -> String {
    let ruby = to_textts_ruby(text);
    BOOKMARK_TAG_RE.replace_all(&ruby, "").into_owned()
}

/// Phân tích `<name>.script.vi.txt` thành kịch bản cho textts, bản giữ dịch và mốc chương.
pub fn parse_lesson_script(path: &Path) -> Result<ParsedLessonScript, TtsStageError> {
    let raw = fs::read_to_string(path).map_err(|e| io_err(path, e))?;
    let clean = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
    let mut plain = Vec::new();
    let mut translated = Vec::new();
    let mut chapters = Vec::new();
    let mut speech = 0usize;
    let mut pending: Option<String> = None;

    for raw_line in clean.lines() {
        let line = raw_line.trim_end();
        let stripped = line.trim();
        if stripped.is_empty() {
            continue;
        }
        if stripped.starts_with("##") {
            pending = Some(stripped.trim_start_matches('#').trim().to_string());
            continue;
        }
        if stripped.starts_with('#') {
            if SINGLE_HASH_CHAPTER_RE.is_match(stripped) {
                pending = Some(stripped.trim_start_matches('#').trim().to_string());
            }
            continue;
        }
        if is_speech(line) {
            if let Some(ch) = pending.take() {
                chapters.push((ch, speech));
            }
            let before_tr = line.split_once(" // ").map_or(line, |(a, _)| a);
            let spoken_part = strip_bookmarks_and_ruby(before_tr).trim_end().to_string();
            plain.push(spoken_part);
            translated.push(strip_bookmarks_and_ruby(line));
            speech += 1;
        } else {
            plain.push(line.to_string());
            translated.push(line.to_string());
        }
    }

    if speech == 0 {
        return Err(TtsStageError::NoSpokenLines(path.to_path_buf()));
    }

    let mut plain_out = plain.join("\n");
    plain_out.push('\n');
    let mut tr_out = translated.join("\n");
    tr_out.push('\n');
    Ok(ParsedLessonScript {
        plain: plain_out,
        translated: tr_out,
        chapters,
    })
}

fn is_kanji(ch: char) -> bool {
    matches!(ch, '\u{4e00}'..='\u{9fff}' | '々')
}

fn has_kanji_without_ruby(line: &str) -> bool {
    let mut chars = line.chars().peekable();
    while let Some(ch) = chars.next() {
        if is_kanji(ch) {
            while chars.peek().copied().is_some_and(is_kanji) {
                chars.next();
            }
            if chars.peek().copied() != Some('{') {
                return true;
            }
        }
    }
    false
}

/// Các dòng thoại có chữ Hán nhưng chưa gắn furigana (`漢字{かな}`).
pub fn unannotated_lines(script: &str) -> Vec<String> {
    script
        .strip_prefix('\u{feff}')
        .unwrap_or(script)
        .lines()
        .filter(|l| is_speech(l) && has_kanji_without_ruby(l))
        .map(|l| l.trim().to_string())
        .collect()
}

fn is_short_utterance(display: &str) -> bool {
    let plain = RUBY_BRACE_OR_PUNCT_RE.replace_all(display, "");
    plain.chars().count() < 5
}

fn is_hiragana(ch: char) -> bool {
    matches!(ch, '\u{3041}'..='\u{3093}')
}

fn is_particle_hiragana(ch: char) -> bool {
    matches!(
        ch,
        'は' | 'が' | 'を' | 'に' | 'で' | 'と' | 'も' | 'の' | 'へ' | 'や'
    )
}

fn strip_ruby_surface(seg: &str) -> String {
    RUBY_PAIR_RE.replace_all(seg, "$1").into_owned()
}

fn strip_ruby_reading(seg: &str) -> String {
    RUBY_PAIR_RE.replace_all(seg, "$2").into_owned()
}

fn match_kanji_ruby_at(s: &str) -> Option<&str> {
    let mut end_kanji = 0usize;
    for (idx, ch) in s.char_indices() {
        if is_kanji(ch) {
            end_kanji = idx + ch.len_utf8();
        } else {
            break;
        }
    }
    if end_kanji == 0 || !s[end_kanji..].starts_with('{') {
        return None;
    }
    let after_open = end_kanji + 1;
    let close_rel = s[after_open..].find('}')?;
    if close_rel == 0 {
        return None;
    }
    Some(&s[..after_open + close_rel + 1])
}

/// Trích các cặp `(từ chữ Hán, cách đọc)` từ dòng có furigana (`三{みっ}つ目{め}` -> `("三つ目", "みっつめ")`).
pub fn word_candidates(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos < text.len() {
        if let Some(first) = match_kanji_ruby_at(&text[pos..]) {
            let start = pos;
            pos += first.len();
            loop {
                let rest = &text[pos..];
                if let Some(next_kr) = match_kanji_ruby_at(rest) {
                    pos += next_kr.len();
                    continue;
                }
                let mut okuri_len = 0usize;
                let mut okuri_count = 0usize;
                for (idx, ch) in rest.char_indices() {
                    if okuri_count < 2 && is_hiragana(ch) && !is_particle_hiragana(ch) {
                        okuri_len = idx + ch.len_utf8();
                        okuri_count += 1;
                    } else {
                        break;
                    }
                }
                if okuri_count > 0 && match_kanji_ruby_at(&rest[okuri_len..]).is_some() {
                    pos += okuri_len;
                    if let Some(next_kr) = match_kanji_ruby_at(&text[pos..]) {
                        pos += next_kr.len();
                        continue;
                    }
                }
                break;
            }
            let seg = &text[start..pos];
            let word = strip_ruby_surface(seg);
            let kana = strip_ruby_reading(seg);
            let non_hira_len = word.chars().filter(|c| !is_hiragana(*c)).count();
            if non_hira_len >= 2 {
                out.push((word, kana));
            }
        } else if let Some(ch) = text[pos..].chars().next() {
            pos += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

pub(crate) fn resolve_abs(path: &Path) -> PathBuf {
    fs::canonicalize(path)
        .or_else(|_| std::path::absolute(path))
        .unwrap_or_else(|_| path.to_path_buf())
}

async fn check_scenes_node(
    node_bin: &str,
    repo_dir: &Path,
    visuals_path: &Path,
    script_path: &Path,
    timeout_ms: u64,
) -> Result<Vec<String>, TtsStageError> {
    let intro_app = repo_dir.join("apps").join("intro");
    let abs_visuals = resolve_abs(visuals_path);
    let abs_script = resolve_abs(script_path);
    let mut cmd = Command::new(node_bin);
    cmd.arg("scripts/lesson.ts")
        .arg("check")
        .arg(&abs_visuals)
        .arg(&abs_script)
        .current_dir(&intro_app)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let timeout = Duration::from_millis(timeout_ms.max(10_000));
    let output = tokio::time::timeout(timeout, cmd.output())
        .await
        .map_err(|_| {
            TtsStageError::SceneCheck(format!("quá hạn {timeout_ms}ms khi chạy lesson.ts check"))
        })?
        .map_err(|e| io_err(&intro_app, e))?;
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let trimmed = combined.trim().to_string();
    if !output.status.success() {
        return Err(TtsStageError::SceneCheck(trimmed));
    }
    Ok(trimmed
        .lines()
        .filter(|l| l.starts_with("warning"))
        .map(ToString::to_string)
        .collect())
}

fn line_cache_key(
    line: &str,
    roles: Option<&Value>,
    level: &str,
    threshold: f64,
    readings: &BTreeMap<String, String>,
) -> String {
    let relevant: BTreeMap<&str, &str> = readings
        .iter()
        .filter(|(k, _)| line.contains(k.as_str()))
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    let payload = json!([line, roles, level, threshold, relevant]);
    let raw = serde_json::to_string(&payload).unwrap_or_default();
    hex::encode(Sha256::digest(raw.as_bytes()))
}

async fn check_audio_with_retry(
    client: &TexttsClient,
    script: &str,
    roles: Option<&Value>,
    threshold: f64,
) -> Result<Vec<crate::textts::LineCheck>, TtsStageError> {
    let req = CheckAudioRequest {
        script: script.to_string(),
        engine: "aivis".to_string(),
        // CLONE_REASON: CheckAudioRequest sở hữu bản sao Option<Value> của roles
        roles: roles.cloned(),
        threshold,
    };
    let mut attempt = 0usize;
    loop {
        match client.check_audio(&req).await {
            Ok(resp) => return Ok(resp.results),
            Err(ClientError::Status {
                status: 500, body, ..
            }) if attempt < 2 && (body.contains("WinError 2") || body.contains(".part.wav")) => {
                attempt += 1;
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
            Err(err) => {
                return Err(TtsStageError::Client {
                    context: "check-audio".to_string(),
                    source: err,
                });
            }
        }
    }
}

fn load_qc_line_cache(cache_path: &Path) -> BTreeMap<String, crate::textts::LineCheck> {
    if !cache_path.is_file() {
        return BTreeMap::new();
    }
    let Ok(raw) = fs::read_to_string(cache_path) else {
        return BTreeMap::new();
    };
    let Ok(raw_map) = serde_json::from_str::<BTreeMap<String, Value>>(&raw) else {
        return BTreeMap::new();
    };
    raw_map
        .into_iter()
        .filter_map(|(k, v)| serde_json::from_value(v).ok().map(|item| (k, item)))
        .collect()
}

async fn textts_check_cached(
    client: &TexttsClient,
    script: &str,
    roles: Option<&Value>,
    level: &str,
    threshold: f64,
    cache_path: &Path,
) -> Result<Vec<crate::textts::LineCheck>, TtsStageError> {
    let lines: Vec<&str> = script
        .lines()
        .map(str::trim_end)
        .filter(|l| is_speech(l))
        .collect();
    let readings = match client.readings().await {
        Ok(r) => r.readings,
        Err(err) => {
            tracing::warn!(error = %err, "không lấy được readings từ textts cho cache key QC");
            BTreeMap::new()
        }
    };
    let keys: Vec<String> = lines
        .iter()
        .map(|l| line_cache_key(l, roles, level, threshold, &readings))
        .collect();

    let mut cache = load_qc_line_cache(cache_path);

    let missing: Vec<usize> = keys
        .iter()
        .enumerate()
        .filter_map(|(i, k)| (!cache.contains_key(k)).then_some(i))
        .collect();

    if !missing.is_empty() {
        let mut missing_script = missing
            .iter()
            .map(|&i| lines[i])
            .collect::<Vec<_>>()
            .join("\n");
        missing_script.push('\n');
        let fresh = check_audio_with_retry(client, &missing_script, roles, threshold).await?;
        if fresh.len() == missing.len() {
            for (&i, item) in missing.iter().zip(fresh) {
                // CLONE_REASON: khóa String của cache
                cache.insert(keys[i].clone(), item);
            }
        } else {
            let full = check_audio_with_retry(client, script, roles, threshold).await?;
            if full.len() != lines.len() {
                return Err(TtsStageError::CheckAudioCountMismatch {
                    checked: full.len(),
                    expected: lines.len(),
                });
            }
            for (k, item) in keys.iter().zip(full) {
                // CLONE_REASON: khóa String của cache
                cache.insert(k.clone(), item);
            }
        }
    }

    if let Some(parent) = cache_path.parent() {
        fs::create_dir_all(parent).map_err(|e| io_err(parent, e))?;
    }
    let mut retained = BTreeMap::new();
    for k in &keys {
        if let Some(item) = cache.get(k) {
            // CLONE_REASON: ghi lại map thu gọn chỉ giữ các câu thuộc kịch bản hiện tại
            retained.insert(k.clone(), item.clone());
        }
    }
    let tmp_path = cache_path.with_extension("tmp");
    let serialized = serde_json::to_string_pretty(&retained).map_err(|e| TtsStageError::Json {
        context: "qc-lines.json".to_string(),
        reason: e.to_string(),
    })?;
    fs::write(&tmp_path, serialized).map_err(|e| io_err(&tmp_path, e))?;
    fs::rename(&tmp_path, cache_path).map_err(|e| io_err(cache_path, e))?;

    let mut results = Vec::with_capacity(keys.len());
    for k in &keys {
        let item = retained.get(k).ok_or_else(|| TtsStageError::Json {
            context: "qc-lines.json".to_string(),
            reason: format!("thiếu khóa cache {k}"),
        })?;
        // CLONE_REASON: danh sách kết quả sở hữu bản sao từng LineCheck
        results.push(item.clone());
    }
    Ok(results)
}

fn build_dialogue_body(title: &str, name: &str, script: &str, roles: Option<&Value>) -> Value {
    let mut body = json!({
        "title": title,
        "filename": name,
        "script": script,
        "options": {
            "srt": true,
            "slow": false,
            "worksheet": false,
            "format": "mp3"
        },
        "timing": {
            "same_speaker_gap_ms": 1300,
            "turn_gap_ms": 1800
        }
    });
    if let (Some(obj), Some(r)) = (body.as_object_mut(), roles) {
        // CLONE_REASON: body JSON sở hữu roles
        obj.insert("roles".to_string(), r.clone());
    }
    body
}

pub(crate) async fn voice_with_qc(
    client: &TexttsClient,
    cfg: &TtsStageConfig,
    tts_cfg: &TtsConfig,
    db: &IzumiDb,
    script: &str,
    roles: Option<&Value>,
) -> Result<(TtsOutcome, Value), TtsStageError> {
    let body = build_dialogue_body(&cfg.title, &cfg.name, script, roles);
    let cache_path = cfg.lesson_dir.join(format!("{}.qc-lines.json", cfg.name));
    let mut history: Vec<Value> = Vec::new();
    let mut taught: HashSet<(String, String)> = HashSet::new();
    let mut last_outcome: Option<TtsOutcome> = None;

    for attempt in 1..=DEFAULT_MAX_ATTEMPTS {
        let outcome = run_dialogue(&body, tts_cfg, db).await?;
        let results = textts_check_cached(
            client,
            script,
            roles,
            &cfg.level,
            DEFAULT_QC_THRESHOLD,
            &cache_path,
        )
        .await?;
        let checked = results.len();
        let suspects: Vec<crate::textts::LineCheck> = results
            .into_iter()
            .filter(|r| !r.ok && !is_short_utterance(&r.display))
            .collect();
        let suspicious_json: Vec<Value> = suspects
            .iter()
            .map(|r| {
                json!({
                    "id": r.id,
                    "display": r.display,
                    "heard": r.heard,
                    "score": r.score,
                })
            })
            .collect();
        let mut entry = json!({
            "attempt": attempt,
            "checked": checked,
            "suspicious": suspicious_json,
        });
        if suspects.is_empty() {
            history.push(entry);
            return Ok((
                outcome,
                json!({
                    "ok": true,
                    "attempts": attempt,
                    "history": history,
                }),
            ));
        }

        let mut new_pairs = Vec::new();
        for s in &suspects {
            for pair in word_candidates(&s.display) {
                if !taught.contains(&pair) {
                    // CLONE_REASON: giữ bản ghi để vừa lưu vào taught vừa gửi lên textts
                    taught.insert(pair.clone());
                    new_pairs.push(pair);
                }
            }
        }
        if new_pairs.is_empty() {
            history.push(entry);
            last_outcome = Some(outcome);
            break;
        }

        let mut added = Vec::new();
        for (word, reading) in new_pairs {
            let req = AddReadingRequest {
                // CLONE_REASON: AddReadingRequest sở hữu word và reading
                word: word.clone(),
                // CLONE_REASON: AddReadingRequest sở hữu word và reading
                reading: reading.clone(),
                accent: None,
            };
            match client.add_reading(&req).await {
                Ok(_) => added.push(format!("{word}={reading}")),
                Err(err) => {
                    tracing::warn!(
                        word = %word,
                        reading = %reading,
                        error = %err,
                        "không thêm được reading vào textts"
                    );
                }
            }
        }
        let added_empty = added.is_empty();
        if let Some(obj) = entry.as_object_mut() {
            obj.insert("readings_added".to_string(), json!(added));
        }
        history.push(entry);
        last_outcome = Some(outcome);
        if added_empty {
            break;
        }
    }

    let final_outcome = match last_outcome {
        Some(out) => out,
        None => run_dialogue(&body, tts_cfg, db).await?,
    };
    let attempts = history.len();
    Ok((
        final_outcome,
        json!({
            "ok": false,
            "attempts": attempts,
            "history": history,
        }),
    ))
}

async fn fetch_audio_queries(
    client: &TexttsClient,
    aivis_url: &str,
    roles: &Value,
    parsed_lines: &[izumi_vislib::PyDict],
) -> Vec<Value> {
    let known = match client.readings().await {
        Ok(r) => r.readings,
        Err(_) => BTreeMap::new(),
    };
    let mut keys_desc: Vec<(&str, &str)> = known
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    keys_desc.sort_by_key(|a| std::cmp::Reverse(a.0.chars().count()));

    let http = reqwest::Client::new();
    let endpoint = format!("{}/audio_query", aivis_url.trim_end_matches('/'));
    let mut queries = Vec::with_capacity(parsed_lines.len());

    for ln in parsed_lines {
        let role_str = match ln.get("role") {
            Some(PyValue::Str(s)) if !s.is_empty() => s.as_str(),
            _ => "1",
        };
        let voice = roles
            .get(role_str)
            .or_else(|| roles.get("1"))
            .and_then(|r| r.get("voice"))
            .and_then(Value::as_str);
        let Some(voice) = voice else {
            return Vec::new();
        };
        let text = match ln.get("text") {
            Some(PyValue::Str(s)) => s.as_str(),
            _ => "",
        };
        let mut spoken = clean_text_for_tts(text);
        for &(w, rd) in &keys_desc {
            spoken = spoken.replace(w, rd);
        }
        let resp = match http
            .post(&endpoint)
            .query(&[("text", spoken.as_str()), ("speaker", voice)])
            .timeout(Duration::from_secs(8))
            .send()
            .await
        {
            Ok(r) if r.status().is_success() => r,
            _ => return Vec::new(),
        };
        match resp.json::<Value>().await {
            Ok(val) => queries.push(val),
            Err(_) => return Vec::new(),
        }
    }
    queries
}

pub(crate) async fn build_timelock_outputs(
    client: &TexttsClient,
    cfg: &TtsStageConfig,
    translated_path: &Path,
    timeline_path: &Path,
    roles: Option<&Value>,
) -> (Option<PathBuf>, Option<PathBuf>) {
    let parsed_dicts = match parse_script_lines_for_manifest(translated_path) {
        Ok(lines) => lines,
        Err(err) => {
            tracing::warn!(error = %err, "không đọc được dòng kịch bản cho audio_manifest");
            return (None, None);
        }
    };

    let mut aq_path: Option<PathBuf> = None;
    let queries = match roles {
        Some(r) if !parsed_dicts.is_empty() => {
            fetch_audio_queries(client, &cfg.aivis_url, r, &parsed_dicts).await
        }
        _ => Vec::new(),
    };
    if !queries.is_empty() {
        let aq_file = cfg
            .lesson_dir
            .join(format!("{}.audio_queries.json", cfg.name));
        if let Ok(mut text) = serde_json::to_string_pretty(&queries) {
            text.push('\n');
            match fs::write(&aq_file, text) {
                Ok(()) => aq_path = Some(aq_file),
                Err(err) => {
                    tracing::warn!(error = %err, "không ghi được audio_queries.json");
                }
            }
        }
    }

    let parsed_values: Vec<PyValue> = parsed_dicts.into_iter().map(PyValue::Dict).collect();
    let mut manifest = match build_audio_manifest_from_timeline(
        timeline_path,
        Some(&parsed_values),
        &cfg.name,
        None,
        None,
    ) {
        Ok(m) => m,
        Err(err) => {
            tracing::warn!(error = %err, "không dựng được audio_manifest từ timeline");
            return (None, aq_path);
        }
    };

    if !queries.is_empty() {
        for (u, aq_val) in manifest.utterances.iter_mut().zip(queries.iter()) {
            let has_phrases = aq_val
                .get("accent_phrases")
                .and_then(Value::as_array)
                .is_some_and(|a| !a.is_empty());
            if has_phrases {
                if let Ok(aq_py) = PyValue::from_json_str(&aq_val.to_string()) {
                    if let Ok(words) = moras_from_audio_query(&aq_py, u.start_s) {
                        u.words = words;
                    }
                    if let Ok(moras) = mora_timings_from_audio_query(&aq_py, u.start_s) {
                        u.moras = moras;
                    }
                }
            }
        }
    }

    let manifest_file = cfg
        .lesson_dir
        .join(format!("{}.audio_manifest.json", cfg.name));
    match manifest.save(&manifest_file) {
        Ok(_) => (Some(manifest_file), aq_path),
        Err(err) => {
            tracing::warn!(error = %err, "không ghi được audio_manifest.json");
            (None, aq_path)
        }
    }
}

/// Chạy trọn gói bước `tts` native cho bài `--script` và ghi `<name>.tts.json`.
pub async fn run_tts_stage(cfg: &TtsStageConfig) -> Result<TtsStageOutcome, TtsStageError> {
    let script_path = cfg.lesson_dir.join(format!("{}.script.vi.txt", cfg.name));
    if !script_path.is_file() {
        return Err(TtsStageError::MissingScript(script_path));
    }

    let parsed = parse_lesson_script(&script_path)?;
    let visuals_path = cfg.lesson_dir.join(format!("{}.visuals.json", cfg.name));
    let warnings = if visuals_path.is_file() {
        check_scenes_node(
            &cfg.node_bin,
            &cfg.repo_dir,
            &visuals_path,
            &script_path,
            cfg.timeout_ms,
        )
        .await?
    } else {
        Vec::new()
    };

    let plain_path = cfg.lesson_dir.join(format!("{}.script.txt", cfg.name));
    let translated_path = cfg.lesson_dir.join(format!("{}.import.txt", cfg.name));
    fs::write(&plain_path, &parsed.plain).map_err(|e| io_err(&plain_path, e))?;
    fs::write(&translated_path, &parsed.translated).map_err(|e| io_err(&translated_path, e))?;

    let client = TexttsClient::new(&cfg.textts_url);
    client
        .health()
        .await
        .map_err(|e| TtsStageError::Preflight {
            // CLONE_REASON: TtsStageError::Preflight sở hữu url
            url: cfg.textts_url.clone(),
            reason: e.to_string(),
        })?;

    let voices_path = cfg.repo_dir.join("scripts").join("lesson_voices.json");
    let roles: Option<Value> = if voices_path.is_file() {
        let raw = fs::read_to_string(&voices_path).map_err(|e| io_err(&voices_path, e))?;
        Some(serde_json::from_str(&raw).map_err(|e| TtsStageError::Json {
            context: voices_path.display().to_string(),
            reason: e.to_string(),
        })?)
    } else {
        None
    };

    let unannotated: Vec<String> = unannotated_lines(&parsed.plain)
        .into_iter()
        .take(20)
        .collect();

    let root = cfg
        .repo_dir
        .parent()
        .and_then(Path::parent)
        .unwrap_or(&cfg.repo_dir);
    let db = IzumiDb::open(&project_db_path(root))?;
    let tts_cfg = TtsConfig {
        // CLONE_REASON: TtsConfig sở hữu chuỗi URL và tên bài
        textts_url: cfg.textts_url.clone(),
        // CLONE_REASON: TtsConfig sở hữu chuỗi URL
        hub_url: cfg.hub_url.clone(),
        out_dir: cfg.lesson_dir.join("textts"),
        // CLONE_REASON: TtsConfig sở hữu tên bài
        name: cfg.name.clone(),
    };

    let (outcome, voice_qc) =
        voice_with_qc(&client, cfg, &tts_cfg, &db, &parsed.plain, roles.as_ref()).await?;

    let (manifest_path, aq_path) = build_timelock_outputs(
        &client,
        cfg,
        &translated_path,
        &outcome.timeline,
        roles.as_ref(),
    )
    .await;

    let chapters_json: Vec<Value> = parsed
        .chapters
        .iter()
        .map(|(t, idx)| json!([t, idx]))
        .collect();
    let duration_s = outcome
        .response
        .get("duration_s")
        // CLONE_REASON: giữ nguyên kiểu JSON của duration_s từ phản hồi textts
        .cloned()
        .unwrap_or(Value::Null);
    let qc_ok = voice_qc.get("ok").and_then(Value::as_bool);
    let state = json!({
        "dry_run": false,
        "name": cfg.name,
        "title": if cfg.title.is_empty() { cfg.name.as_str() } else { cfg.title.as_str() },
        "questions": [],
        "starts": [],
        "chapters": chapters_json,
        "translated": translated_path.display().to_string(),
        "audio": outcome.audio.display().to_string(),
        "srt": outcome.srt.display().to_string(),
        "timeline": outcome.timeline.display().to_string(),
        "audio_manifest": manifest_path.as_ref().map(|p| p.display().to_string()),
        "audio_queries": aq_path.as_ref().map(|p| p.display().to_string()),
        "duration_s": duration_s,
        "warnings": warnings,
        "qc": {
            "unannotated_lines": unannotated,
            "voice": voice_qc,
        },
    });
    let state_path = cfg.lesson_dir.join(format!("{}.tts.json", cfg.name));
    let mut state = state;
    if let Ok(prev_raw) = fs::read_to_string(&state_path) {
        if let Ok(prev_val) = serde_json::from_str::<Value>(&prev_raw) {
            if let (Some(cues), Some(obj)) = (prev_val.get("visuals_cues"), state.as_object_mut()) {
                // CLONE_REASON: giữ lại visuals_cues từ lần dựng trước cho bước scenes
                obj.insert("visuals_cues".to_string(), cues.clone());
            }
        }
    }
    let mut state_text = serde_json::to_string_pretty(&state).map_err(|e| TtsStageError::Json {
        context: "tts.json".to_string(),
        reason: e.to_string(),
    })?;
    state_text.push('\n');
    let tmp_state = state_path.with_extension("tmp");
    fs::write(&tmp_state, state_text).map_err(|e| io_err(&tmp_state, e))?;
    fs::rename(&tmp_state, &state_path).map_err(|e| io_err(&state_path, e))?;

    Ok(TtsStageOutcome {
        state_path,
        audio_path: outcome.audio,
        srt_path: outcome.srt,
        timeline_path: outcome.timeline,
        manifest_path,
        qc_ok,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("izumi_tts_stage_{tag}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("tạo thư mục tạm");
        dir
    }

    #[test]
    fn parse_lesson_script_strips_bookmarks_converts_ruby_and_tracks_chapters() {
        let dir = temp_dir("parse");
        let script_path = dir.join("demo.script.vi.txt");
        fs::write(
            &script_path,
            concat!(
                "# Ghi chú bình thường không phải chương\n",
                "## Mở đầu\n",
                "[1] 今日{きょう}は<bookmark mark=\"A\"/>いい天気{てんき}ですね。 // Hôm nay trời đẹp nhỉ.\n",
                "[pause=500]\n",
                "# Chặng 2: Luyện tập\n",
                "[2] {日本語|にほんご}を勉強{べんきょう}します。\n",
            ),
        )
        .expect("ghi script");

        let parsed = parse_lesson_script(&script_path).expect("parse thành công");
        assert_eq!(
            parsed.chapters,
            vec![
                ("Mở đầu".to_string(), 0),
                ("Chặng 2: Luyện tập".to_string(), 1),
            ]
        );
        assert_eq!(
            parsed.plain,
            "[1] 今日{きょう}はいい天気{てんき}ですね。\n[pause=500]\n[2] 日本語{にほんご}を勉強{べんきょう}します。\n"
        );
        assert_eq!(
            parsed.translated,
            concat!(
                "[1] 今日{きょう}はいい天気{てんき}ですね。 // Hôm nay trời đẹp nhỉ.\n",
                "[pause=500]\n",
                "[2] 日本語{にほんご}を勉強{べんきょう}します。\n",
            )
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn unannotated_lines_catches_only_kanji_without_ruby() {
        let script = concat!(
            "[1] 日本語{にほんご}を勉強{べんきょう}します。\n",
            "[2] 今日はいい天気{てんき}ですね。\n",
            "[pause=500]\n",
        );
        assert_eq!(
            unannotated_lines(script),
            vec!["[2] 今日はいい天気{てんき}ですね。".to_string()]
        );
    }

    #[test]
    fn word_candidates_joins_kanji_and_okurigana_but_skips_particles() {
        let c1 = word_candidates("[1] 三{みっ}つ目{め}と電車{でんしゃ}に乗{の}る");
        assert_eq!(
            c1,
            vec![
                ("三つ目".to_string(), "みっつめ".to_string()),
                ("電車".to_string(), "でんしゃ".to_string()),
            ]
        );
        let c2 = word_candidates("[1] 本{ほん}を読{よ}む");
        assert!(c2.is_empty());
    }

    #[test]
    fn parse_lesson_script_strips_utf8_bom() {
        let dir = temp_dir("bom");
        let script_path = dir.join("bom.script.vi.txt");
        fs::write(&script_path, "\u{feff}## Mở đầu\n[1] はい。\n").expect("ghi script");
        let parsed = parse_lesson_script(&script_path).expect("parse bom thành công");
        assert_eq!(parsed.chapters, vec![("Mở đầu".to_string(), 0)]);
        assert_eq!(parsed.plain, "[1] はい。\n");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_qc_line_cache_ignores_malformed_entries() {
        let dir = temp_dir("qc_cache");
        let cache_path = dir.join("demo.qc-lines.json");
        fs::write(
            &cache_path,
            serde_json::json!({
                "bad_null": null,
                "bad_partial": { "id": "L1" },
                "good": {
                    "id": "L1",
                    "display": "はい",
                    "heard": "はい",
                    "score": 1.0,
                    "ok": true
                }
            })
            .to_string(),
        )
        .expect("ghi cache");
        let loaded = load_qc_line_cache(&cache_path);
        assert_eq!(loaded.len(), 1);
        assert!(loaded.contains_key("good"));
        let _ = fs::remove_dir_all(&dir);
    }
}
