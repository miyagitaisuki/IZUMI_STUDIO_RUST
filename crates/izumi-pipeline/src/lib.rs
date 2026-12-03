pub mod clients;
pub mod orchestrator;
pub mod schema;

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;
    use std::sync::Arc;

    use izumi_db::IzumiDb;

    use crate::clients::PipelineConfig;
    use crate::orchestrator::{run_build, PipelineError};
    use crate::schema::{
        export_typescript_types, BundleSceneKind, DialogueCue, SceneBundle, SceneSpec, VideoAspect,
    };

    fn sample_bundle() -> SceneBundle {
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

        let db = Arc::new(IzumiDb::open_in_memory().expect("in-memory db"));
        let summary = run_build(&dir, &PipelineConfig::default(), Arc::clone(&db), true)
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

    /// Ghi director_plan.json + scenes.json hợp lệ để gate qua, trả về thư mục bài.
    fn write_passing_gate_files(dir: &std::path::Path) {
        let plan = serde_json::json!({
            "lane": "creative",
            "total_cues": 1,
            "scenes": [{ "lane": "creative", "cues": [0] }],
            "shorts": []
        });
        fs::write(dir.join("director_plan.json"), plan.to_string()).expect("write plan");
        let scenes = serde_json::json!({
            "scenes": [{ "kind": "vislib", "overlay": "camera_viewfinder" }]
        });
        fs::write(dir.join("scenes.json"), scenes.to_string()).expect("write scenes");
    }

    #[tokio::test]
    async fn build_on_empty_lesson_dir_fails_gate_and_creates_no_job() {
        let dir = temp_dir("empty_dir");
        let db = Arc::new(IzumiDb::open_in_memory().expect("in-memory db"));

        let err = run_build(&dir, &PipelineConfig::default(), Arc::clone(&db), true)
            .await
            .expect_err("empty lesson dir must fail the gate");
        assert!(matches!(err, PipelineError::GateFailed { errors } if errors >= 1));
        assert!(db.list_jobs(None, 10).expect("list jobs").is_empty());

        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn build_with_invalid_bundle_json_returns_schema_error_and_no_job() {
        let dir = temp_dir("bad_bundle");
        write_passing_gate_files(&dir);
        fs::write(dir.join("scene_bundle.json"), "{not json").expect("write bad bundle");
        let db = Arc::new(IzumiDb::open_in_memory().expect("in-memory db"));

        let err = run_build(&dir, &PipelineConfig::default(), Arc::clone(&db), true)
            .await
            .expect_err("invalid bundle must fail");
        assert!(matches!(err, PipelineError::Schema(_)), "got: {err:?}");
        assert!(db.list_jobs(None, 10).expect("list jobs").is_empty());

        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn build_missing_bundle_file_returns_schema_io_error() {
        let dir = temp_dir("no_bundle");
        write_passing_gate_files(&dir);
        let db = Arc::new(IzumiDb::open_in_memory().expect("in-memory db"));

        let err = run_build(&dir, &PipelineConfig::default(), db, true)
            .await
            .expect_err("missing bundle must fail");
        assert!(matches!(err, PipelineError::Schema(_)), "got: {err:?}");

        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn real_build_with_unreachable_hub_marks_job_failed() {
        let dir = temp_dir("hub_down");
        write_passing_gate_files(&dir);
        let bundle_json = serde_json::to_string_pretty(&sample_bundle()).expect("serialize");
        fs::write(dir.join("scene_bundle.json"), bundle_json).expect("write bundle");
        let db = Arc::new(IzumiDb::open_in_memory().expect("in-memory db"));
        // Socket đã bind nhưng không listen: hệ điều hành giữ cổng độc quyền và mọi kết nối
        // đều bị từ chối ngay (không phụ thuộc may rủi như đóng listener rồi đoán cổng).
        let reserved = tokio::net::TcpSocket::new_v4().expect("create socket");
        reserved
            .bind("127.0.0.1:0".parse().expect("valid addr"))
            .expect("bind reserved port");
        let port = reserved.local_addr().expect("local addr").port();
        let cfg = PipelineConfig {
            hub_url: format!("http://127.0.0.1:{port}"),
            ..PipelineConfig::default()
        };

        let err = run_build(&dir, &cfg, Arc::clone(&db), false)
            .await
            .expect_err("unreachable hub must fail");
        assert!(matches!(err, PipelineError::Client(_)), "got: {err:?}");

        let jobs = db.list_jobs(None, 10).expect("list jobs");
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].status, "failed");
        assert!(jobs[0].error_msg.is_some());

        drop(reserved);
        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn build_dir_write_failure_marks_job_failed_not_stuck_building() {
        let dir = temp_dir("write_fail");
        write_passing_gate_files(&dir);
        let bundle_json = serde_json::to_string_pretty(&sample_bundle()).expect("serialize");
        fs::write(dir.join("scene_bundle.json"), bundle_json).expect("write bundle");
        // Một FILE tên `build` làm create_dir_all thất bại sau khi job đã được tạo.
        fs::write(dir.join("build"), "not a directory").expect("create blocking file");
        let db = Arc::new(IzumiDb::open_in_memory().expect("in-memory db"));

        let err = run_build(&dir, &PipelineConfig::default(), Arc::clone(&db), true)
            .await
            .expect_err("unwritable build dir must fail");
        assert!(matches!(err, PipelineError::Io(_)), "got: {err:?}");

        let jobs = db.list_jobs(None, 10).expect("list jobs");
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].status, "failed");

        let _ = fs::remove_dir_all(&dir);
    }
}
