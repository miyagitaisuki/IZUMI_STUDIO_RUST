//! Snapshot test (`insta`) cho `GateReport` và vi phạm TSX: bắt thay đổi hành vi vô tình khi sửa gate.
//!
//! Trường không ổn định (`lesson_dir`, `duration_ms`) được che bằng redaction. Khi hành vi đổi có chủ ý:
//! `INSTA_UPDATE=always cargo test -p izumi-gate --test snapshots`, rồi đọc kỹ diff `.snap` trong PR.
//! Trong CI snapshot thiếu hoặc lệch sẽ làm test fail (insta không tự ghi khi có biến `CI`).

use std::fs;
use std::path::PathBuf;

use izumi_gate::report::GateReport;
use izumi_gate::tsx_ast::check_tsx_source;
use izumi_gate::{run_coder_gate, run_director_gate};

fn lesson(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("izumi_snap_{tag}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp lesson");
    dir
}

macro_rules! snap_report {
    ($name:expr, $report:expr) => {
        insta::assert_json_snapshot!($name, $report, {
            ".lesson_dir" => "[lesson_dir]",
            ".duration_ms" => 0,
        })
    };
}

/// Dọn thư mục tạm và chuẩn hoá `\\` -> `/` trong đường dẫn tương đối, để snapshot giống nhau trên Windows và Linux.
fn finish(dir: &PathBuf, mut report: GateReport) -> GateReport {
    let _ = fs::remove_dir_all(dir);
    for violation in &mut report.violations {
        violation.file = violation.file.take().map(|f| f.replace('\\', "/"));
    }
    report
}

#[test]
fn director_empty_lesson_dir() {
    let dir = lesson("dir_empty");
    let report = finish(&dir, run_director_gate(&dir, false));
    snap_report!("director_empty_lesson_dir", report);
}

#[test]
fn director_cue_coverage_and_short_order() {
    let dir = lesson("dir_cues");
    let plan = serde_json::json!({
        "lane": "creative",
        "total_cues": 4,
        "scenes": [{ "lane": "creative", "cues": [0, 3] }],
        "shorts": [
            { "start": [2, 1], "grammar": { "cue": 2 }, "examples": [{ "cue": 2 }, { "cue": 1 }] }
        ]
    });
    fs::write(dir.join("director_plan.json"), plan.to_string()).expect("write plan");
    let report = finish(&dir, run_director_gate(&dir, false));
    snap_report!("director_cue_coverage_and_short_order", report);
}

#[test]
fn director_invalid_lane_on_plan_and_scene() {
    let dir = lesson("dir_lane");
    let plan = serde_json::json!({
        "lane": "factory",
        "scenes": [{ "lane": "factory", "cues": [0] }]
    });
    fs::write(dir.join("director_plan.json"), plan.to_string()).expect("write plan");
    let report = finish(&dir, run_director_gate(&dir, false));
    snap_report!("director_invalid_lane_on_plan_and_scene", report);
}

#[test]
fn director_project_yaml_speed_mismatch_is_warning() {
    let dir = lesson("dir_speed");
    fs::write(
        dir.join("director_plan.json"),
        r#"{"lane":"creative","scenes":[{"lane":"creative","cues":[0]}]}"#,
    )
    .expect("write plan");
    fs::write(
        dir.join("project.yaml"),
        "series: Minna no Nihongo\naivis_speed: 1.2\n",
    )
    .expect("write project.yaml");
    let report = finish(&dir, run_director_gate(&dir, false));
    snap_report!("director_project_yaml_speed_mismatch_is_warning", report);
}

#[test]
fn coder_empty_lesson_dir() {
    let dir = lesson("coder_empty");
    let report = finish(&dir, run_coder_gate(&dir, false, None));
    snap_report!("coder_empty_lesson_dir", report);
}

#[test]
fn coder_unknown_overlay_and_unsafe_tsx() {
    let dir = lesson("coder_bad");
    let manifest = serde_json::json!({
        "scenes": [
            { "kind": "vislib", "overlay": "unknown_overlay_xyz" },
            { "kind": "custom_scene", "overlay": "white_flash" }
        ]
    });
    fs::write(dir.join("scenes.json"), manifest.to_string()).expect("write manifest");
    fs::create_dir_all(dir.join("custom_scenes")).expect("create custom_scenes");
    fs::write(
        dir.join("custom_scenes").join("Bad.tsx"),
        "import fs from \"node:fs\";\nexport const Bad = () => <div>{eval(\"1\")}</div>;\n",
    )
    .expect("write tsx");
    let report = finish(&dir, run_coder_gate(&dir, false, None));
    snap_report!("coder_unknown_overlay_and_unsafe_tsx", report);
}

#[test]
fn tsx_violations_for_unsafe_and_leaked_furigana_source() {
    let source = r#"import fs from "node:fs";
const x = require("child_process");
export const Bad = () => {
  eval("1+1");
  return <div dangerouslySetInnerHTML={{ __html: `来{き}たため` }} />;
};
"#;
    insta::assert_json_snapshot!(
        "tsx_violations_for_unsafe_and_leaked_furigana_source",
        check_tsx_source("custom_scenes/Bad.tsx", source)
    );
}

#[test]
fn tsx_violations_for_syntax_error() {
    insta::assert_json_snapshot!(
        "tsx_violations_for_syntax_error",
        check_tsx_source(
            "custom_scenes/Broken.tsx",
            "export const Broken = () => <div><span></div>;"
        )
    );
}
