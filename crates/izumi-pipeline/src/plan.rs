use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;

/// Matches `BRAND_INTRO_SECONDS` in `4_build.py`.
pub const BRAND_INTRO_SECONDS: u64 = 6;
/// Matches `MICRO_LESSON_THRESHOLD_S` in `4_build.py`.
pub const MICRO_LESSON_THRESHOLD_S: f64 = 120.0;

/// Build stage matching `4_build.py --stage`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BuildStage {
    #[serde(alias = "all")]
    Full,
    Preview,
    AudioOnly,
}

/// Runtime paths and executables used to construct a `BuildPlan`.
#[derive(Debug, Clone)]
pub struct PlanEnv {
    pub repo_dir: PathBuf,
    pub python_bin: String,
    pub bun_bin: String,
    pub node_bin: String,
}

impl PlanEnv {
    pub fn intro_app_dir(&self) -> PathBuf {
        self.repo_dir.join("apps").join("intro")
    }
}

/// Nguồn sinh `.visuals.json` của bài (Chặng 8 thuần Rust: chỉ còn `visuals.toml`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VisualsSource {
    /// Tự động dùng `visuals.toml`.
    #[default]
    Auto,
    /// Bắt buộc có `visuals.toml` trên đĩa (báo lỗi nếu thiếu).
    Toml,
}

/// Options for `build_lesson_plan`.
#[derive(Debug, Clone)]
pub struct PlanOptions {
    pub stage: BuildStage,
    pub title_override: Option<String>,
    pub level: String,
    pub visuals: VisualsSource,
    /// Gộp bước `dom audit` + `preview` thành một bước `audit preview` (dùng chung 1 Chromium).
    pub combined_audit_preview: bool,
}

impl Default for PlanOptions {
    fn default() -> Self {
        Self {
            stage: BuildStage::Full,
            title_override: None,
            level: "N5".to_string(),
            visuals: VisualsSource::Auto,
            combined_audit_preview: false,
        }
    }
}

/// A single executable step in a lesson build plan (Chặng 1 · Mục 1.1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Step {
    pub label: String,
    pub program: String,
    #[serde(default)]
    pub args: Vec<String>,
    pub cwd: PathBuf,
    #[serde(default)]
    pub needs_gpu: bool,
    /// Per-step timeout in seconds (defaults to 900s if omitted).
    #[serde(default = "default_step_timeout_s")]
    pub timeout_s: u64,
    #[serde(default)]
    pub inputs: Vec<PathBuf>,
    #[serde(default)]
    pub outputs: Vec<PathBuf>,
    /// Nếu có: bước chạy trong tiến trình Rust thay vì spawn `program` (Chặng 2 · Mục 2.1).
    /// `program`/`args` vẫn mô tả lệnh Python tương đương, để plan có thể so với golden Python.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub native: Option<NativeStep>,
}

/// Bước được chạy trong tiến trình. Không spawn subprocess.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum NativeStep {
    /// `izumi_gate::run_coder_gate` trên thư mục bài. Tương đương `pipeline/3_gate_coder.py`.
    ///
    /// Là mặc định của `build_lesson_plan` từ khi parity tổng (`parity_full`, 24 ca) xanh:
    /// approval hash, độ phủ storyboard, lane factory, cú pháp và các luật TSX đều đã được port.
    /// Thoát 1 khi FAIL như Python. Python vẫn là đường dự phòng bằng `native_gate_coder_step`
    /// không dùng; xem README, mục Chặng 2.
    GateCoder { lesson_dir: PathBuf },
    /// Dựng mp4 bằng `opencut-render` trong tiến trình, NGAY TRƯỚC bước subprocess mang nó (Mục 5.2).
    /// Bước subprocess giữ nguyên `program`/`args` (golden không đổi) và nhận biến
    /// `IZUMI_NATIVE_RENDERED_MP4=<output>` để Python chỉ chạy tiếp qc/Short/manifest.
    /// Không bật feature `native-render` thì bỏ qua: Python tự render như trước.
    OpencutRender { project: PathBuf, output: PathBuf },
    /// Dịch `visuals.toml` (Mục 4.6): gate `izumi_vislib::visuals_toml::check`, rồi ghi `<bai>.visuals.json`.
    /// Log vào `<bai>/_logs/vislib_toml.log`: JSON lines và một dòng tóm tắt.
    VislibToml {
        lesson_dir: PathBuf,
        name: String,
        public_dir: PathBuf,
    },
    /// Nối intro logo với intro của bài (`izumi_media::brand::concat`).
    BrandConcat {
        brand_dir: PathBuf,
        clip: PathBuf,
        out: PathBuf,
    },
    /// Trộn nhạc nền và hiệu ứng (`izumi_media::mix::mix`). File mốc vắng thì bỏ qua.
    Mix {
        audio_dir: PathBuf,
        video: PathBuf,
        out: PathBuf,
        mood: String,
        bgm_delay_s: u32,
        /// Tiền tố `<bai>` của các file `.markers.json`, `.ink-events.json`, `.sfx-events.json`.
        events: Option<PathBuf>,
    },
    /// Kiểm video cuối (`izumi_media::video_qc`); không đạt thì bước lỗi.
    QcVideo { video: PathBuf, short: bool },
    /// Sinh ảnh/SFX qua IMEJI v2 (`assets2b::run`); bước này tự xin GPU lease.
    Assets2b {
        lesson_dir: PathBuf,
        repo_dir: PathBuf,
    },
    /// Gắn logo góc, Short thêm intro dọc (`izumi_media::brand::apply`).
    BrandApply {
        brand_dir: PathBuf,
        video: PathBuf,
        out: PathBuf,
        short: bool,
    },
    /// Sinh `<name>.thumb.json` và dựng `<name>.thumb.png` qua `thumbnail::render_thumbnail`.
    Thumbnail {
        lesson_dir: PathBuf,
        intro_app: PathBuf,
        repo_dir: PathBuf,
        node_bin: String,
        name: String,
        title: String,
        is_short: bool,
    },
    /// Dựng một shot Blender qua `blender::run_one_shot` (cache `scene_cache` + GPU lease).
    BlenderShot {
        lesson_dir: PathBuf,
        spec_path: PathBuf,
        repo_dir: PathBuf,
        python_bin: String,
    },
    /// Chạy bước `tts` trong tiến trình Rust (`tts_stage::run_tts_stage`).
    Tts {
        lesson_dir: PathBuf,
        repo_dir: PathBuf,
        node_bin: String,
        name: String,
        title: String,
        level: String,
    },
    /// Chạy bước `scenes` trong tiến trình Rust (`scenes_stage::run_scenes_stage`).
    Scenes {
        lesson_dir: PathBuf,
        repo_dir: PathBuf,
        node_bin: String,
        name: String,
        intro_clip: Option<PathBuf>,
        outro_clip: Option<PathBuf>,
        preview: bool,
    },
}

