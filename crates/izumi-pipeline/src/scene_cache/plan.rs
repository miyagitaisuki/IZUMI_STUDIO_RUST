//! Kế hoạch render theo cảnh (port `SceneCacheStore.plan_render` và `partition_frames`).
//!
//! Hàm `has` cho biết một khóa cảnh đã có clip trong cache hay chưa; kho thật nằm ở `store.rs`.
//! Test golden truyền một tập khóa trong bộ nhớ, nên không cần đĩa.

use serde_json::{Map, Value};

use super::hash::{
    audio_segment_hash, extract_bg_id, extract_outfit_id, py_int, scene_fingerprint, scene_hash,
    CustomSources, SceneHashInput, TRANSITION_SEC,
};

/// Một cảnh trong kế hoạch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedScene {
    pub scene_index: usize,
    pub template: String,
    pub start_frame: i64,
    pub end_frame: i64,
    pub duration_frames: i64,
    pub scene_hash: String,
    pub cached: bool,
    pub outfit_id: String,
    pub bg_id: String,
}

/// Kế hoạch đầy đủ của một bài.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RenderPlan {
    pub aspect_ratio: String,
    pub fps: i64,
    pub total_frames: i64,
    pub scenes: Vec<PlannedScene>,
}

impl RenderPlan {
    pub fn hits(&self) -> usize {
        self.scenes.iter().filter(|s| s.cached).count()
    }

    pub fn misses(&self) -> usize {
        self.scenes.len() - self.hits()
    }

    /// Số frame phải render lại (các cảnh chưa có trong cache).
    pub fn rerender_frames(&self) -> i64 {
        self.scenes
            .iter()
            .filter(|s| !s.cached)
            .map(|s| s.duration_frames)
            .sum()
    }
}

/// Tham số của `plan_render`; mặc định giống Python.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanOptions<'a> {
    pub aspect_ratio: &'a str,
    pub fps: i64,
    pub with_transitions: bool,
    pub renderer_version: &'a str,
}

impl Default for PlanOptions<'_> {
    fn default() -> Self {
        Self {
            aspect_ratio: "16:9",
            fps: super::hash::DEFAULT_FPS,
            with_transitions: true,
            renderer_version: super::hash::LEGACY_RENDERER_VERSION,
        }
    }
}

/// Chia `[0, total_frames - 1]` thành các đoạn `[start, end]` liên tiếp, như `partition_frames`.
pub fn partition_frames(segments: &[(f64, f64)], total_frames: i64, fps: i64) -> Vec<(i64, i64)> {
    if segments.is_empty() || total_frames <= 0 {
        return Vec::new();
    }
    let n = segments.len();
    let last = total_frames - 1;
    let mut starts: Vec<i64> = segments
        .iter()
        .map(|(s, _)| ((s * fps as f64).round_ties_even() as i64).clamp(0, last))
        .collect();
    starts[0] = 0;
    let mut ranges: Vec<(i64, i64)> = Vec::with_capacity(n);
    for i in 0..n {
        let mut sf = if i == 0 {
            starts[0]
        } else {
            let prev_end = ranges[i - 1].1;
            (prev_end + 1).max(starts[i])
        };
        if sf >= total_frames {
            sf = last;
        }
        let ef = if i + 1 < n {
            (last.min(starts[i + 1] - 1)).max(sf)
        } else {
            last
        };
        ranges.push((sf, ef));
    }
    ranges
}

