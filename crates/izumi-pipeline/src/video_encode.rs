//! Chọn bộ mã hoá video cho bước dựng (Mục 5.5), có GPU lease của hub.
//!
//! - Bản xem trước: NVENC HQ khi (1) ffmpeg có `h264_nvenc` và `nvidia-smi` thấy GPU, và (2) xin được
//!   `GpuLeaseGuard` từ hub. Lease được giữ đến khi `GpuLeaseGuard` bị drop hoặc release.
//! - Mọi trường hợp còn lại (không có NVIDIA GPU, hub offline, GPU đang bận, lỗi client) rơi về x264 trên CPU,
//!   không lỗi: CI không đỏ khi máy không có GPU.
//! - Bản cuối: luôn x264 (`final_encoder`), trừ khi bản đo đạt ngưỡng và được chốt lại.

use izumi_media::video_encoder::{probe_nvenc, VideoEncoder};

use crate::lease_guard::{acquire_gpu_or_fallback, GpuLeaseGuard, LeaseError};

/// Tên người giữ lease của bước mã hoá xem trước (hiện trên hub).
pub const PREVIEW_HOLDER: &str = "izumi_video_preview";

/// Kết quả chọn encoder. `lease` giữ GPU khi `encoder` là NVENC; phải được giữ sống đến hết lần mã hoá.
pub struct EncoderPick {
    pub encoder: VideoEncoder,
    /// `-hwaccel cuda` khi giải mã; chỉ có nghĩa với NVENC.
    pub cuda_decode: bool,
    pub lease: Option<GpuLeaseGuard>,
}

impl EncoderPick {
    fn cpu(reason: &str) -> Self {
        tracing::info!(reason, "bản xem trước dùng x264 (CPU), không giữ GPU lease");
        Self {
            encoder: VideoEncoder::X264,
            cuda_decode: false,
            lease: None,
        }
    }
}

/// Chọn encoder xem trước khi đã biết NVENC có sẵn hay không (`nvenc_available`).
/// Không bao giờ trả lỗi: mọi thất bại xin lease đều rơi về x264.
pub async fn pick_preview_encoder(
    hub_url: &str,
    ttl_sec: u64,
    nvenc_available: bool,
) -> EncoderPick {
    if !nvenc_available {
        return EncoderPick::cpu("không có NVENC");
    }
    match acquire_gpu_or_fallback(hub_url, None, PREVIEW_HOLDER, ttl_sec, 0).await {
        Ok(Some(lease)) => EncoderPick {
            encoder: VideoEncoder::NvencHq,
            cuda_decode: true,
            lease: Some(lease),
        },
        Ok(None) => EncoderPick::cpu("hub offline"),
        Err(LeaseError::Busy { .. }) => EncoderPick::cpu("GPU đang bận"),
        Err(LeaseError::Client(err)) => {
            tracing::warn!(%err, "xin GPU lease thất bại");
            EncoderPick::cpu("lỗi client hub")
        }
    }
}

/// Dò NVENC bằng `ffmpeg_bin` rồi chọn encoder xem trước.
pub async fn pick_preview_encoder_probed(
    hub_url: &str,
    ttl_sec: u64,
    ffmpeg_bin: &str,
    probe_timeout_ms: u64,
) -> EncoderPick {
    let available = probe_nvenc(ffmpeg_bin, probe_timeout_ms).await;
    pick_preview_encoder(hub_url, ttl_sec, available).await
}

/// Encoder cho bản cuối: x264, không xin GPU.
pub fn final_encoder() -> VideoEncoder {
    VideoEncoder::X264
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn no_nvenc_picks_x264_without_touching_hub() {
        // Hub không được gọi khi không có NVENC: địa chỉ không tồn tại vẫn phải cho x264.
        let pick = pick_preview_encoder("http://127.0.0.1:1", 30, false).await;
        assert_eq!(pick.encoder, VideoEncoder::X264);
        assert!(!pick.cuda_decode);
        assert!(pick.lease.is_none());
    }

    #[tokio::test]
    async fn offline_hub_falls_back_to_x264_even_when_nvenc_exists() {
        let pick = pick_preview_encoder("http://127.0.0.1:1", 30, true).await;
        assert_eq!(pick.encoder, VideoEncoder::X264);
        assert!(pick.lease.is_none());
    }

    #[tokio::test]
    async fn missing_ffmpeg_probe_falls_back_to_x264() {
        let pick = pick_preview_encoder_probed(
            "http://127.0.0.1:1",
            30,
            "izumi-no-such-ffmpeg-binary",
            2_000,
        )
        .await;
        assert_eq!(pick.encoder, VideoEncoder::X264);
        assert!(pick.lease.is_none());
    }

    #[test]
    fn final_output_is_always_x264() {
        assert_eq!(final_encoder(), VideoEncoder::X264);
    }
}
