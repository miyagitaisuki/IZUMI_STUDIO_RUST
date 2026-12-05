//! Test `POST /api/v1/dialogue` và `POST /api/v1/lesson` của `TexttsClient` (Chặng 3 · Mục 3.1).
//! Mock server ghi lại body để kiểm hình dạng gửi đi; test drift đối chiếu tên trường với
//! `services/textts/server.py` (và `core/models.py` cho `Timing`).

mod common;

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use axum::http::StatusCode;
use axum::routing::post;
use axum::{Json, Router};
use izumi_pipeline::clients::ClientError;
use izumi_pipeline::textts::{
    BgmItem, BgmLayer, BgmSpec, DialogueRequest, Emotion, LessonRequest, QuestionItem, RoleInput,
    Speed, TexttsClient, Timing, VocabItem,
};
use serde_json::Value;

use common::{class_fields, keys_of, spawn, textts_source};

const DIALOGUE_OK: &str = r#"{"ok":true,"title":"hoi_thoai","filename":"1-02","bgm":[{"path":"/lib/mua.mp3","db":-20.0}],
  "credits":["OtoLogic (CC BY 4.0)"],"folder":"/out/1-02","duration_s":12.5,"line_count":3,
  "files":{"audio":"/out/1-02/1-02.mp3","audio_url":"http://x/files/1-02/1-02.mp3"},
  "timeline":[{"id":"L1","role":"1","start_ms":2000,"end_ms":3100,"text":"こんにちは","thu_them":1}],
  "qc":{"available":true,"checked":3,"ok":true,"suspicious":[]}}"#;

const LESSON_OK: &str = r#"{"ok":true,"title":"bai-1","filename":"bai-1","bgm":[],"credits":[],
  "folder":"/out/bai-1","duration_s":40.0,"line_count":4,"files":{"audio":"/out/bai-1/bai-1.mp3"},
  "timeline":[],"vocab_count":2,"question_count":1}"#;

fn with_role() -> DialogueRequest {
    let mut req = DialogueRequest::new("[1] こんにちは");
    req.roles = Some(
        [(
            "1".to_string(),
            RoleInput {
                name: "Giáo viên".to_string(),
                emotion: Some(Emotion::Happy),
                speed: Some(Speed::Slow),
                ..RoleInput::default()
            },
        )]
        .into_iter()
        .collect(),
    );
    req
}

/// Mock server ghi body vào `captured` rồi trả `body`.
fn capturing_router(
    path: &'static str,
    status: StatusCode,
    body: &'static str,
) -> (Router, Arc<Mutex<Option<Value>>>) {
    let captured: Arc<Mutex<Option<Value>>> = Arc::new(Mutex::new(None));
    let cap = captured.clone();
    let router = Router::new().route(
        path,
        post(move |Json(v): Json<Value>| {
            let cap = cap.clone();
            async move {
                *cap.lock().expect("lock") = Some(v);
                (status, body)
            }
        }),
    );
    (router, captured)
}

#[tokio::test]
async fn dialogue_posts_server_defaults_and_parses_response() {
    let (router, captured) = capturing_router("/api/v1/dialogue", StatusCode::OK, DIALOGUE_OK);
    let addr = spawn(router).await;
    let client = TexttsClient::new(format!("http://{addr}"));

    let resp = client
        .dialogue(&DialogueRequest::new("[1] こんにちは"))
        .await
        .expect("dialogue ok");
    assert!(resp.ok);
    assert_eq!(resp.filename, "1-02");
    assert_eq!(resp.line_count, 3);
    assert_eq!(resp.bgm[0].db, -20.0);
    assert_eq!(resp.timeline[0].start_ms, 2000);
    assert_eq!(resp.timeline[0].end_ms, 3100);
    assert!(resp.qc.is_some(), "qc phải có khi server trả về");

    let body = captured
        .lock()
        .expect("lock")
        .clone()
        .expect("server nhận body");
    assert_eq!(body["title"], "hoi_thoai");
    assert_eq!(body["engine"], "aivis");
    assert!(body["roles"].is_null());
    assert!(body["timing"].is_null());
    assert_eq!(body["options"]["lufs"], -16.0);
    assert_eq!(body["options"]["format"], "mp3");
    assert_eq!(body["options"]["shadow"], false);
    assert_eq!(body["options"]["shadow_gap_ms"], 1500);
}

