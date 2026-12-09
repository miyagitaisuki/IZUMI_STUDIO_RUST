//! Cổng QBank native (Chặng 8 · PR #136), thay `--question` / `--chapter` của `opencut_ptc.py`.
//!
//! Bao gồm:
//! - `QbankClient`: gọi `/api/questions/{id}` và `/api/questions?limit=5000`.
//! - `build_qbank_script`: dựng `.script.txt`, `.script.vi.txt` và `starts` (`[pause=1500]`).
//! - `add_question_markers`: gắn marker `question` (`ref: "qbank:{id}"`) vào `<name>.project.json`.
//! - `write_qbank_manifest`: ghi `<name>.qbank.json` (`attach_audio` hoặc `none`).
//! - `run_qbank_lesson`: chạy trọn gói `tts` -> `scenes` -> `render`/`qbank` (hỗ trợ `--dry-run`).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::LazyLock;
use std::time::Duration;

use izumi_db::IzumiDb;
use regex::Regex;
use serde_json::{json, Value};
use thiserror::Error;
use tokio::process::Command;

use crate::assets2b::project_db_path;
use crate::scenes_stage::{find_opencut, run_scenes_stage, ScenesStageConfig, ScenesStageError};
use crate::textts::TexttsClient;
use crate::tts::TtsConfig;
use crate::tts_stage::{
    build_timelock_outputs, env_url, is_speech, to_textts_ruby, unannotated_lines, voice_with_qc,
    TtsStageConfig, TtsStageError,
};

pub const PAUSE_BETWEEN_QUESTIONS_MS: u64 = 1500;
const DEFAULT_QBANK_TIMEOUT_SECS: u64 = 30;
const DEFAULT_RENDER_TIMEOUT_MS: u64 = 3_600_000;

static LEADING_ROLE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*\[?\d+\]?[\s\u{3000}:：]*").expect("regex hằng hợp lệ"));
static SPEAKER_LABEL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^\s*(?:Nam|Nữ|Người dẫn|Giáo viên|Học sinh|Thầy|Cô|Bố|Mẹ|Con|Anh|Chị)\s*\d*\s*[:：]\s*",
    )
    .expect("regex hằng hợp lệ")
});

/// Kết quả dựng kịch bản QBank trước khi gọi TTS.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedQbankScript {
    pub plain: String,
    pub translated: String,
    pub starts: Vec<usize>,
}

/// Cấu hình chạy một bài QBank (`--question` hoặc `--chapter`).
#[derive(Debug, Clone)]
pub struct QbankLessonConfig {
    pub out_dir: PathBuf,
    pub repo_dir: PathBuf,
    pub node_bin: String,
    pub name: String,
    pub title: String,
    pub level: String,
    pub question_ids: Vec<u64>,
    pub chapter_id: Option<u64>,
    pub limit: usize,
    pub stage: String,
    pub dry_run: bool,
    pub max_attempts: usize,
    pub qbank_url: String,
    pub textts_url: String,
    pub aivis_url: String,
    pub hub_url: String,
}

impl QbankLessonConfig {
    /// Tạo cấu hình QBank với các URL dịch vụ lấy từ biến môi trường.
    pub fn from_env(
        out_dir: PathBuf,
        repo_dir: PathBuf,
        node_bin: String,
        name: String,
        title: String,
        hub_url: String,
    ) -> Self {
        Self {
            out_dir,
            repo_dir,
            node_bin,
            name,
            title,
            level: "N5".to_string(),
            question_ids: Vec::new(),
            chapter_id: None,
            limit: 0,
            stage: "all".to_string(),
            dry_run: false,
            max_attempts: 2,
            qbank_url: env_url("QBANK_URL", "http://127.0.0.1:8765"),
            textts_url: env_url("TEXTTS_URL", "http://127.0.0.1:8000"),
            aivis_url: env_url("AIVIS_URL", "http://127.0.0.1:10101"),
            hub_url,
        }
    }
}

#[derive(Debug, Error)]
pub enum QbankError {
    #[error("cần truyền --question <id> hoặc --chapter <id>")]
    MissingSelector,

    #[error("không tìm thấy câu hỏi nghe nào từ QBank")]
    NoQuestions,

    #[error("câu hỏi {0} không có transcript (không phải câu nghe?)")]
    MissingTranscript(u64),

    #[error("lỗi HTTP QBank ({url}): {reason}")]
    Http { url: String, reason: String },

