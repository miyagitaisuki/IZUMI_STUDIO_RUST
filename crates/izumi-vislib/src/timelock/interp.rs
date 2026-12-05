//! `TimeInterpolator`: nội suy tuyến tính từ vị trí ký tự sang giây (`timelock.py`).
//!
//! Đầu vào là `f64`: Python có thể nhận `int` cho `start_s`/`end_s`, nhưng đường chạy thật (manifest) luôn có
//! `float`, nên golden ép `float` ở harness trước khi gọi (xem `tools/gen_vislib_core_golden.py`).

use super::text::{plain_text, reading_text};
use super::{round3, WordTiming};

/// Bảng mốc `(x, y)` theo thứ tự tăng dần của `x`.
#[derive(Debug, Clone, PartialEq)]
pub struct TimeInterpolator {
    /// Vị trí ký tự của từng mốc.
    pub xs: Vec<f64>,
    /// Thời điểm (giây) của từng mốc.
    pub ys: Vec<f64>,
}

impl TimeInterpolator {
    /// `TimeInterpolator(xs, ys)`: độ dài lệch hoặc rỗng thì dùng mốc mặc định `[0, 1] -> [0, 0]`.
    pub fn new(xs: Vec<f64>, ys: Vec<f64>) -> Self {
        if xs.is_empty() || xs.len() != ys.len() {
            Self {
                xs: vec![0.0, 1.0],
                ys: vec![0.0, 0.0],
            }
        } else {
            Self { xs, ys }
        }
    }

    /// `interpolate(x)`: giá trị đã làm tròn 3 chữ số.
    pub fn interpolate(&self, x: f64) -> f64 {
        let (Some(&first_x), Some(&last_x)) = (self.xs.first(), self.xs.last()) else {
            return 0.0;
        };
        if x <= first_x {
            return round3(self.ys[0]);
        }
        if x >= last_x {
            return round3(self.ys[self.ys.len() - 1]);
        }
        for i in 0..self.xs.len().saturating_sub(1) {
            let (x0, x1) = (self.xs[i], self.xs[i + 1]);
            if x0 <= x && x <= x1 {
                if x1 <= x0 {
                    return round3(self.ys[i]);
                }
                let t = (x - x0) / (x1 - x0);
                return round3(self.ys[i] + t * (self.ys[i + 1] - self.ys[i]));
            }
        }
        round3(self.ys[self.ys.len() - 1])
    }

    /// `from_boundaries`: dựng mốc từ ranh giới từ/mora. `use_reading` đếm theo chữ đọc.
    pub fn from_boundaries(
        text: &str,
        boundaries: &[WordTiming],
        start_s: f64,
        end_s: f64,
        use_reading: bool,
    ) -> Self {
        let reference = if use_reading {
            reading_text(text)
        } else {
            plain_text(text)
        };
        let total_len = super::py_count(&reference).max(1) as f64;
        if boundaries.is_empty() {
            return Self::new(vec![0.0, total_len], vec![start_s, end_s]);
        }
        let b_total = boundaries
            .iter()
            .map(|b| super::py_count(&plain_text(&b.text)).max(1))
            .sum::<usize>()
            .max(1) as f64;
        let mut xs = vec![0.0];
        let mut ys = vec![start_s];
        let mut acc = 0usize;
        for b in boundaries {
            let w_len = super::py_count(&plain_text(&b.text)).max(1);
            let x_start = (acc as f64 / b_total) * total_len;
            if x_start > last(&xs) {
                xs.push(x_start);
                ys.push(b.start_s);
            }
            acc += w_len;
            let x_end = (acc as f64 / b_total) * total_len;
            if x_end > last(&xs) {
                xs.push(x_end);
                ys.push(b.end_s);
            }
        }
        if last(&xs) < total_len {
            xs.push(total_len);
            ys.push(end_s);
        }
        Self::new(xs, ys)
    }
}

fn last(v: &[f64]) -> f64 {
    v.last().copied().unwrap_or(f64::NEG_INFINITY)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interpolates_between_knots_and_rounds() {
        let it = TimeInterpolator::new(vec![0.0, 3.0], vec![0.0, 1.0]);
        assert_eq!(it.interpolate(1.0), 0.333);
        assert_eq!(it.interpolate(-5.0), 0.0);
        assert_eq!(it.interpolate(9.0), 1.0);
    }

    #[test]
    fn mismatched_lengths_fall_back_to_default_knots() {
        let it = TimeInterpolator::new(vec![0.0], vec![0.5, 2.0]);
        assert_eq!(it.xs, vec![0.0, 1.0]);
        assert_eq!(it.ys, vec![0.0, 0.0]);
    }
}