#[tokio::test]
async fn lesson_posts_flattened_body_and_parses_counts() {
    let (router, captured) = capturing_router("/api/v1/lesson", StatusCode::OK, LESSON_OK);
    let addr = spawn(router).await;
    let client = TexttsClient::new(format!("http://{addr}"));

    let mut req = LessonRequest::new("[1] こんにちは");
    req.base = with_role();
    req.vocab = vec![
        VocabItem {
            word: "学校".into(),
            reading: "がっこう".into(),
            meaning: "trường học".into(),
        },
        VocabItem {
            word: "先生".into(),
            reading: "せんせい".into(),
            meaning: "giáo viên".into(),
        },
    ];
    req.questions = vec![QuestionItem {
        question: "何ですか".into(),
        choices: vec!["はい".into(), "いいえ".into()],
        answer: Some(1),
        explanation: String::new(),
    }];

    let resp = client.lesson(&req).await.expect("lesson ok");
    assert_eq!(resp.vocab_count, 2);
    assert_eq!(resp.question_count, 1);

    let body = captured
        .lock()
        .expect("lock")
        .clone()
        .expect("server nhận body");
    // Các trường của DialogueRequest nằm ngang hàng với trường của LessonRequest (flatten).
    assert_eq!(body["script"], "[1] こんにちは");
    assert_eq!(body["roles"]["1"]["emotion"], "happy");
    assert_eq!(body["roles"]["1"]["speed"], "slow");
    assert_eq!(body["roles"]["1"]["gain_db"], 0.0);
    assert_eq!(body["vocab"][1]["word"], "先生");
    assert_eq!(body["questions"][0]["answer"], 1);
    assert_eq!(body["roleplay"], true);
    assert_eq!(body["shadowing"], true);
}

#[tokio::test]
async fn bgm_list_serializes_names_and_layers_like_pydantic() {
    let (router, captured) = capturing_router("/api/v1/dialogue", StatusCode::OK, DIALOGUE_OK);
    let addr = spawn(router).await;
    let client = TexttsClient::new(format!("http://{addr}"));

    let mut req = DialogueRequest::new("[1] こんにちは");
    req.options.bgm = Some(BgmSpec::Many(vec![
        BgmItem::Name("cong-vien".to_string()),
        BgmItem::Layer(BgmLayer {
            reference: "mua".to_string(),
            db: Some(-26.0),
        }),
    ]));
    req.timing = Some(Timing::default());
    client.dialogue(&req).await.expect("dialogue ok");

    let body = captured
        .lock()
        .expect("lock")
        .clone()
        .expect("server nhận body");
    assert_eq!(body["options"]["bgm"][0], "cong-vien");
    assert_eq!(body["options"]["bgm"][1]["ref"], "mua");
    assert_eq!(body["options"]["bgm"][1]["db"], -26.0);
    assert_eq!(body["timing"]["turn_gap_ms"], 600);
}

#[tokio::test]
async fn pitch_out_of_range_is_rejected_without_sending() {
    let client = TexttsClient::new("http://127.0.0.1:9");
    let mut req = with_role();
    if let Some(roles) = req.roles.as_mut() {
        roles.get_mut("1").expect("vai 1").pitch = Some(60);
    }
    let err = client.dialogue(&req).await.expect_err("pitch 60 phải lỗi");
    match err {
        ClientError::InvalidRequest { reason, .. } => assert!(reason.contains("pitch"), "{reason}"),
        other => panic!("sai loại lỗi: {other:?}"),
    }
}

#[tokio::test]
async fn bgm_layer_db_out_of_range_is_rejected_without_sending() {
    let client = TexttsClient::new("http://127.0.0.1:9");
    let mut req = DialogueRequest::new("[1] こんにちは");
    req.options.bgm = Some(BgmSpec::Many(vec![BgmItem::Layer(BgmLayer {
        reference: "mua".to_string(),
        db: Some(-50.0),
    })]));
    let err = client.dialogue(&req).await.expect_err("db -50 phải lỗi");
    match err {
        ClientError::InvalidRequest { reason, .. } => assert!(reason.contains("mua"), "{reason}"),
        other => panic!("sai loại lỗi: {other:?}"),
    }
}

