//! Chuỗi bộ lọc trộn nhạc nền với giọng (Chặng 2 · Mục 2.3).
//!
//! Port đúng chuỗi của `apps/opencut/scripts/lesson_audio.py` (`MUSIC_FILTER`, `DUCK_FILTER`,
//! đoạn đầu `mix()`). Hàm này là đường sản xuất; `build_auto_duck_args` trong `lib.rs` là
//! bản nháp cũ, không được dùng ở đâu và có tham số khác, nên không dùng để so khớp.
//!
//! Golden: chuỗi kỳ vọng sinh bằng
//! `python3 -c "import sys; sys.path.insert(0,'apps/opencut/scripts'); import lesson_audio as la; ..."`
//! với mặc định `music_db=-7.0`, `DUCK_RATIO=3.5`, `DUCK_THRESHOLD=0.025`.
//! Không sửa tay các chuỗi golden; nếu Python đổi, sinh lại.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::MediaError;

/// Số thực theo kiểu `repr` của Python (`-7.0`, `3.5`, `0.025`): luôn có dấu thập phân.
fn py_float(v: f64) -> String {
    format!("{v:?}")
}

/// Chuỗi nhạc nền: chuẩn hoá âm lượng rồi chỉnh dB. Khớp `MUSIC_FILTER` của Python.
pub fn music_filter(music_db: f64) -> String {
    format!("loudnorm=I=-30:TP=-3:LRA=7,volume={}dB", py_float(music_db))
}

/// Bộ nén sidechain: giọng (`key`) kéo nhạc xuống khi có người nói. Khớp `DUCK_FILTER`.
pub fn duck_filter(ratio: f64, threshold: f64) -> String {
    format!(
        "sidechaincompress=threshold={}:ratio={}:attack=120:release=1400:makeup=1",
        py_float(threshold),
        py_float(ratio)
    )
}

/// Đoạn nhạc đã trễ `delay_s` giây (fade-in 0,4 s). Khớp nhánh `bgm_delay_s > 0` của Python.
pub fn music_delay_suffix(delay_s: f64) -> String {
    let delay_ms = (delay_s * 1000.0).round() as i64;
    format!(",aformat=channel_layouts=stereo,afade=t=in:st=0:d=0.4,adelay={delay_ms}|{delay_ms}")
}

/// Âm lượng đích của bản trộn (`LUFS` trong Python).
pub const MIX_LUFS: f64 = -16.0;
/// Mặc định của `lesson_audio.py mix`.
pub const DEFAULT_MUSIC_DB: f64 = -7.0;
pub const DEFAULT_DUCK_RATIO: f64 = 3.5;
pub const DEFAULT_DUCK_THRESHOLD: f64 = 0.025;

/// Hiệu ứng có sẵn, đúng thứ tự Python thêm vào ffmpeg.
pub const SFX_KINDS: [&str; 10] = [
    "pop",
    "click",
    "whoosh",
    "ting",
    "camera_shutter",
    "sub_bass_drop",
    "ui_window_snap",
    "anime_speed_whoosh",
    "ethereal_swell",
    "impact_flash_hit",
];

