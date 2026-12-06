//! `izumi scene-plan`: ghi hoặc kiểm file kế hoạch cảnh (Mục 5.3 PR 2).
//!
//! `lesson.ts` và `opencut_ptc.py` đọc file này làm nguồn sự thật; không còn băm cảnh ở TypeScript.
//! Dựng mốc thời gian đúng như TS (`bodyRange`, `planScenes`, làm tròn frame) qua `scene_cache::timeline`.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::Args;
use izumi_pipeline::scene_cache::{
    body_range, build_plan_file, custom_sources_for, plan_scenes, plan_timeline,
    renderer_fingerprint, round_ms, total_frames_of, verify_plan_file, write_plan_atomic,
    TimelineInput,
};
use serde_json::{Map, Value};

#[derive(Debug, Args)]
pub struct ScenePlanArgs {
    /// visuals.json của bài
    #[arg(long, required_unless_present = "verify", conflicts_with = "verify")]
    pub visuals: Option<PathBuf>,

    /// project.json của bài (phụ đề là các cue)
    #[arg(long, required_unless_present = "verify", conflicts_with = "verify")]
    pub project: Option<PathBuf>,

    /// Thư mục clip cảnh (`<hash>.mp4`)
    #[arg(long, required_unless_present = "verify", conflicts_with = "verify")]
    pub cache_dir: Option<PathBuf>,

    /// File plan đầu ra (ghi tạm rồi đổi tên)
    #[arg(long, required_unless_present = "verify", conflicts_with = "verify")]
    pub out: Option<PathBuf>,

    /// Thư mục `apps/opencut` (chứa `apps/intro/src` và `lessons/`)
    #[arg(long, default_value = "apps/opencut")]
    pub opencut_dir: PathBuf,

    /// Tỷ lệ khung: mặc định lấy từ visuals (`aspect: "9:16"` là dọc)
    #[arg(long, value_parser = ["16:9", "9:16"])]
    pub aspect: Option<String>,

    #[arg(long, default_value_t = 30)]
    pub fps: i64,

    /// Kiểm plan có sẵn với mã nguồn hiện tại (không sinh lại); lỗi nếu lệch
    #[arg(long, value_name = "PLAN")]
    pub verify: Option<PathBuf>,
}

pub fn run_scene_plan(args: ScenePlanArgs) -> ExitCode {
    match run(args) {
        Ok(summary) => {
            println!("{summary}");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("scene-plan: {message}");
            ExitCode::from(1)
        }
    }
}

fn run(args: ScenePlanArgs) -> Result<String, String> {
    let fingerprint = current_fingerprint(&args.opencut_dir)?;
    if let Some(plan_path) = &args.verify {
        let file = verify_plan_file(plan_path, &fingerprint).map_err(|e| e.to_string())?;
        return Ok(format!(
            "{{\"ok\":true,\"renderer_fingerprint\":\"{}\",\"scenes\":{}}}",
            file.renderer_fingerprint,
            file.scenes.len()
        ));
    }

    let visuals_path = args.visuals.as_deref().ok_or("thiếu --visuals")?;
    let project_path = args.project.as_deref().ok_or("thiếu --project")?;
    let cache_dir = args.cache_dir.as_deref().ok_or("thiếu --cache-dir")?;
    let out = args.out.as_deref().ok_or("thiếu --out")?;
    let visuals = read_json(visuals_path)?;
    let project = read_json(project_path)?;
    let project_map = project
        .as_object()
        .ok_or("project.json không phải đối tượng")?;

    let scenes = object_array(visuals.get("scenes"));
    let cues = object_array(project.get("subtitles"));
    let aspect = match args.aspect.as_deref() {
        Some(a) => a.to_string(),
        None if visuals.get("aspect").and_then(Value::as_str) == Some("9:16") => "9:16".to_string(),
        None => "16:9".to_string(),
    };
    let lesson_dir = project_path.parent().unwrap_or_else(|| Path::new("."));
    let opencut = args.opencut_dir.as_path();

    let (body_start, body_end) = body_range(project_map).map_err(|e| e.to_string())?;
    let duration = round_ms(body_end - body_start);
    let segments = plan_scenes(&cues, &scenes, body_start, duration).map_err(|e| e.to_string())?;
    let total_frames = total_frames_of(duration, args.fps);

    let input = TimelineInput {
        cues: &cues,
        segments: &segments,
        total_frames,
        aspect_ratio: &aspect,
        fps: args.fps,
        renderer_version: &fingerprint,
    };
    let plan = plan_timeline(
        &input,
        |hash: &str| {
            cache_dir
                .join(format!("{hash}.mp4"))
                .metadata()
                .is_ok_and(|m| m.is_file() && m.len() > 0)
        },
        |scene: &Map<String, Value>| custom_sources_for(scene, opencut, lesson_dir),
    );
    let file = build_plan_file(&plan, cache_dir, &fingerprint);
    write_plan_atomic(out, &file).map_err(|e| e.to_string())?;
    Ok(format!(
        "{{\"ok\":true,\"out\":\"{}\",\"scenes\":{},\"hits\":{},\"misses\":{},\"total_frames\":{}}}",
        out.display().to_string().replace('\\', "/"),
        file.scenes.len(),
        file.hits,
        file.misses,
        file.total_frames
    ))
}

/// Khóa phiên bản renderer: băm `apps/intro/src` cùng phiên bản Remotion trong `apps/intro/package.json`.
fn current_fingerprint(opencut_dir: &Path) -> Result<String, String> {
    let intro = opencut_dir.join("apps/intro");
    let package = read_json(&intro.join("package.json"))?;
    let remotion = ["dependencies", "devDependencies"]
        .iter()
        .find_map(|key| {
            package
                .get(*key)
                .and_then(|deps| deps.get("remotion"))
                .and_then(Value::as_str)
        })
        .ok_or("apps/intro/package.json thiếu remotion")?
        .to_string();
    renderer_fingerprint(&intro.join("src"), &remotion)
        .map_err(|e| format!("băm apps/intro/src: {e}"))
}

fn read_json(path: &Path) -> Result<Value, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("đọc {}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("JSON {}: {e}", path.display()))
}

fn object_array(value: Option<&Value>) -> Vec<Map<String, Value>> {
    value
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|v| v.as_object().cloned())
                .collect()
        })
        .unwrap_or_default()
}