/// Lập kế hoạch cho các cảnh (đã có thứ tự cue hoặc chưa; hàm tự sắp xếp ổn định theo `cue`).
pub fn plan_render<F, C>(
    scenes: &[Map<String, Value>],
    cues: &[Map<String, Value>],
    options: &PlanOptions<'_>,
    has: F,
    custom_for: C,
) -> RenderPlan
where
    F: Fn(&str) -> bool,
    C: Fn(&Map<String, Value>) -> Option<CustomSources>,
{
    let fps = options.fps;
    let aspect = options.aspect_ratio;
    let mut ordered: Vec<&Map<String, Value>> = scenes.iter().collect();
    ordered.sort_by_key(|s| py_int(s.get("cue"), 0));
    if ordered.is_empty() || cues.is_empty() {
        return RenderPlan {
            aspect_ratio: aspect.to_string(),
            fps,
            total_frames: 0,
            scenes: Vec::new(),
        };
    }

    let last_cue = cues.len() as i64 - 1;
    let base_start = num_or(&cues[0], "start", 0.0);
    let total_dur = (num_or(&cues[cues.len() - 1], "end", 0.0) - base_start).max(0.1);
    let total_frames = ((total_dur * fps as f64).round_ties_even() as i64).max(1);

    let n = ordered.len();
    let mut seg_times: Vec<(f64, f64)> = Vec::with_capacity(n);
    let mut seg_cues: Vec<&[Map<String, Value>]> = Vec::with_capacity(n);
    for (i, sc) in ordered.iter().enumerate() {
        let c0 = py_int(sc.get("cue"), 0).clamp(0, last_cue);
        let c1 = if sc.get("until_cue").is_some_and(|v| !v.is_null()) {
            py_int(sc.get("until_cue"), 0).clamp(c0, last_cue)
        } else if i + 1 < n {
            (py_int(ordered[i + 1].get("cue"), cues.len() as i64) - 1).clamp(c0, last_cue)
        } else {
            last_cue
        };
        let (c0, c1) = (c0 as usize, c1 as usize);
        let s_t = (num_or(&cues[c0], "start", base_start) - base_start).max(0.0);
        let e_t = (num_or(&cues[c1], "end", base_start + total_dur) - base_start)
            .max(s_t + 1.0 / fps as f64);
        seg_times.push((s_t, e_t));
        seg_cues.push(&cues[c0..=c1]);
    }

    let frame_ranges = partition_frames(&seg_times, total_frames, fps);
    let customs: Vec<Option<CustomSources>> = ordered.iter().map(|s| custom_for(s)).collect();
    let fingerprints: Vec<String> = ordered
        .iter()
        .zip(&customs)
        .map(|(s, c)| scene_fingerprint(s, c.as_ref()))
        .collect();
    let trans_frames = (TRANSITION_SEC * fps as f64).round_ties_even() as i64;

    let mut planned = Vec::with_capacity(n);
    for (i, sc) in ordered.iter().enumerate() {
        let (sf, ef) = frame_ranges[i];
        let dur = (ef - sf + 1).max(1);
        let next_frames = if i + 1 < n {
            frame_ranges[i + 1].1 - frame_ranges[i + 1].0 + 1
        } else {
            0
        };
        let has_overlap =
            options.with_transitions && i + 1 < n && trans_frames.min(dur).min(next_frames) > 0;
        let audio = audio_segment_hash(seg_cues[i]);
        let next_fp = if has_overlap {
            fingerprints[i + 1].as_str()
        } else {
            ""
        };
        let hash = scene_hash(&SceneHashInput {
            scene: sc,
            aspect_ratio: aspect,
            duration_frames: dur,
            audio_segment_hash: &audio,
            beats: &[],
            captions: &[],
            next_scene_fingerprint: next_fp,
            transition_index: if has_overlap { (i % 6) as i64 } else { -1 },
            pan_parity: if aspect == "9:16" { 0 } else { (i % 2) as i64 },
            fps,
            renderer_version: options.renderer_version,
            custom: customs[i].as_ref(),
        });
        let cached = has(&hash);
        planned.push(PlannedScene {
            scene_index: i,
            template: sc
                .get("template")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            start_frame: sf,
            end_frame: ef,
            duration_frames: dur,
            scene_hash: hash,
            cached,
            outfit_id: extract_outfit_id(sc),
            bg_id: extract_bg_id(sc),
        });
    }

    RenderPlan {
        aspect_ratio: aspect.to_string(),
        fps,
        total_frames,
        scenes: planned,
    }
}

fn num_or(map: &Map<String, Value>, key: &str, default: f64) -> f64 {
    map.get(key).and_then(Value::as_f64).unwrap_or(default)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partition_covers_all_frames_without_gaps() {
        let segments = [(0.0, 2.2), (2.5, 4.7), (5.0, 7.2)];
        let ranges = partition_frames(&segments, 225, 30);
        assert_eq!(ranges.first().map(|r| r.0), Some(0));
        assert_eq!(ranges.last().map(|r| r.1), Some(224));
        for pair in ranges.windows(2) {
            assert_eq!(pair[0].1 + 1, pair[1].0, "contiguous: {pair:?}");
        }
    }
}