    #[error("lỗi file {path}: {reason}")]
    Io { path: PathBuf, reason: String },

    #[error("lỗi JSON {context}: {reason}")]
    Json { context: String, reason: String },

    #[error("lỗi marker QBank: {0}")]
    Marker(String),

    #[error("lỗi bước TTS: {0}")]
    Tts(#[from] TtsStageError),

    #[error("lỗi bước scenes: {0}")]
    Scenes(#[from] ScenesStageError),

    #[error("lỗi chạy {program}: {reason}")]
    Subprocess { program: String, reason: String },

    #[error("lỗi cơ sở dữ liệu: {0}")]
    Db(#[from] izumi_db::DbError),
}

fn io_err(path: &Path, source: std::io::Error) -> QbankError {
    QbankError::Io {
        path: path.to_path_buf(),
        reason: source.to_string(),
    }
}

fn read_json_value(path: &Path, context: &str) -> Result<Value, QbankError> {
    let raw = fs::read_to_string(path).map_err(|e| io_err(path, e))?;
    let clean = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
    serde_json::from_str::<Value>(clean).map_err(|e| QbankError::Json {
        context: context.to_string(),
        reason: e.to_string(),
    })
}

fn write_json_atomic(path: &Path, val: &Value, context: &str) -> Result<(), QbankError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| io_err(parent, e))?;
    }
    let mut text = serde_json::to_string_pretty(val).map_err(|e| QbankError::Json {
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

/// Client HTTP kết nối tới dịch vụ QBank.
#[derive(Debug, Clone)]
pub struct QbankClient {
    base_url: String,
    http: reqwest::Client,
}

impl QbankClient {
    pub fn new(base_url: &str) -> Self {
        Self {
            base_url: base_url.trim_end_matches('/').to_string(),
            http: reqwest::Client::new(),
        }
    }

    pub fn from_env() -> Self {
        Self::new(&env_url("QBANK_URL", "http://127.0.0.1:8765"))
    }

    async fn get_json(&self, path: &str) -> Result<Value, QbankError> {
        let url = format!("{}{}", self.base_url, path);
        let resp = self
            .http
            .get(&url)
            .timeout(Duration::from_secs(DEFAULT_QBANK_TIMEOUT_SECS))
            .send()
            .await
            .map_err(|e| QbankError::Http {
                // CLONE_REASON: QbankError::Http sở hữu URL lỗi
                url: url.clone(),
                reason: e.to_string(),
            })?;
        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(QbankError::Http {
                url,
                reason: format!("HTTP {status}: {body}"),
            });
        }
        resp.json::<Value>().await.map_err(|e| QbankError::Http {
            url,
            reason: e.to_string(),
        })
    }

    /// Lấy chi tiết một câu hỏi QBank theo ID.
    pub async fn fetch_question(&self, question_id: u64) -> Result<Value, QbankError> {
        self.get_json(&format!("/api/questions/{question_id}"))
            .await
    }

    /// Lấy danh sách câu hỏi nghe theo `chapter_id`, giới hạn bởi `limit` (0 = không giới hạn).
    pub async fn fetch_chapter_questions(
        &self,
        chapter_id: u64,
        limit: usize,
    ) -> Result<Vec<Value>, QbankError> {
        let payload = self.get_json("/api/questions?limit=5000").await?;
        let items = match payload {
            Value::Array(arr) => arr,
            Value::Object(mut obj) => match obj.remove("items") {
                Some(Value::Array(arr)) => arr,
                Some(_) | None => {
                    return Err(QbankError::Json {
                        context: "GET /api/questions".to_string(),
                        reason: "object thiếu mảng `items` hợp lệ".to_string(),
                    });
                }
            },
            _ => {
                return Err(QbankError::Json {
                    context: "GET /api/questions".to_string(),
                    reason: "phản hồi không phải mảng hoặc object".to_string(),
                });
            }
        };
        let mut found: Vec<Value> = items
            .into_iter()
            .filter(|q| {
                let ch_ok = q.get("chapter_id").and_then(Value::as_u64) == Some(chapter_id);
                let has_tr = q
                    .get("transcript")
                    .and_then(Value::as_str)
                    .is_some_and(|s| !s.trim().is_empty());
                ch_ok && has_tr
            })
            .collect();
        if limit > 0 {
            found.truncate(limit);
        }
        Ok(found)
    }
}

fn extract_translations(question: &Value, speech_count: usize) -> Option<Vec<String>> {
    let raw_tr = question.get("translation").and_then(Value::as_str)?;
    let lines: Vec<String> = raw_tr
        .lines()
        .filter(|l| {
            let trimmed = l.trim();
            !trimmed.is_empty() && !trimmed.starts_with("[pause")
        })
        .map(|l| {
            let no_role = LEADING_ROLE_RE.replace(l, "");
            SPEAKER_LABEL_RE.replace(&no_role, "").trim().to_string()
        })
        .collect();
    if lines.is_empty() {
        return None;
    }
    if lines.len() != speech_count {
        let qid = question.get("id").and_then(Value::as_u64).unwrap_or(0);
        tracing::warn!(
            question_id = qid,
            translation_lines = lines.len(),
            spoken_lines = speech_count,
            "số dòng dịch lệch số dòng thoại; bỏ qua phần dịch"
        );
        return None;
    }
    Some(lines)
}

/// Dựng kịch bản textts, kịch bản giữ dịch và vị trí dòng bắt đầu từng câu hỏi QBank.
pub fn build_qbank_script(questions: &[Value]) -> Result<ParsedQbankScript, QbankError> {
    if questions.is_empty() {
        return Err(QbankError::NoQuestions);
    }
    let mut plain = Vec::new();
    let mut translated = Vec::new();
    let mut starts = Vec::with_capacity(questions.len());
    let mut speech = 0usize;

    for (pos, question) in questions.iter().enumerate() {
        let qid = question.get("id").and_then(Value::as_u64).unwrap_or(0);
        let transcript = question
            .get("transcript")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or(QbankError::MissingTranscript(qid))?;
        if pos > 0 {
            let pause = format!("[pause={PAUSE_BETWEEN_QUESTIONS_MS}]");
            // CLONE_REASON: cả plain và translated cùng lưu dòng pause phân tách câu
            plain.push(pause.clone());
            translated.push(pause);
        }
        starts.push(speech);
        let ruby_tr = to_textts_ruby(transcript);
        let lines: Vec<&str> = ruby_tr
            .lines()
            .map(str::trim_end)
            .filter(|l| !l.trim().is_empty())
            .collect();
        let spoken_count = lines.iter().filter(|l| is_speech(l)).count();
        if spoken_count == 0 {
            return Err(QbankError::MissingTranscript(qid));
        }
        let tr = extract_translations(question, spoken_count);
        let mut idx = 0usize;
        for line in lines {
            plain.push(line.to_string());
            if is_speech(line) {
                if let Some(tr_lines) = &tr {
                    translated.push(format!("{line} // {}", tr_lines[idx]));
                } else {
                    translated.push(line.to_string());
                }
                idx += 1;
                speech += 1;
            } else {
                translated.push(line.to_string());
            }
        }
    }

    let mut plain_out = plain.join("\n");
    plain_out.push('\n');
    let mut tr_out = translated.join("\n");
    tr_out.push('\n');
    Ok(ParsedQbankScript {
        plain: plain_out,
        translated: tr_out,
        starts,
    })
}

/// Gắn marker `question` (`ref: "qbank:{id}"`) vào `<name>.project.json` và sắp theo thời gian.
pub fn add_question_markers(
    project_path: &Path,
    questions: &[Value],
    starts: &[usize],
) -> Result<usize, QbankError> {
    if questions.is_empty() {
        return Ok(0);
    }
    if questions.len() != starts.len() {
        return Err(QbankError::Marker(format!(
            "lệch số câu hỏi ({}) và starts ({})",
            questions.len(),
            starts.len()
        )));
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

    for (question, &first_line) in questions.iter().zip(starts.iter()) {
        let qid = question
            .get("id")
            .and_then(Value::as_u64)
            .ok_or_else(|| QbankError::Marker("thiếu `id` câu hỏi QBank".to_string()))?;
        if first_line >= cues.len() {
            return Err(QbankError::Marker(format!(
                "câu hỏi {qid} bắt đầu ở dòng {first_line}, nhưng project chỉ có {} subtitles",
                cues.len()
            )));
        }
        let start = cues[first_line]
            .get("start")
            .and_then(Value::as_f64)
            .ok_or_else(|| {
                QbankError::Marker(format!("subtitle[{first_line}] thiếu trường `start`"))
            })?;
        let label = question
            .get("code")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .map(ToString::to_string)
            .unwrap_or_else(|| format!("Q{qid}"));
        let time = (start * 1000.0).round() / 1000.0;
        markers.push(json!({
            "time": time,
            "kind": "question",
            "label": label,
            "ref": format!("qbank:{qid}"),
        }));
    }

    markers.sort_by(|a, b| {
        let ta = a.get("time").and_then(Value::as_f64).unwrap_or(0.0);
        let tb = b.get("time").and_then(Value::as_f64).unwrap_or(0.0);
        ta.total_cmp(&tb)
    });

    let obj = project.as_object_mut().ok_or_else(|| QbankError::Json {
        context: "project.json".to_string(),
        reason: "gốc JSON không phải object".to_string(),
    })?;
    obj.insert("markers".to_string(), Value::Array(markers));
    write_json_atomic(project_path, &project, "project.json")?;
    Ok(questions.len())
}

/// Ghi `<name>.qbank.json` cho QBank MCP tools (`attach_audio` hoặc `none`).
pub fn write_qbank_manifest(
    out_dir: &Path,
    name: &str,
    questions: &[Value],
    audio: &Path,
    qc: &Value,
) -> Result<PathBuf, QbankError> {
    let voice_ok = qc
        .get("voice")
        .and_then(|v| v.get("ok").or_else(|| v.get("skipped")))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let engine_ok = qc
        .get("engine")
        .and_then(|e| e.get("ok"))
        .and_then(Value::as_bool)
        != Some(false);
    let qc_passed = voice_ok && engine_ok;

    let mut q_summary = Vec::with_capacity(questions.len());
    for q in questions {
        let qid = q
            .get("id")
            .filter(|v| !v.is_null() && v.as_str().is_none_or(|s| !s.trim().is_empty()))
            .ok_or_else(|| QbankError::Marker("thiếu `id` câu hỏi QBank".to_string()))?;
        q_summary.push(json!({
            // CLONE_REASON: serialize trường id câu hỏi vào qbank.json
            "id": qid.clone(),
            // CLONE_REASON: serialize trường code vào qbank.json
            "code": q.get("code").cloned().unwrap_or(Value::Null),
            // CLONE_REASON: serialize trường status vào qbank.json
            "status": q.get("status").cloned().unwrap_or(Value::Null),
            // CLONE_REASON: serialize trường chapter_id vào qbank.json
            "chapter_id": q.get("chapter_id").cloned().unwrap_or(Value::Null),
        }));
    }

    let audio_str = audio.display().to_string();
    let actions = if questions.len() == 1 && qc_passed {
        vec![json!({
            "tool": "attach_audio",
            // CLONE_REASON: serialize question_id cho MCP attach_audio
            "question_id": q_summary[0]["id"].clone(),
            "file_path": audio_str,
        })]
    } else if questions.len() == 1 {
        vec![json!({
            "tool": "none",
            "reason": "QC did not pass; review qc.json before attaching",
        })]
    } else {
        vec![json!({
            "tool": "none",
            "reason": concat!(
                "several questions share one lesson audio; ",
                "attach it to a passage or the chapter by hand"
            ),
        })]
    };

    let manifest_path = out_dir.join(format!("{name}.qbank.json"));
    let payload = json!({
        "lesson": name,
        "qc_passed": qc_passed,
        "questions": q_summary,
        "audio": audio_str,
        "actions": actions,
    });
    write_json_atomic(&manifest_path, &payload, "qbank.json")?;
    Ok(manifest_path)
}

async fn resolve_questions(cfg: &QbankLessonConfig) -> Result<Vec<Value>, QbankError> {
    if cfg.question_ids.is_empty() && cfg.chapter_id.is_none() {
        return Err(QbankError::MissingSelector);
    }
    let client = QbankClient::new(&cfg.qbank_url);
    let questions = if !cfg.question_ids.is_empty() {
        let mut out = Vec::with_capacity(cfg.question_ids.len());
        for &qid in &cfg.question_ids {
            out.push(client.fetch_question(qid).await?);
        }
        out
    } else if let Some(ch_id) = cfg.chapter_id {
        client.fetch_chapter_questions(ch_id, cfg.limit).await?
    } else {
        Vec::new()
    };
    if questions.is_empty() {
        return Err(QbankError::NoQuestions);
    }
    Ok(questions)
}

async fn run_qbank_tts(cfg: &QbankLessonConfig) -> Result<Value, QbankError> {
    fs::create_dir_all(&cfg.out_dir).map_err(|e| io_err(&cfg.out_dir, e))?;
    let questions = resolve_questions(cfg).await?;
    let parsed = build_qbank_script(&questions)?;

    let plain_path = cfg.out_dir.join(format!("{}.script.txt", cfg.name));
    let translated_path = cfg.out_dir.join(format!("{}.script.vi.txt", cfg.name));
    fs::write(&plain_path, &parsed.plain).map_err(|e| io_err(&plain_path, e))?;
    fs::write(&translated_path, &parsed.translated).map_err(|e| io_err(&translated_path, e))?;

    let unannotated: Vec<String> = unannotated_lines(&parsed.plain)
        .into_iter()
        .take(20)
        .collect();
    if cfg.dry_run {
        let q_ids: Vec<Value> = questions
            .iter()
            .filter_map(|q| q.get("id").cloned())
            .collect();
        return Ok(json!({
            "dry_run": true,
            "questions": q_ids,
            "chapters": [],
            "warnings": [],
            "script": plain_path.display().to_string(),
            "unannotated_lines": unannotated,
            "qc": {},
        }));
    }

    let client = TexttsClient::new(&cfg.textts_url);
    client
        .health()
        .await
        .map_err(|e| TtsStageError::Preflight {
            // CLONE_REASON: TtsStageError::Preflight sở hữu URL lỗi
            url: cfg.textts_url.clone(),
            reason: e.to_string(),
        })?;

    let root = cfg
        .repo_dir
        .parent()
        .and_then(Path::parent)
        .unwrap_or(&cfg.repo_dir);
    let db = IzumiDb::open(&project_db_path(root))?;
    let mut stage_cfg = TtsStageConfig::from_env(
        // CLONE_REASON: TtsStageConfig sở hữu out_dir
        cfg.out_dir.clone(),
        // CLONE_REASON: TtsStageConfig sở hữu repo_dir
        cfg.repo_dir.clone(),
        // CLONE_REASON: TtsStageConfig sở hữu các trường chuỗi cấu hình
        cfg.node_bin.clone(),
        // CLONE_REASON: TtsStageConfig sở hữu tên bài
        cfg.name.clone(),
        // CLONE_REASON: TtsStageConfig sở hữu tiêu đề bài
        cfg.title.clone(),
        // CLONE_REASON: TtsStageConfig sở hữu cấp độ
        cfg.level.clone(),
        // CLONE_REASON: TtsStageConfig sở hữu hub_url
        cfg.hub_url.clone(),
    );
    // CLONE_REASON: dùng lại cấu hình URL từ QbankLessonConfig
    stage_cfg.textts_url = cfg.textts_url.clone();
    // CLONE_REASON: dùng lại cấu hình URL từ QbankLessonConfig
    stage_cfg.aivis_url = cfg.aivis_url.clone();

    let tts_cfg = TtsConfig {
        // CLONE_REASON: TtsConfig sở hữu URL và tên bài
        textts_url: cfg.textts_url.clone(),
        // CLONE_REASON: TtsConfig sở hữu hub_url
        hub_url: cfg.hub_url.clone(),
        out_dir: cfg.out_dir.join("textts"),
        // CLONE_REASON: TtsConfig sở hữu tên bài
        name: cfg.name.clone(),
    };

    let (outcome, voice_qc) =
        voice_with_qc(&client, &stage_cfg, &tts_cfg, &db, &parsed.plain, None).await?;
    let (manifest_path, aq_path) = build_timelock_outputs(
        &client,
        &stage_cfg,
        &translated_path,
        &outcome.timeline,
        None,
    )
    .await;

    let duration_s = outcome
        .response
        .get("duration_s")
        // CLONE_REASON: giữ nguyên kiểu JSON của duration_s từ textts
        .cloned()
        .unwrap_or(Value::Null);
    let title_str = if cfg.title.is_empty() {
        cfg.name.as_str()
    } else {
        cfg.title.as_str()
    };
    let state = json!({
        "dry_run": false,
        "name": cfg.name,
        "title": title_str,
        "questions": questions,
        "starts": parsed.starts,
        "chapters": [],
        "translated": translated_path.display().to_string(),
        "audio": outcome.audio.display().to_string(),
        "srt": outcome.srt.display().to_string(),
        "timeline": outcome.timeline.display().to_string(),
        "audio_manifest": manifest_path.as_ref().map(|p| p.display().to_string()),
        "audio_queries": aq_path.as_ref().map(|p| p.display().to_string()),
        "duration_s": duration_s,
        "warnings": [],
        "qc": {
            "unannotated_lines": unannotated,
            "voice": voice_qc,
        },
    });
    let state_path = cfg.out_dir.join(format!("{}.tts.json", cfg.name));
    write_json_atomic(&state_path, &state, "tts.json")?;
    Ok(state)
}

async fn run_qbank_render(
    cfg: &QbankLessonConfig,
    state: &Value,
    attempt: usize,
) -> Result<Value, QbankError> {
    let project_str = state
        .get("project")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| QbankError::Json {
            context: "tts.json".to_string(),
            reason: "thiếu trường `project` (cần chạy bước scenes trước)".to_string(),
        })?;
    let audio_str = state
        .get("audio")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| QbankError::Json {
            context: "tts.json".to_string(),
            reason: "thiếu trường `audio`".to_string(),
        })?;
    let project_path = Path::new(project_str);
    let audio_path = Path::new(audio_str);
    let video_path = cfg.out_dir.join(format!("{}.mp4", cfg.name));

    let opencut = find_opencut(&cfg.repo_dir)?;
    let prog = opencut.display().to_string();
    let mut args = vec![
        "render".to_string(),
        project_path.display().to_string(),
        "-o".to_string(),
        video_path.display().to_string(),
    ];
    let has_visuals = cfg
        .out_dir
        .join(format!("{}.visuals.json", cfg.name))
        .is_file();
    if !has_visuals {
        args.push("--burn-subtitles".to_string());
    }
    let mut cmd = Command::new(&prog);
    cmd.args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let output = tokio::time::timeout(
        Duration::from_millis(DEFAULT_RENDER_TIMEOUT_MS),
        cmd.output(),
    )
    .await
    .map_err(|_| QbankError::Subprocess {
        // CLONE_REASON: QbankError::Subprocess sở hữu tên chương trình
        program: prog.clone(),
        reason: "quá hạn render".to_string(),
    })?
    .map_err(|e| QbankError::Subprocess {
        // CLONE_REASON: QbankError::Subprocess sở hữu tên chương trình
        program: prog.clone(),
        reason: e.to_string(),
    })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(QbankError::Subprocess {
            program: prog,
            reason: stderr,
        });
    }

