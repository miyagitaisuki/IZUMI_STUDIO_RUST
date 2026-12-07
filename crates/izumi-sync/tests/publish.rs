//! Integration tests for Chặng 7.2 (`publish.rs` YouTube/Facebook + Human Approval Gate).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{post, put};
use axum::{Json, Router};
use chrono::{Duration, Utc};
use izumi_sync::publish::{
    chapters_from_markers, format_facebook_caption, parse_facebook_publish_at, parse_iso_duration,
    resolve_publish_targets, token_path_for, validate_description, verify_publish_gate,
    FacebookClient, PublishApproval, PublishError, PublishTarget, YouTubeClient,
    YouTubeUploadRequest,
};
use serde_json::json;
use tokio::net::TcpListener;

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("izumi_sync_72_{label}_{}_{id}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

#[test]
fn publish_gate_refuses_without_qc_and_human_signoff() {
    let no_qc = PublishApproval {
        qc_passed: false,
        human_approved: true,
        approved_by: "thay".to_string(),
        approved_at: None,
    };
    assert!(matches!(
        verify_publish_gate(&no_qc),
        Err(PublishError::QcNotPassed)
    ));

    let no_human = PublishApproval {
        qc_passed: true,
        human_approved: false,
        approved_by: "thay".to_string(),
        approved_at: None,
    };
    assert!(matches!(
        verify_publish_gate(&no_human),
        Err(PublishError::HumanApprovalRequired)
    ));

    let blank_approver = PublishApproval {
        qc_passed: true,
        human_approved: true,
        approved_by: "   ".to_string(),
        approved_at: None,
    };
    assert!(matches!(
        verify_publish_gate(&blank_approver),
        Err(PublishError::HumanApprovalRequired)
    ));

    let ok = PublishApproval {
        qc_passed: true,
        human_approved: true,
        approved_by: "thay".to_string(),
        approved_at: Some("2026-12-07T09:00:00Z".to_string()),
    };
    assert!(verify_publish_gate(&ok).is_ok());
}

#[test]
fn description_chapters_duration_targets_and_tokens_match_python() {
    assert!(!validate_description("", false).is_empty());
    assert!(!validate_description("Xin chao", true).is_empty());

    let short_ok = "Xin chào.\n\n――― Giấy phép và ghi công ―――\n- CC BY\n";
    assert!(validate_description(short_ok, true).is_empty());
    assert_eq!(validate_description(short_ok, false).len(), 2);

    let long_ok = concat!(
        "Xin chào.\n\nCách học hiệu quả:\n- Đọc to.\n\n",
        "――― Những việc không nên làm ―――\n- Không sao chép.\n\n",
        "――― Giấy phép và ghi công ―――\n- CC BY\n"
    );
    assert!(validate_description(long_ok, false).is_empty());

    assert_eq!(parse_iso_duration("PT4M09S"), (249, "4:09".to_string()));
    assert_eq!(parse_iso_duration("PT55S"), (55, "0:55".to_string()));

    assert_eq!(
        resolve_publish_targets(&["facebook,youtube,facebook"]),
        vec![PublishTarget::Facebook, PublishTarget::Youtube]
    );
    assert_eq!(
        resolve_publish_targets(&["invalid"]),
        vec![PublishTarget::Youtube]
    );

    let tmp = TempDir::new("markers_tokens");
    let mpath = tmp.path().join("m.markers.json");
    fs::write(
        &mpath,
        json!([
            {"time": 0.0, "label": "intro"},
            {"time": 0.0, "label": "Mở bài"},
            {"time": 25.0, "label": "Từ vựng"},
            {"time": 50.0, "label": "Ngữ pháp 1"},
        ])
        .to_string(),
    )
    .expect("write markers");
    let ch = chapters_from_markers(&mpath).expect("chapters");
    assert_eq!(ch.len(), 3);
    assert_eq!(ch[0], (0.0, "Mở bài".to_string()));

    let legacy = tmp.path().join("youtube_token.json");
    let tdir = tmp.path().join("youtube_tokens");
    fs::write(&legacy, r#"{"refresh_token":"rt-viet"}"#).expect("write legacy");
    assert_eq!(token_path_for("viet", &legacy, &tdir), legacy);
    assert_eq!(token_path_for("eng", &legacy, &tdir), tdir.join("eng.json"));
}

#[test]
fn facebook_schedule_and_caption_formatting_match_python() {
    let now = Utc::now();
    let too_soon = (now + Duration::minutes(3)).to_rfc3339();
    assert!(matches!(
        parse_facebook_publish_at(&too_soon, now),
        Err(PublishError::Validation(_))
    ));
    let future = (now + Duration::hours(2)).to_rfc3339();
    assert!(parse_facebook_publish_at(&future, now).expect("future") > now.timestamp());

    let yt_desc = concat!(
        "【Minna no Nihongo】第14課 て形\n\nXin chào.\n\n",
        "Cách học hiệu quả:\n- Đọc to.\n\n",
        "Dự án: OpenCut IMEJI.\n",
        "Nếu bạn thấy hữu ích, hãy đăng ký kênh nhé.\n\n",
        "――― Những việc không nên làm ―――\n- Không tua.\n\n",
        "――― Giấy phép và ghi công ―――\n- CC BY\n"
    );
    let fb_long = format_facebook_caption(
        "第14課 て形",
        yt_desc,
        false,
        &[
            (0.0, "Mở bài".to_string()),
            (60.0, "Ngữ pháp".to_string()),
            (120.0, "outro".to_string()),
        ],
    );
    assert!(fb_long.contains("🇯🇵 第14課 て形"));
    assert!(fb_long.contains("💡 Mẹo học nhanh:"));
    assert!(fb_long.contains("⏱ Nội dung bài học:"));
    assert!(!fb_long.to_lowercase().contains("outro"));
    assert!(!fb_long.contains("Giấy phép và ghi công"));
    assert!(!fb_long.contains("đăng ký kênh"));
    assert!(fb_long.contains("#MinnaNoNihongo"));

    let fb_short = format_facebook_caption("〜てもいいですか #Shorts", "", true, &[]);
    assert!(fb_short.contains("⚡ 〜てもいいですか #Shorts"));
    assert!(fb_short.contains("#ReelsTiengNhat"));
}

#[tokio::test]
async fn youtube_and_facebook_gated_uploads_work_and_block_unapproved() {
    let tmp = TempDir::new("mock_uploads");
    let mp4 = tmp.path().join("lesson.final.mp4");
    fs::write(&mp4, b"0123456789abcdef").expect("write mp4");
    let srt = tmp.path().join("lesson.srt");
    fs::write(&srt, "1\n00:00:00,000 --> 00:00:01,000\nこんにちは\n").expect("write srt");

    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let port = listener.local_addr().expect("addr").port();
    let base = format!("http://127.0.0.1:{port}");
    let cap_bodies: Arc<Mutex<Vec<Vec<u8>>>> = Arc::new(Mutex::new(Vec::new()));
    let cap_ref = Arc::clone(&cap_bodies);
    let base_clone = base.clone();

    let app = Router::new()
        .route(
            "/upload/youtube/v3/videos",
            post(move || {
                let loc = format!("{base_clone}/yt_session/1");
                async move {
                    let mut h = HeaderMap::new();
                    h.insert("location", loc.parse().expect("hdr"));
                    (StatusCode::OK, h, Json(json!({ "ok": true })))
                }
            }),
        )
        .route(
            "/yt_session/1",
            put(|| async { (StatusCode::OK, Json(json!({ "id": "YT_VID_99" }))) }),
        )
        .route(
            "/page_99/videos",
            post(|body: Bytes| async move {
                let text = String::from_utf8_lossy(&body);
                if text.contains("upload_phase=start") {
                    Json(json!({
                        "upload_session_id": "s1",
                        "video_id": "FB_VID_77"
                    }))
                } else {
                    Json(json!({ "success": true }))
                }
            }),
        )
        .route(
            "/FB_VID_77/captions",
            post(
                |State(st): State<Arc<Mutex<Vec<Vec<u8>>>>>, body: Bytes| async move {
                    st.lock().expect("lock").push(body.to_vec());
                    Json(json!({ "success": true }))
                },
            ),
        )
        .with_state(cap_ref);

    let handle = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let yt = YouTubeClient::new("yt_tok").with_api_base(base.clone());
    let req = YouTubeUploadRequest {
        video_path: mp4.clone(),
        title: "Bài 1".to_string(),
        description: "Xin chào.\n\n――― Giấy phép và ghi công ―――\n- CC BY\n".to_string(),
        tags: vec!["JLPT".to_string()],
        category_id: "27".to_string(),
        privacy_status: "private".to_string(),
        publish_at: None,
        is_short: true,
    };

    // Unapproved -> blocked BEFORE touching network
    let unapproved = PublishApproval {
        qc_passed: true,
        human_approved: false,
        approved_by: "thay".to_string(),
        approved_at: None,
    };
    assert!(matches!(
        yt.upload_video_gated(&unapproved, &req).await,
        Err(PublishError::HumanApprovalRequired)
    ));

    // Approved -> succeeds
    let approved = PublishApproval {
        qc_passed: true,
        human_approved: true,
        approved_by: "thay".to_string(),
        approved_at: Some("2026-12-07T09:00:00Z".to_string()),
    };
    let yt_id = yt
        .upload_video_gated(&approved, &req)
        .await
        .expect("yt upload");
    assert_eq!(yt_id, "YT_VID_99");

    let fb = FacebookClient::new("page_99", "fb_tok").with_graph_base(base);
    let fb_id = fb
        .upload_video_resumable_gated(&approved, &mp4, "Title", "Desc", true)
        .await
        .expect("fb upload");
    assert_eq!(fb_id, "FB_VID_77");

    fb.upload_caption(&fb_id, &srt, "ja_JP")
        .await
        .expect("fb caption");
    let captured = cap_bodies.lock().expect("lock");
    let raw_cap = String::from_utf8_lossy(&captured[0]);
    assert!(raw_cap.contains(r#"filename="lesson.ja_JP.srt""#));
    assert!(raw_cap.contains("Content-Type: application/octet-stream"));
    assert!(raw_cap.contains("こんにちは"));

    handle.abort();
}

#[tokio::test]
async fn empty_video_file_is_rejected_before_network() {
    let tmp = TempDir::new("empty_vid");
    let empty = tmp.path().join("empty.mp4");
    fs::write(&empty, b"").expect("write empty");

    let approved = PublishApproval {
        qc_passed: true,
        human_approved: true,
        approved_by: "thay".to_string(),
        approved_at: None,
    };
    let yt = YouTubeClient::new("tok").with_api_base("http://127.0.0.1:1");
    let req = YouTubeUploadRequest {
        video_path: empty.clone(),
        title: "Empty".to_string(),
        description: "Xin chào.

――― Giấy phép và ghi công ―――
- CC BY
"
        .to_string(),
        tags: vec![],
        category_id: "27".to_string(),
        privacy_status: "private".to_string(),
        publish_at: None,
        is_short: true,
    };
    assert!(matches!(
        yt.upload_video_gated(&approved, &req).await,
        Err(PublishError::Validation(_))
    ));

    let fb = FacebookClient::new("p1", "tok").with_graph_base("http://127.0.0.1:1");
    assert!(matches!(
        fb.upload_video_resumable_gated(&approved, &empty, "T", "D", false)
            .await,
        Err(PublishError::Validation(_))
    ));
}