/// Bước `vislib_toml` (native): thay cho `gate coder` + `make_visuals` khi bài dùng `visuals.toml`.
pub fn native_vislib_toml_step(lesson_dir: &Path, name: &str, public_dir: &Path) -> Step {
    Step {
        label: "vislib_toml".to_string(),
        program: "izumi-vislib".to_string(),
        args: vec![lesson_dir.join("visuals.toml").display().to_string()],
        cwd: lesson_dir.to_path_buf(),
        needs_gpu: false,
        timeout_s: step_timeout_s("vislib_toml"),
        inputs: Vec::new(),
        outputs: Vec::new(),
        native: Some(NativeStep::VislibToml {
            lesson_dir: lesson_dir.to_path_buf(),
            name: name.to_string(),
            public_dir: public_dir.to_path_buf(),
        }),
    }
}

/// Xác nhận nguồn visuals thuần Rust (`visuals.toml`).
pub fn resolve_visuals_source(lesson_dir: &Path, choice: VisualsSource) -> Result<bool, PlanError> {
    let has_toml = lesson_dir.join("visuals.toml").is_file();
    match choice {
        VisualsSource::Toml if !has_toml => Err(PlanError::Validation(format!(
            "{}: không có visuals.toml (đã chọn --visuals toml)",
            lesson_dir.display()
        ))),
        VisualsSource::Auto | VisualsSource::Toml => Ok(true),
    }
}

/// Bước "gate coder" dạng native (`izumi_gate::run_coder_gate`).
pub fn native_gate_coder_step(_py: &str, repo: &Path, lesson_dir: &Path) -> Step {
    Step {
        label: "gate coder".to_string(),
        program: "izumi-gate".to_string(),
        args: vec!["coder".to_string(), lesson_dir.display().to_string()],
        cwd: repo.to_path_buf(),
        needs_gpu: false,
        timeout_s: step_timeout_s("gate coder"),
        inputs: Vec::new(),
        outputs: Vec::new(),
        native: Some(NativeStep::GateCoder {
            lesson_dir: lesson_dir.to_path_buf(),
        }),
    }
}

fn default_step_timeout_s() -> u64 {
    900
}

/// Ordered sequence of steps for building one lesson.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildPlan {
    pub lesson_id: String,
    pub stage: BuildStage,
    pub steps: Vec<Step>,
}

/// Difference between a generated Rust plan and a Python golden `plan.<stage>.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanDiff {
    pub step_index: usize,
    pub field: &'static str,
    pub golden: String,
    pub actual: String,
}

#[derive(Debug, Error)]
pub enum PlanError {
    #[error("failed to read plan file '{path}': {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("invalid plan JSON in '{path}': {source}")]
    Json {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },

    #[error("plan validation error: {0}")]
    Validation(String),

    #[error("step label '{0}' not found in build plan")]
    StepNotFound(String),
}

/// Wire schema produced by `python pipeline/4_build.py --plan-json`.
#[derive(Debug, Deserialize)]
struct PythonGoldenPlan {
    lesson: String,
    stage: BuildStage,
    steps: Vec<PythonGoldenStep>,
}

#[derive(Debug, Deserialize)]
struct PythonGoldenStep {
    label: String,
    cmd: Vec<String>,
    cwd: PathBuf,
    needs_gpu: bool,
}

/// A whole 1080p lecture can render for more than an hour.
const SCENES_TIMEOUT_S: u64 = 7200;
const RENDER_TIMEOUT_S: u64 = 3600;
const OTHER_TIMEOUT_S: u64 = 900;

/// Matches `_step_timeout_s` in `4_build.py`, except that `scenes` gets two hours.
///
/// `IZUMI_RENDER_TIMEOUT_S` overrides the limit of every rendering step.
pub fn step_timeout_s(label: &str) -> u64 {
    let render_override = std::env::var("IZUMI_RENDER_TIMEOUT_S").ok();
    step_timeout_with(label, render_override.as_deref())
}

fn step_timeout_with(label: &str, render_override: Option<&str>) -> u64 {
    let low = label.to_ascii_lowercase();
    let default = if low == "scenes" {
        SCENES_TIMEOUT_S
    } else if low.starts_with("blender ")
        || low.contains("render")
        || low.contains("remotion")
        || low.contains("mix")
    {
        RENDER_TIMEOUT_S
    } else {
        return OTHER_TIMEOUT_S;
    };
    render_override
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|&s| s > 0)
        .unwrap_or(default)
}

fn read_json_file(path: &Path) -> Option<Value> {
    let raw = fs::read_to_string(path).ok()?;
    let clean = raw.strip_prefix('\u{FEFF}').unwrap_or(&raw);
    serde_json::from_str::<Value>(clean).ok()
}

/// Matches `_title` in `4_build.py`.
pub fn read_lesson_title(lesson_dir: &Path, lesson_name: &str) -> String {
    let sb = lesson_dir.join("storyboard.json");
    if let Some(val) = read_json_file(&sb) {
        if let Some(title) = val.get("title").and_then(Value::as_str) {
            if !title.is_empty() {
                return title.to_string();
            }
        }
    }
    lesson_name.to_string()
}

/// Matches `_has_imeji_prompts` in `4_build.py`.
pub fn has_imeji_prompts(lesson_dir: &Path) -> bool {
    let Some(data) = read_json_file(&lesson_dir.join("storyboard.json")) else {
        return false;
    };
    let is_truthy_prompt = |obj: &Value| -> bool {
        ["image_prompt", "image_prompts", "sfx_prompts"]
            .iter()
            .any(|k| match obj.get(*k) {
                Some(Value::String(s)) => !s.is_empty(),
                Some(Value::Array(a)) => !a.is_empty(),
                Some(Value::Object(m)) => !m.is_empty(),
                Some(Value::Bool(b)) => *b,
                Some(Value::Number(_)) => true,
                _ => false,
            })
    };
    if is_truthy_prompt(&data) {
        return true;
    }
    data.get("scenes")
        .and_then(Value::as_array)
        .is_some_and(|scenes| scenes.iter().any(is_truthy_prompt))
}

