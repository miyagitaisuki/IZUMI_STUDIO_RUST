//! Nhận diện kênh: nối intro logo và gắn logo góc (Chặng 2 · Mục 2.4, Chặng 8).
//!
//! Port đúng đối số ffmpeg của `apps/opencut/scripts/brand_intro.py` (`concat`, `apply`).
//! Các hàm `*_args` thuần (so golden); [`concat()`] và [`apply()`] đo clip bằng ffprobe rồi chạy
//! ffmpeg. Ba file nhận diện trong `assets/brand/` là tài sản tĩnh đã commit, không sinh lại.
//!
//! Golden: `tests/golden/brand_args.json`, sinh bằng `python3 tools/gen_brand_golden.py`.
//! Không sửa tay golden; nếu Python đổi thì sinh lại.

use std::path::{Path, PathBuf};

use crate::video_encoder::{nvenc_hq_args, probe_nvenc, FINAL_CQ, PREVIEW_CQ};
use crate::MediaError;

/// Số khung hình mỗi giây của intro và chuẩn hoá (`FPS` trong Python).
pub const FPS: u32 = 30;

/// Độ dài intro logo (`INTRO_SECONDS` trong Python), viết đúng như `repr` của Python.
pub const INTRO_SECONDS: &str = "6.0";

/// Thông tin đo được của một clip: có tiếng không, và dài bao nhiêu giây.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Probe {
    pub has_audio: bool,
    pub duration_s: f64,
}

/// Tham số mã hoá chung (`ENC` trong Python).
const ENC: &[&str] = &[
    "-c:v",
    "libx264",
    "-pix_fmt",
    "yuv420p",
    "-crf",
    "18",
    "-preset",
    "medium",
    "-c:a",
    "aac",
    "-b:a",
    "192k",
    "-ar",
    "48000",
    "-ac",
    "2",
    "-movflags",
    "+faststart",
];

/// Lề logo góc của bài dài và của Shorts (`apply` trong Python).
pub const LONG_MARGIN: (u32, u32) = (40, 32);
pub const SHORT_MARGIN: (u32, u32) = (40, 80);

fn push_str(out: &mut Vec<String>, items: &[&str]) {
    out.extend(items.iter().map(|s| (*s).to_string()));
}

/// Chuẩn hoá hình (khung, fps, sar) của input `vi` và tiếng của input `ai` (`_norm` trong Python).
fn norm(vi: usize, ai: usize, w: u32, h: u32, tag: &str) -> String {
    format!(
        "[{vi}:v]scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2:white,\
         fps={FPS},setsar=1,format=yuv420p[v{tag}];\
         [{ai}:a]aresample=48000,aformat=channel_layouts=stereo[a{tag}];"
    )
}

/// `-i` cho từng clip; clip câm được lót một nguồn im lặng dài bằng nó (`_inputs` trong Python).
/// Trả về (đối số, danh sách (vi, ai)).
fn inputs(clips: &[(&str, Probe)]) -> (Vec<String>, Vec<(usize, usize)>) {
    let mut args = Vec::new();
    let mut pairs = Vec::new();
    let mut n = 0usize;
    for (path, probe) in clips {
        args.push("-i".to_string());
        args.push((*path).to_string());
        let vi = n;
        n += 1;
        if probe.has_audio {
            pairs.push((vi, vi));
        } else {
            args.push("-f".to_string());
            args.push("lavfi".to_string());
            args.push("-t".to_string());
            args.push(format!("{:.3}", probe.duration_s));
            args.push("-i".to_string());
            args.push("anullsrc=r=48000:cl=stereo".to_string());
            pairs.push((vi, n));
            n += 1;
        }
    }
    (args, pairs)
}

/// Đối số ffmpeg để nối hai clip (`concat` trong Python). Mặc định `w=1920, h=1080`.
pub fn concat_args(
    first: (&str, Probe),
    second: (&str, Probe),
    out: &str,
    w: u32,
    h: u32,
) -> Vec<String> {
    let (mut args, pairs) = inputs(&[first, second]);
    let mut fc = String::new();
    for (k, (vi, ai)) in pairs.iter().enumerate() {
        fc.push_str(&norm(*vi, *ai, w, h, &k.to_string()));
    }
    fc.push_str("[v0][a0][v1][a1]concat=n=2:v=1:a=1[v][a]");
    args.push("-filter_complex".to_string());
    args.push(fc);
    push_str(&mut args, &["-map", "[v]", "-map", "[a]"]);
    push_str(&mut args, ENC);
    args.push(out.to_string());
    args
}

