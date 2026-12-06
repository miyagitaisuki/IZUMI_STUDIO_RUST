//! Dựng mốc thời gian của bài đúng như TypeScript (Mục 5.3 PR 2): `bodyRange`, `planScenes` (kèm cảnh
//! mặc định từ khóa), `partitionFrames` và kế hoạch băm theo cảnh của `buildSceneCachePlan`.
//!
//! Đây là nguồn sự thật của khoảng frame khi render; golden `tests/scene_plan_parity/golden.json` do
//! `apps/opencut/apps/intro/scripts/gen-scene-plan-golden.ts` sinh từ chính mã TS.
//! Quy tắc số: `Math.round` của JS (làm tròn nửa lên), không phải `round` của Python.

use serde_json::{Map, Value};
use thiserror::Error;

use super::hash::{
    audio_segment_hash, extract_bg_id, extract_outfit_id, scene_fingerprint, scene_hash,
    CustomSources, SceneHashInput, TRANSITION_SEC,
};
use super::plan::{PlannedScene, RenderPlan};

/// Độ dài tối đa của từ khóa cảnh mặc định (ký tự, như `WHOLE` của TS).
const WHOLE: usize = 24;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum TimelineError {
    #[error("the project has no subtitles and no audio: nothing to time the scenes by")]
    NothingToTimeBy,

    #[error("scene {template:?} has cue {cue}, but the lesson has {cues} cues (0..{max})")]
    CueOutOfRange {
        template: String,
        cue: String,
        cues: usize,
        max: i64,
    },
}

/// `Math.round(x)` của JS: làm tròn nửa lên.
pub fn js_round(x: f64) -> f64 {
    (x + 0.5).floor()
}

/// `Math.round(n * 1000) / 1000`, như `buildProps`.
pub fn round_ms(n: f64) -> f64 {
    js_round(n * 1000.0) / 1000.0
}

/// `max(1, Math.round(duration * fps))`.
pub fn total_frames_of(duration: f64, fps: i64) -> i64 {
    (js_round(duration * fps as f64) as i64).max(1)
}

/// Một đoạn của bài (`Segment` của TS).
#[derive(Debug, Clone, PartialEq)]
pub struct Segment {
    pub start: f64,
    pub end: f64,
    /// Cue đầu và cue cuối mà đoạn phủ (kể cả hai đầu).
    pub cues: (usize, usize),
    /// Thời điểm bắt đầu của từng cue trong đoạn, tính từ đầu đoạn.
    pub beats: Vec<f64>,
    pub scene: Map<String, Value>,
}

/// Mốc thân bài trên đồng hồ project: `(start, end)`.
///
/// Có clip audio thì lấy clip dài nhất (hòa thì clip đứng trước); không có thì lấy khoảng phụ đề.
pub fn body_range(project: &Map<String, Value>) -> Result<(f64, f64), TimelineError> {
    let clips: Vec<&Map<String, Value>> = array_of(project.get("audio"))
        .into_iter()
        .filter(|c| num(c, "duration").is_some_and(|d| d != 0.0))
        .collect();
    if !clips.is_empty() {
        let mut best = clips[0];
        for c in &clips[1..] {
            if num(c, "duration").unwrap_or(0.0) > num(best, "duration").unwrap_or(0.0) {
                best = c;
            }
        }
        let start = num(best, "start").unwrap_or(0.0);
        let end = start + num(best, "duration").unwrap_or(0.0);
        return Ok((start, end));
    }
    let cues = array_of(project.get("subtitles"));
    if cues.is_empty() {
        return Err(TimelineError::NothingToTimeBy);
    }
    let starts = cues.iter().map(|c| num(c, "start").unwrap_or(f64::NAN));
    let ends = cues.iter().map(|c| num(c, "end").unwrap_or(f64::NAN));
    let min = starts.fold(f64::INFINITY, f64::min);
    let max = ends.fold(f64::NEG_INFINITY, f64::max);
    Ok((min, max))
}