/// Nguồn của một hiệu ứng: loại có sẵn hoặc file riêng của bài.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SfxSource {
    Builtin(&'static str),
    Custom(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct SfxEvent {
    pub at_s: f64,
    pub source: SfxSource,
}

/// Đầu vào đã đọc xong của một lần trộn; [`mix_args`] không đụng đĩa.
#[derive(Debug, Clone, PartialEq)]
pub struct MixSpec {
    pub video: String,
    pub bgm: String,
    pub out: String,
    pub music_db: f64,
    pub duck_ratio: f64,
    pub duck_threshold: f64,
    pub bgm_delay_s: f64,
    pub chime: String,
    /// Mốc chương (giây) cần chuông.
    pub chapters: Vec<f64>,
    pub chalk: String,
    /// (bắt đầu, độ dài) của từng nét phấn.
    pub chalk_events: Vec<(f64, f64)>,
    /// File của các loại có sẵn đang có trên đĩa.
    pub builtin: Vec<(&'static str, String)>,
    pub sfx: Vec<SfxEvent>,
}

/// `int(t * 1000)` của Python: cắt phần lẻ.
fn millis(at_s: f64) -> i64 {
    (at_s * 1000.0) as i64
}

/// Thêm một input hiệu ứng, tách thành `times.len()` bản rồi đặt trễ đúng mốc.
struct Graph {
    inputs: Vec<String>,
    parts: Vec<String>,
    layers: Vec<String>,
    next_index: usize,
}

impl Graph {
    fn add_input(&mut self, path: &str) -> usize {
        self.inputs.push("-i".to_string());
        self.inputs.push(path.to_string());
        let index = self.next_index;
        self.next_index += 1;
        index
    }

    fn add_hits(&mut self, path: &str, volume: &str, split: &str, delayed: &str, times: &[f64]) {
        let index = self.add_input(path);
        let labels: String = (0..times.len()).map(|i| format!("[{split}{i}]")).collect();
        self.parts.push(format!(
            "[{index}:a]volume={volume},asplit={}{labels}",
            times.len()
        ));
        for (i, at) in times.iter().enumerate() {
            let ms = millis(*at);
            self.parts
                .push(format!("[{split}{i}]adelay={ms}|{ms}[{delayed}{i}]"));
            self.layers.push(format!("[{delayed}{i}]"));
        }
    }
}

/// Đối số ffmpeg của `lesson_audio.mix` (không gồm `ffmpeg -y -loglevel error`).
#[must_use]
pub fn mix_args(spec: &MixSpec) -> Vec<String> {
    let mut music = music_filter(spec.music_db);
    if spec.bgm_delay_s > 0.0 {
        music.push_str(&music_delay_suffix(spec.bgm_delay_s));
    }
    let mut graph = Graph {
        inputs: Vec::new(),
        parts: vec![
            "[0:a]asplit=2[voice][key]".to_string(),
            format!("[1:a]{music}[music]"),
            format!(
                "[music][key]{}[ducked]",
                duck_filter(spec.duck_ratio, spec.duck_threshold)
            ),
        ],
        layers: vec!["[voice]".to_string(), "[ducked]".to_string()],
        next_index: 2,
    };
    if !spec.chapters.is_empty() {
        graph.add_hits(&spec.chime, "-12dB", "s", "d", &spec.chapters);
    }
    if !spec.chalk_events.is_empty() {
        graph
            .inputs
            .extend(["-stream_loop".to_string(), "-1".to_string()]);
        let index = graph.add_input(&spec.chalk);
        let count = spec.chalk_events.len();
        let labels: String = (0..count).map(|i| format!("[c{i}]")).collect();
        graph
            .parts
            .push(format!("[{index}:a]volume=-14dB,asplit={count}{labels}"));
        for (i, (start, duration)) in spec.chalk_events.iter().enumerate() {
            let offset = (i * 3) % 30;
            let fade_out = (duration - 0.03).max(0.0);
            let ms = millis(*start);
            graph.parts.push(format!(
                "[c{i}]atrim=start={offset}:duration={duration:.3},asetpts=PTS-STARTPTS,\
                 afade=t=in:st=0:d=0.03,afade=t=out:st={fade_out:.3}:d=0.03,adelay={ms}|{ms}[cd{i}]"
            ));
            graph.layers.push(format!("[cd{i}]"));
        }
    }
    for kind in SFX_KINDS {
        let times: Vec<f64> = spec
            .sfx
            .iter()
            .filter(|e| e.source == SfxSource::Builtin(kind))
            .map(|e| e.at_s)
            .collect();
        let Some((_, path)) = spec.builtin.iter().find(|(name, _)| *name == kind) else {
            continue;
        };
        if times.is_empty() {
            continue;
        }
        let volume = if kind == "whoosh" { "-16dB" } else { "-14dB" };
        graph.add_hits(
            path,
            volume,
            &format!("x{kind}"),
            &format!("xd{kind}"),
            &times,
        );
    }
    // File riêng: gom theo đường dẫn, giữ thứ tự xuất hiện đầu tiên.
    let mut custom: Vec<(&str, Vec<f64>)> = Vec::new();
    for event in &spec.sfx {
        if let SfxSource::Custom(path) = &event.source {
            match custom.iter_mut().find(|(p, _)| *p == path.as_str()) {
                Some((_, times)) => times.push(event.at_s),
                None => custom.push((path.as_str(), vec![event.at_s])),
            }
        }
    }
    for (i, (path, times)) in custom.iter().enumerate() {
        graph.add_hits(
            path,
            "-14dB",
            &format!("xc{i}_"),
            &format!("xcd{i}_"),
            times,
        );
    }
    graph.parts.push(format!(
        "{}amix=inputs={}:duration=first:normalize=0,loudnorm=I={}:TP=-1.0:LRA=11[a]",
        graph.layers.concat(),
        graph.layers.len(),
        py_float(MIX_LUFS)
    ));

    let mut args: Vec<String> = ["-i", &spec.video, "-stream_loop", "-1", "-i", &spec.bgm]
        .iter()
        .map(ToString::to_string)
        .collect();
    args.extend(graph.inputs);
    args.push("-filter_complex".to_string());
    args.push(graph.parts.join(";"));
    args.extend(
        [
            "-map",
            "0:v",
            "-map",
            "[a]",
            "-c:v",
            "copy",
            "-c:a",
            "aac",
            "-b:a",
            "192k",
            "-shortest",
            &spec.out,
        ]
        .iter()
        .map(ToString::to_string),
    );
    args
}

/// Đọc JSON tùy chọn: file vắng là `None`, file hỏng là lỗi.
fn read_events(path: Option<&Path>) -> Result<Option<Value>, MediaError> {
    let Some(path) = path.filter(|p| p.is_file()) else {
        return Ok(None);
    };
    let invalid = |reason: String| MediaError::InvalidEvents {
        path: path.display().to_string(),
        reason,
    };
    let raw = std::fs::read_to_string(path).map_err(|e| invalid(e.to_string()))?;
    serde_json::from_str(&raw)
        .map(Some)
        .map_err(|e| invalid(e.to_string()))
}

/// Danh sách phần tử: mảng ở gốc, hoặc mảng dưới khóa `key`.
fn items<'a>(data: &'a Value, key: &str) -> &'a [Value] {
    data.get(key)
        .unwrap_or(data)
        .as_array()
        .map_or(&[], Vec::as_slice)
}

fn number(item: &Value, keys: &[&str], default: f64) -> f64 {
    keys.iter()
        .find_map(|key| item.get(key))
        .and_then(|v| v.as_f64().or_else(|| v.as_str()?.trim().parse().ok()))
        .unwrap_or(default)
}

/// Mốc `kind == "chapter"` sau giây 0,5, tăng dần (`chapter_times`).
#[must_use]
pub fn chapter_times(data: &Value) -> Vec<f64> {
    let mut times: Vec<f64> = items(data, "markers")
        .iter()
        .filter(|m| m.get("kind").and_then(Value::as_str) == Some("chapter"))
        .map(|m| number(m, &["time", "at"], 0.0))
        .filter(|t| *t > 0.5)
        .collect();
    times.sort_by(f64::total_cmp);
    times
}

/// Nét phấn dài hơn 0,05 s, mỗi nét tối đa 10 s (`chalk_events`).
#[must_use]
pub fn chalk_events(data: &Value) -> Vec<(f64, f64)> {
    items(data, "events")
        .iter()
        .filter(|it| it.is_object())
        .map(|it| {
            (
                number(it, &["startSec"], 0.0),
                number(it, &["durationSec"], 0.0),
            )
        })
        .filter(|(start, duration)| *start >= 0.0 && *duration > 0.05)
        .map(|(start, duration)| (start, duration.min(10.0)))
        .collect()
}

/// Mốc hiệu ứng (`sfx_events`). File riêng không tồn tại thì bỏ mốc đó.
#[must_use]
pub fn sfx_events(data: &Value) -> Vec<SfxEvent> {
    items(data, "events")
        .iter()
        .filter(|it| it.is_object())
        .filter_map(|it| {
            let at_s = number(it, &["startSec", "atSec"], -1.0);
            if at_s < 0.0 {
                return None;
            }
            let custom = ["file", "path"]
                .iter()
                .find_map(|key| it.get(key)?.as_str().filter(|s| !s.is_empty()));
            let source = match custom {
                Some(path) if Path::new(path).is_file() => SfxSource::Custom(path.to_string()),
                Some(_) => return None,
                None => {
                    let kind = it.get("kind").and_then(Value::as_str).unwrap_or("pop");
                    let kind = kind.to_lowercase();
                    SfxSource::Builtin(SFX_KINDS.into_iter().find(|k| *k == kind)?)
                }
            };
            Some(SfxEvent { at_s, source })
        })
        .collect()
}

/// CRC-32 (IEEE), như `zlib.crc32`: chọn nhạc ổn định theo tên bài.
fn crc32(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(u32::MAX, |crc, byte| {
        (0..8).fold(crc ^ u32::from(*byte), |c, _| {
            (c >> 1) ^ (0xEDB8_8320 & (c & 1).wrapping_neg())
        })
    })
}

/// Chọn nhạc trong `bgm_dir` theo `mood` và `seed` (`user_music`).
#[must_use]
pub fn pick_music(bgm_dir: &Path, mood: Option<&str>, seed: &str) -> Option<PathBuf> {
    let mut found: Vec<(String, PathBuf)> = std::fs::read_dir(bgm_dir)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|p| {
            p.is_file()
                && p.extension().and_then(|e| e.to_str()).is_some_and(|e| {
                    ["mp3", "m4a", "ogg"]
                        .iter()
                        .any(|ext| e.eq_ignore_ascii_case(ext))
                })
        })
        .filter_map(|p| {
            let name = p.file_name()?.to_string_lossy().into_owned();
            Some((name, p))
        })
        .collect();
    found.sort_by_cached_key(|(name, _)| name.to_lowercase());
    let lyria: Vec<_> = found
        .iter()
        .filter(|(name, _)| name.starts_with("lyria_"))
        .collect();
    let mut pool = if lyria.is_empty() {
        found.iter().collect()
    } else {
        lyria
    };
    if let Some(mood) = mood.filter(|m| !m.is_empty()) {
        let mut key = mood.trim().to_lowercase();
        if let Some(stem) = [".mp3", ".m4a", ".ogg", ".wav"]
            .iter()
            .find_map(|ext| key.strip_suffix(ext))
        {
            key = stem.to_string();
        }
        let matched: Vec<_> = pool
            .iter()
            .copied()
            .filter(|(_, path)| {
                let stem = path
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_lowercase())
                    .unwrap_or_default();
                match key.as_str() {
                    "shorts" => stem.contains("_30s"),
                    "long" => !stem.contains("_30s"),
                    other => stem.contains(other),
                }
            })
            .collect();
        if !matched.is_empty() {
            pool = matched;
        }
    }
    let index = usize::try_from(crc32(seed.as_bytes()))
        .ok()?
        .checked_rem(pool.len())?;
    pool.get(index).map(|(_, path)| path.to_path_buf())
}

