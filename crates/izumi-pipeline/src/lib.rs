pub mod assets2b;
pub mod blender;
pub mod canary;
pub mod clients;
pub mod imeji;
pub mod imeji_start;
pub mod layout_report;
pub mod lease_guard;
pub mod orchestrator;
pub mod plan;
pub mod preview_manifest;
pub mod preview_stamp;
pub mod qbank;
pub mod quality_gate;
pub mod runner;
pub mod scene_cache;
pub mod scenes_stage;
pub mod schema;
pub mod short;
pub mod telemetry;
pub mod textts;
pub mod thumbnail;
pub mod tts;
pub mod tts_stage;
pub mod video_encode;
pub mod vislib_toml;

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use izumi_db::IzumiDb;

    use crate::clients::PipelineConfig;
    use crate::orchestrator::run_build;
    use crate::schema::{
        export_typescript_types, BundleSceneKind, DialogueCue, SceneBundle, SceneSpec, VideoAspect,
    };

    pub(crate) fn sample_bundle() -> SceneBundle {
        SceneBundle {
            lesson_code: "try-n2-1-8".to_string(),
            series: "TRY! N2".to_string(),
            aspect: VideoAspect::Landscape16x9,
            fps: 30,
            speech_speed: 1.02,
            total_frames: 900,
            script_sha256: "a".repeat(64),
            cues: vec![DialogueCue {
                cue_index: 0,
                speaker: "Sakura".to_string(),
                jp_ruby_text: "来{き}たため".to_string(),
                vi_text: "vì đã đến".to_string(),
                start_sec: 0.0,
                end_sec: 3.5,
                audio_file: Some("audio/cue_000.wav".to_string()),
            }],
            scenes: vec![SceneSpec {
                id: "s01".to_string(),
                kind: BundleSceneKind::CustomScene,
                component: "GrammarCard".to_string(),
                overlay: Some("camera_viewfinder".to_string()),
                start_frame: 0,
                duration_frames: 300,
                cues: vec![0],
                props_json: "{}".to_string(),
            }],
        }
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("izumi_pipe_{tag}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn validates_scene_bundle_and_catches_errors() {
        let mut bundle = sample_bundle();
        assert!(bundle.validate().is_ok());

        bundle.scenes[0].overlay = Some("invalid_overlay".to_string());
        assert!(bundle.validate().is_err());

        let mut bad_cue = sample_bundle();
        bad_cue.scenes[0].cues = vec![99];
        assert!(bad_cue.validate().is_err());
    }

    #[test]
    fn exports_typescript_bindings() {
        let dir = temp_dir("ts_export");
        export_typescript_types(&dir).expect("export ts");
        let generated = dir.join("SceneBundle.ts");
        assert!(generated.is_file());
        let content = fs::read_to_string(generated).expect("read generated ts");
        assert!(content.contains("SceneBundle"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn dry_run_orchestrator_records_job_in_db() {
        let dir = temp_dir("dry_run");
        let plan = serde_json::json!({
            "lane": "creative",
            "total_cues": 1,
            "scenes": [{ "lane": "creative", "cues": [0] }],
            "shorts": []
        });
        fs::write(dir.join("director_plan.json"), plan.to_string()).expect("write plan");

        let scenes = serde_json::json!({
            "scenes": [
                { "kind": "vislib", "overlay": "camera_viewfinder" },
                { "kind": "custom_scene", "overlay": "white_flash" }
            ]
        });
        fs::write(dir.join("scenes.json"), scenes.to_string()).expect("write scenes");

        let bundle_json = serde_json::to_string_pretty(&sample_bundle()).expect("serialize");
        fs::write(dir.join("scene_bundle.json"), bundle_json).expect("write bundle");

        let db = IzumiDb::open_in_memory().expect("in-memory db");
        let summary = run_build(&dir, &PipelineConfig::default(), &db, true)
            .await
            .expect("dry run succeeds");
        assert_eq!(summary.status, "dry_run_ok");
        assert!(dir.join("build").join("scene_bundle.json").is_file());

        let job = db
            .get_job(&summary.job_id)
            .expect("get job")
            .expect("job saved");
        assert_eq!(job.status, "dry_run_ok");

        let _ = fs::remove_dir_all(&dir);
    }
}
