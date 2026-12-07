//! Integration tests for Izumi Quality Engine PR Q2 (`izumi-db` + `izumi-pipeline::quality_gate`).

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;

use axum::http::StatusCode;
use axum::routing::post;
use axum::{Json, Router};
use izumi_db::IzumiDb;
use izumi_gate::scorecard::{AssetContract, AssetInventory};
use izumi_pipeline::lease_guard::GpuLeaseGuard;
use izumi_pipeline::quality_gate::{
    run_hidden_quality_gate, BlindCriticConfig, BlindCriticRequest, BlindCriticResponse,
    CriticPillarGrade, QualityGateRequest, QualityGateStatus,
};
use tokio::net::TcpListener;

async fn spawn_mock_server(app: Router) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    format!("http://{addr}")
}

fn rich_inventory() -> AssetInventory {
    AssetInventory {
        duration_secs: 360,
        total_scenes: 10,
        illustrated_scenes: 8,
        blender_shots: 1,
        ai_images_generated: 3,
        total_image_refs: 10,
        unique_image_refs: 8,
        sfx_cues: 4,
        has_bgm_mood: true,
        blender_exempt: false,
    }
}

fn full_contract() -> AssetContract {
    AssetContract {
        blender_shots: vec!["b0_desk".to_string()],
        ai_images: vec!["img_01".to_string(), "img_02".to_string()],
        illustrations: vec!["illus_01".to_string()],
        sfx_cues: vec!["sfx_01".to_string()],
    }
}

fn make_request(endpoint: Option<String>) -> QualityGateRequest {
    QualityGateRequest {
        target_type: "lesson".to_string(),
        target_id: "biz-mail-ch4-2".to_string(),
        profile: "japanese_lesson_v1".to_string(),
        rubrics_dir: None,
        technical_passed: true,
        inventory: rich_inventory(),
        expected_contract: full_contract(),
        delivered_contract: full_contract(),
        preview_frames: vec!["_preview/01.png".to_string()],
        critic: BlindCriticConfig {
            endpoint,
            api_key: Some("secret-test".to_string()),
            timeout_secs: 10,
        },
    }
}

#[tokio::test]
async fn releases_gpu_lease_before_critic_and_persists_pass_with_baseline() {
    let released = Arc::new(AtomicBool::new(false));
    let critic_saw_released = Arc::new(AtomicBool::new(false));

    let rel_hub = Arc::clone(&released);
    let rel_critic = Arc::clone(&released);
    let saw_critic = Arc::clone(&critic_saw_released);

    let app = Router::new()
        .route(
            "/gpu/release",
            post(move || {
                let rel_hub = Arc::clone(&rel_hub);
                async move {
                    rel_hub.store(true, Ordering::SeqCst);
                    StatusCode::OK
                }
            }),
        )
        .route(
            "/critic",
            post(move |Json(_req): Json<BlindCriticRequest>| {
                let rel_critic = Arc::clone(&rel_critic);
                let saw_critic = Arc::clone(&saw_critic);
                async move {
                    saw_critic.store(rel_critic.load(Ordering::SeqCst), Ordering::SeqCst);
                    let mut pillars = BTreeMap::new();
                    pillars.insert(
                        "pedagogy_structure".to_string(),
                        CriticPillarGrade {
                            score: 18,
                            notes: vec!["clear progression".to_string()],
                        },
                    );
                    pillars.insert(
                        "media_richness_assets".to_string(),
                        CriticPillarGrade {
                            score: 26,
                            notes: vec![],
                        },
                    );
                    pillars.insert(
                        "art_and_audio_fit".to_string(),
                        CriticPillarGrade {
                            score: 26,
                            notes: vec![],
                        },
                    );
                    pillars.insert(
                        "technical_polish".to_string(),
                        CriticPillarGrade {
                            score: 18,
                            notes: vec![],
                        },
                    );
                    Json(BlindCriticResponse { pillars })
                }
            }),
        );

    let base_url = spawn_mock_server(app).await;
    let db = IzumiDb::open_in_memory().expect("open db");
    let guard = GpuLeaseGuard::new(&base_url, "lease-q2");
    let req = make_request(Some(format!("{base_url}/critic")));

    let out1 = run_hidden_quality_gate(&req, Some(guard), &db)
        .await
        .expect("run 1");
    assert!(released.load(Ordering::SeqCst));
    assert!(
        critic_saw_released.load(Ordering::SeqCst),
        "GPU lease must be released BEFORE Blind Critic is invoked"
    );
    assert_eq!(out1.status, QualityGateStatus::Passed);
    assert_eq!(out1.scorecard.as_ref().expect("card").total_score, 88);
    assert!(out1.baseline.is_none());

    // Second run sees baseline = 88.0 -> delta = 0.0
    let out2 = run_hidden_quality_gate(&req, None, &db)
        .await
        .expect("run 2");
    assert_eq!(out2.status, QualityGateStatus::Passed);
    assert!((out2.delta_vs_baseline.expect("delta") - 0.0).abs() < 1e-9);
    assert_eq!(
        db.list_quality_scores("japanese_lesson_v1", "1.0", 10)
            .expect("list")
            .len(),
        2
    );
}