/// `planScenes`: đoạn theo cảnh, cue không có cảnh nào phủ được cảnh mặc định từ khóa.
///
/// `body_start` là mốc thân bài (`bodyRange().start`), `duration` là độ dài thân bài đã làm tròn ms.
pub fn plan_scenes(
    cues: &[Map<String, Value>],
    scenes: &[Map<String, Value>],
    body_start: f64,
    duration: f64,
) -> Result<Vec<Segment>, TimelineError> {
    if cues.is_empty() {
        return Ok(Vec::new());
    }
    let n_cues = cues.len();
    // Sắp theo `cue` (ổn định, như `Array.prototype.sort`).
    let mut sorted: Vec<&Map<String, Value>> = scenes.iter().collect();
    for s in &sorted {
        let cue = s.get("cue").and_then(Value::as_f64);
        let ok = cue.is_some_and(|c| c.fract() == 0.0 && c >= 0.0 && (c as usize) < n_cues);
        if !ok {
            return Err(TimelineError::CueOutOfRange {
                template: s
                    .get("template")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                cue: cue
                    .map(|c| c.to_string())
                    .unwrap_or_else(|| "undefined".into()),
                cues: n_cues,
                max: n_cues as i64 - 1,
            });
        }
    }
    sorted.sort_by(|a, b| {
        let ca = a.get("cue").and_then(Value::as_f64).unwrap_or(0.0);
        let cb = b.get("cue").and_then(Value::as_f64).unwrap_or(0.0);
        ca.partial_cmp(&cb).unwrap_or(std::cmp::Ordering::Equal)
    });

    let mut owner: Vec<Option<usize>> = vec![None; n_cues];
    for (i, s) in sorted.iter().enumerate() {
        let cue = s.get("cue").and_then(Value::as_f64).unwrap_or(0.0) as usize;
        let next = sorted
            .get(i + 1)
            .and_then(|n| n.get("cue").and_then(Value::as_f64))
            .map(|c| c as usize)
            .unwrap_or(n_cues);
        let until = num(s, "until_cue").map(|u| u as i64);
        let next_minus_1 = next as i64 - 1;
        let last = until
            .unwrap_or(next_minus_1)
            .min(next_minus_1)
            .min(n_cues as i64 - 1);
        let upper = last.max(cue as i64);
        owner[cue..=(upper as usize)].fill(Some(i));
    }

    let mut segments: Vec<Segment> = Vec::new();
    let mut c = 0usize;
    while c < n_cues {
        let who = owner[c];
        let mut end = c;
        if let Some(w) = who {
            while end + 1 < n_cues && owner[end + 1] == Some(w) {
                end += 1;
            }
        }
        let beats: Vec<f64> = (c..=end)
            .map(|q| num(&cues[q], "start").unwrap_or(0.0))
            .collect();
        let scene = match who {
            Some(w) => sorted[w].clone(),
            None => default_scene(&cues[c]),
        };
        segments.push(Segment {
            start: num(&cues[c], "start").unwrap_or(0.0) - body_start,
            end: 0.0,
            cues: (c, end),
            beats,
            scene,
        });
        c = end + 1;
    }

    if let Some(first) = segments.first_mut() {
        first.start = 0.0;
    }
    for seg in &mut segments {
        let first = seg.beats.first().copied().unwrap_or(0.0);
        seg.beats = seg
            .beats
            .iter()
            .map(|b| round_ms((b - first).max(0.0)))
            .collect();
        seg.start = round_ms(seg.start.max(0.0));
    }
    let starts: Vec<f64> = segments.iter().map(|s| s.start).collect();
    let count = segments.len();
    for (i, seg) in segments.iter_mut().enumerate() {
        seg.end = if i + 1 < count {
            starts[i + 1]
        } else {
            round_ms(duration)
        };
    }
    Ok(segments)
}

/// `defaultScene`: cảnh từ khóa cho cue không có cảnh tác giả.
fn default_scene(cue: &Map<String, Value>) -> Map<String, Value> {
    let mut scene = Map::new();
    scene.insert("template".into(), Value::String("keyword".into()));
    scene.insert(
        "keyword".into(),
        Value::String(keyword_of(
            cue.get("text").and_then(Value::as_str).unwrap_or(""),
        )),
    );
    if let Some(t) = cue.get("translation").filter(|v| !v.is_null()) {
        scene.insert("caption".into(), t.clone());
    }
    scene
}

/// `keywordOf`: từ Hán/katakana dài nhất; không có thì câu đầu (hoặc mệnh đề đầu) tối đa 24 ký tự.
pub fn keyword_of(text: &str) -> String {
    let plain: String = strip_ruby(text)
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    let runs = kanji_katakana_runs(&plain);
    let mut best = "";
    for run in &runs {
        if run.chars().count() > best.chars().count() {
            best = run;
        }
    }
    if !best.is_empty() {
        return best.to_string();
    }
    let sentence: String = plain
        .chars()
        .take_while(|c| !"。！？!?".contains(*c))
        .collect();
    if sentence.chars().count() <= WHOLE {
        return if sentence.is_empty() {
            take_chars(&plain, WHOLE)
        } else {
            sentence
        };
    }
    let clause: String = sentence
        .chars()
        .take_while(|c| !"、，,".contains(*c))
        .collect();
    if clause.chars().count() <= WHOLE {
        clause
    } else {
        take_chars(&clause, WHOLE)
    }
}