/// Tham số của một lần trộn trên đĩa.
#[derive(Debug, Clone)]
pub struct MixOptions {
    pub video: PathBuf,
    pub out: PathBuf,
    /// `apps/opencut/assets/audio`.
    pub audio_dir: PathBuf,
    pub bgm: Option<PathBuf>,
    pub mood: Option<String>,
    pub markers: Option<PathBuf>,
    pub ink_events: Option<PathBuf>,
    pub sfx_events: Option<PathBuf>,
    pub music_db: f64,
    pub duck_ratio: f64,
    pub duck_threshold: f64,
    pub bgm_delay_s: f64,
}

impl MixOptions {
    /// Mặc định giống `lesson_audio.py mix` không có cờ nào.
    #[must_use]
    pub fn new(video: PathBuf, out: PathBuf, audio_dir: PathBuf) -> Self {
        Self {
            video,
            out,
            audio_dir,
            bgm: None,
            mood: None,
            markers: None,
            ink_events: None,
            sfx_events: None,
            music_db: DEFAULT_MUSIC_DB,
            duck_ratio: DEFAULT_DUCK_RATIO,
            duck_threshold: DEFAULT_DUCK_THRESHOLD,
            bgm_delay_s: 0.0,
        }
    }
}

/// Trộn nhạc nền, chuông chương, tiếng phấn và hiệu ứng vào video; hình được chép nguyên.
///
/// # Errors
/// Thiếu video/nhạc, file mốc hỏng, hoặc ffmpeg lỗi.
pub async fn mix(opts: &MixOptions, timeout_ms: u64) -> Result<(), MediaError> {
    let require = |path: &Path| {
        if path.is_file() {
            Ok(())
        } else {
            Err(MediaError::MissingFile(path.display().to_string()))
        }
    };
    require(&opts.video)?;
    let sfx_dir = opts.audio_dir.join("sfx");
    let pad = opts.audio_dir.join("bgm").join("soft-pad.wav");
    let seed = opts
        .video
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let bgm = opts
        .bgm
        .clone() // CLONE_REASON: opts chỉ được mượn
        .or_else(|| pick_music(&opts.audio_dir.join("bgm"), opts.mood.as_deref(), &seed))
        .unwrap_or_else(|| pad.clone()); // CLONE_REASON: pad còn dùng để so bên dưới

    let markers = read_events(opts.markers.as_deref())?;
    let chapters = markers.as_ref().map(chapter_times).unwrap_or_default();
    let chalk = sfx_dir.join("chalk.wav");
    let ink = read_events(opts.ink_events.as_deref())?;
    let chalk_events = match ink.as_ref() {
        Some(data) if chalk.is_file() => chalk_events(data),
        _ => Vec::new(),
    };
    let events = read_events(opts.sfx_events.as_deref())?;
    let sfx = events.as_ref().map(sfx_events).unwrap_or_default();

    let chime = sfx_dir.join("chime.wav");
    let needs_sounds = (bgm == pad && !pad.is_file())
        || (!chapters.is_empty() && !chime.is_file())
        || (!sfx.is_empty()
            && ["pop", "click", "whoosh"]
                .iter()
                .any(|kind| !sfx_dir.join(format!("{kind}.wav")).is_file()));
    if needs_sounds {
        crate::sounds::make(&opts.audio_dir, timeout_ms).await?;
    }
    require(&bgm)?;

    let builtin = SFX_KINDS
        .into_iter()
        .map(|kind| (kind, sfx_dir.join(format!("{kind}.wav"))))
        .filter(|(_, path)| path.is_file())
        .map(|(kind, path)| (kind, path.display().to_string()))
        .collect();
    let args = mix_args(&MixSpec {
        video: opts.video.display().to_string(),
        bgm: bgm.display().to_string(),
        out: opts.out.display().to_string(),
        music_db: opts.music_db,
        duck_ratio: opts.duck_ratio,
        duck_threshold: opts.duck_threshold,
        bgm_delay_s: opts.bgm_delay_s,
        chime: chime.display().to_string(),
        chapters,
        chalk: chalk.display().to_string(),
        chalk_events,
        builtin,
        sfx,
    });
    crate::create_parent(&opts.out).await?;
    crate::run_ffmpeg(&crate::ffmpeg_program(), args, timeout_ms).await
}