#[tokio::test]
async fn tier1_enforce_failure_short_circuits_without_calling_critic() {
    let hits = Arc::new(AtomicUsize::new(0));
    let hits_clone = Arc::clone(&hits);
    let app = Router::new().route(
        "/critic",
        post(move || {
            let hits_clone = Arc::clone(&hits_clone);
            async move {
                hits_clone.fetch_add(1, Ordering::SeqCst);
                StatusCode::INTERNAL_SERVER_ERROR
            }
        }),
    );
    let base_url = spawn_mock_server(app).await;
    let db = IzumiDb::open_in_memory().expect("open db");

    let mut req = make_request(Some(format!("{base_url}/critic")));
    // Drop Blender shot from delivered contract
    req.delivered_contract.blender_shots.clear();

    let out = run_hidden_quality_gate(&req, None, &db)
        .await
        .expect("short-circuit");
    assert_eq!(out.status, QualityGateStatus::Blocked);
    assert_eq!(hits.load(Ordering::SeqCst), 0);
    assert!(out.markdown_report.contains("CODER_ASSET_CONTRACT_DROPPED"));
}

#[tokio::test]
async fn critic_http_error_fails_closed_to_pending_human_review() {
    let app = Router::new().route(
        "/critic",
        post(|| async { (StatusCode::SERVICE_UNAVAILABLE, "overloaded") }),
    );
    let base_url = spawn_mock_server(app).await;
    let db = IzumiDb::open_in_memory().expect("open db");
    let req = make_request(Some(format!("{base_url}/critic")));

    let out = run_hidden_quality_gate(&req, None, &db)
        .await
        .expect("fail-closed");
    assert!(matches!(
        out.status,
        QualityGateStatus::PendingHumanReview { .. }
    ));
    assert!(out.scorecard.is_none());
    let rows = db
        .list_quality_scores("japanese_lesson_v1", "1.0", 5)
        .expect("list");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].verdict, "PENDING_HUMAN_REVIEW");
    assert!(!rows[0].passed);
}

#[tokio::test]
async fn empty_pillars_fails_closed_and_advisory_technical_fail_short_circuits() {
    let hits = Arc::new(AtomicUsize::new(0));
    let hits_clone = Arc::clone(&hits);
    let app = Router::new().route(
        "/critic",
        post(move || {
            let hits_clone = Arc::clone(&hits_clone);
            async move {
                hits_clone.fetch_add(1, Ordering::SeqCst);
                Json(BlindCriticResponse {
                    pillars: BTreeMap::new(),
                })
            }
        }),
    );
    let base_url = spawn_mock_server(app).await;
    let db = IzumiDb::open_in_memory().expect("open db");

    // Empty pillars from HTTP 200 -> fail-closed PendingHumanReview
    let req = make_request(Some(format!("{base_url}/critic")));
    let out = run_hidden_quality_gate(&req, None, &db)
        .await
        .expect("empty pillars");
    assert!(matches!(
        out.status,
        QualityGateStatus::PendingHumanReview { .. }
    ));
    assert_eq!(hits.load(Ordering::SeqCst), 1);

    // Advisory profile (`experimental`) with technical_passed=false short-circuits without Critic
    let mut adv_req = make_request(Some(format!("{base_url}/critic")));
    adv_req.profile = "experimental".to_string();
    adv_req.technical_passed = false;
    let adv_out = run_hidden_quality_gate(&adv_req, None, &db)
        .await
        .expect("advisory tech fail");
    assert_eq!(adv_out.status, QualityGateStatus::Blocked);
    assert_eq!(hits.load(Ordering::SeqCst), 1);
}
