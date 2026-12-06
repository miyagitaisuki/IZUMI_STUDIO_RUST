//! Parity cache cảnh: Rust so với `apps/opencut/scripts/scene_cache.py` qua `tests/scene_cache_parity/golden.json`.
//!
//! Golden do `tools/gen_scene_cache_golden.py` sinh; không sửa tay (quy tắc 13).
//! Kiểm tra: JSON chuẩn hoá của số thực, băm từng cảnh, kế hoạch hit/miss, và
//! mục tiêu Mục 5.3: sửa 1 cảnh thì tỷ lệ frame phải render lại ≤ 0.30 (giảm ≥ 70%).

use std::collections::HashSet;
use std::path::PathBuf;

use izumi_pipeline::scene_cache::{
    canonical_json, plan_render, scene_hash, CustomSources, PlanOptions, RenderPlan, SceneHashInput,
};
use serde_json::{Map, Value};

fn golden() -> Value {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/scene_cache_parity/golden.json");
    let text = std::fs::read_to_string(&path).expect("đọc golden.json");
    serde_json::from_str(&text).expect("golden.json hợp lệ")
}

fn maps(value: &Value) -> Vec<Map<String, Value>> {
    value
        .as_array()
        .expect("mảng")
        .iter()
        .map(|v| v.as_object().expect("đối tượng").clone())
        .collect()
}

fn no_custom(_: &Map<String, Value>) -> Option<CustomSources> {
    None
}

#[test]
fn canonical_floats_match_python() {
    let g = golden();
    let case = &g["canonical_floats"];
    let got = canonical_json(&case["input"]);
    assert_eq!(got, case["canonical_json"].as_str().unwrap());
}

#[test]
fn scene_hashes_match_python() {
    let g = golden();
    let renderer = g["renderer_version"].as_str().unwrap();
    for case in g["scene_hash"].as_array().unwrap() {
        let scene = case["scene"].as_object().unwrap();
        let k = &case["kwargs"];
        let beats: Vec<f64> = k
            .get("beats")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_f64).collect())
            .unwrap_or_default();
        let captions: Vec<Value> = k
            .get("captions_slice")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let input = SceneHashInput {
            scene,
            aspect_ratio: k
                .get("aspect_ratio")
                .and_then(Value::as_str)
                .unwrap_or("16:9"),
            duration_frames: k["duration_frames"].as_i64().unwrap(),
            audio_segment_hash: k
                .get("audio_segment_hash")
                .and_then(Value::as_str)
                .unwrap_or(""),
            beats: &beats,
            captions: &captions,
            next_scene_fingerprint: k
                .get("next_scene_fingerprint")
                .and_then(Value::as_str)
                .unwrap_or(""),
            transition_index: k
                .get("transition_index")
                .and_then(Value::as_i64)
                .unwrap_or(-1),
            pan_parity: k.get("pan_parity").and_then(Value::as_i64).unwrap_or(0),
            fps: k.get("fps").and_then(Value::as_i64).unwrap_or(30),
            renderer_version: k
                .get("renderer_version")
                .and_then(Value::as_str)
                .unwrap_or(renderer),
            custom: None,
        };
        assert_eq!(
            scene_hash(&input),
            case["scene_hash"].as_str().unwrap(),
            "ca {}",
            case["name"]
        );
    }
}

fn options(golden: &Value) -> PlanOptions<'_> {
    PlanOptions {
        renderer_version: golden["renderer_version"].as_str().unwrap(),
        fps: golden["fps"].as_i64().unwrap(),
        ..PlanOptions::default()
    }
}