/// Matches `_bgm_mood` in `4_build.py`.
pub fn read_bgm_mood(lesson_dir: &Path) -> String {
    let Some(data) = read_json_file(&lesson_dir.join("storyboard.json")) else {
        return "long".to_string();
    };
    if let Some(bgm) = data.get("bgm").and_then(Value::as_str) {
        let trimmed = bgm.trim();
        if !trimmed.is_empty() && !trimmed.contains(' ') && trimmed.chars().count() <= 48 {
            return trimmed.to_string();
        }
    }
    "long".to_string()
}

/// Bài ngắn (bỏ brand intro) hay không; `project.yaml` là nguồn quyết định.
///
/// `skip_brand_intro: true` hoặc `target_duration_s` trong `project.yaml` khóa kết quả,
/// thời lượng đo sau TTS không lật lại được kế hoạch. Chỉ khi `project.yaml` không khai
/// mới đọc `.audio_manifest.json` / `.timeline.json`. Chặt hơn `_is_micro_lesson` của
/// `4_build.py`: không có nguồn nào thì báo lỗi thay vì coi là bài dài.
///
/// # Errors
/// [`PlanError::Validation`] khi `target_duration_s` không phải số dương, hoặc không có
/// nguồn thời lượng nào.
pub fn is_micro_lesson(lesson_dir: &Path, lesson_name: &str) -> Result<bool, PlanError> {
    let mut target = None;
    if let Ok(raw) = fs::read_to_string(lesson_dir.join("project.yaml")) {
        let clean = raw.strip_prefix('\u{FEFF}').unwrap_or(&raw);
        // Chỉ khóa ở cột 0: khóa lồng trong khối khác không phải thiết lập của bài.
        for line in clean.lines().filter(|l| !l.starts_with([' ', '\t', '#'])) {
            let Some((key, value)) = line.split_once(':') else {
                continue;
            };
            let value = value.split(" #").next().unwrap_or_default();
            let value = value.trim().trim_matches(['"', '\'']);
            match key.trim() {
                "skip_brand_intro" if value.eq_ignore_ascii_case("true") => return Ok(true),
                "target_duration_s" => {
                    let seconds = value.parse::<f64>().ok().filter(|d| *d > 0.0);
                    target = Some(seconds.ok_or_else(|| {
                        PlanError::Validation(format!(
                            "project.yaml: target_duration_s phải là số dương, đang là '{value}'"
                        ))
                    })?);
                }
                _ => {}
            }
        }
    }
    if let Some(seconds) = target {
        return Ok(seconds < MICRO_LESSON_THRESHOLD_S);
    }

    for suffix in [".audio_manifest.json", ".timeline.json"] {
        let cand = lesson_dir.join(format!("{lesson_name}{suffix}"));
        let Some(data) = read_json_file(&cand) else {
            continue;
        };
        let total = data
            .get("total_duration_s")
            .and_then(Value::as_f64)
            .or_else(|| data.get("duration_s").and_then(Value::as_f64));
        if let Some(seconds) = total.filter(|d| *d > 0.0) {
            return Ok(seconds < MICRO_LESSON_THRESHOLD_S);
        }
    }
    Err(PlanError::Validation(format!(
        "không biết thời lượng bài '{lesson_name}': thêm target_duration_s vào project.yaml"
    )))
}

/// Matches `_blender_shots` in `4_build.py`.
pub fn find_blender_shots(lesson_dir: &Path) -> Vec<PathBuf> {
    let dir = lesson_dir.join("blender_shots");
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut shots: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().and_then(|e| e.to_str()) == Some("json"))
        .collect();
    shots.sort();
    shots
}

/// Matches `_short_cue` in `4_build.py`: returns `cue` of first scene with `template == "grammar"`.
pub fn read_short_grammar_cue(short_visuals: &Path) -> Result<Option<i64>, PlanError> {
    let raw = fs::read_to_string(short_visuals).map_err(|source| PlanError::Io {
        path: short_visuals.to_path_buf(),
        source,
    })?;
    let clean = raw.strip_prefix('\u{FEFF}').unwrap_or(&raw);
    let data: Value = serde_json::from_str(clean).map_err(|source| PlanError::Json {
        path: short_visuals.to_path_buf(),
        source,
    })?;
    let found = data
        .get("scenes")
        .and_then(Value::as_array)
        .and_then(|scenes| {
            scenes.iter().find_map(|sc| {
                if sc.get("template").and_then(Value::as_str) == Some("grammar") {
                    sc.get("cue").and_then(Value::as_i64)
                } else {
                    None
                }
            })
        });
    Ok(found)
}

/// Ports `_existing_only` from `4_build.py`: drops optional mix flags whose target file is absent.
pub fn filter_existing_mix_args(step: &Step) -> Step {
    if step.label != "mix" {
        // CLONE_REASON: trả về Step sở hữu đồng nhất kiểu với nhánh lọc mix
        return step.clone();
    }
    let mut filtered = Vec::with_capacity(step.args.len());
    let mut idx = 0;
    while idx < step.args.len() {
        let arg = &step.args[idx];
        let is_opt_flag = matches!(arg.as_str(), "--markers" | "--ink-events" | "--sfx-events");
        if is_opt_flag && idx + 1 < step.args.len() {
            if Path::new(&step.args[idx + 1]).is_file() {
                // CLONE_REASON: giữ lại cặp cờ hợp lệ vào Vec<String> mới
                filtered.push(arg.clone());
                // CLONE_REASON: giữ lại giá trị đường dẫn vào Vec<String> mới
                filtered.push(step.args[idx + 1].clone());
            }
            idx += 2;
        } else {
            // CLONE_REASON: sao chép tham số còn lại sang Vec<String> mới
            filtered.push(arg.clone());
            idx += 1;
        }
    }
    Step {
        // CLONE_REASON: Step sở hữu các trường metadata
        label: step.label.clone(),
        // CLONE_REASON: Step sở hữu program
        program: step.program.clone(),
        args: filtered,
        // CLONE_REASON: Step sở hữu cwd
        cwd: step.cwd.clone(),
        needs_gpu: step.needs_gpu,
        timeout_s: step.timeout_s,
        // CLONE_REASON: Step sở hữu inputs
        inputs: step.inputs.clone(),
        // CLONE_REASON: Step sở hữu outputs
        outputs: step.outputs.clone(),
        // CLONE_REASON: Step sở hữu native (bản sao của bước gốc)
        native: step.native.clone(),
    }
}

