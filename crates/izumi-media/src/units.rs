//! Đơn vị thời gian có kiểu (Chặng 2 · Mục 2.6).
//!
//! Tránh nhầm khung hình với giây: `Frames` và `Seconds` là hai kiểu riêng, chuyển đổi
//! phải đi qua `fps` rõ ràng. Làm tròn theo quy tắc cố định: đổi giây sang khung hình
//! làm tròn về gần nhất, nửa thì lên (`f64::round`).
//!
//! Đây là chuyển đổi thuần, khớp `scene_timing` của `4_build.py` ở repo cũ
//! (`round(sec * fps)`).

use serde::{Deserialize, Serialize};

use crate::MediaError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Frames(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct Seconds(pub f64);

/// Tốc độ khung hình hợp lệ: 1..=240 fps.
fn check_fps(fps: u32) -> Result<(), MediaError> {
    if (1..=240).contains(&fps) {
        Ok(())
    } else {
        Err(MediaError::InvalidFps(fps))
    }
}

impl Seconds {
    pub fn new(value: f64) -> Result<Self, MediaError> {
        if value.is_finite() && value >= 0.0 {
            Ok(Self(value))
        } else {
            Err(MediaError::InvalidDuration(value))
        }
    }

    pub fn to_frames(self, fps: u32) -> Result<Frames, MediaError> {
        check_fps(fps)?;
        Ok(Frames((self.0 * f64::from(fps)).round() as u64))
    }
}

impl Frames {
    pub fn to_seconds(self, fps: u32) -> Result<Seconds, MediaError> {
        check_fps(fps)?;
        Ok(Seconds(self.0 as f64 / f64::from(fps)))
    }

    pub fn checked_add(self, other: Frames) -> Option<Frames> {
        self.0.checked_add(other.0).map(Frames)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seconds_to_frames_rounds_to_nearest_half_up() {
        assert_eq!(Seconds(1.0).to_frames(30).expect("fps"), Frames(30));
        assert_eq!(Seconds(0.5).to_frames(1).expect("fps"), Frames(1));
        assert_eq!(Seconds(0.4).to_frames(1).expect("fps"), Frames(0));
        // 1,02 s × 30 fps = 30,6 → 31
        assert_eq!(Seconds(1.02).to_frames(30).expect("fps"), Frames(31));
    }

    #[test]
    fn frames_to_seconds_is_exact_for_whole_frames() {
        let s = Frames(45).to_seconds(30).expect("fps");
        assert!((s.0 - 1.5).abs() < 1e-12);
    }

    #[test]
    fn round_trip_is_stable_on_frame_grid() {
        // Với mọi số khung hình trong một phút, đi-về phải trả đúng số khung hình ban đầu.
        for fps in [24u32, 25, 30, 60] {
            for n in 0..=(60 * u64::from(fps)) {
                let back = Frames(n)
                    .to_seconds(fps)
                    .and_then(|s| s.to_frames(fps))
                    .expect("valid fps");
                assert_eq!(back, Frames(n), "fps={fps} n={n}");
            }
        }
    }

    #[test]
    fn rejects_invalid_fps_and_negative_or_nan_seconds() {
        assert!(Frames(1).to_seconds(0).is_err());
        assert!(Frames(1).to_seconds(241).is_err());
        assert!(Seconds(1.0).to_frames(0).is_err());
        assert!(Seconds::new(-0.1).is_err());
        assert!(Seconds::new(f64::NAN).is_err());
        assert!(Seconds::new(0.0).is_ok());
    }

    #[test]
    fn checked_add_reports_overflow_instead_of_wrapping() {
        assert_eq!(Frames(1).checked_add(Frames(2)), Some(Frames(3)));
        assert_eq!(Frames(u64::MAX).checked_add(Frames(1)), None);
    }
}
