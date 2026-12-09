//! Cắt YouTube Short (`pick_short` + `lesson.ts short`) và ghi trạng thái `opencut.db`
//! cho đuôi render native (Chặng 8 · PR #137), thay fallback `--short` / `--factory-db`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use izumi_db::factory::{
    record_factory_render, FactoryRenderCacheSummary, FactoryRenderSceneRow, FactoryRenderTrack,
};
use serde::Serialize;
use serde_json::{json, Value};
use thiserror::Error;
use tokio::process::Command;

/// Ngưỡng thời lượng tối đa của một Short tự động (chừa chỗ cho outro để dưới 60 giây).
pub const SHORT_MAX_SECONDS: f64 = 55.0;
const SHORT_TIMEOUT_MS: u64 = 300_000;

/// Lỗi khi chọn hoặc dựng clip Short.
#[derive(Debug, Error)]
pub enum ShortError {
    #[error("lỗi I/O tại {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("lỗi đọc JSON {context}: {reason}")]
    Json { context: String, reason: String },
    #[error("không có điểm ngữ pháp phù hợp dưới {max_seconds:.0}s: {reason}")]
    NoCandidate { max_seconds: f64, reason: String },
    #[error("chạy lệnh {program} thất bại: {reason}")]
    Subprocess { program: String, reason: String },
}

/// Ứng viên Short được chọn từ `<name>.visuals.json` và `<name>.project.json`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ShortChoice {
    pub grammar_cue: usize,
    pub practice_cue: Option<usize>,
    pub duration_s: f64,
    pub score: usize,
    pub reasons: Vec<String>,
}

fn io_err(path: &Path, source: std::io::Error) -> ShortError {
    ShortError::Io {
        path: path.to_path_buf(),
        source,
    }
}

fn read_json_value(path: &Path, context: &str) -> Result<Value, ShortError> {
    let raw = fs::read_to_string(path).map_err(|e| io_err(path, e))?;
    serde_json::from_str(&raw).map_err(|e| ShortError::Json {
        context: context.to_string(),
        reason: e.to_string(),
    })
}

fn scene_last_cue(scenes: &[&Value], index: usize, cue_count: usize) -> usize {
    let scene = scenes[index];
    if let Some(until) = scene.get("until_cue").and_then(Value::as_u64) {
        let u = usize::try_from(until).unwrap_or(usize::MAX);
        return u.min(cue_count.saturating_sub(1));
    }
    let nxt = if index + 1 < scenes.len() {
        scenes[index + 1]
            .get("cue")
            .and_then(Value::as_u64)
            .and_then(|v| usize::try_from(v).ok())
            .unwrap_or(cue_count)
    } else {
        cue_count
    };
    nxt.saturating_sub(1).min(cue_count.saturating_sub(1))
}

fn cue_span_seconds(
    cues: &[Value],
    scenes: &[&Value],
    start_cue: usize,
    end_scene_index: usize,
) -> Option<(f64, f64)> {
    let last_cue = scene_last_cue(scenes, end_scene_index, cues.len());
    let start = cues.get(start_cue)?.get("start").and_then(Value::as_f64)?;
    let end = cues.get(last_cue)?.get("end").and_then(Value::as_f64)? + 0.8;
    Some((start, end))
}