fn push_step(
    steps: &mut Vec<Step>,
    label: impl Into<String>,
    program: &str,
    args: Vec<String>,
    cwd: &Path,
    needs_gpu: bool,
) {
    let label_str = label.into();
    let timeout_s = step_timeout_s(&label_str);
    steps.push(Step {
        label: label_str,
        program: program.to_string(),
        args,
        cwd: cwd.to_path_buf(),
        needs_gpu,
        timeout_s,
        inputs: Vec::new(),
        outputs: Vec::new(),
        native: None,
    });
}

/// Chuyển bước vừa thêm sang chạy trong tiến trình; `program`/`args` giữ để so golden Python.
fn set_native(steps: &mut [Step], native: NativeStep) {
    if let Some(step) = steps.last_mut() {
        step.native = Some(native);
    }
}

fn script_args(repo_dir: &Path, relative: &str, extra: &[String]) -> Vec<String> {
    let mut out = Vec::with_capacity(1 + extra.len());
    let mut script_path = repo_dir.to_path_buf();
    for part in relative.split('/') {
        script_path.push(part);
    }
    out.push(script_path.display().to_string());
    out.extend(extra.iter().cloned());
    out
}

/// Port of `_build_steps_meta` from `apps/opencut/pipeline/4_build.py` (Chặng 1 · Mục 1.1).
pub fn build_lesson_plan(
    lesson_dir: &Path,
    env: &PlanEnv,
    opts: &PlanOptions,
) -> Result<BuildPlan, PlanError> {
    let name = lesson_dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| PlanError::Validation("lesson_dir has no valid folder name".to_string()))?;

    let title = opts
        .title_override
        .as_deref()
        .filter(|t| !t.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| read_lesson_title(lesson_dir, &name));

    let at = |suffix: &str| {
        lesson_dir
            .join(format!("{name}{suffix}"))
            .display()
            .to_string()
    };
    let repo = &env.repo_dir;
    let intro_app = env.intro_app_dir();
    let py = env.python_bin.as_str();
    let bun = env.bun_bin.as_str();
    let node = env.node_bin.as_str();

    let ptc_base = script_args(
        repo,
        "scripts/opencut_ptc.py",
        &[
            "lesson".to_string(),
            "--out".to_string(),
            lesson_dir.display().to_string(),
            "--name".to_string(),
            // CLONE_REASON: phần tử lệnh Vec<String> sở hữu tên bài
            name.clone(),
            "--title".to_string(),
            // CLONE_REASON: phần tử lệnh Vec<String> sở hữu tiêu đề
            title.clone(),
            "--level".to_string(),
            // CLONE_REASON: phần tử lệnh Vec<String> sở hữu cấp độ
            opts.level.clone(),
            "--script".to_string(),
            at(".script.vi.txt"),
            "--visuals".to_string(),
            at(".visuals.json"),
            "--karaoke".to_string(),
        ],
    );

    let micro = is_micro_lesson(lesson_dir, &name)?;
    let intro_clip = if micro {
        at(".intro.mp4")
    } else {
        at(".brand-intro.mp4")
    };
    let bgm_delay_str = if micro {
        "0".to_string()
    } else {
        BRAND_INTRO_SECONDS.to_string()
    };
    let clips = [
        "--intro".to_string(),
        intro_clip,
        "--outro".to_string(),
        at(".outro.mp4"),
    ];

    let mut steps = Vec::with_capacity(22);
    let brand_dir = repo.join("assets").join("brand");
    let file = |suffix: &str| lesson_dir.join(format!("{name}{suffix}"));
    let audio_dir = repo.join("assets").join("audio");

    let _use_toml = resolve_visuals_source(lesson_dir, opts.visuals)?;

    // Optional: imeji assets
    if has_imeji_prompts(lesson_dir) {
        push_step(
            &mut steps,
            "imeji assets",
            py,
            script_args(
                repo,
                "pipeline/2b_gen_assets.py",
                &[lesson_dir.display().to_string()],
            ),
            repo,
            true,
        );
        set_native(
            &mut steps,
            NativeStep::Assets2b {
                lesson_dir: lesson_dir.to_path_buf(),
                repo_dir: repo.to_path_buf(),
            },
        );
    }

    // Optional: blender shots
    let blender_cli = repo
        .parent()
        .and_then(Path::parent)
        .unwrap_or(repo)
        .join("packages")
        .join("izumi_blender")
        .join("cli.py");
    for spec_path in find_blender_shots(lesson_dir) {
        let stem = spec_path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "shot".to_string());
        let out_mp4 = intro_app
            .join("public")
            .join("blender-shots")
            .join(&name)
            .join(format!("{stem}.mp4"));
        push_step(
            &mut steps,
            format!("blender {stem}"),
            py,
            vec![
                blender_cli.display().to_string(),
                "shot".to_string(),
                "--spec".to_string(),
                spec_path.display().to_string(),
                "--out".to_string(),
                out_mp4.display().to_string(),
            ],
            repo,
            true,
        );
        set_native(
            &mut steps,
            NativeStep::BlenderShot {
                lesson_dir: lesson_dir.to_path_buf(),
                spec_path,
                repo_dir: repo.to_path_buf(),
                python_bin: py.to_string(),
            },
        );
    }

    // 2. vislib_toml (chạy SAU imeji assets & blender shots để asset đã có trên đĩa)
    steps.push(native_vislib_toml_step(
        lesson_dir,
        &name,
        &intro_app.join("public"),
    ));

    // 3. tts
    // CLONE_REASON: ptc_base dùng chung cho 3 bước tts, scenes và render
    let mut tts_args = ptc_base.clone();
    tts_args.push("--stage".to_string());
    tts_args.push("tts".to_string());
    push_step(&mut steps, "tts", py, tts_args, repo, false);
    set_native(
        &mut steps,
        NativeStep::Tts {
            lesson_dir: lesson_dir.to_path_buf(),
            repo_dir: repo.to_path_buf(),
            node_bin: node.to_string(),
            // CLONE_REASON: NativeStep::Tts sở hữu name, title và level
            name: name.clone(),
            // CLONE_REASON: NativeStep::Tts sở hữu title
            title: title.clone(),
            // CLONE_REASON: NativeStep::Tts sở hữu level
            level: opts.level.clone(),
        },
    );

    // 4-7. intro & outro voice + render
    for kind in ["intro", "outro"] {
        push_step(
            &mut steps,
            format!("{kind} voice"),
            bun,
            vec![
                "run".to_string(),
                "scripts/speak.ts".to_string(),
                at(&format!(".{kind}.json")),
            ],
            &intro_app,
            false,
        );
        push_step(
            &mut steps,
            format!("{kind} render"),
            bun,
            vec![
                "run".to_string(),
                "scripts/render.ts".to_string(),
                format!("scenes/{name}.{kind}.props.json"),
                "-o".to_string(),
                at(&format!(".{kind}.mp4")),
            ],
            &intro_app,
            true,
        );
    }

    // 8. brand intro (non-micro lessons only)
    if !micro {
        push_step(
            &mut steps,
            "brand intro",
            py,
            script_args(
                repo,
                "scripts/brand_intro.py",
                &[
                    "concat".to_string(),
                    at(".intro.mp4"),
                    "-o".to_string(),
                    at(".brand-intro.mp4"),
                ],
            ),
            repo,
            false,
        );
        set_native(
            &mut steps,
            NativeStep::BrandConcat {
                // CLONE_REASON: brand_dir dùng lại cho bước logo góc
                brand_dir: brand_dir.clone(),
                clip: file(".intro.mp4"),
                out: file(".brand-intro.mp4"),
            },
        );
    }

    // 9. scenes
    // CLONE_REASON: ptc_base dùng chung cho bước scenes và render
    let mut scenes_args = ptc_base.clone();
    scenes_args.extend(clips.iter().cloned());
    scenes_args.push("--stage".to_string());
    scenes_args.push("scenes".to_string());
    push_step(&mut steps, "scenes", py, scenes_args, repo, false);
    let intro_file = file(if micro {
        ".intro.mp4"
    } else {
        ".brand-intro.mp4"
    });
    set_native(
        &mut steps,
        NativeStep::Scenes {
            lesson_dir: lesson_dir.to_path_buf(),
            repo_dir: repo.to_path_buf(),
            node_bin: node.to_string(),
            // CLONE_REASON: NativeStep::Scenes sở hữu name
            name: name.clone(),
            intro_clip: Some(intro_file),
            outro_clip: Some(file(".outro.mp4")),
            preview: opts.stage == BuildStage::Preview,
        },
    );

    if opts.combined_audit_preview {
        // 10+11 (gộp). audit preview: dùng chung một Chromium cho DOM audit và preview.
        push_step(
            &mut steps,
            "audit preview",
            node,
            vec![
                "scripts/lesson.ts".to_string(),
                "audit-preview".to_string(),
                at(".visuals.json"),
                at(".project.json"),
                "--sample".to_string(),
                "-o".to_string(),
                lesson_dir.join("_preview").display().to_string(),
            ],
            &intro_app,
            true,
        );
    } else {
        // 10. dom audit
        push_step(
            &mut steps,
            "dom audit",
            node,
            vec![
                "scripts/lesson.ts".to_string(),
                "check".to_string(),
                at(".visuals.json"),
                at(".project.json"),
                "--audit-mode".to_string(),
            ],
            &intro_app,
            false,
        );

        // 11. preview
        push_step(
            &mut steps,
            "preview",
            node,
            vec![
                "scripts/lesson.ts".to_string(),
                "preview".to_string(),
                at(".visuals.json"),
                at(".project.json"),
                "--sample".to_string(),
                "-o".to_string(),
                lesson_dir.join("_preview").display().to_string(),
            ],
            &intro_app,
            true,
        );
    }

    if opts.stage == BuildStage::Preview {
        return Ok(BuildPlan {
            lesson_id: name,
            stage: opts.stage,
            steps,
        });
    }

    // 12. render
    let mut render_args = ptc_base;
    render_args.extend(clips);
    render_args.push("--render".to_string());
    // Do not pass `--scene-cache` alongside `--karaoke` (`opencut_ptc.py` rejects both).
    push_step(&mut steps, "render", py, render_args, repo, true);
    // Mục 5.2: mp4 do opencut-render dựng trước bước này (chỉ khi bật feature `native-render`).
    if let Some(render_step) = steps.last_mut() {
        render_step.native = Some(NativeStep::OpencutRender {
            project: lesson_dir.join(format!("{name}.project.json")),
            output: lesson_dir.join(format!("{name}.mp4")),
        });
    }

    // 13. mix
    let mood = read_bgm_mood(lesson_dir);
    let mix_args = script_args(
        repo,
        "scripts/lesson_audio.py",
        &[
            "mix".to_string(),
            at(".mp4"),
            "--mood".to_string(),
            // CLONE_REASON: mood còn dùng cho bước native bên dưới
            mood.clone(),
            "--bgm-delay".to_string(),
            bgm_delay_str,
            "--markers".to_string(),
            at(".markers.json"),
            "--ink-events".to_string(),
            at(".ink-events.json"),
            "--sfx-events".to_string(),
            at(".sfx-events.json"),
            "-o".to_string(),
            at(".mixed.mp4"),
        ],
    );
    push_step(&mut steps, "mix", py, mix_args, repo, false);
    set_native(
        &mut steps,
        NativeStep::Mix {
            // CLONE_REASON: audio_dir dùng lại cho Short
            audio_dir: audio_dir.clone(),
            video: file(".mp4"),
            out: file(".mixed.mp4"),
            mood,
            bgm_delay_s: if micro { 0 } else { BRAND_INTRO_SECONDS as u32 },
            events: Some(lesson_dir.join(&name)),
        },
    );

    // 14. corner logo
    push_step(
        &mut steps,
        "corner logo",
        py,
        script_args(
            repo,
            "scripts/brand_intro.py",
            &[
                "apply".to_string(),
                at(".mixed.mp4"),
                "-o".to_string(),
                at(".final.mp4"),
            ],
        ),
        repo,
        false,
    );
    set_native(
        &mut steps,
        NativeStep::BrandApply {
            // CLONE_REASON: brand_dir dùng lại cho Short
            brand_dir: brand_dir.clone(),
            video: file(".mixed.mp4"),
            out: file(".final.mp4"),
            short: false,
        },
    );

    // 15. qc video
    push_step(
        &mut steps,
        "qc video",
        py,
        script_args(
            repo,
            "scripts/lesson_qc.py",
            &["video".to_string(), at(".final.mp4")],
        ),
        repo,
        false,
    );

    set_native(
        &mut steps,
        NativeStep::QcVideo {
            video: file(".final.mp4"),
            short: false,
        },
    );

    // 16. thumbnail
    push_step(
        &mut steps,
        "thumbnail",
        py,
        script_args(
            repo,
            "scripts/opencut_ptc.py",
            &[
                "thumbnail".to_string(),
                "--out".to_string(),
                lesson_dir.display().to_string(),
                "--name".to_string(),
                // CLONE_REASON: tên bài cần giữ lại cho nhánh Short và BuildPlan
                name.clone(),
                "--title".to_string(),
                // CLONE_REASON: title dùng lại cho NativeStep::Thumbnail bên dưới
                title.clone(),
            ],
        ),
        repo,
        false,
    );
    set_native(
        &mut steps,
        NativeStep::Thumbnail {
            lesson_dir: lesson_dir.to_path_buf(),
            // CLONE_REASON: intro_app còn dùng cho bước Short phía sau
            intro_app: intro_app.clone(),
            repo_dir: repo.to_path_buf(),
            node_bin: node.to_string(),
            // CLONE_REASON: tên bài còn dùng cho nhánh Short và BuildPlan
            name: name.clone(),
            title,
            is_short: false,
        },
    );

    // 17-20. Optional Short pipeline
    let short_path = lesson_dir.join(format!("{name}.short.visuals.json"));
    if short_path.is_file() {
        let Some(cue) = read_short_grammar_cue(&short_path)? else {
            return Err(PlanError::Validation(format!(
                "{}: missing grammar scene cue for Short",
                short_path.display()
            )));
        };
        push_step(
            &mut steps,
            "short render",
            node,
            vec![
                "scripts/lesson.ts".to_string(),
                "short".to_string(),
                short_path.display().to_string(),
                at(".project.json"),
                "--grammar".to_string(),
                cue.to_string(),
                "-o".to_string(),
                at(".short.mp4"),
            ],
            &intro_app,
            true,
        );
        push_step(
            &mut steps,
            "short mix",
            py,
            script_args(
                repo,
                "scripts/lesson_audio.py",
                &[
                    "mix".to_string(),
                    at(".short.mp4"),
                    "--mood".to_string(),
                    "shorts".to_string(),
                    "-o".to_string(),
                    at(".short.mixed.mp4"),
                ],
            ),
            repo,
            false,
        );
        set_native(
            &mut steps,
            NativeStep::Mix {
                audio_dir,
                video: file(".short.mp4"),
                out: file(".short.mixed.mp4"),
                mood: "shorts".to_string(),
                bgm_delay_s: 0,
                events: None,
            },
        );
        push_step(
            &mut steps,
            "short logo",
            py,
            script_args(
                repo,
                "scripts/brand_intro.py",
                &[
                    "apply".to_string(),
                    at(".short.mixed.mp4"),
                    "-o".to_string(),
                    at(".short.final.mp4"),
                    "--short".to_string(),
                ],
            ),
            repo,
            false,
        );
        set_native(
            &mut steps,
            NativeStep::BrandApply {
                brand_dir,
                video: file(".short.mixed.mp4"),
                out: file(".short.final.mp4"),
                short: true,
            },
        );
        push_step(
            &mut steps,
            "short qc",
            py,
            script_args(
                repo,
                "scripts/lesson_qc.py",
                &[
                    "video".to_string(),
                    at(".short.final.mp4"),
                    "--short".to_string(),
                ],
            ),
            repo,
            false,
        );
        set_native(
            &mut steps,
            NativeStep::QcVideo {
                video: file(".short.final.mp4"),
                short: true,
            },
        );
    }

    Ok(BuildPlan {
        lesson_id: name,
        stage: opts.stage,
        steps,
    })
}