fn assert_plan_matches(plan: &RenderPlan, expected: &Value, name: &str) {
    assert_eq!(
        plan.total_frames,
        expected["total_frames"].as_i64().unwrap(),
        "{name}: total_frames"
    );
    let want = expected["scenes"].as_array().unwrap();
    assert_eq!(plan.scenes.len(), want.len(), "{name}: số cảnh");
    for (got, want) in plan.scenes.iter().zip(want) {
        assert_eq!(
            got.scene_index as i64,
            want["scene_index"].as_i64().unwrap(),
            "{name}"
        );
        assert_eq!(
            got.start_frame,
            want["start_frame"].as_i64().unwrap(),
            "{name}: start"
        );
        assert_eq!(
            got.end_frame,
            want["end_frame"].as_i64().unwrap(),
            "{name}: end"
        );
        assert_eq!(
            got.duration_frames,
            want["duration_frames"].as_i64().unwrap(),
            "{name}: dur"
        );
        assert_eq!(
            got.scene_hash,
            want["scene_hash"].as_str().unwrap(),
            "{name}: hash cảnh {}",
            got.scene_index
        );
    }
}

#[test]
fn plans_match_python_for_benchmark_lessons() {
    let g = golden();
    let opts = options(&g);
    for (name, lesson) in g["plan"].as_object().unwrap() {
        let scenes = maps(&lesson["visuals"]["scenes"]);
        let cues = maps(&lesson["cues"]);
        let plan = plan_render(&scenes, &cues, &opts, |_| false, no_custom);
        assert_plan_matches(&plan, &lesson["plan"], name);
    }
}

/// Sửa `title` của cảnh thứ `index` (theo thứ tự cue), như `edit_case` trong generator.
fn edit_title(scenes: &mut [Map<String, Value>], index: usize) {
    let mut order: Vec<usize> = (0..scenes.len()).collect();
    order.sort_by_key(|&i| {
        scenes[i]
            .get("cue")
            .and_then(Value::as_f64)
            .map(|f| f.trunc() as i64)
            .unwrap_or(0)
    });
    let target = order[index];
    let title = scenes[target]
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    scenes[target].insert("title".into(), Value::String(format!("{title} (sửa)")));
}

#[test]
fn editing_one_scene_rerenders_only_that_scene_within_target() {
    let g = golden();
    let opts = options(&g);
    let mut worst_ratio: f64 = 0.0;
    for case in g["edit_one_scene"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let lesson_name = name
            .strip_suffix("-middle")
            .or_else(|| name.strip_suffix("-first"))
            .expect("tên ca");
        let lesson = &g["plan"][lesson_name];
        let cues = maps(&lesson["cues"]);
        let original_scenes = maps(&lesson["visuals"]["scenes"]);

        let original = plan_render(&original_scenes, &cues, &opts, |_| false, no_custom);
        let cached: HashSet<String> = original
            .scenes
            .iter()
            .map(|s| s.scene_hash.clone())
            .collect();

        let mut edited = original_scenes.clone();
        let index = case["edit_index"].as_u64().unwrap() as usize;
        edit_title(&mut edited, index);
        let after = plan_render(&edited, &cues, &opts, |h| cached.contains(h), no_custom);

        let misses: Vec<usize> = after
            .scenes
            .iter()
            .filter(|s| !s.cached)
            .map(|s| s.scene_index)
            .collect();
        let want: Vec<usize> = case["rerender_scene_indexes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_u64().unwrap() as usize)
            .collect();
        assert_eq!(misses, want, "{name}: cảnh phải render lại");
        assert_eq!(
            after.rerender_frames(),
            case["rerender_frames"].as_i64().unwrap(),
            "{name}: frame"
        );
        let ratio = after.rerender_frames() as f64 / after.total_frames as f64;
        let want_ratio = case["rerender_frame_ratio"].as_f64().unwrap();
        assert!(
            (ratio - want_ratio).abs() < 1e-4,
            "{name}: tỷ lệ {ratio} ≠ {want_ratio}"
        );
        worst_ratio = worst_ratio.max(ratio);
    }
    assert!(
        worst_ratio <= 0.30,
        "mục tiêu 5.3 (giảm ≥70%): tỷ lệ lớn nhất {worst_ratio}"
    );
}