    // CLONE_REASON: giữ lại bản sao qc để bổ sung build_attempts rồi ghi qc.json
    let mut qc = state.get("qc").cloned().unwrap_or_else(|| json!({}));
    if let Some(qc_obj) = qc.as_object_mut() {
        qc_obj.insert("build_attempts".to_string(), json!(attempt));
    }
    let questions = state
        .get("questions")
        .and_then(Value::as_array)
        // CLONE_REASON: truyền danh sách câu hỏi sang write_qbank_manifest
        .cloned()
        .unwrap_or_default();
    let qbank_path = if questions.is_empty() {
        None
    } else {
        Some(write_qbank_manifest(
            &cfg.out_dir,
            &cfg.name,
            &questions,
            audio_path,
            &qc,
        )?)
    };
    let qc_path = cfg.out_dir.join(format!("{}.qc.json", cfg.name));
    write_json_atomic(&qc_path, &qc, "qc.json")?;
    let q_ids: Vec<Value> = questions
        .iter()
        .filter_map(|q| q.get("id").cloned())
        .collect();
    Ok(json!({
        "project": project_str,
        "video": video_path.display().to_string(),
        "questions": q_ids,
        "markers": state.get("markers").cloned().unwrap_or(json!(0)),
        "duration_s": state.get("duration_s").cloned().unwrap_or(Value::Null),
        "qc": qc,
        "qbank": qbank_path.map(|p| p.display().to_string()),
    }))
}