#[cfg(test)]
mod tests {
    use super::*;

    // Golden từ lesson_audio.py với mặc định của Python.
    const GOLDEN_MUSIC: &str = "loudnorm=I=-30:TP=-3:LRA=7,volume=-7.0dB";
    const GOLDEN_DUCK: &str =
        "sidechaincompress=threshold=0.025:ratio=3.5:attack=120:release=1400:makeup=1";

    #[test]
    fn measure_ducking_uses_the_same_chain() {
        let script = include_str!("../../../apps/opencut/scripts/measure_ducking.py");
        for line in [
            format!(
                "MUSIC_FILTER = \"{}\"",
                music_filter(0.0).replace("0.0dB", "{music_db}dB")
            ),
            format!(
                "DUCK_FILTER = \"{}\"",
                duck_filter(DEFAULT_DUCK_RATIO, DEFAULT_DUCK_THRESHOLD)
                    .replace("0.025", "{threshold}")
                    .replace("3.5", "{ratio}")
            ),
            format!("DUCK_RATIO = {DEFAULT_DUCK_RATIO}"),
            format!("DUCK_THRESHOLD = {DEFAULT_DUCK_THRESHOLD}"),
        ] {
            assert!(script.contains(&line), "measure_ducking.py thiếu: {line}");
        }
    }

    #[test]
    fn music_filter_matches_python_default() {
        assert_eq!(music_filter(-7.0), GOLDEN_MUSIC);
    }

    #[test]
    fn duck_filter_matches_python_default() {
        assert_eq!(duck_filter(3.5, 0.025), GOLDEN_DUCK);
    }

    #[test]
    fn float_formatting_follows_python_repr() {
        // Python: "volume=-4.0dB", "ratio=4.0" (không phải "-4" hay "4").
        assert_eq!(
            music_filter(-4.0),
            "loudnorm=I=-30:TP=-3:LRA=7,volume=-4.0dB"
        );
        assert!(duck_filter(4.0, 0.03).contains("ratio=4.0:"));
    }

    #[test]
    fn delay_suffix_rounds_to_milliseconds() {
        assert_eq!(
            music_delay_suffix(1.25),
            ",aformat=channel_layouts=stereo,afade=t=in:st=0:d=0.4,adelay=1250|1250"
        );
    }
}