/// Đối số ffmpeg gắn logo góc từ giây 6 trở đi, bài dài (`apply(short=False)` trong Python).
pub fn apply_long_args(video: &str, corner: &str, out: &str) -> Vec<String> {
    let (mx, my) = LONG_MARGIN;
    let fc = format!(
        "[1:v]format=rgba[lg];[0:v][lg]overlay={mx}:{my}:enable='gte(t,{INTRO_SECONDS})'[v]"
    );
    let mut args = Vec::new();
    push_str(&mut args, &["-i"]);
    args.push(video.to_string());
    push_str(&mut args, &["-i"]);
    args.push(corner.to_string());
    push_str(&mut args, &["-filter_complex"]);
    args.push(fc);
    push_str(&mut args, &["-map", "[v]", "-map", "0:a?"]);
    push_str(&mut args, ENC);
    args.push(out.to_string());
    args
}

/// Đối số ffmpeg cho Shorts: nối intro dọc vào đầu, logo góc suốt phần nội dung
/// (`apply(short=True)` trong Python). Khung cố định 1080x1920.
pub fn apply_short_args(
    intro: (&str, Probe),
    video: (&str, Probe),
    corner: &str,
    out: &str,
) -> Vec<String> {
    let (w, h) = (1080u32, 1920u32);
    let (mx, my) = SHORT_MARGIN;
    let (mut args, pairs) = inputs(&[intro, video]);
    // Chỉ số input của logo: số `-i` đã có trước khi thêm logo (Python: sum(x == "-i")).
    let logo_index = args.iter().filter(|x| x.as_str() == "-i").count();
    let (vi, ai) = pairs[0];
    let (vm, am) = pairs[1];
    let mut fc = norm(vi, ai, w, h, "i");
    fc.push_str(&norm(vm, am, w, h, "m"));
    fc.push_str(&format!(
        "[{logo_index}:v]format=rgba[lg];[vm][lg]overlay={mx}:{my}[vml];"
    ));
    fc.push_str("[vi][ai][vml][am]concat=n=2:v=1:a=1[v][a]");
    args.push("-i".to_string());
    args.push(corner.to_string());
    args.push("-filter_complex".to_string());
    args.push(fc);
    push_str(&mut args, &["-map", "[v]", "-map", "[a]"]);
    push_str(&mut args, ENC);
    args.push(out.to_string());
    args
}

/// Ba file nhận diện trong `assets/brand/`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrandAssets {
    pub intro_16x9: PathBuf,
    pub intro_9x16: PathBuf,
    pub corner: PathBuf,
}

impl BrandAssets {
    /// # Errors
    /// [`MediaError::MissingFile`] nếu thiếu một trong ba file.
    pub fn load(brand_dir: &Path) -> Result<Self, MediaError> {
        let required = |name: &str| {
            let path = brand_dir.join(name);
            if path.is_file() {
                Ok(path)
            } else {
                Err(MediaError::MissingFile(path.display().to_string()))
            }
        };
        Ok(Self {
            intro_16x9: required("izumi_intro_16x9.mp4")?,
            intro_9x16: required("izumi_intro_9x16.mp4")?,
            corner: required("izumi_corner.png")?,
        })
    }
}

async fn probe(path: &Path, timeout_ms: u64) -> Result<Probe, MediaError> {
    if !path.is_file() {
        return Err(MediaError::MissingFile(path.display().to_string()));
    }
    Ok(Probe {
        has_audio: crate::has_audio(path, timeout_ms).await?,
        duration_s: crate::probe_duration_sec(path, timeout_ms).await?,
    })
}

/// Phần hình của [`ENC`] (đầu mảng), được thay bằng NVENC khi máy có GPU.
const ENC_VIDEO_LEN: usize = 8;