/// Chạy trọn gói bài QBank theo `--stage tts|scenes|render|all` (hỗ trợ retry Engine QC).
pub async fn run_qbank_lesson(cfg: &QbankLessonConfig) -> Result<Value, QbankError> {
    let attempts = cfg.max_attempts.max(1);
    let stage = cfg.stage.as_str();
    if !matches!(stage, "all" | "tts" | "scenes" | "render") {
        return Err(QbankError::Json {
            context: "stage".to_string(),
            reason: format!("stage không hợp lệ: {stage}"),
        });
    }
    if cfg.dry_run && !matches!(stage, "all" | "tts") {
        return Ok(json!({
            "dry_run": true,
            "stage": stage,
        }));
    }
    let state_path = cfg.out_dir.join(format!("{}.tts.json", cfg.name));

    for attempt in 1..=attempts {
        let mut state = if matches!(stage, "all" | "tts") {
            let st = run_qbank_tts(cfg).await?;
            if st.get("dry_run").and_then(Value::as_bool) == Some(true) {
                return Ok(st);
            }
            if stage == "tts" {
                return Ok(st);
            }
            st
        } else {
            if !state_path.is_file() {
                return Err(QbankError::Scenes(ScenesStageError::MissingState(
                    state_path,
                )));
            }
            read_json_value(&state_path, "tts.json")?
        };

        if matches!(stage, "all" | "scenes") {
            let mut sc_cfg = ScenesStageConfig::from_env(
                // CLONE_REASON: ScenesStageConfig sở hữu out_dir
                cfg.out_dir.clone(),
                // CLONE_REASON: ScenesStageConfig sở hữu repo_dir
                cfg.repo_dir.clone(),
                // CLONE_REASON: ScenesStageConfig sở hữu node_bin và name
                cfg.node_bin.clone(),
                // CLONE_REASON: ScenesStageConfig sở hữu name
                cfg.name.clone(),
                None,
                None,
            );
            // CLONE_REASON: đồng bộ URL dịch vụ từ QbankLessonConfig
            sc_cfg.textts_url = cfg.textts_url.clone();
            // CLONE_REASON: đồng bộ URL dịch vụ từ QbankLessonConfig
            sc_cfg.aivis_url = cfg.aivis_url.clone();
            let outcome = run_scenes_stage(&sc_cfg).await?;
            state = read_json_value(&outcome.state_path, "tts.json")?;
            if stage == "scenes" {
                return Ok(json!({
                    "stage": "scenes",
                    "project": outcome.project_path.display().to_string(),
                    "qc": state.get("qc").cloned().unwrap_or(json!({})),
                    "retry": outcome.retry,
                }));
            }
            if outcome.retry && attempt < attempts {
                tracing::info!(attempt, "engine QC đã dạy reading mới; dựng lại QBank TTS");
                continue;
            }
        }

        return run_qbank_render(cfg, &state, attempt).await;
    }

    unreachable!("vòng lặp attempts >= 1 luôn return ở nhánh cuối")
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{routing::get, Json, Router};

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("izumi_qbank_{tag}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn build_qbank_script_aligns_translations_and_inserts_pauses() {
        let questions = vec![
            json!({
                "id": 101,
                "transcript": "1 今日{きょう}は雨{あめ}です。\n[pause=500]\n2 傘{かさ}を持{も}ちましょう。",
                "translation": "Nam: Hôm nay trời mưa.\nNữ 2: Hãy mang ô nhé."
            }),
            json!({
                "id": 102,
                "transcript": "1 駅{えき}はどこですか。",
                "translation": "Dòng 1\nDòng thừa"
            }),
        ];
        let parsed = build_qbank_script(&questions).expect("build script");
        assert_eq!(parsed.starts, vec![0, 2]);
        assert!(parsed.plain.contains("[pause=1500]"));
        assert!(parsed
            .translated
            .contains("1 今日{きょう}は雨{あめ}です。 // Hôm nay trời mưa."));
        assert!(parsed
            .translated
            .contains("2 傘{かさ}を持{も}ちましょう。 // Hãy mang ô nhé."));
        assert!(!parsed.translated.contains("Dòng thừa"));
    }

    #[test]
    fn add_question_markers_appends_and_sorts() {
        let dir = temp_dir("markers");
        let proj = dir.join("q.project.json");
        write_json_atomic(
            &proj,
            &json!({
                "subtitles": [
                    {"start": 1.5, "text": "a"},
                    {"start": 10.2567, "text": "b"}
                ],
                "markers": [{"time": 5.0, "kind": "note", "label": "mid"}]
            }),
            "project.json",
        )
        .expect("write project");

        let questions = vec![json!({"id": 7323, "code": "N2-01"}), json!({"id": 7514})];
        let count = add_question_markers(&proj, &questions, &[0, 1]).expect("add markers");
        assert_eq!(count, 2);

        let updated = read_json_value(&proj, "project.json").expect("read");
        let markers = updated["markers"].as_array().expect("markers");
        assert_eq!(markers.len(), 3);
        assert_eq!(markers[0]["label"], "N2-01");
        assert_eq!(markers[0]["ref"], "qbank:7323");
        assert_eq!(markers[1]["label"], "mid");
        assert_eq!(markers[2]["label"], "Q7514");
        assert_eq!(markers[2]["time"], 10.257);

        let oob = add_question_markers(&proj, &[json!({"id": 1})], &[99]);
        assert!(matches!(oob, Err(QbankError::Marker(_))));
        let mismatch = add_question_markers(&proj, &[json!({"id": 1})], &[]);
        assert!(matches!(mismatch, Err(QbankError::Marker(_))));
        assert_eq!(add_question_markers(&proj, &[], &[]).expect("empty"), 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn build_qbank_script_rejects_empty_and_pause_only() {
        assert!(matches!(
            build_qbank_script(&[]),
            Err(QbankError::NoQuestions)
        ));
        let pause_only = vec![json!({"id": 55, "transcript": "[pause=500]
"})];
        assert!(matches!(
            build_qbank_script(&pause_only),
            Err(QbankError::MissingTranscript(55))
        ));
    }

    #[test]
    fn write_qbank_manifest_single_and_multi_question() {
        let dir = temp_dir("manifest");
        let audio = dir.join("q.mp3");
        let single_ok = write_qbank_manifest(
            &dir,
            "q1",
            &[json!({"id": 7323, "code": "Q1", "status": "draft", "chapter_id": 10})],
            &audio,
            &json!({"voice": {"ok": true}, "engine": {"ok": true}}),
        )
        .expect("single ok");
        let v1 = read_json_value(&single_ok, "qbank.json").expect("read");
        assert_eq!(v1["qc_passed"], json!(true));
        assert_eq!(v1["actions"][0]["tool"], json!("attach_audio"));

        let multi = write_qbank_manifest(
            &dir,
            "q2",
            &[json!({"id": 1}), json!({"id": 2})],
            &audio,
            &json!({"voice": {"ok": true}, "engine": {"ok": true}}),
        )
        .expect("multi");
        let v2 = read_json_value(&multi, "qbank.json").expect("read");
        assert_eq!(v2["actions"][0]["tool"], json!("none"));

        let single_fail = write_qbank_manifest(
            &dir,
            "q3",
            &[json!({"id": 88})],
            &audio,
            &json!({"voice": {"ok": false}, "engine": {"ok": true}}),
        )
        .expect("single fail");
        let v3 = read_json_value(&single_fail, "qbank.json").expect("read");
        assert_eq!(v3["qc_passed"], json!(false));
        assert_eq!(v3["actions"][0]["tool"], json!("none"));

        let skipped = write_qbank_manifest(
            &dir,
            "q4",
            &[json!({"id": 89})],
            &audio,
            &json!({"voice": {"skipped": true}, "engine": {"ok": true}}),
        )
        .expect("skipped");
        let v4 = read_json_value(&skipped, "qbank.json").expect("read");
        assert_eq!(v4["qc_passed"], json!(true));
        assert_eq!(v4["actions"][0]["tool"], json!("attach_audio"));

        let no_id = write_qbank_manifest(
            &dir,
            "q5",
            &[json!({"code": "X"})],
            &audio,
            &json!({"voice": {"ok": true}, "engine": {"ok": true}}),
        );
        assert!(matches!(no_id, Err(QbankError::Marker(_))));
        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn qbank_client_fetches_question_and_chapter_with_limit() {
        let app = Router::new()
            .route(
                "/api/questions/7323",
                get(|| async { Json(json!({"id": 7323, "transcript": "1 テスト"})) }),
            )
            .route(
                "/api/questions",
                get(|| async {
                    Json(json!({
                        "items": [
                            {"id": 1, "chapter_id": 193, "transcript": "1 A"},
                            {"id": 2, "chapter_id": 193, "transcript": ""},
                            {"id": 3, "chapter_id": 193, "transcript": "1 B"},
                            {"id": 4, "chapter_id": 999, "transcript": "1 C"}
                        ]
                    }))
                }),
            );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let addr = listener.local_addr().expect("addr");
        let handle = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let client = QbankClient::new(&format!("http://{addr}"));
        let q = client.fetch_question(7323).await.expect("fetch question");
        assert_eq!(q["id"], json!(7323));

        let ch = client
            .fetch_chapter_questions(193, 1)
            .await
            .expect("fetch chapter");
        assert_eq!(ch.len(), 1);
        assert_eq!(ch[0]["id"], json!(1));
        handle.abort();
    }
}