#[tokio::test]
async fn lesson_server_422_is_status_error() {
    let router = Router::new().route(
        "/api/v1/lesson",
        post(|| async { (StatusCode::UNPROCESSABLE_ENTITY, r#"{"detail":"sai"}"#) }),
    );
    let addr = spawn(router).await;
    let client = TexttsClient::new(format!("http://{addr}"));

    let err = client
        .lesson(&LessonRequest::new("[1] こんにちは"))
        .await
        .expect_err("422 phải lỗi");
    assert!(
        matches!(err, ClientError::Status { status: 422, .. }),
        "{err:?}"
    );
}

#[tokio::test]
async fn dialogue_missing_timeline_is_invalid_response() {
    let (router, _captured) = capturing_router(
        "/api/v1/dialogue",
        StatusCode::OK,
        r#"{"ok":true,"title":"t","filename":"f","bgm":[],"credits":[],"folder":"/o",
           "duration_s":1.0,"line_count":1,"files":{}}"#,
    );
    let addr = spawn(router).await;
    let client = TexttsClient::new(format!("http://{addr}"));

    let err = client
        .dialogue(&DialogueRequest::new("[1] こんにちは"))
        .await
        .expect_err("thiếu timeline phải lỗi");
    assert!(
        matches!(err, ClientError::InvalidResponse { .. }),
        "{err:?}"
    );
}

// ---- Drift: tên trường, giá trị Literal và khoá phản hồi khớp services/textts ----

fn union(a: BTreeSet<String>, b: BTreeSet<String>) -> BTreeSet<String> {
    a.into_iter().chain(b).collect()
}

#[test]
fn request_fields_match_server_pydantic_models() {
    let server = textts_source("server.py");
    let models = textts_source("core/models.py");

    let role = serde_json::to_value(RoleInput::default()).expect("serialize");
    assert_eq!(
        keys_of(&role),
        class_fields(&server, "RoleInput"),
        "RoleInput lệch server.py"
    );

    let layer = serde_json::to_value(BgmLayer {
        reference: "x".into(),
        db: None,
    })
    .expect("serialize");
    assert_eq!(
        keys_of(&layer),
        class_fields(&server, "BgmLayer"),
        "BgmLayer lệch server.py"
    );

    let dialogue = serde_json::to_value(DialogueRequest::new("x")).expect("serialize");
    assert_eq!(
        keys_of(&dialogue),
        class_fields(&server, "DialogueRequest"),
        "DialogueRequest lệch server.py"
    );

    let options = serde_json::to_value(DialogueRequest::new("x").options).expect("serialize");
    assert_eq!(
        keys_of(&options),
        class_fields(&server, "DialogueOptions"),
        "DialogueOptions lệch server.py"
    );

    let lesson = serde_json::to_value(LessonRequest::new("x")).expect("serialize");
    let expected_lesson = union(
        class_fields(&server, "DialogueRequest"),
        class_fields(&server, "LessonRequest"),
    );
    assert_eq!(
        keys_of(&lesson),
        expected_lesson,
        "LessonRequest lệch server.py"
    );

    let vocab = serde_json::to_value(VocabItem {
        word: "x".into(),
        reading: "".into(),
        meaning: "".into(),
    })
    .expect("serialize");
    assert_eq!(
        keys_of(&vocab),
        class_fields(&server, "VocabItem"),
        "VocabItem lệch server.py"
    );

    let question = serde_json::to_value(QuestionItem {
        question: "x".into(),
        choices: vec![],
        answer: None,
        explanation: String::new(),
    })
    .expect("serialize");
    assert_eq!(
        keys_of(&question),
        class_fields(&server, "QuestionItem"),
        "QuestionItem lệch server.py"
    );

    let timing = serde_json::to_value(Timing::default()).expect("serialize");
    assert_eq!(
        keys_of(&timing),
        class_fields(&models, "Timing"),
        "Timing lệch core/models.py"
    );
}

#[test]
fn literal_values_match_server() {
    let server = textts_source("server.py");
    // Giá trị Literal của server.py phải đúng chuỗi client đang serialize.
    assert!(
        server.contains(r#"Literal["neutral", "happy", "sad", "angry", "surprised"]"#),
        "emotion lệch server.py"
    );
    assert!(
        server.contains(r#"Literal["slow", "normal", "fast"]"#),
        "speed lệch server.py"
    );
    assert!(
        server.contains(r#"format: Literal["mp3", "wav"] = "mp3""#),
        "format lệch server.py"
    );
    assert_eq!(
        serde_json::to_value(Emotion::Surprised).expect("ser"),
        "surprised"
    );
    assert_eq!(serde_json::to_value(Speed::Fast).expect("ser"), "fast");
}

#[test]
fn response_keys_match_server_result() {
    let server = textts_source("server.py");
    let start = server.find("def _result(").expect("có hàm _result");
    let block: &str = &server[start..];
    let block = &block[..block.find("\n\n\n").unwrap_or(block.len())];
    for key in [
        "ok",
        "title",
        "filename",
        "bgm",
        "credits",
        "folder",
        "duration_s",
        "line_count",
        "files",
        "timeline",
    ] {
        assert!(
            block.contains(&format!("\"{key}\":")),
            "_result thiếu khoá {key}"
        );
    }
    // Khoá riêng của bài học và đường dẫn tới chúng.
    assert!(
        server.contains("vocab_count=len(req.vocab)"),
        "thiếu vocab_count"
    );
    assert!(
        server.contains("question_count=len(req.questions)"),
        "thiếu question_count"
    );
}
