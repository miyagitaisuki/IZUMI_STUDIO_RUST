//! Chọn bộ mã hoá video cho bước dựng (Mục 5.5), có GPU lease của hub.
//!
//! - Bản xem trước: NVENC HQ cq19 + cuda decode khi (1) ffmpeg có `h264_nvenc` và `nvidia-smi` thấy GPU,
//!   và (2) xin được `GpuLeaseGuard` từ hub. Lease được giữ đến khi `GpuLeaseGuard` bị drop hoặc release.
//! - Bản cuối: NVENC HQ cq25 + cuda decode, cùng điều kiện như trên (mặc định đã chốt).
//!   Chọn tường minh x264 bằng [`FinalPolicy::X264`].
//! - Mọi trường hợp còn lại (không có NVIDIA GPU, hub offline, GPU đang bận, lỗi client) rơi về x264 trên CPU,
//!   không lỗi: CI không đỏ khi máy không có GPU.

use izumi_media::video_encoder::{probe_nvenc, VideoEncoder, FINAL_CQ, PREVIEW_CQ};

use crate::lease_guard::{acquire_gpu_or_fallback, GpuLeaseGuard, LeaseError};

/// Tên người giữ lease của bước mã hoá xem trước (hiện trên hub).
pub const PREVIEW_HOLDER: &str = "izumi_video_preview";
/// Tên người giữ lease của bước mã hoá bản cuối (hiện trên hub).
pub const FINAL_HOLDER: &str = "izumi_video_final";

/// Chính sách bản cuối: mặc định NVENC cq25; `X264` ép x264 CPU (không xin lease).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FinalPolicy {
    NvencDefault,
    X264,
}

/// Kết quả chọn encoder. `lease` giữ GPU khi `encoder` là NVENC; phải được giữ sống đến hết lần mã hoá.
pub struct EncoderPick {
    pub encoder: VideoEncoder,
    /// `-hwaccel cuda` khi giải mã; chỉ có nghĩa với NVENC.
    pub cuda_decode: bool,
    pub lease: Option<GpuLeaseGuard>,
}

impl EncoderPick {
    fn cpu(reason: &str) -> Self {
        tracing::info!(reason, "dùng x264 (CPU), không giữ GPU lease");
        Self {
            encoder: VideoEncoder::X264,
            cuda_decode: false,
            lease: None,
        }
    }
}

/// Chọn NVENC với `cq` và người giữ lease `holder`, hoặc rơi về x264 khi không có GPU/lease.
/// Không bao giờ trả lỗi.
async fn pick_nvenc_or_x264(
    hub_url: &str,
    ttl_sec: u64,
    nvenc_available: bool,
    holder: &str,
    cq: u8,
) -> EncoderPick {
    if !nvenc_available {
        return EncoderPick::cpu("không có NVENC");
    }
    match acquire_gpu_or_fallback(hub_url, None, holder, ttl_sec, 0).await {
        Ok(Some(lease)) => EncoderPick {
            encoder: VideoEncoder::NvencHq { cq },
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

/// Chọn encoder xem trước (NVENC cq19) khi đã biết NVENC có sẵn hay không.
pub async fn pick_preview_encoder(
    hub_url: &str,
    ttl_sec: u64,
    nvenc_available: bool,
) -> EncoderPick {
    pick_nvenc_or_x264(
        hub_url,
        ttl_sec,
        nvenc_available,
        PREVIEW_HOLDER,
        PREVIEW_CQ,
    )
    .await
}

/// Chọn encoder bản cuối (NVENC cq25 theo mặc định; `FinalPolicy::X264` ép x264).
pub async fn pick_final_encoder(
    hub_url: &str,
    ttl_sec: u64,
    nvenc_available: bool,
    policy: FinalPolicy,
) -> EncoderPick {
    match policy {
        FinalPolicy::X264 => EncoderPick::cpu("ép x264 cho bản cuối"),
        FinalPolicy::NvencDefault => {
            pick_nvenc_or_x264(hub_url, ttl_sec, nvenc_available, FINAL_HOLDER, FINAL_CQ).await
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

/// Dò NVENC bằng `ffmpeg_bin` rồi chọn encoder bản cuối.
pub async fn pick_final_encoder_probed(
    hub_url: &str,
    ttl_sec: u64,
    ffmpeg_bin: &str,
    probe_timeout_ms: u64,
    policy: FinalPolicy,
) -> EncoderPick {
    let available = probe_nvenc(ffmpeg_bin, probe_timeout_ms).await;
    pick_final_encoder(hub_url, ttl_sec, available, policy).await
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

    #[tokio::test]
    async fn final_default_is_nvenc_cq25_only_when_a_lease_is_granted() {
        // Không có GPU: bản cuối rơi về x264 mà không chạm hub.
        let no_gpu =
            pick_final_encoder("http://127.0.0.1:1", 30, false, FinalPolicy::NvencDefault).await;
        assert_eq!(no_gpu.encoder, VideoEncoder::X264);
        assert!(no_gpu.lease.is_none());
        // Có GPU nhưng hub offline (không có lease): vẫn x264.
        let offline =
            pick_final_encoder("http://127.0.0.1:1", 30, true, FinalPolicy::NvencDefault).await;
        assert_eq!(offline.encoder, VideoEncoder::X264);
        assert!(offline.lease.is_none());
    }

    #[tokio::test]
    async fn explicit_x264_policy_ignores_gpu() {
        let pick = pick_final_encoder("http://127.0.0.1:1", 30, true, FinalPolicy::X264).await;
        assert_eq!(pick.encoder, VideoEncoder::X264);
        assert!(pick.lease.is_none());
    }
}
