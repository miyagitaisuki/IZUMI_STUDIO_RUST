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

#[cfg(test)]
mod tests {
    use super::*;

    // Golden từ lesson_audio.py với mặc định của Python.
    const GOLDEN_MUSIC: &str = "loudnorm=I=-30:TP=-3:LRA=7,volume=-7.0dB";
    const GOLDEN_DUCK: &str =
        "sidechaincompress=threshold=0.025:ratio=3.5:attack=120:release=1400:makeup=1";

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
