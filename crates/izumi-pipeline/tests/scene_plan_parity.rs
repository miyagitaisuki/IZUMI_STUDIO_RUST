//! Đối chiếu mốc thời gian và kế hoạch cảnh với TypeScript (Mục 5.3 PR 2).
//!
//! Golden `tests/scene_plan_parity/golden.json` do `apps/opencut/apps/intro/scripts/gen-scene-plan-golden.ts`
//! sinh từ `bodyRange` + `planScenes` + `buildSceneCachePlan` của chính bài dựng. Không sửa tay (quy tắc 13).
//! Fixture là bài thật: `biz-mail-ch4-2` (có audio), cùng bài bỏ audio, và `try-n2-48-52` (có audio).

use std::path::PathBuf;

use izumi_pipeline::scene_cache::{
    body_range, plan_scenes, plan_timeline, round_ms, total_frames_of, TimelineInput,
};
use serde_json::{Map, Value};

const EPS: f64 = 1e-9;

fn fixture(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden_lessons/fixtures/scene_plan")
        .join(rel)
}

fn read_object(path: &PathBuf) -> Map<String, Value> {
    let text =
        std::fs::read_to_string(path).unwrap_or_else(|e| panic!("đọc {}: {e}", path.display()));
    serde_json::from_str::<Value>(&text)
        .unwrap_or_else(|e| panic!("JSON {}: {e}", path.display()))
        .as_object()
        .expect("đối tượng")
        .clone()
}

fn golden() -> Value {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/scene_plan_parity/golden.json");
    serde_json::from_str(&std::fs::read_to_string(path).expect("đọc golden"))
        .expect("golden hợp lệ")
}

fn maps(value: Option<&Value>) -> Vec<Map<String, Value>> {
    value
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|v| v.as_object().cloned()).collect())
        .unwrap_or_default()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < EPS
}

/// So JSON theo giá trị, coi mọi số là f64 (JS không phân biệt 320 và 320.0).
fn json_eq(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => close(x.as_f64().unwrap(), y.as_f64().unwrap()),
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(p, q)| json_eq(p, q))
        }
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len()
                && x.iter()
                    .all(|(k, v)| y.get(k).is_some_and(|w| json_eq(v, w)))
        }
        _ => a == b,
    }
}

#[test]
fn timeline_and_plan_match_typescript_on_real_lessons() {
    let g = golden();
    let renderer = g["renderer_version"].as_str().unwrap();
    let fps = 30;
    for case in g["cases"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let project = read_object(&fixture(case["project"].as_str().unwrap()));
        let visuals = read_object(&fixture(case["visuals"].as_str().unwrap()));
        let cues = maps(project.get("subtitles"));
        let scenes = maps(visuals.get("scenes"));
        let aspect = if visuals.get("aspect").and_then(Value::as_str) == Some("9:16") {
            "9:16"
        } else {
            "16:9"
        };

        let (start, end) = body_range(&project).unwrap_or_else(|e| panic!("{name}: {e}"));
        let duration = round_ms(end - start);
        assert!(
            close(start, case["body_start"].as_f64().unwrap()),
            "{name}: body_start {start}"
        );
        assert!(
            close(duration, case["duration"].as_f64().unwrap()),
            "{name}: duration {duration}"
        );
        let total = total_frames_of(duration, fps);
        assert_eq!(
            total,
            case["total_frames"].as_i64().unwrap(),
            "{name}: total_frames"
        );

        let segments =
            plan_scenes(&cues, &scenes, start, duration).unwrap_or_else(|e| panic!("{name}: {e}"));
        let want_segments = case["segments"].as_array().unwrap();
        assert_eq!(segments.len(), want_segments.len(), "{name}: số đoạn");
        for (i, (got, want)) in segments.iter().zip(want_segments).enumerate() {
            assert!(
                close(got.start, want["start"].as_f64().unwrap()),
                "{name}: đoạn {i} start {} ",
                got.start
            );
            assert!(
                close(got.end, want["end"].as_f64().unwrap()),
                "{name}: đoạn {i} end {}",
                got.end
            );
            let want_cues = want["cues"].as_array().unwrap();
            assert_eq!(
                (got.cues.0 as i64, got.cues.1 as i64),
                (
                    want_cues[0].as_i64().unwrap(),
                    want_cues[1].as_i64().unwrap()
                ),
                "{name}: đoạn {i} cues"
            );
            let want_beats = want["beats"].as_array().unwrap();
            assert_eq!(
                got.beats.len(),
                want_beats.len(),
                "{name}: đoạn {i} số beats"
            );
            for (gb, wb) in got.beats.iter().zip(want_beats) {
                assert!(
                    close(*gb, wb.as_f64().unwrap()),
                    "{name}: đoạn {i} beat {gb}"
                );
            }
            assert!(
                json_eq(&Value::Object(got.scene.clone()), &want["scene"]),
                "{name}: đoạn {i} scene"
            );
        }

        let input = TimelineInput {
            cues: &cues,
            segments: &segments,
            total_frames: total,
            aspect_ratio: aspect,
            fps,
            renderer_version: renderer,
        };
        let plan = plan_timeline(&input, |_| false, |_| None);
        let want_scenes = case["scenes"].as_array().unwrap();
        assert_eq!(plan.scenes.len(), want_scenes.len(), "{name}: số cảnh");
        for (got, want) in plan.scenes.iter().zip(want_scenes) {
            let at = format!("{name}: cảnh {}", got.scene_index);
            assert_eq!(
                got.start_frame,
                want["start_frame"].as_i64().unwrap(),
                "{at} start_frame"
            );
            assert_eq!(
                got.end_frame,
                want["end_frame"].as_i64().unwrap(),
                "{at} end_frame"
            );
            assert_eq!(
                got.duration_frames,
                want["duration_frames"].as_i64().unwrap(),
                "{at} duration"
            );
            assert_eq!(
                got.scene_hash,
                want["scene_hash"].as_str().unwrap(),
                "{at} hash"
            );
            assert_eq!(
                got.outfit_id,
                want["outfit_id"].as_str().unwrap(),
                "{at} outfit"
            );
            assert_eq!(got.bg_id, want["bg_id"].as_str().unwrap(), "{at} bg");
        }
    }
}
