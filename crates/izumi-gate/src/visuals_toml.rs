//! Gate Coder cho `visuals.toml` (Chặng 4 · mục 4.5 PR 1).
//!
//! Bất đối xứng đi lên: file TOML được dịch bằng [`izumi_vislib::visuals_toml::build`], rồi mọi
//! `*.visuals.json` sinh ra đi qua đúng [`validate_visuals`] của gate trên `visuals.json`. Lỗi dịch (cú pháp,
//! khoá lạ, nền không có tên) là lỗi chặn. Hàm này chưa nối vào `3_gate_coder.py` hay `izumi gate`.

use std::path::Path;

use izumi_vislib::assets_fs::AssetFs;
use izumi_vislib::guardrails::{accents, validate_visuals, Findings, ValidateOptions};
use izumi_vislib::{visuals_toml, PyValue};

/// Kiểm `visuals.toml` và các `visuals.json` nó sinh ra.
///
/// `lane` là `"creative"` hoặc `"factory"` (như `get_project_lane`). Trả về lỗi/cảnh báo, không panic.
pub fn check_visuals_toml(
    text: &str,
    lesson_dir: &Path,
    name: &str,
    public_dir: &Path,
    lane: &str,
    fs: &dyn AssetFs,
) -> Findings {
    let report = match visuals_toml::build(text, lesson_dir, name, public_dir, fs) {
        Ok(report) => report,
        Err(err) => {
            return Findings {
                errors: vec![err.to_string()],
                warnings: Vec::new(),
            }
        }
    };
    let accent_list = match accents(fs, &public_dir.join("lottie")) {
        Ok(list) => list,
        Err(err) => {
            return Findings {
                errors: vec![err.to_string()],
                warnings: Vec::new(),
            }
        }
    };
    let mut out = Findings::default();
    for file in report
        .files
        .iter()
        .filter(|f| f.name.ends_with(".visuals.json") || f.name.ends_with(".visuals_9x16.json"))
    {
        let data = match PyValue::from_json_str(&file.text) {
            Ok(data) => data,
            Err(err) => {
                out.errors
                    .push(format!("{}: JSON sinh ra không đọc được: {err}", file.name));
                continue;
            }
        };
        let opts = ValidateOptions {
            cue_count: None,
            public_dir,
            check_assets: true,
            skip_asset_check: false,
            fallback_bg_dir: public_dir,
            lane,
            accents: &accent_list,
        };
        match validate_visuals(&data, &opts, fs) {
            Ok(findings) => {
                out.errors.extend(
                    findings
                        .errors
                        .into_iter()
                        .map(|e| format!("{}: {e}", file.name)),
                );
                out.warnings.extend(
                    findings
                        .warnings
                        .into_iter()
                        .map(|w| format!("{}: {w}", file.name)),
                );
            }
            Err(err) => out.errors.push(format!("{}: {err}", file.name)),
        }
    }
    out
}