/// Chọn điểm ngữ pháp tốt nhất (`grammar` + `examples` + `practice` nếu vừa) dưới `max_seconds`.
pub fn pick_short(
    visuals_path: &Path,
    project_path: &Path,
    max_seconds: f64,
) -> Result<ShortChoice, ShortError> {
    let visuals = read_json_value(visuals_path, "visuals.json")?;
    let project = read_json_value(project_path, "project.json")?;
    let cues = project
        .get("subtitles")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let raw_scenes = visuals
        .get("scenes")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);

    let mut scenes: Vec<&Value> = raw_scenes.iter().collect();
    scenes.sort_by_key(|sc| sc.get("cue").and_then(Value::as_u64).unwrap_or(0));

    let mut candidates: Vec<ShortChoice> = Vec::new();
    for (gi, grammar) in scenes.iter().enumerate() {
        if grammar.get("template").and_then(Value::as_str) != Some("grammar") {
            continue;
        }
        let Some(examples) = scenes.get(gi + 1).copied() else {
            continue;
        };
        if examples.get("template").and_then(Value::as_str) != Some("examples") {
            continue;
        }
        let Some(grammar_cue) = grammar
            .get("cue")
            .and_then(Value::as_u64)
            .and_then(|v| usize::try_from(v).ok())
        else {
            continue;
        };

        let mut practice = scenes
            .get(gi + 2)
            .copied()
            .filter(|sc| sc.get("template").and_then(Value::as_str) == Some("practice"));

        let end_idx = if practice.is_some() { gi + 2 } else { gi + 1 };
        let Some((mut start, mut end)) = cue_span_seconds(cues, &scenes, grammar_cue, end_idx)
        else {
            continue;
        };

        if practice.is_some() && end - start >= max_seconds {
            practice = None;
            let Some((s2, e2)) = cue_span_seconds(cues, &scenes, grammar_cue, gi + 1) else {
                continue;
            };
            start = s2;
            end = e2;
        }
        if end - start >= max_seconds || end <= start {
            continue;
        }

        let items = examples
            .get("items")
            .and_then(Value::as_array)
            .map_or(0, Vec::len);
        let parts = grammar
            .get("parts")
            .and_then(Value::as_array)
            .map_or(0, Vec::len);
        let practice_cue = practice
            .and_then(|p| p.get("cue"))
            .and_then(Value::as_u64)
            .and_then(|v| usize::try_from(v).ok());
        let score = 2 * items.min(4) + parts + if practice_cue.is_some() { 4 } else { 0 };
        let mut reasons = vec![
            format!("{items} example(s)"),
            format!("{parts} pattern part(s)"),
        ];
        if let Some(pc) = practice_cue {
            reasons.push(format!("practice question at cue {pc}"));
        }
        let duration_s = ((end - start) * 100.0).round() / 100.0;
        candidates.push(ShortChoice {
            grammar_cue,
            practice_cue,
            duration_s,
            score,
            reasons,
        });
    }

    candidates
        .into_iter()
        .max_by(|a, b| {
            a.score
                .cmp(&b.score)
                .then_with(|| b.grammar_cue.cmp(&a.grammar_cue))
        })
        .ok_or_else(|| ShortError::NoCandidate {
            max_seconds,
            reason: "hãy tự cắt Short bằng `lesson.ts short --grammar <cue>`".to_string(),
        })
}

fn resolve_abs(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn default_short_target(project_path: &Path, grammar_cue: usize) -> PathBuf {
    let fname = project_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("lesson");
    let stem = fname
        .strip_suffix(".project.json")
        .or_else(|| fname.strip_suffix(".json"))
        .unwrap_or(fname);
    let out_name = format!("{stem}.short-{grammar_cue}.mp4");
    project_path
        .parent()
        .map_or_else(|| PathBuf::from(&out_name), |p| p.join(&out_name))
}

/// Chọn điểm ngữ pháp và dựng clip dọc 1080x1920 qua `node scripts/lesson.ts short`.
pub async fn make_short(
    repo_dir: &Path,
    visuals_path: &Path,
    project_path: &Path,
    out: Option<&Path>,
) -> Result<Value, ShortError> {
    let choice = pick_short(visuals_path, project_path, SHORT_MAX_SECONDS)?;
    let target = out
        .map(Path::to_path_buf)
        .unwrap_or_else(|| default_short_target(project_path, choice.grammar_cue));
    let direct_intro = repo_dir.join("apps").join("intro");
    let nested_intro = repo_dir
        .join("apps")
        .join("opencut")
        .join("apps")
        .join("intro");
    let intro_app = if direct_intro.join("scripts").join("lesson.ts").is_file() {
        direct_intro
    } else if nested_intro.join("scripts").join("lesson.ts").is_file() {
        nested_intro
    } else {
        return Err(ShortError::Io {
            path: direct_intro.join("scripts").join("lesson.ts"),
            source: std::io::Error::new(std::io::ErrorKind::NotFound, "không thấy lesson.ts"),
        });
    };

    let node_bin = std::env::var("IZUMI_NODE_BIN")
        .or_else(|_| std::env::var("OPENCUT_NODE"))
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "node".to_string());
    let abs_visuals = resolve_abs(visuals_path);
    let abs_project = resolve_abs(project_path);
    let rooted_target = if target.is_relative() {
        std::env::current_dir()
            .map(|cwd| cwd.join(&target))
            // CLONE_REASON: giữ target nếu không lấy được current_dir
            .unwrap_or_else(|_| target.clone())
    } else {
        // CLONE_REASON: giữ nguyên đường dẫn tuyệt đối của target
        target.clone()
    };
    let abs_target = rooted_target
        .parent()
        .and_then(|p| fs::canonicalize(p).ok())
        .and_then(|dir| rooted_target.file_name().map(|f| dir.join(f)))
        .unwrap_or(rooted_target);

    let args = vec![
        "scripts/lesson.ts".to_string(),
        "short".to_string(),
        abs_visuals.display().to_string(),
        abs_project.display().to_string(),
        "--grammar".to_string(),
        choice.grammar_cue.to_string(),
        "-o".to_string(),
        abs_target.display().to_string(),
    ];

    let mut cmd = Command::new(&node_bin);
    cmd.args(&args)
        .current_dir(&intro_app)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let timeout_ms = std::env::var("IZUMI_SHORT_TIMEOUT_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|ms| *ms > 0)
        .unwrap_or(SHORT_TIMEOUT_MS);
    let output = tokio::time::timeout(Duration::from_millis(timeout_ms), cmd.output())
        .await
        .map_err(|_| ShortError::Subprocess {
            // CLONE_REASON: ShortError::Subprocess sở hữu tên lệnh
            program: node_bin.clone(),
            reason: "quá hạn dựng Short".to_string(),
        })?
        .map_err(|e| ShortError::Subprocess {
            // CLONE_REASON: ShortError::Subprocess sở hữu tên lệnh
            program: node_bin.clone(),
            reason: e.to_string(),
        })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let reason = if !stderr.is_empty() { stderr } else { stdout };
        return Err(ShortError::Subprocess {
            program: node_bin,
            reason,
        });
    }

    let mut val = serde_json::to_value(&choice).map_err(|e| ShortError::Json {
        context: "short_choice".to_string(),
        reason: e.to_string(),
    })?;
    if let Some(obj) = val.as_object_mut() {
        obj.insert("path".to_string(), json!(abs_target.display().to_string()));
    }
    Ok(val)
}

