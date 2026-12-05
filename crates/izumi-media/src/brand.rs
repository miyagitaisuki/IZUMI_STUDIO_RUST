//! Nhận diện kênh: nối intro logo và gắn logo góc (Chặng 2 · Mục 2.4).
//!
//! Port đúng đối số ffmpeg của `apps/opencut/scripts/brand_intro.py` (`concat`, `apply`).
//! Hàm ở đây thuần: không chạy ffmpeg, không gọi ffprobe. Người gọi tự đo `has_audio`
//! và `duration_s` của từng clip (Python làm việc này bằng `_has_audio` và `_duration`),
//! rồi truyền vào. Chỉ phần tạo danh sách đối số được port; việc chạy ffmpeg nằm ở bước khác.
//!
//! Golden: `tests/golden/brand_args.json`, sinh bằng `python3 tools/gen_brand_golden.py`.
//! Không sửa tay golden; nếu Python đổi thì sinh lại.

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
