//! Bước `thumbnail` native (Chặng 8 · Bước 3): sinh `<name>.thumb.json` và gọi
//! `node scripts/lesson.ts thumbnail` để dựng `<name>.thumb.png` mà không qua `opencut_ptc.py`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use regex::Regex;
use serde_json::{json, Map, Value};
use thiserror::Error;
use tokio::io::AsyncReadExt;
use tokio::process::Command;

use crate::runner::{kill_process_tree, StepGroupGuard};

const BUSINESS_SERIES: &str = "ビジネス日本語";
const BUSINESS_SERIES_VI: &str = "Tiếng Nhật thương mại";
const TRY_N2_BG_REL: &str = "thumbnails/try-n2/bg.webp";

/// Lỗi khi sinh spec hoặc dựng ảnh thumbnail qua Remotion (`lesson.ts thumbnail`).
#[derive(Debug, Error)]
pub enum ThumbnailError {
    /// Lỗi I/O đọc/ghi file spec hoặc ảnh.
    #[error("thumbnail I/O error: {0}")]
    Io(#[from] std::io::Error),
    /// Lỗi serialize/deserialize JSON.
    #[error("thumbnail JSON error: {0}")]
    Json(#[from] serde_json::Error),
    /// Lỗi regex nội bộ.
    #[error("thumbnail regex error: {0}")]
    Regex(#[from] regex::Error),
    /// Lệnh `node scripts/lesson.ts thumbnail` thất bại hoặc không sinh ra PNG.
    #[error("thumbnail render failed: {0}")]
    Render(String),
}

/// Tham số sinh spec thumbnail tương đương `build_thumbnail_spec` trong `opencut_ptc.py`.
#[derive(Debug, Clone)]
pub struct ThumbnailOptions<'a> {
    /// Mã bài (ví dụ `try-n2-1-8`, `biz-mail-ch4-2`, `minna-19`).
    pub name: &'a str,
    /// Tiêu đề bài giảng (tùy chọn).
    pub title: &'a str,
    /// Đường dẫn `<name>.visuals.json` (tùy chọn).
    pub visuals_path: Option<&'a Path>,
    /// Thư mục bài giảng chứa `storyboard.json` / `thumbnail.json` (tùy chọn).
    pub lesson_dir: Option<&'a Path>,
    /// Thư mục gốc OpenCut (chứa `apps/intro/public/thumbnails/biz/`).
    pub repo_dir: &'a Path,
    /// Dựng thumbnail dọc cho YouTube Shorts.
    pub is_short: bool,
}

fn clean_jp_text(text: &str) -> Result<String, ThumbnailError> {
    let re = Regex::new(r"\{[^}]*\}|\[\[|\]\]")?;
    Ok(re.replace_all(text, "").trim().to_string())
}

fn is_try_n2(name: &str, title: &str) -> bool {
    let n = name.to_ascii_lowercase();
    let t = title.to_ascii_uppercase();
    n.starts_with("try-n2") || t.contains("TRY! N2") || t.contains("TRY N2")
}

fn is_business(name: &str, title: &str) -> bool {
    title.contains(BUSINESS_SERIES)
        || title.contains(BUSINESS_SERIES_VI)
        || name.starts_with("biz-")
}

fn has_jp_kana_or_kanji(s: &str) -> bool {
    s.chars()
        .any(|c| ('\u{3040}'..='\u{30ff}').contains(&c) || ('\u{4e00}'..='\u{9faf}').contains(&c))
}

fn split_jp_title(text: &str, width: usize, max_lines: usize) -> Vec<String> {
    let mut parts: Vec<String> = Vec::new();
    let mut cur = String::new();
    for ch in text.chars() {
        if ch == '（' && !cur.is_empty() {
            parts.push(std::mem::take(&mut cur));
        }
        cur.push(ch);
        if matches!(ch, 'の' | '・' | 'と' | 'を' | '、' | '）') {
            parts.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        parts.push(cur);
    }

    let mut lines: Vec<String> = Vec::new();
    for part in parts {
        let should_append = lines
            .last()
            .is_some_and(|last| last.chars().count() + part.chars().count() <= width);
        if should_append {
            if let Some(last) = lines.last_mut() {
                last.push_str(&part);
            }
        } else {
            lines.push(part);
        }
    }
    if lines.len() > max_lines && max_lines > 0 {
        let tail = lines.split_off(max_lines - 1).concat();
        lines.push(tail);
    }
    lines
}

fn read_thumb_text(lesson_dir: Option<&Path>) -> Map<String, Value> {
    let Some(dir) = lesson_dir else {
        return Map::new();
    };
    let candidates = [
        (dir.join("storyboard.json"), Some("thumbnail")),
        (dir.join("thumbnail.json"), None),
    ];
    for (path, key) in candidates {
        let Ok(raw) = fs::read_to_string(&path) else {
            continue;
        };
        let Ok(data) = serde_json::from_str::<Value>(&raw) else {
            continue;
        };
        let block = match key {
            Some(k) => data.get(k),
            None => Some(&data),
        };
        if let Some(obj) = block.and_then(Value::as_object) {
            let has_jp = obj.get("jp").is_some_and(|v| !v.is_null());
            let has_vi = obj.get("vi").is_some_and(|v| !v.is_null());
            if has_jp || has_vi {
                // CLONE_REASON: trả về bản sở hữu map JSON đã trích từ file cấu hình bài
                return obj.clone();
            }
        }
    }
    Map::new()
}

fn value_to_string_list(val: Option<&Value>) -> Option<Vec<String>> {
    match val? {
        Value::Array(arr) if !arr.is_empty() => Some(
            arr.iter()
                .map(|v| {
                    v.as_str()
                        .map(str::to_string)
                        .unwrap_or_else(|| v.to_string())
                })
                .collect(),
        ),
        Value::String(s) if !s.is_empty() => Some(vec![s.to_string()]),
        _ => None,
    }
}

fn try_n2_spec(
    name: &str,
    title: &str,
    lesson_dir: Option<&Path>,
) -> Result<Map<String, Value>, ThumbnailError> {
    let head = title.split('|').next().unwrap_or("").trim();
    let clean_title = clean_jp_text(head)?;
    let custom = read_thumb_text(lesson_dir);

    let re_ch_jp = Regex::new(r"第\s*(\d+)\s*課")?;
    let re_ch_vi = Regex::new(r"(?i)Bài\s*(\d+)")?;
    let chapter_lbl = re_ch_jp
        .captures(&clean_title)
        .or_else(|| re_ch_vi.captures(&clean_title))
        .and_then(|c| c.get(1))
        .map(|m| format!("第{}課", m.as_str()))
        .unwrap_or_else(|| "文法".to_string());

    let re_rng = Regex::new(r"(\d+)\s*[〜~\-–]\s*(\d+)")?;
    let re_name_rng = Regex::new(r"try-n2-(\d+)-(\d+)")?;
    let lower_name = name.to_ascii_lowercase();
    let range_lbl = re_rng
        .captures(&clean_title)
        .or_else(|| re_name_rng.captures(&lower_name))
        .and_then(|c| Some((c.get(1)?.as_str(), c.get(2)?.as_str())))
        .map(|(a, b)| format!("({a}〜{b})"))
        .unwrap_or_default();

    let lesson_lines = value_to_string_list(custom.get("lesson")).unwrap_or_else(|| {
        if range_lbl.is_empty() {
            // CLONE_REASON: chapter_lbl còn dùng làm fallback cho jp_lines bên dưới
            vec![chapter_lbl.clone()]
        } else {
            // CLONE_REASON: chapter_lbl còn dùng làm fallback cho jp_lines bên dưới
            vec![chapter_lbl.clone(), range_lbl]
        }
    });
    let series_lines = value_to_string_list(custom.get("series"))
        .unwrap_or_else(|| vec!["TRY!".to_string(), "N2".to_string()]);

    let re_prefix = Regex::new(r"(?i)^(?:【?TRY!?\s*N2】?)\s*")?;
    let re_ch_strip = Regex::new(r"(?i)(?:第\s*\d+\s*課|Bài\s*\d+)\s*")?;
    let re_rng_strip = Regex::new(r"[（(]\s*\d+\s*[〜~\-–]\s*\d+\s*[）)]\s*")?;
    let s1 = re_prefix.replace(&clean_title, "");
    let s2 = re_ch_strip.replace_all(&s1, "");
    let mut jp_raw = re_rng_strip.replace_all(&s2, "").trim().to_string();

    if jp_raw.is_empty() {
        if let Some((_, after_pipe)) = title.split_once('|') {
            let after_colon = after_pipe
                .split_once(':')
                .map_or(after_pipe, |(_, r)| r)
                .trim();
            if has_jp_kana_or_kanji(after_colon) {
                let first = after_colon.split([',', '、']).next().unwrap_or(after_colon);
                jp_raw = clean_jp_text(first)?;
            }
        }
    }

    let jp_lines = value_to_string_list(custom.get("jp")).unwrap_or_else(|| {
        if jp_raw.is_empty() {
            vec![chapter_lbl]
        } else {
            split_jp_title(&jp_raw, 6, 2)
        }
    });
    let vi_lines = value_to_string_list(custom.get("vi"))
        .unwrap_or_else(|| vec!["Ngữ pháp".to_string(), "TRY! N2".to_string()]);

    let bg = custom
        .get("background")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or(TRY_N2_BG_REL);

    let mut out = Map::new();
    out.insert("layout".to_string(), json!("try-n2"));
    out.insert("background".to_string(), json!(bg));
    out.insert("seriesLines".to_string(), json!(series_lines));
    out.insert("lessonLines".to_string(), json!(lesson_lines));
    out.insert("jpLines".to_string(), json!(jp_lines));
    out.insert("viLines".to_string(), json!(vi_lines));
    Ok(out)
}

fn business_spec(
    name: &str,
    title: &str,
    lesson_dir: Option<&Path>,
    repo_dir: &Path,
) -> Result<Map<String, Value>, ThumbnailError> {
    let head = title.split('|').next().unwrap_or("");
    let t = head
        .replace(&format!("【{BUSINESS_SERIES}】"), "")
        .replace(&format!("【{BUSINESS_SERIES_VI}】"), "")
        .trim()
        .to_string();
    let re_ch = Regex::new(r"(?i)(?:第\s*(\d+)\s*章|Chương\s*(\d+))\s*([①-⑳])?")?;
    let (chapter, num_badge, rest_start) = if let Some(caps) = re_ch.captures(&t) {
        let ch = caps
            .get(1)
            .or_else(|| caps.get(2))
            .map(|m| m.as_str().to_string())
            .unwrap_or_default();
        let badge = caps.get(3).map(|m| m.as_str().to_string());
        let end = caps.get(0).map_or(0, |m| m.end());
        (ch, badge, end)
    } else {
        (String::new(), None, 0)
    };

    let label = if chapter.is_empty() {
        BUSINESS_SERIES.to_string()
    } else if let Some(ref b) = num_badge {
        format!("第{chapter}章 {b}")
    } else {
        format!("第{chapter}章")
    };

    let mut rest = t[rest_start..]
        .trim_matches(|c: char| matches!(c, ' ' | '　' | '・' | ':' | '：'))
        .to_string();
    let mut jp_topic =
        // CLONE_REASON: rest có thể đổi nhánh khi rỗng và đọc phần sau `|`
        rest.clone();

    if rest.is_empty() {
        if let Some((_, after_pipe)) = title.split_once('|') {
            let after_pipe = after_pipe.trim();
            let re_paren = Regex::new(r"[（(]([^()（）]+)[）)]")?;
            let found_jp = re_paren
                .captures_iter(after_pipe)
                .filter_map(|c| c.get(1).map(|m| m.as_str().trim()))
                .find(|s| has_jp_kana_or_kanji(s));
            if let Some(jp) = found_jp {
                jp_topic = jp.to_string();
                rest = jp.to_string();
            } else {
                jp_topic.clear();
                rest = after_pipe.to_string();
            }
        }
    }

    let topic = if rest.is_empty() {
        name.to_string()
    } else {
        rest
    };

    let custom = read_thumb_text(lesson_dir);
    let jp_lines = value_to_string_list(custom.get("jp")).unwrap_or_else(|| {
        let mut v = vec![label];
        if !jp_topic.is_empty() {
            v.extend(split_jp_title(&jp_topic, 5, 3));
        }
        v
    });
    let vi_lines = value_to_string_list(custom.get("vi")).unwrap_or_else(|| {
        let mut v = Vec::new();
        if !chapter.is_empty() {
            let line = match num_badge {
                Some(ref b) => format!("Chương {chapter} {b}:"),
                None => format!("Chương {chapter}:"),
            };
            v.push(line);
        }
        v.push("Tiếng Nhật".to_string());
        v.push("công sở".to_string());
        v
    });

    let public_dir = repo_dir.join("apps").join("intro").join("public");
    let bg_dir = public_dir.join("thumbnails").join("biz");
    let mut bg = bg_dir.join(format!("ch{chapter}.webp"));
    if !bg.is_file() && bg_dir.is_dir() {
        if let Ok(entries) = fs::read_dir(&bg_dir) {
            let mut webps: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("webp"))
                .collect();
            webps.sort();
            if let Some(first) = webps.into_iter().next() {
                bg = first;
            }
        }
    }
    let bg_rel = bg
        .strip_prefix(&public_dir)
        .unwrap_or(&bg)
        .to_string_lossy()
        .replace('\\', "/");

    let mut out = Map::new();
    out.insert("layout".to_string(), json!("business"));
    out.insert("background".to_string(), json!(bg_rel));
    out.insert("jpLines".to_string(), json!(jp_lines));
    out.insert("viLines".to_string(), json!(vi_lines));
    out.insert("topic".to_string(), json!(topic));
    Ok(out)
}

fn extract_lesson_label(name: &str, title: &str) -> Result<String, ThumbnailError> {
    let re = Regex::new(r"(?i)(?:bài|bai|minna[-_\s]*|第)\s*0*(\d+)")?;
    for src in [title, name] {
        if let Some(caps) = re.captures(src) {
            if let Some(num) = caps.get(1).and_then(|m| m.as_str().parse::<u32>().ok()) {
                return Ok(format!("BÀI {num}"));
            }
        }
    }
    let fallback = if !name.is_empty() {
        name
    } else if !title.is_empty() {
        title
    } else {
        "BÀI HỌC"
    };
    Ok(fallback.to_uppercase())
}

fn extract_topic(title: &str, scenes: &[Value]) -> Result<String, ThumbnailError> {
    let re_strip = Regex::new(r"(?i)^(?:Bước nền|Mẫu|Ngữ pháp)\s*\d*\s*:\s*")?;
    for s in scenes {
        if let Some(board) = s.get("board").and_then(Value::as_object) {
            if let (Some(bt), true) = (
                board.get("title").and_then(Value::as_str),
                board.contains_key("formula"),
            ) {
                let cleaned = clean_jp_text(bt)?;
                let stripped = re_strip.replace(&cleaned, "").trim().to_string();
                if !stripped.is_empty() {
                    return Ok(stripped);
                }
            }
        }
        if s.get("template").and_then(Value::as_str) == Some("grammar") {
            if let Some(st) = s.get("title").and_then(Value::as_str) {
                return clean_jp_text(st);
            }
        }
    }
    if let Some((_, part)) = title.rsplit_once('|') {
        let trimmed = part.trim();
        if !trimmed.is_empty() {
            let cut: String = trimmed.chars().take(32).collect();
            let shortened = if trimmed.chars().count() > 32 {
                cut.rsplit_once(' ').map_or(cut.as_str(), |(l, _)| l)
            } else {
                cut.as_str()
            };
            return Ok(shortened
                .trim_end_matches([' ', '・', ',', '，', '。', '、', '&'])
                .to_string());
        }
    }
    Ok(if title.is_empty() {
        "Ngữ Pháp".to_string()
    } else {
        title.to_string()
    })
}

fn extract_ribbon(scenes: &[Value]) -> Result<String, ThumbnailError> {
    let re_rhs = Regex::new(r"→[^\n]*?\[\[([^\]]+)\]\]")?;
    let re_hl = Regex::new(r"\[\[([^\]]+)\]\]")?;
    let re_form = Regex::new(r"([たてない辞書可能意向命令禁止条件受身使役]+形)")?;

    for s in scenes {
        if s.get("template").and_then(Value::as_str) == Some("grammar") {
            if let Some(res) = s
                .get("result")
                .and_then(|r| r.get("text"))
                .and_then(Value::as_str)
            {
                if !res.is_empty() {
                    return clean_jp_text(res);
                }
            }
        }
        if let Some(board) = s.get("board").and_then(Value::as_object) {
            if let Some(formula) = board.get("formula").and_then(Value::as_str) {
                if !formula.is_empty() {
                    let raw = if formula.contains('→') {
                        re_rhs
                            .captures(formula)
                            .and_then(|c| c.get(1).map(|m| m.as_str()))
                            .or_else(|| {
                                re_hl
                                    .captures(formula)
                                    .and_then(|c| c.get(1).map(|m| m.as_str()))
                            })
                            .unwrap_or(formula)
                    } else {
                        re_hl
                            .captures(formula)
                            .and_then(|c| c.get(1).map(|m| m.as_str()))
                            .unwrap_or(formula)
                    };
                    let mut clean = clean_jp_text(raw)?.replace("（か）", "");
                    let title_clean =
                        clean_jp_text(board.get("title").and_then(Value::as_str).unwrap_or(""))?;
                    let form_match = re_form
                        .captures(&title_clean)
                        .and_then(|c| c.get(1).map(|m| m.as_str()));
                    if clean.chars().count() == 1 {
                        if let Some(fm) = form_match {
                            clean = format!("〜{fm}");
                        }
                    } else if let Some(first) = clean.chars().next() {
                        if ('\u{3041}'..='\u{3096}').contains(&first) && clean.chars().count() <= 12
                        {
                            clean = format!("〜{clean}");
                        }
                    }
                    return Ok(clean);
                }
            }
        }
    }
    Ok(String::new())
}

fn extract_examples(scenes: &[Value]) -> Result<Vec<Value>, ThumbnailError> {
    let mut examples = Vec::new();
    for s in scenes {
        if s.get("template").and_then(Value::as_str) == Some("examples") {
            if let Some(items) = s.get("items").and_then(Value::as_array) {
                for item in items.iter().take(3) {
                    let jp = clean_jp_text(item.get("text").and_then(Value::as_str).unwrap_or(""))?;
                    let vi = item
                        .get("translation")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim();
                    if !jp.is_empty() {
                        if vi.is_empty() {
                            examples.push(json!({ "jp": jp }));
                        } else {
                            examples.push(json!({ "jp": jp, "vi": vi }));
                        }
                    }
                }
                if !examples.is_empty() {
                    break;
                }
            }
        }
        if let Some(drills) = s
            .get("board")
            .and_then(|b| b.get("drills"))
            .and_then(Value::as_array)
        {
            for d in drills.iter().take(3) {
                let raw_tail = d.get("tail").and_then(Value::as_str).unwrap_or("");
                let word = clean_jp_text(d.get("word").and_then(Value::as_str).unwrap_or(""))?;
                let tail = clean_jp_text(raw_tail)?
                    .trim_start_matches('→')
                    .trim()
                    .to_string();
                if !tail.is_empty() && !word.is_empty() {
                    let mut jp = if word.contains("ます") && tail.chars().count() > 2 {
                        let stem = word.split("ます").next().unwrap_or(&word);
                        format!("{stem}{tail}")
                    } else {
                        format!("{word} {tail}")
                    };
                    if raw_tail.contains('→') {
                        if let Some((lhs, _)) = word.split_once('を') {
                            jp = format!("{lhs}を{tail}");
                        } else if let Some((lhs, _)) = word.split_once('に') {
                            jp = format!("{lhs}に{tail}");
                        } else if let Some((lhs, _)) = word.split_once('で') {
                            jp = format!("{lhs}で{tail}");
                        } else if tail.chars().count() <= 10
                            && !["です", "ます", "でした", "ました", "ません"]
                                .iter()
                                .any(|suf| tail.ends_with(suf))
                        {
                            jp = format!("{word} → {tail}");
                        } else {
                            jp = tail;
                        }
                    }
                    examples.push(json!({ "jp": jp }));
                } else if !word.is_empty() {
                    examples.push(json!({ "jp": word }));
                }
            }
            if !examples.is_empty() {
                break;
            }
        }
    }
    Ok(examples)
}

/// Sinh JSON spec cho `<name>.thumb.json` (tương đương `opencut_ptc.py:build_thumbnail_spec`).
pub fn build_thumbnail_spec(opts: &ThumbnailOptions<'_>) -> Result<Value, ThumbnailError> {
    let scenes: Vec<Value> = opts
        .visuals_path
        .filter(|p| p.is_file())
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
        .and_then(|v| v.get("scenes").and_then(Value::as_array).cloned())
        .unwrap_or_default();

    let effective_dir = opts
        .lesson_dir
        .or_else(|| opts.visuals_path.and_then(Path::parent));

    if is_try_n2(opts.name, opts.title) {
        let mut spec = try_n2_spec(opts.name, opts.title, effective_dir)?;
        if opts.is_short {
            spec.insert("short".to_string(), Value::Bool(true));
        }
        return Ok(Value::Object(spec));
    }

    if is_business(opts.name, opts.title) {
        let mut spec = business_spec(opts.name, opts.title, effective_dir, opts.repo_dir)?;
        if opts.is_short {
            spec.insert("short".to_string(), Value::Bool(true));
        }
        return Ok(Value::Object(spec));
    }

    let ribbon = extract_ribbon(&scenes)?;
    let mut examples = extract_examples(&scenes)?;
    examples.truncate(if opts.is_short { 2 } else { 3 });

    let mut spec = Map::new();
    spec.insert(
        "lessonLabel".to_string(),
        json!(extract_lesson_label(opts.name, opts.title)?),
    );
    spec.insert("seriesLabel".to_string(), json!("Minna no Nihongo"));
    spec.insert(
        "topic".to_string(),
        json!(extract_topic(opts.title, &scenes)?),
    );
    spec.insert(
        "ribbon".to_string(),
        json!(if ribbon.is_empty() {
            "文法ポイント".to_string()
        } else {
            ribbon
        }),
    );
    spec.insert("examples".to_string(), Value::Array(examples));
    if opts.is_short {
        spec.insert("short".to_string(), Value::Bool(true));
    }
    Ok(Value::Object(spec))
}

/// Tham số thực thi bước dựng ảnh thumbnail qua `node scripts/lesson.ts thumbnail`.
#[derive(Debug, Clone, Copy)]
pub struct ThumbnailRenderArgs<'a> {
    /// Thư mục bài giảng chứa `<name>.visuals.json` và nhận `<name>.thumb.{json,png}`.
    pub lesson_dir: &'a Path,
    /// Thư mục `apps/opencut/apps/intro` chứa `scripts/lesson.ts`.
    pub intro_app: &'a Path,
    /// Thư mục gốc OpenCut chứa `apps/intro/public/thumbnails/biz/`.
    pub repo_dir: &'a Path,
    /// Đường dẫn binary `node`.
    pub node_bin: &'a str,
    /// Mã bài.
    pub name: &'a str,
    /// Tiêu đề bài.
    pub title: &'a str,
    /// Dựng thumbnail dọc cho YouTube Shorts.
    pub is_short: bool,
    /// Ghi đè `<name>.thumb.json` ngay cả khi đã tồn tại.
    pub force: bool,
    /// Thời hạn tối đa (ms) cho lệnh render Node.
    pub timeout_ms: u64,
}

fn strip_win_verbatim(path: PathBuf) -> PathBuf {
    let Some(s) = path.to_str() else {
        return path;
    };
    if let Some(unc) = s.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{unc}"));
    }
    if let Some(rest) = s.strip_prefix(r"\\?\") {
        return PathBuf::from(rest);
    }
    path
}

