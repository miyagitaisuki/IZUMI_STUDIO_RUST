pub mod approval;
pub mod asset_extract;
pub mod coder;
pub mod coverage;
pub mod director;
pub mod hash;
pub mod jp_text;
pub mod lane;
pub mod presets;
pub mod report;
pub mod rubric;
pub mod scorecard;
pub mod storyboard;
pub mod structure;
pub mod tsc;
pub mod tsx_approval;
pub mod tsx_ast;
pub mod visuals_ast;

use std::path::Path;
use std::time::Instant;

use crate::report::GateReport;

pub use coder::run_coder_gate;
pub use director::run_director_gate;

pub fn run_all_gates(lesson_dir: &Path, strict: bool, presets_file: Option<&Path>) -> GateReport {
    let started = Instant::now();
    let dir_report = run_director_gate(lesson_dir, strict);
    let coder_report = run_coder_gate(lesson_dir, strict, presets_file);

    let mut violations = dir_report.violations;
    violations.extend(coder_report.violations);

    let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    GateReport::build(
        "all",
        lesson_dir.display().to_string(),
        strict,
        duration_ms,
        coder_report.metrics,
        violations,
    )
}
