//! Chọn bộ mã hoá H.264 cho video (Mục 5.5).
//!
//! Quy tắc đã chốt (thầy duyệt, RTX 5060 Ti 16 GB):
//! - Bản xem trước (preview): NVENC HQ `h264_nvenc -preset p6 -rc vbr -cq 19 -b:v 0 -spatial-aq 1 -temporal-aq 1`,
//!   khi có NVIDIA GPU và giữ được GPU lease của hub.
//! - Bản cuối (final): x264 (`libx264 -preset medium -crf 18`, khớp `ENC` của [`crate::brand`]),
//!   trừ khi NVENC HQ đạt VMAF ≥ 93 và PSNR ≥ 40 dB so với x264 (ngưỡng đo bằng
//!   `apps/opencut/scripts/bench_encoders.py`). Hiện mặc định x264 cho bản cuối.
//! - Không có NVIDIA GPU, ffmpeg thiếu `h264_nvenc`, hoặc không xin được lease: rơi về x264 (CPU).
//!
//! Module này chỉ tạo đối số và dò khả năng; việc giữ lease nằm ở `izumi-pipeline`.
//! Dò chỉ dùng `ffmpeg -encoders` và `nvidia-smi -L`; không chạy thử mã hoá.

use crate::run_cmd;

/// Đối số mã hoá NVENC HQ cho bản xem trước (sau `-i`).
pub const NVENC_HQ_ARGS: &[&str] = &[
    "-c:v",
    "h264_nvenc",
    "-preset",
    "p6",
    "-rc",
    "vbr",
    "-cq",
    "19",
    "-b:v",
    "0",
    "-spatial-aq",
    "1",
    "-temporal-aq",
    "1",
];

/// Đối số mã hoá x264 cho bản cuối (sau `-i`), khớp phần hình của `ENC` trong [`crate::brand`].
pub const X264_FINAL_ARGS: &[&str] = &["-c:v", "libx264", "-preset", "medium", "-crf", "18"];

/// Bộ mã hoá H.264 được chọn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoEncoder {
    /// x264 trên CPU: bản cuối và đường dự phòng.
    X264,
    /// NVENC HQ trên GPU NVIDIA: bản xem trước khi có lease.
    NvencHq,
}

impl VideoEncoder {
    pub fn name(self) -> &'static str {
        match self {
            VideoEncoder::X264 => "libx264",
            VideoEncoder::NvencHq => "h264_nvenc",
        }
    }

    /// Đối số đặt trước `-i` (giải mã). `-hwaccel cuda` chỉ áp dụng cho NVENC và khi `cuda_decode` bật.
    pub fn input_args(self, cuda_decode: bool) -> Vec<String> {
        match self {
            VideoEncoder::NvencHq if cuda_decode => {
                vec!["-hwaccel".to_string(), "cuda".to_string()]
            }
            _ => Vec::new(),
        }
    }

    /// Đối số mã hoá hình (sau `-i`), kèm `-pix_fmt yuv420p` như bản Python.
    pub fn output_args(self) -> Vec<String> {
        let base = match self {
            VideoEncoder::X264 => X264_FINAL_ARGS,
            VideoEncoder::NvencHq => NVENC_HQ_ARGS,
        };
        base.iter()
            .map(|s| (*s).to_string())
            .chain(["-pix_fmt".to_string(), "yuv420p".to_string()])
            .collect()
    }
}

/// `true` nếu đầu ra `ffmpeg -encoders` liệt kê encoder `name` (dòng bắt đầu bằng cờ `V`).
pub fn parse_has_encoder(encoders_output: &str, name: &str) -> bool {
    encoders_output.lines().any(|line| {
        let mut parts = line.split_whitespace();
        matches!((parts.next(), parts.next()), (Some(flags), Some(n)) if flags.starts_with('V') && n == name)
    })
}

/// `true` nếu ffmpeg tại `ffmpeg_bin` có `h264_nvenc` VÀ `nvidia-smi -L` liệt kê ít nhất một GPU.
/// Mọi lỗi (thiếu ffmpeg, thiếu nvidia-smi, quá thời gian) đều cho `false`: dùng x264.
pub async fn probe_nvenc(ffmpeg_bin: &str, timeout_ms: u64) -> bool {
    let encoders = run_cmd(
        ffmpeg_bin,
        &["-hide_banner".to_string(), "-encoders".to_string()],
        timeout_ms,
    )
    .await;
    let Ok(encoders) = encoders else {
        return false;
    };
    if !parse_has_encoder(&encoders, "h264_nvenc") {
        return false;
    }
    let gpus = run_cmd("nvidia-smi", &["-L".to_string()], timeout_ms.min(10_000)).await;
    matches!(gpus, Ok(list) if list.lines().any(|l| l.starts_with("GPU ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nvenc_args_match_the_approved_preset() {
        let args = VideoEncoder::NvencHq.output_args();
        let joined = args.join(" ");
        assert!(joined.starts_with(
            "-c:v h264_nvenc -preset p6 -rc vbr -cq 19 -b:v 0 -spatial-aq 1 -temporal-aq 1"
        ));
        assert!(joined.ends_with("-pix_fmt yuv420p"));
    }

    #[test]
    fn x264_final_matches_brand_video_params() {
        let args = VideoEncoder::X264.output_args();
        assert_eq!(
            args,
            vec!["-c:v", "libx264", "-preset", "medium", "-crf", "18", "-pix_fmt", "yuv420p"]
        );
    }

    #[test]
    fn cuda_decode_only_for_nvenc() {
        assert_eq!(
            VideoEncoder::NvencHq.input_args(true),
            vec!["-hwaccel".to_string(), "cuda".to_string()]
        );
        assert!(VideoEncoder::NvencHq.input_args(false).is_empty());
        assert!(VideoEncoder::X264.input_args(true).is_empty());
    }

    #[test]
    fn parses_encoder_listing() {
        let listing = " V....D libx264              libx264 H.264\n V....D h264_nvenc           NVIDIA NVENC H.264\n A....D aac                  AAC\n";
        assert!(parse_has_encoder(listing, "h264_nvenc"));
        assert!(parse_has_encoder(listing, "libx264"));
        assert!(!parse_has_encoder(listing, "h264_amf"));
        assert!(!parse_has_encoder(listing, "aac"));
        assert!(!parse_has_encoder("", "h264_nvenc"));
    }

    #[tokio::test]
    async fn missing_ffmpeg_means_no_nvenc() {
        assert!(!probe_nvenc("izumi-no-such-ffmpeg-binary", 2_000).await);
    }
}