fn take_chars(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// `text.replace(/\{[^}]*\}/g, "").replace(/[（(][぀-ゟ]+[）)]/g, "")`.
fn strip_ruby(text: &str) -> String {
    // Bước 1: bỏ `{...}` (ngoặc không đóng thì giữ nguyên).
    let mut step1 = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '{' {
            let rest: Vec<char> = chars.clone().collect();
            if let Some(close) = rest.iter().position(|&x| x == '}') {
                for _ in 0..=close {
                    chars.next();
                }
                continue;
            }
        }
        step1.push(c);
    }
    // Bước 2: bỏ `（かな）` hoặc `(かな)` với 1+ ký tự hiragana.
    let v: Vec<char> = step1.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < v.len() {
        if v[i] == '（' || v[i] == '(' {
            let mut j = i + 1;
            while j < v.len() && is_hiragana(v[j]) {
                j += 1;
            }
            if j > i + 1 && j < v.len() && (v[j] == '）' || v[j] == ')') {
                i = j + 1;
                continue;
            }
        }
        out.push(v[i]);
        i += 1;
    }
    out
}

fn is_hiragana(c: char) -> bool {
    ('\u{3040}'..='\u{309F}').contains(&c)
}

fn is_kanji(c: char) -> bool {
    ('\u{4E00}'..='\u{9FFF}').contains(&c) || c == '\u{3005}'
}

fn is_katakana(c: char) -> bool {
    ('\u{30A1}'..='\u{30FA}').contains(&c) || c == '\u{30FC}'
}

/// `/[一-鿿々]{2,}|[ァ-ヺー]{3,}/g`: quét trái sang phải, mỗi lần khớp dài nhất có thể.
fn kanji_katakana_runs(s: &str) -> Vec<String> {
    let v: Vec<char> = s.chars().collect();
    let mut runs = Vec::new();
    let mut p = 0;
    while p < v.len() {
        let c = v[p];
        if is_kanji(c) {
            let mut e = p;
            while e < v.len() && is_kanji(v[e]) {
                e += 1;
            }
            if e - p >= 2 {
                runs.push(v[p..e].iter().collect());
                p = e;
                continue;
            }
        } else if is_katakana(c) {
            let mut e = p;
            while e < v.len() && is_katakana(v[e]) {
                e += 1;
            }
            if e - p >= 3 {
                runs.push(v[p..e].iter().collect());
                p = e;
                continue;
            }
        }
        p += 1;
    }
    runs
}

/// `partitionFrames` của TS: làm tròn bằng `Math.round`, đoạn đầu luôn từ frame 0.
pub fn partition_frames_ts(
    segments: &[(f64, f64)],
    total_frames: i64,
    fps: i64,
) -> Vec<(i64, i64)> {
    if segments.is_empty() || total_frames <= 0 {
        return Vec::new();
    }
    let n = segments.len();
    let last = total_frames - 1;
    let mut starts: Vec<i64> = segments
        .iter()
        .map(|(s, _)| (js_round(s * fps as f64) as i64).clamp(0, last))
        .collect();
    starts[0] = 0;
    let mut ranges: Vec<(i64, i64)> = Vec::with_capacity(n);
    for i in 0..n {
        let mut sf = if i == 0 {
            starts[0]
        } else {
            (ranges[i - 1].1 + 1).max(starts[i])
        };
        if sf >= total_frames {
            sf = last;
        }
        let ef = if i + 1 < n {
            last.min(starts[i + 1] - 1).max(sf)
        } else {
            last
        };
        ranges.push((sf, ef));
    }
    ranges
}

/// Đầu vào của `plan_timeline`.
pub struct TimelineInput<'a> {
    pub cues: &'a [Map<String, Value>],
    pub segments: &'a [Segment],
    pub total_frames: i64,
    pub aspect_ratio: &'a str,
    pub fps: i64,
    pub renderer_version: &'a str,
}