fn canonical_plain_dir(dir: &Path) -> PathBuf {
    let abs = fs::canonicalize(dir).unwrap_or_else(|_| {
        std::env::current_dir()
            .map(|cwd| cwd.join(dir))
            .unwrap_or_else(|_| dir.to_path_buf())
    });
    strip_win_verbatim(abs)
}

/// Ghi `<name>.thumb.json` (nếu chưa có hoặc `force = true`) và dựng `<name>.thumb.png`.
pub async fn render_thumbnail(args: &ThumbnailRenderArgs<'_>) -> Result<PathBuf, ThumbnailError> {
    let meta = args.lesson_dir.join(format!("{}.thumb.json", args.name));
    let visuals = args.lesson_dir.join(format!("{}.visuals.json", args.name));

    if args.force || !meta.is_file() {
        let opts = ThumbnailOptions {
            name: args.name,
            title: args.title,
            visuals_path: visuals.is_file().then_some(visuals.as_path()),
            lesson_dir: Some(args.lesson_dir),
            repo_dir: args.repo_dir,
            is_short: args.is_short,
        };
        let spec = build_thumbnail_spec(&opts)?;
        fs::create_dir_all(args.lesson_dir)?;
        let body = format!("{}\n", serde_json::to_string_pretty(&spec)?);
        fs::write(&meta, body)?;
    }

    fs::create_dir_all(args.lesson_dir)?;
    let out_dir = canonical_plain_dir(args.lesson_dir);
    let meta_abs = out_dir.join(format!("{}.thumb.json", args.name));
    let png_abs = out_dir.join(format!("{}.thumb.png", args.name));

    let mut cmd = Command::new(args.node_bin);
    cmd.current_dir(args.intro_app)
        .arg("scripts/lesson.ts")
        .arg("thumbnail")
        .arg(&meta_abs)
        .arg("-o")
        .arg(&png_abs)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    if args.is_short {
        cmd.arg("--short");
    }
    #[cfg(unix)]
    cmd.process_group(0);

    let mut child = cmd.spawn()?;
    let mut guard = StepGroupGuard { pid: child.id() };
    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();
    let stdout_task = tokio::spawn(async move {
        let mut buf = Vec::new();
        if let Some(mut r) = stdout_pipe {
            let _ = r.read_to_end(&mut buf).await;
        }
        buf
    });
    let stderr_task = tokio::spawn(async move {
        let mut buf = Vec::new();
        if let Some(mut r) = stderr_pipe {
            let _ = r.read_to_end(&mut buf).await;
        }
        buf
    });

    let timeout_ms = args.timeout_ms.max(1_000);
    let status = match tokio::time::timeout(Duration::from_millis(timeout_ms), child.wait()).await {
        Ok(res) => res?,
        Err(_) => {
            kill_process_tree(&mut child).await;
            guard.pid = None;
            return Err(ThumbnailError::Render(format!(
                "timeout after {timeout_ms}ms"
            )));
        }
    };
    guard.pid = None;

    let stdout_bytes = stdout_task.await.unwrap_or_default();
    let stderr_bytes = stderr_task.await.unwrap_or_default();
    let stdout = String::from_utf8_lossy(&stdout_bytes);
    let stderr = String::from_utf8_lossy(&stderr_bytes);
    let png_non_empty = fs::metadata(&png_abs).map(|m| m.len() > 0).unwrap_or(false);
    if !status.success() || !png_non_empty {
        return Err(ThumbnailError::Render(format!(
            "exit {:?}\nstdout: {}\nstderr: {}",
            status.code(),
            stdout.trim(),
            stderr.trim()
        )));
    }
    Ok(png_abs)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("izumi_thumb_{tag}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");
        dir
    }

    #[test]
    fn try_n2_spec_extracts_chapter_range_and_jp_lines() {
        let repo = temp_dir("try_n2_repo");
        let spec = build_thumbnail_spec(&ThumbnailOptions {
            name: "try-n2-1-8",
            title: "TRY! N2 第1課 (1〜8) 友達の結婚式",
            visuals_path: None,
            lesson_dir: None,
            repo_dir: &repo,
            is_short: false,
        })
        .expect("spec");
        assert_eq!(spec["layout"], "try-n2");
        assert_eq!(spec["background"], "thumbnails/try-n2/bg.webp");
        assert_eq!(spec["seriesLines"], json!(["TRY!", "N2"]));
        assert_eq!(spec["lessonLines"], json!(["第1課", "(1〜8)"]));
        assert_eq!(spec["jpLines"], json!(["友達の結婚式"]));
        let _ = fs::remove_dir_all(&repo);
    }

    #[test]
    fn try_n2_spec_respects_storyboard_thumbnail_override() {
        let dir = temp_dir("try_n2_custom");
        fs::write(
            dir.join("storyboard.json"),
            r#"{"thumbnail": {"jp": ["文法", "まとめ"], "vi": ["Ôn tập N2"]}}"#,
        )
        .expect("write storyboard");
        let spec = build_thumbnail_spec(&ThumbnailOptions {
            name: "try-n2-9-15",
            title: "TRY! N2 Bài 2 (9-15)",
            visuals_path: None,
            lesson_dir: Some(&dir),
            repo_dir: &dir,
            is_short: true,
        })
        .expect("spec");
        assert_eq!(spec["jpLines"], json!(["文法", "まとめ"]));
        assert_eq!(spec["viLines"], json!(["Ôn tập N2"]));
        assert_eq!(spec["short"], json!(true));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn business_spec_resolves_chapter_and_background() {
        let repo = temp_dir("biz_repo");
        let biz_dir = repo.join("apps/intro/public/thumbnails/biz");
        fs::create_dir_all(&biz_dir).expect("mkdir biz");
        fs::write(biz_dir.join("ch4.webp"), b"WEBP").expect("write bg");

        let spec = build_thumbnail_spec(&ThumbnailOptions {
            name: "biz-mail-ch4-2",
            title: "【Tiếng Nhật thương mại】 Chương 4 ② Xin lỗi khách hàng",
            visuals_path: None,
            lesson_dir: None,
            repo_dir: &repo,
            is_short: false,
        })
        .expect("spec");
        assert_eq!(spec["layout"], "business");
        assert_eq!(spec["background"], "thumbnails/biz/ch4.webp");
        assert_eq!(
            spec["viLines"],
            json!(["Chương 4 ②:", "Tiếng Nhật", "công sở"])
        );
        let _ = fs::remove_dir_all(&repo);
    }

    #[test]
    fn minna_spec_extracts_formula_bridge_and_drills() {
        let dir = temp_dir("minna");
        let visuals = dir.join("minna-19.visuals.json");
        fs::write(
            &visuals,
            r#"{
              "scenes": [
                {
                  "template": "vn",
                  "board": {
                    "title": "Bước nền: た形",
                    "formula": "[[て]] → [[た]]",
                    "drills": [
                      {"word": "ご飯を食べます", "tail": "→ 食べた"},
                      {"word": "行きます", "tail": "行った"}
                    ]
                  }
                }
              ]
            }"#,
        )
        .expect("write visuals");

        let spec = build_thumbnail_spec(&ThumbnailOptions {
            name: "minna-19",
            title: "Minna no Nihongo Bài 19 | Thể た",
            visuals_path: Some(&visuals),
            lesson_dir: Some(&dir),
            repo_dir: &dir,
            is_short: false,
        })
        .expect("spec");
        assert_eq!(spec["lessonLabel"], "BÀI 19");
        assert_eq!(spec["seriesLabel"], "Minna no Nihongo");
        assert_eq!(spec["topic"], "た形");
        assert_eq!(spec["ribbon"], "〜た形");
        assert_eq!(
            spec["examples"],
            json!([{"jp": "ご飯を食べた"}, {"jp": "行き行った"}])
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
