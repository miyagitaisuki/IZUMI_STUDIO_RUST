//! Golden của `izumi-media::brand` (Chặng 2 · Mục 2.4): đối số ffmpeg phải khớp từng phần tử
//! với `apps/opencut/scripts/brand_intro.py`. Golden sinh bằng `python3 tools/gen_brand_golden.py`.

use std::collections::BTreeMap;

use izumi_media::brand::{apply_long_args, apply_short_args, concat_args, Probe};
use serde::Deserialize;

const GOLDEN: &str = include_str!("golden/brand_args.json");

#[derive(Deserialize)]
struct Golden {
    probes: BTreeMap<String, ProbeJson>,
    cases: Vec<Case>,
}

#[derive(Deserialize)]
struct ProbeJson {
    has_audio: bool,
    duration_s: f64,
}

#[derive(Deserialize)]
struct Case {
    name: String,
    #[serde(rename = "fn")]
    func: String,
    first: Option<String>,
    second: Option<String>,
    video: Option<String>,
    args: Vec<String>,
}

fn probe(golden: &Golden, name: &str) -> Probe {
    let p = golden
        .probes
        .get(name)
        .unwrap_or_else(|| panic!("golden thiếu probe cho {name}"));
    Probe {
        has_audio: p.has_audio,
        duration_s: p.duration_s,
    }
}

fn required(value: &Option<String>, field: &str, case: &str) -> String {
    value
        .clone()
        .unwrap_or_else(|| panic!("ca {case} thiếu trường {field}"))
}

#[test]
fn brand_args_match_python_golden() {
    let golden: Golden = serde_json::from_str(GOLDEN).expect("golden là JSON hợp lệ");
    assert!(!golden.cases.is_empty(), "golden phải có ít nhất một ca");

    for case in &golden.cases {
        let got = match case.func.as_str() {
            "concat" => {
                let first = required(&case.first, "first", &case.name);
                let second = required(&case.second, "second", &case.name);
                concat_args(
                    (&first, probe(&golden, &first)),
                    (&second, probe(&golden, &second)),
                    "out.mp4",
                    1920,
                    1080,
                )
            }
            "apply_long" => {
                let video = required(&case.video, "video", &case.name);
                // Bài dài không cần probe: chỉ dùng video và logo.
                apply_long_args(&video, "corner.png", "out.mp4")
            }
            "apply_short" => {
                let video = required(&case.video, "video", &case.name);
                apply_short_args(
                    ("intro_9x16.mp4", probe(&golden, "intro_9x16.mp4")),
                    (&video, probe(&golden, &video)),
                    "corner.png",
                    "out.mp4",
                )
            }
            other => panic!("ca {} có hàm lạ: {other}", case.name),
        };
        assert_eq!(
            got, case.args,
            "ca {} lệch golden Python (đối số ffmpeg)",
            case.name
        );
    }
}

// ---- Drift: hằng số phải khớp brand_intro.py ----

fn python_source() -> String {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../apps/opencut/scripts/brand_intro.py"
    );
    // Chuẩn hoá CRLF -> LF: checkout Windows (autocrlf) ghi CRLF, còn các mẫu so khớp dùng "\n".
    std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("không đọc được {path}: {e}"))
        .replace("\r\n", "\n")
}

#[test]
fn constants_match_python_source() {
    let src = python_source();
    assert!(
        src.contains("\nINTRO_SECONDS = 6.0\n"),
        "INTRO_SECONDS lệch brand_intro.py"
    );
    assert!(src.contains("\nFPS = 30\n"), "FPS lệch brand_intro.py");
    assert_eq!(izumi_media::brand::FPS, 30);
    assert_eq!(izumi_media::brand::INTRO_SECONDS, "6.0");
    assert!(
        src.contains("ENC = [\"-c:v\", \"libx264\", \"-pix_fmt\", \"yuv420p\", \"-crf\", \"18\""),
        "ENC lệch brand_intro.py"
    );
}