fn parse_render_cache(cache_path: &Path, aspect: &str) -> Option<FactoryRenderCacheSummary> {
    let raw = fs::read_to_string(cache_path).ok()?;
    let val: Value = serde_json::from_str(&raw).ok()?;
    let scenes_arr = val
        .get("scenes")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);

    let json_i64 =
        |v: &Value| -> Option<i64> { v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)) };
    let hits = val.get("hits").and_then(json_i64).unwrap_or(0);
    let misses = val.get("misses").and_then(json_i64).unwrap_or(0);
    let hit_rate = val
        .get("hitRate")
        .or_else(|| val.get("hit_rate"))
        .and_then(Value::as_f64)
        .unwrap_or(0.0);
    let saved_frames = val
        .get("savedFrames")
        .or_else(|| val.get("saved_frames"))
        .and_then(json_i64)
        .unwrap_or(0);
    let summary_val = json!({
        "aspect": aspect,
        "hits": hits,
        "misses": misses,
        "hit_rate": hit_rate,
        "saved_frames": saved_frames,
        "total_scenes": scenes_arr.len(),
    });

    let mut rows = Vec::with_capacity(scenes_arr.len());
    for sc in scenes_arr {
        let scene_index = sc
            .get("sceneIndex")
            .or_else(|| sc.get("scene_index"))
            .and_then(json_i64)
            .unwrap_or(0);
        let scene_hash = sc
            .get("sceneHash")
            .or_else(|| sc.get("scene_hash"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let template = sc
            .get("template")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let cached = sc
            .get("cached")
            .and_then(|v| v.as_bool().or_else(|| json_i64(v).map(|n| n != 0)))
            .unwrap_or(false);
        let render_ms = sc.get("render_ms").and_then(json_i64).unwrap_or(0);
        rows.push(FactoryRenderSceneRow {
            scene_index,
            scene_hash,
            template,
            cached,
            render_ms,
        });
    }
    Some(FactoryRenderCacheSummary {
        summary_json: summary_val.to_string(),
        scenes: rows,
    })
}

/// Ghi chuyển trạng thái `RENDERED` vào `opencut.db` (non-blocking: chỉ log warning nếu lỗi).
pub(crate) fn track_factory_render(
    db_path: PathBuf,
    lesson_id: &str,
    title: &str,
    level: &str,
    out_dir: &Path,
    video_path: &Path,
    qc: &Value,
) {
    let short_path = qc
        .get("short")
        .and_then(|s| s.get("path").or_else(|| s.get("video")))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    let aspect = if short_path.is_some() { "9:16" } else { "16:9" };
    let track = FactoryRenderTrack {
        db_path,
        lesson_id: lesson_id.to_string(),
        title: title.to_string(),
        level: level.to_string(),
        aspect: aspect.to_string(),
        lesson_dir: resolve_abs(out_dir).display().to_string(),
        video_path: resolve_abs(video_path).display().to_string(),
        short_path,
        qc_summary_json: qc.to_string(),
        agent: "izumi_pipeline".to_string(),
    };
    let cache_path = out_dir.join(format!("{lesson_id}.render-cache.json"));
    let cache = parse_render_cache(&cache_path, aspect);
    if let Err(err) = record_factory_render(&track, cache.as_ref()) {
        tracing::warn!(lesson = lesson_id, error = %err, "bỏ qua ghi factory_state");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("izumi_short_{tag}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn pick_short_prefers_practice_and_falls_back_when_over_limit() {
        let dir = temp_dir("pick");
        let visuals = dir.join("l.visuals.json");
        let project = dir.join("l.project.json");
        fs::write(
            &visuals,
            json!({
                "scenes": [
                    {"cue": 0, "template": "grammar", "parts": ["A", "B"]},
                    {"cue": 1, "template": "examples", "items": [1, 2, 3]},
                    {"cue": 2, "template": "practice"},
                    {"cue": 3, "template": "grammar", "parts": ["C"]},
                    {"cue": 4, "template": "examples", "items": [1, 2]},
                    {"cue": 5, "template": "practice"}
                ]
            })
            .to_string(),
        )
        .expect("write visuals");
        fs::write(
            &project,
            json!({
                "subtitles": [
                    {"start": 0.0, "end": 10.0},
                    {"start": 10.0, "end": 40.0},
                    {"start": 40.0, "end": 70.0},
                    {"start": 70.0, "end": 80.0},
                    {"start": 80.0, "end": 95.0},
                    {"start": 95.0, "end": 110.0}
                ]
            })
            .to_string(),
        )
        .expect("write project");

        // Cặp 0..2 dài 70.8s -> rớt practice còn 0..1 (40.8s, score = 2*3 + 2 = 8).
        // Cặp 3..5 dài 40.8s (score = 2*2 + 1 + 4 = 9) -> thắng.
        let choice = pick_short(&visuals, &project, SHORT_MAX_SECONDS).expect("pick");
        assert_eq!(choice.grammar_cue, 3);
        assert_eq!(choice.practice_cue, Some(5));
        assert_eq!(choice.score, 9);

        let over = pick_short(&visuals, &project, 5.0);
        assert!(matches!(over, Err(ShortError::NoCandidate { .. })));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn parse_render_cache_handles_camel_case_float_and_int_bool() {
        let dir = temp_dir("cache_parse");
        let p = dir.join("1-02.render-cache.json");
        fs::write(
            &p,
            json!({
                "hits": 2.0,
                "misses": 1,
                "hitRate": 0.67,
                "savedFrames": 300.0,
                "scenes": [{
                    "sceneIndex": 0.0,
                    "sceneHash": "abc",
                    "template": "grammar",
                    "cached": 1,
                    "render_ms": 42.0
                }]
            })
            .to_string(),
        )
        .expect("write");
        let parsed = parse_render_cache(&p, "16:9").expect("parse");
        assert_eq!(parsed.scenes.len(), 1);
        assert!(parsed.scenes[0].cached);
        assert_eq!(parsed.scenes[0].render_ms, 42);
        assert!(parsed.summary_json.contains(r#""hits":2"#));
        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn make_short_errors_when_lesson_ts_missing() {
        let dir = temp_dir("missing_ts");
        let visuals = dir.join("l.visuals.json");
        let project = dir.join("l.project.json");
        fs::write(
            &visuals,
            json!({
                "scenes": [
                    {"cue": 0, "template": "grammar", "parts": ["A"]},
                    {"cue": 1, "template": "examples", "items": [1]}
                ]
            })
            .to_string(),
        )
        .expect("vis");
        fs::write(
            &project,
            json!({
                "subtitles": [
                    {"start": 0.0, "end": 5.0},
                    {"start": 5.0, "end": 12.0}
                ]
            })
            .to_string(),
        )
        .expect("proj");
        let err = make_short(&dir, &visuals, &project, None).await;
        assert!(matches!(err, Err(ShortError::Io { .. })));
        let _ = fs::remove_dir_all(&dir);
    }
}