/// Đổi phần hình x264 trong `args` sang NVENC HQ `cq`; `None` nếu `args` không chứa phần đó.
fn with_nvenc(args: &[String], cq: u8) -> Option<Vec<String>> {
    let video = &ENC[..ENC_VIDEO_LEN];
    let at = args
        .windows(video.len())
        .position(|w| w.iter().zip(video).all(|(a, b)| a == b))?;
    let mut out = args[..at].to_vec();
    out.extend(nvenc_hq_args(cq));
    push_str(&mut out, &["-pix_fmt", "yuv420p"]);
    out.extend_from_slice(&args[at + video.len()..]);
    Some(out)
}

/// Chạy ffmpeg bằng NVENC khi có; không có hoặc lỗi thì chạy đúng `args` gốc (x264).
async fn run_encode(args: Vec<String>, cq: u8, timeout_ms: u64) -> Result<(), MediaError> {
    if probe_nvenc("ffmpeg", timeout_ms).await {
        if let Some(hw) = with_nvenc(&args, cq) {
            match crate::run_ffmpeg("ffmpeg", hw, timeout_ms).await {
                Ok(()) => return Ok(()),
                Err(err) => tracing::warn!(%err, "NVENC lỗi; mã hoá lại bằng libx264"),
            }
        }
    }
    crate::run_ffmpeg("ffmpeg", args, timeout_ms).await
}

/// Nối intro logo 16:9 với `clip` (intro của bài) thành `out` 1920x1080.
///
/// # Errors
/// Thiếu file nhận diện hoặc `clip`, hay ffprobe/ffmpeg lỗi.
pub async fn concat(
    brand_dir: &Path,
    clip: &Path,
    out: &Path,
    timeout_ms: u64,
) -> Result<(), MediaError> {
    let assets = BrandAssets::load(brand_dir)?;
    let intro = assets.intro_16x9.display().to_string();
    let second = clip.display().to_string();
    let args = concat_args(
        (&intro, probe(&assets.intro_16x9, timeout_ms).await?),
        (&second, probe(clip, timeout_ms).await?),
        &out.display().to_string(),
        1920,
        1080,
    );
    crate::create_parent(out).await?;
    // Clip trung gian, còn được mã hoá lại: CQ thấp để không mất chất lượng.
    run_encode(args, PREVIEW_CQ, timeout_ms).await
}

/// Gắn nhận diện vào video đã mix: bài dài chỉ đặt logo góc, Short nối thêm intro dọc.
///
/// # Errors
/// Thiếu file nhận diện hoặc `video`, hay ffprobe/ffmpeg lỗi.
pub async fn apply(
    brand_dir: &Path,
    video: &Path,
    out: &Path,
    short: bool,
    timeout_ms: u64,
) -> Result<(), MediaError> {
    let assets = BrandAssets::load(brand_dir)?;
    if !video.is_file() {
        return Err(MediaError::MissingFile(video.display().to_string()));
    }
    let video_arg = video.display().to_string();
    let corner = assets.corner.display().to_string();
    let out_arg = out.display().to_string();
    let args = if short {
        let intro = assets.intro_9x16.display().to_string();
        apply_short_args(
            (&intro, probe(&assets.intro_9x16, timeout_ms).await?),
            (&video_arg, probe(video, timeout_ms).await?),
            &corner,
            &out_arg,
        )
    } else {
        apply_long_args(&video_arg, &corner, &out_arg)
    };
    crate::create_parent(out).await?;
    run_encode(args, FINAL_CQ, timeout_ms).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nvenc_replaces_only_the_video_encoder() {
        let args = apply_long_args("in.mp4", "logo.png", "out.mp4");
        let hw = with_nvenc(&args, FINAL_CQ).expect("ENC present");
        assert!(hw.iter().any(|a| a == "h264_nvenc"));
        assert!(!hw.iter().any(|a| a == "libx264" || a == "-crf"));
        assert!(hw.windows(2).any(|w| w[0] == "-c:a" && w[1] == "aac"));
        assert_eq!(hw.last().map(String::as_str), Some("out.mp4"));
    }

    #[test]
    fn missing_brand_asset_is_reported_by_path() {
        let dir = std::env::temp_dir().join(format!("izumi_brand_missing_{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("mkdir");
        let err = BrandAssets::load(&dir).expect_err("empty dir");
        assert!(
            err.to_string().contains("izumi_intro_16x9.mp4"),
            "got: {err}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
