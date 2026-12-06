//! Chọn bộ mã hoá video cho bước dựng (Mục 5.5), có GPU lease của hub.
//!
//! - Bản xem trước: NVENC HQ cq19 + cuda decode, chỉ khi (1) NVENC khả dụng (FFmpeg có `h264_nvenc` và
//!   `nvidia-smi` thấy GPU) và (2) hub cấp `GpuLeaseGuard`. Lease được giữ đến khi `EncoderPick` bị drop.
//! - Bản cuối: NVENC HQ cq25 + cuda decode, cùng điều kiện (mặc định đã chốt). [`FinalPolicy::X264`] ép x264.
//! - Mọi trường hợp còn lại (không có GPU, hub offline, GPU đang bận, lỗi client) rơi về x264 trên CPU,
//!   có log lý do. Không bao giờ trả lỗi: CI không đỏ khi máy không có GPU.
//!
//! Logic quyết định là hàm thuần [`decide`]: test không cần GPU hay hub.

use izumi_media::video_encoder::{VideoEncoder, FINAL_CQ, PREVIEW_CQ};

use crate::lease_guard::{acquire_gpu_or_fallback, GpuLeaseGuard, LeaseError};

/// Tên người giữ lease của bước xem trước (hiện trên hub).
pub const PREVIEW_HOLDER: &str = "izumi_video_preview";
/// Tên người giữ lease của bước bản cuối (hiện trên hub).
pub const FINAL_HOLDER: &str = "izumi_video_final";

/// Chính sách bản cuối: mặc định NVENC cq25; `X264` ép x264 CPU (không xin lease).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FinalPolicy {
    NvencDefault,
    X264,
}

/// Kết quả xin lease GPU, tách khỏi hub để [`decide`] là hàm thuần.
pub enum LeaseOutcome {
    Granted(GpuLeaseGuard),
    HubOffline,
    Busy,
    ClientError(String),
}

/// Encoder đã chọn. `lease` giữ GPU khi `encoder` là NVENC; phải được giữ sống đến hết lần mã hoá.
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

/// Quyết định thuần: NVENC với `cq` khi có NVENC và lease; ngược lại x264 (có lý do).
pub fn decide(nvenc_available: bool, outcome: LeaseOutcome, cq: u8) -> EncoderPick {
    if !nvenc_available {
        return EncoderPick::cpu("không có NVENC");
    }
    match outcome {
        LeaseOutcome::Granted(lease) => EncoderPick {
            encoder: VideoEncoder::NvencHq { cq },
            cuda_decode: true,
            lease: Some(lease),
        },
        LeaseOutcome::HubOffline => EncoderPick::cpu("hub offline"),
        LeaseOutcome::Busy => EncoderPick::cpu("GPU đang bận"),
        LeaseOutcome::ClientError(error) => {
            tracing::warn!(%error, "xin GPU lease thất bại");
            EncoderPick::cpu("lỗi client hub")
        }
    }
}

async fn acquire(hub_url: &str, ttl_sec: u64, holder: &str) -> LeaseOutcome {
    match acquire_gpu_or_fallback(hub_url, None, holder, ttl_sec, 0).await {
        Ok(Some(lease)) => LeaseOutcome::Granted(lease),
        Ok(None) => LeaseOutcome::HubOffline,
        Err(LeaseError::Busy { .. }) => LeaseOutcome::Busy,
        Err(LeaseError::Client(error)) => LeaseOutcome::ClientError(error.to_string()),
    }
}

/// Chọn encoder xem trước (NVENC cq19). Không gọi hub khi NVENC không khả dụng.
pub async fn pick_preview_encoder(
    hub_url: &str,
    ttl_sec: u64,
    nvenc_available: bool,
) -> EncoderPick {
    if !nvenc_available {
        return EncoderPick::cpu("không có NVENC");
    }
    let outcome = acquire(hub_url, ttl_sec, PREVIEW_HOLDER).await;
    decide(true, outcome, PREVIEW_CQ)
}

/// Chọn encoder bản cuối (NVENC cq25 theo mặc định; [`FinalPolicy::X264`] ép x264).
pub async fn pick_final_encoder(
    hub_url: &str,
    ttl_sec: u64,
    nvenc_available: bool,
    policy: FinalPolicy,
) -> EncoderPick {
    match policy {
        FinalPolicy::X264 => EncoderPick::cpu("ép x264 cho bản cuối"),
        FinalPolicy::NvencDefault if !nvenc_available => EncoderPick::cpu("không có NVENC"),
        FinalPolicy::NvencDefault => {
            let outcome = acquire(hub_url, ttl_sec, FINAL_HOLDER).await;
            decide(true, outcome, FINAL_CQ)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lease() -> LeaseOutcome {
        LeaseOutcome::Granted(GpuLeaseGuard::new("http://127.0.0.1:1", "lease-test"))
    }

    #[test]
    fn preview_with_lease_picks_nvenc_cq19_and_cuda_decode() {
        let pick = decide(true, lease(), PREVIEW_CQ);
        assert_eq!(pick.encoder, VideoEncoder::NvencHq { cq: 19 });
        assert!(pick.cuda_decode);
        assert!(pick.lease.is_some());
    }

    #[test]
    fn final_with_lease_picks_nvenc_cq25_and_cuda_decode() {
        let pick = decide(true, lease(), FINAL_CQ);
        assert_eq!(pick.encoder, VideoEncoder::NvencHq { cq: 25 });
        assert!(pick.cuda_decode);
        assert!(pick.lease.is_some());
    }

    #[test]
    fn without_nvenc_falls_back_to_x264_and_drops_the_lease() {
        let pick = decide(false, lease(), FINAL_CQ);
        assert_eq!(pick.encoder, VideoEncoder::X264);
        assert!(!pick.cuda_decode);
        assert!(pick.lease.is_none());
    }

    #[test]
    fn hub_offline_busy_or_error_fall_back_to_x264() {
        for outcome in [
            LeaseOutcome::HubOffline,
            LeaseOutcome::Busy,
            LeaseOutcome::ClientError("connection reset".to_owned()),
        ] {
            let pick = decide(true, outcome, PREVIEW_CQ);
            assert_eq!(pick.encoder, VideoEncoder::X264);
            assert!(pick.lease.is_none());
        }
    }

    #[tokio::test]
    async fn no_nvenc_gives_x264_without_asking_the_hub() {
        let preview = pick_preview_encoder("http://127.0.0.1:1", 30, false).await;
        assert_eq!(preview.encoder, VideoEncoder::X264);
        let final_pick =
            pick_final_encoder("http://127.0.0.1:1", 30, false, FinalPolicy::NvencDefault).await;
        assert_eq!(final_pick.encoder, VideoEncoder::X264);
        assert!(final_pick.lease.is_none());
    }

    #[tokio::test]
    async fn offline_hub_gives_x264_for_both_stages() {
        let preview = pick_preview_encoder("http://127.0.0.1:1", 30, true).await;
        assert_eq!(preview.encoder, VideoEncoder::X264);
        let final_pick =
            pick_final_encoder("http://127.0.0.1:1", 30, true, FinalPolicy::NvencDefault).await;
        assert_eq!(final_pick.encoder, VideoEncoder::X264);
        assert!(final_pick.lease.is_none());
    }

    #[tokio::test]
    async fn explicit_x264_policy_ignores_gpu() {
        let pick = pick_final_encoder("http://127.0.0.1:1", 30, true, FinalPolicy::X264).await;
        assert_eq!(pick.encoder, VideoEncoder::X264);
        assert!(pick.lease.is_none());
    }
}