impl BuildPlan {
    pub fn load_from_json(path: &Path) -> Result<Self, PlanError> {
        let raw = fs::read_to_string(path).map_err(|source| PlanError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        let clean = raw.strip_prefix('\u{FEFF}').unwrap_or(&raw);
        let plan: Self = serde_json::from_str(clean).map_err(|source| PlanError::Json {
            path: path.to_path_buf(),
            source,
        })?;
        plan.validate()?;
        Ok(plan)
    }

    /// Load a golden `plan.<stage>.json` emitted by `python pipeline/4_build.py --plan-json`.
    pub fn load_python_golden(path: &Path) -> Result<Self, PlanError> {
        let raw = fs::read_to_string(path).map_err(|source| PlanError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        let clean = raw.strip_prefix('\u{FEFF}').unwrap_or(&raw);
        let parsed: PythonGoldenPlan =
            serde_json::from_str(clean).map_err(|source| PlanError::Json {
                path: path.to_path_buf(),
                source,
            })?;
        let mut steps = Vec::with_capacity(parsed.steps.len());
        for g_step in parsed.steps {
            let mut iter = g_step.cmd.into_iter();
            let program = iter.next().ok_or_else(|| {
                PlanError::Validation(format!("golden step '{}' has empty cmd", g_step.label))
            })?;
            let args: Vec<String> = iter.collect();
            let timeout_s = step_timeout_s(&g_step.label);
            steps.push(Step {
                label: g_step.label,
                program,
                args,
                cwd: g_step.cwd,
                needs_gpu: g_step.needs_gpu,
                timeout_s,
                inputs: Vec::new(),
                outputs: Vec::new(),
                native: None,
            });
        }
        let plan = Self {
            lesson_id: parsed.lesson,
            stage: parsed.stage,
            steps,
        };
        plan.validate()?;
        Ok(plan)
    }

    pub fn validate(&self) -> Result<(), PlanError> {
        if self.lesson_id.trim().is_empty() {
            return Err(PlanError::Validation(
                "lesson_id must not be empty".to_string(),
            ));
        }
        if self.steps.is_empty() {
            return Err(PlanError::Validation(
                "build plan must contain at least one step".to_string(),
            ));
        }
        let mut seen_labels: HashSet<&str> = HashSet::with_capacity(self.steps.len());
        for (idx, step) in self.steps.iter().enumerate() {
            if step.label.trim().is_empty() {
                return Err(PlanError::Validation(format!(
                    "steps[{idx}].label must not be empty"
                )));
            }
            if !seen_labels.insert(step.label.as_str()) {
                return Err(PlanError::Validation(format!(
                    "duplicate step label '{}'",
                    step.label
                )));
            }
            if step.program.trim().is_empty() {
                return Err(PlanError::Validation(format!(
                    "steps[{idx}] ('{}').program must not be empty",
                    step.label
                )));
            }
            if step.timeout_s == 0 {
                return Err(PlanError::Validation(format!(
                    "steps[{idx}] ('{}').timeout_s must be > 0",
                    step.label
                )));
            }
        }
        Ok(())
    }

    /// Return slice of steps starting from `from_label` (implements `--from <step>`).
    pub fn slice_from(&self, from_label: &str) -> Result<&[Step], PlanError> {
        let pos = self
            .steps
            .iter()
            .position(|s| s.label.eq_ignore_ascii_case(from_label))
            .ok_or_else(|| PlanError::StepNotFound(from_label.to_string()))?;
        Ok(&self.steps[pos..])
    }

    /// Compare this plan against a Python golden plan (Mục 1.1 parity check).
    pub fn diff_against_golden(&self, golden: &Self) -> Vec<PlanDiff> {
        let mut diffs = Vec::new();
        if self.steps.len() != golden.steps.len() {
            diffs.push(PlanDiff {
                step_index: 0,
                field: "steps.len",
                golden: golden.steps.len().to_string(),
                actual: self.steps.len().to_string(),
            });
        }
        for (idx, (g, a)) in golden.steps.iter().zip(self.steps.iter()).enumerate() {
            if g.label != a.label {
                diffs.push(PlanDiff {
                    step_index: idx,
                    field: "label",
                    // CLONE_REASON: PlanDiff sở hữu chuỗi để báo cáo sau khi mượn xong
                    golden: g.label.clone(),
                    // CLONE_REASON: PlanDiff sở hữu chuỗi để báo cáo sau khi mượn xong
                    actual: a.label.clone(),
                });
            }
            if g.program != a.program {
                diffs.push(PlanDiff {
                    step_index: idx,
                    field: "program",
                    // CLONE_REASON: PlanDiff sở hữu chuỗi để báo cáo sau khi mượn xong
                    golden: g.program.clone(),
                    // CLONE_REASON: PlanDiff sở hữu chuỗi để báo cáo sau khi mượn xong
                    actual: a.program.clone(),
                });
            }
            if g.args != a.args {
                diffs.push(PlanDiff {
                    step_index: idx,
                    field: "args",
                    golden: format!("{:?}", g.args),
                    actual: format!("{:?}", a.args),
                });
            }
            if g.cwd != a.cwd {
                diffs.push(PlanDiff {
                    step_index: idx,
                    field: "cwd",
                    golden: g.cwd.display().to_string(),
                    actual: a.cwd.display().to_string(),
                });
            }
            if g.needs_gpu != a.needs_gpu {
                diffs.push(PlanDiff {
                    step_index: idx,
                    field: "needs_gpu",
                    golden: g.needs_gpu.to_string(),
                    actual: a.needs_gpu.to_string(),
                });
            }
        }
        diffs
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scenes_gets_two_hours_unless_overridden() {
        assert_eq!(step_timeout_with("scenes", None), 7200);
        assert_eq!(step_timeout_with("short render", None), 3600);
        assert_eq!(step_timeout_with("qc video", None), 900);
        assert_eq!(step_timeout_with("scenes", Some("10000")), 10_000);
        assert_eq!(step_timeout_with("mix", Some("60")), 60);
        assert_eq!(step_timeout_with("qc video", Some("60")), 900);
        assert_eq!(step_timeout_with("scenes", Some("0")), 7200);
        assert_eq!(step_timeout_with("scenes", Some("abc")), 7200);
    }

    fn sample_step(label: &str, needs_gpu: bool) -> Step {
        Step {
            label: label.to_string(),
            program: "python".to_string(),
            args: vec!["script.py".to_string()],
            cwd: PathBuf::from("."),
            needs_gpu,
            timeout_s: 600,
            inputs: Vec::new(),
            outputs: Vec::new(),
            native: None,
        }
    }

    fn sample_plan() -> BuildPlan {
        BuildPlan {
            lesson_id: "try-n2-96-99".to_string(),
            stage: BuildStage::Full,
            steps: vec![
                sample_step("tts", true),
                sample_step("words", true),
                sample_step("scenes", false),
                sample_step("render", true),
            ],
        }
    }

    #[test]
    fn validates_good_plan_and_rejects_empty_or_duplicate() {
        assert!(sample_plan().validate().is_ok());

        let mut empty = sample_plan();
        empty.steps.clear();
        assert!(empty.validate().is_err());

        let mut dup = sample_plan();
        dup.steps.push(sample_step("tts", false));
        assert!(dup.validate().is_err());

        let mut zero_timeout = sample_plan();
        zero_timeout.steps[0].timeout_s = 0;
        assert!(zero_timeout.validate().is_err());
    }

    #[test]
    fn slice_from_starts_at_requested_step_case_insensitive() {
        let plan = sample_plan();
        let sliced = plan.slice_from("SCENES").expect("slice_from");
        assert_eq!(sliced.len(), 2);
        assert_eq!(sliced[0].label, "scenes");
        assert_eq!(sliced[1].label, "render");
        assert!(plan.slice_from("nonexistent").is_err());
    }

    #[test]
    fn diff_against_golden_detects_mismatches() {
        let golden = sample_plan();
        assert!(golden.diff_against_golden(&golden).is_empty());

        let mut actual = sample_plan();
        actual.steps[1].needs_gpu = false;
        actual.steps[2].args = vec!["other.py".to_string()];
        let diffs = actual.diff_against_golden(&golden);
        assert_eq!(diffs.len(), 2);
        assert_eq!(diffs[0].field, "needs_gpu");
        assert_eq!(diffs[1].field, "args");
    }

    #[test]
    fn micro_lesson_is_locked_by_project_yaml_and_fails_closed() {
        let dir = std::env::temp_dir().join(format!("izumi_micro_lock_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");
        assert!(is_micro_lesson(&dir, "demo").is_err());

        fs::write(
            dir.join("demo.audio_manifest.json"),
            r#"{"total_duration_s": 40}"#,
        )
        .expect("manifest");
        assert!(is_micro_lesson(&dir, "demo").expect("from manifest"));

        fs::write(
            dir.join("project.yaml"),
            "target_duration_s: 600  # bài dài\n",
        )
        .expect("yaml");
        assert!(!is_micro_lesson(&dir, "demo").expect("locked by yaml"));

        fs::write(dir.join("project.yaml"), "target_duration_s: abc\n").expect("yaml");
        assert!(is_micro_lesson(&dir, "demo").is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn build_lesson_plan_handles_micro_lesson_and_short() {
        let tmp = std::env::temp_dir().join(format!("izumi_plan_micro_{}", std::process::id()));
        let lesson = tmp.join("micro-demo");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&lesson).expect("mkdir");
        fs::write(lesson.join("project.yaml"), "target_duration_s: 90\n").expect("yaml");
        fs::write(
            lesson.join("storyboard.json"),
            r#"{"title":"Micro Demo","bgm":"upbeat","scenes":[]}"#,
        )
        .expect("sb");
        fs::write(
            lesson.join("micro-demo.short.visuals.json"),
            r#"{"scenes":[{"template":"grammar","cue":5}]}"#,
        )
        .expect("short");

        let env = PlanEnv {
            repo_dir: tmp.clone(),
            python_bin: "python".to_string(),
            bun_bin: "bun".to_string(),
            node_bin: "node".to_string(),
        };
        let plan = build_lesson_plan(&lesson, &env, &PlanOptions::default()).expect("plan");
        // Micro lesson skips brand intro -> 18 steps (14 main + 4 short)
        assert!(!plan.steps.iter().any(|s| s.label == "brand intro"));
        assert_eq!(plan.steps.len(), 18);
        let mix = plan.steps.iter().find(|s| s.label == "mix").expect("mix");
        assert!(mix.args.contains(&"upbeat".to_string()));
        assert!(mix.args.contains(&"0".to_string()));

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn combined_audit_preview_merges_dom_audit_and_preview_into_one_step() {
        let tmp =
            std::env::temp_dir().join(format!("izumi_plan_audit_preview_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let lesson = tmp.join("lessons").join("demo-ap");
        fs::create_dir_all(&lesson).expect("mkdir lesson");
        fs::write(
            lesson.join("project.yaml"),
            "lesson_id: demo-ap\ntitle: Demo\ntarget_duration_s: 600\n",
        )
        .expect("write project.yaml");
        let env = PlanEnv {
            repo_dir: tmp.join("apps").join("opencut"),
            python_bin: "python".to_string(),
            bun_bin: "bun".to_string(),
            node_bin: "node".to_string(),
        };
        let opts = PlanOptions {
            stage: BuildStage::Preview,
            combined_audit_preview: true,
            ..Default::default()
        };
        let plan = build_lesson_plan(&lesson, &env, &opts).expect("plan");
        assert!(!plan.steps.iter().any(|s| s.label == "dom audit"));
        assert!(!plan.steps.iter().any(|s| s.label == "preview"));
        let ap = plan
            .steps
            .iter()
            .find(|s| s.label == "audit preview")
            .expect("audit preview step");
        assert!(ap.needs_gpu);
        assert_eq!(ap.args[0], "scripts/lesson.ts");
        assert_eq!(ap.args[1], "audit-preview");
        assert!(ap.args.contains(&"--sample".to_string()));
        let preview_dir = lesson.join("_preview").display().to_string();
        assert!(ap
            .args
            .windows(2)
            .any(|w| w == ["-o", preview_dir.as_str()]));
        assert_eq!(ap.cwd, env.repo_dir.join("apps").join("intro"));

        let default_plan = build_lesson_plan(
            &lesson,
            &env,
            &PlanOptions {
                stage: BuildStage::Preview,
                ..Default::default()
            },
        )
        .expect("default plan");
        assert_eq!(plan.steps.len() + 1, default_plan.steps.len());
        assert!(default_plan.steps.iter().any(|s| s.label == "dom audit"));
        assert!(default_plan.steps.iter().any(|s| s.label == "preview"));
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn blender_shots_attach_native_step() {
        let tmp = std::env::temp_dir().join(format!("izumi_plan_bl_{}", std::process::id()));
        let lesson = tmp.join("demo-bl");
        let blender_dir = lesson.join("blender_shots");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&blender_dir).expect("mkdir");
        fs::write(
            lesson.join("project.yaml"),
            "title: Demo\ntarget_duration_s: 600\n",
        )
        .expect("yaml");
        fs::write(
            lesson.join("visuals.toml"),
            "schema = \"izumi.visuals.toml/1\"\n",
        )
        .expect("toml");
        let spec = blender_dir.join("intro_3d.json");
        fs::write(&spec, r#"{"camera":"wide"}"#).expect("spec");

        let env = PlanEnv {
            repo_dir: tmp.join("apps").join("opencut"),
            python_bin: "python".to_string(),
            bun_bin: "bun".to_string(),
            node_bin: "node".to_string(),
        };
        let plan = build_lesson_plan(&lesson, &env, &PlanOptions::default()).expect("plan");
        let step = plan
            .steps
            .iter()
            .find(|s| s.label == "blender intro_3d")
            .expect("blender step");
        assert!(step.needs_gpu);
        assert!(matches!(
            &step.native,
            Some(NativeStep::BlenderShot {
                lesson_dir,
                spec_path,
                repo_dir,
                python_bin,
            }) if lesson_dir == &lesson
                && spec_path == &spec
                && repo_dir == &env.repo_dir
                && python_bin == "python"
        ));
        let _ = fs::remove_dir_all(&tmp);
    }
}