/// `buildSceneCachePlan` (không tính captions: PR 2 chưa hỗ trợ karaoke, lesson.ts từ chối ca này).
pub fn plan_timeline<F, C>(input: &TimelineInput<'_>, has: F, custom_for: C) -> RenderPlan
where
    F: Fn(&str) -> bool,
    C: Fn(&Map<String, Value>) -> Option<CustomSources>,
{
    let segs = input.segments;
    let fps = input.fps;
    let aspect = input.aspect_ratio;
    let n = segs.len();
    let bounds: Vec<(f64, f64)> = segs.iter().map(|s| (s.start, s.end)).collect();
    let ranges = partition_frames_ts(&bounds, input.total_frames, fps);
    let customs: Vec<Option<CustomSources>> = segs.iter().map(|s| custom_for(&s.scene)).collect();
    let fingerprints: Vec<String> = segs
        .iter()
        .zip(&customs)
        .map(|(s, c)| scene_fingerprint(&s.scene, c.as_ref()))
        .collect();
    let trans_frames = js_round(TRANSITION_SEC * fps as f64) as i64;

    let mut planned = Vec::with_capacity(n);
    for (i, seg) in segs.iter().enumerate() {
        let (sf, ef) = ranges.get(i).copied().unwrap_or((0, 0));
        let dur = (ef - sf + 1).max(1);
        let next_frames = if i + 1 < n {
            ranges[i + 1].1 - ranges[i + 1].0 + 1
        } else {
            0
        };
        let has_overlap = i + 1 < n && trans_frames.min(dur).min(next_frames) > 0;
        let (c0, c1) = seg.cues;
        let c1 = c1.min(input.cues.len().saturating_sub(1));
        let slice: &[Map<String, Value>] = if !input.cues.is_empty() && c0 <= c1 {
            &input.cues[c0..=c1]
        } else {
            &[]
        };
        let audio = audio_segment_hash(slice);
        let next_fp = if has_overlap {
            fingerprints[i + 1].as_str()
        } else {
            ""
        };
        let hash = scene_hash(&SceneHashInput {
            scene: &seg.scene,
            aspect_ratio: aspect,
            duration_frames: dur,
            audio_segment_hash: &audio,
            beats: &seg.beats,
            captions: &[],
            next_scene_fingerprint: next_fp,
            transition_index: if has_overlap { (i % 6) as i64 } else { -1 },
            pan_parity: if aspect == "9:16" { 0 } else { (i % 2) as i64 },
            fps,
            renderer_version: input.renderer_version,
            custom: customs[i].as_ref(),
        });
        let cached = has(&hash);
        planned.push(PlannedScene {
            scene_index: i,
            template: seg
                .scene
                .get("template")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            start_frame: sf,
            end_frame: ef,
            duration_frames: dur,
            scene_hash: hash,
            cached,
            outfit_id: extract_outfit_id(&seg.scene),
            bg_id: extract_bg_id(&seg.scene),
        });
    }

    RenderPlan {
        aspect_ratio: aspect.to_string(),
        fps,
        total_frames: input.total_frames,
        scenes: planned,
    }
}

fn num(map: &Map<String, Value>, key: &str) -> Option<f64> {
    map.get(key).and_then(Value::as_f64)
}

fn array_of(value: Option<&Value>) -> Vec<&Map<String, Value>> {
    value
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_object).collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyword_prefers_longest_kanji_run_then_first_sentence() {
        assert_eq!(
            keyword_of("先輩{せんぱい}、会議{かいぎ}の日程{にってい}"),
            "先輩"
        );
        assert_eq!(keyword_of("ビジネスメールを書く。"), "ビジネスメール");
        assert_eq!(keyword_of("ab、cd"), "ab、cd");
        assert_eq!(keyword_of("食（た）べる"), "食べる");
    }

    #[test]
    fn partition_uses_round_half_up() {
        // 0.5 * 30 = 15 phải làm tròn lên (JS), không về số chẵn (Python).
        assert_eq!(js_round(2.5), 3.0);
        assert_eq!(js_round(-2.5), -2.0);
        let r = partition_frames_ts(&[(0.0, 1.0), (0.5, 2.0)], 60, 30);
        assert_eq!(r, vec![(0, 14), (15, 59)]);
    }

    #[test]
    fn body_range_prefers_longest_audio_then_cue_span() {
        let project: Map<String, Value> = serde_json::from_str(
            r#"{"audio":[{"start":0,"duration":9.5},{"start":9.5,"duration":289.8},{"start":299.3,"duration":10.7}],
                "subtitles":[{"start":11.5,"end":12.0,"text":"a"}]}"#,
        )
        .unwrap();
        let (a, b) = body_range(&project).unwrap();
        assert!((a - 9.5).abs() < 1e-9 && (b - 299.3).abs() < 1e-9);
        let no_audio: Map<String, Value> = serde_json::from_str(
            r#"{"subtitles":[{"start":2,"end":3,"text":"a"},{"start":5,"end":7,"text":"b"}]}"#,
        )
        .unwrap();
        assert_eq!(body_range(&no_audio), Ok((2.0, 7.0)));
        assert_eq!(body_range(&Map::new()), Err(TimelineError::NothingToTimeBy));
    }
}
