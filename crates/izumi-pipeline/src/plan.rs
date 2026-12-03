use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Build stage matching `4_build.py --stage`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BuildStage {
    Full,
    Preview,
    AudioOnly,
}

/// A single executable step in a lesson build plan (Chặng 1 · Mục 1.1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Step {
    pub label: String,
    pub program: String,
    #[serde(default)]
    pub args: Vec<String>,
    pub cwd: PathBuf,
    #[serde(default)]
    pub needs_gpu: bool,
    /// Per-step timeout in seconds (defaults to 900s if omitted in legacy plan JSON).
    #[serde(default = "default_step_timeout_s")]
    pub timeout_s: u64,
    #[serde(default)]
    pub inputs: Vec<PathBuf>,
    #[serde(default)]
    pub outputs: Vec<PathBuf>,
}

fn default_step_timeout_s() -> u64 {
    900
}

/// Ordered sequence of steps for building one lesson.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildPlan {
    pub lesson_id: String,
    pub stage: BuildStage,
    pub steps: Vec<Step>,
}

/// Difference between a generated Rust plan and a Python golden `plan.<stage>.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanDiff {
    pub step_index: usize,
    pub field: &'static str,
    pub golden: String,
    pub actual: String,
}

#[derive(Debug, Error)]
pub enum PlanError {
    #[error("failed to read plan file '{path}': {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("invalid plan JSON in '{path}': {source}")]
    Json {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },

    #[error("plan validation error: {0}")]
    Validation(String),

    #[error("step label '{0}' not found in build plan")]
    StepNotFound(String),
}

impl BuildPlan {
    pub fn load_from_json(path: &Path) -> Result<Self, PlanError> {
        let raw = fs::read_to_string(path).map_err(|source| PlanError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        let clean = raw.strip_prefix('\u{FEFF}').unwrap_or(&raw);
        let plan: Self = serde_json::from_str(clean).map_err(|source| PlanError::Json {
            path: path.to_path_buf(),
            source,
        })?;
        plan.validate()?;
        Ok(plan)
    }

    pub fn validate(&self) -> Result<(), PlanError> {
        if self.lesson_id.trim().is_empty() {
            return Err(PlanError::Validation(
                "lesson_id must not be empty".to_string(),
            ));
        }
        if self.steps.is_empty() {
            return Err(PlanError::Validation(
                "build plan must contain at least one step".to_string(),
            ));
        }
        let mut seen_labels: HashSet<&str> = HashSet::with_capacity(self.steps.len());
        for (idx, step) in self.steps.iter().enumerate() {
            if step.label.trim().is_empty() {
                return Err(PlanError::Validation(format!(
                    "steps[{idx}].label must not be empty"
                )));
            }
            if !seen_labels.insert(step.label.as_str()) {
                return Err(PlanError::Validation(format!(
                    "duplicate step label '{}'",
                    step.label
                )));
            }
            if step.program.trim().is_empty() {
                return Err(PlanError::Validation(format!(
                    "steps[{idx}] ('{}').program must not be empty",
                    step.label
                )));
            }
            if step.timeout_s == 0 {
                return Err(PlanError::Validation(format!(
                    "steps[{idx}] ('{}').timeout_s must be > 0",
                    step.label
                )));
            }
        }
        Ok(())
    }

    /// Return slice of steps starting from `from_label` (implements `--from <step>`).
    pub fn slice_from(&self, from_label: &str) -> Result<&[Step], PlanError> {
        let pos = self
            .steps
            .iter()
            .position(|s| s.label.eq_ignore_ascii_case(from_label))
            .ok_or_else(|| PlanError::StepNotFound(from_label.to_string()))?;
        Ok(&self.steps[pos..])
    }

    /// Compare this plan against a Python golden plan (Mục 1.1 parity check).
    pub fn diff_against_golden(&self, golden: &Self) -> Vec<PlanDiff> {
        let mut diffs = Vec::new();
        if self.steps.len() != golden.steps.len() {
            diffs.push(PlanDiff {
                step_index: 0,
                field: "steps.len",
                golden: golden.steps.len().to_string(),
                actual: self.steps.len().to_string(),
            });
        }
        for (idx, (g, a)) in golden.steps.iter().zip(self.steps.iter()).enumerate() {
            if g.label != a.label {
                diffs.push(PlanDiff {
                    step_index: idx,
                    field: "label",
                    // CLONE_REASON: PlanDiff sở hữu chuỗi để báo cáo sau khi mượn xong
                    golden: g.label.clone(),
                    // CLONE_REASON: PlanDiff sở hữu chuỗi để báo cáo sau khi mượn xong
                    actual: a.label.clone(),
                });
            }
            if g.program != a.program {
                diffs.push(PlanDiff {
                    step_index: idx,
                    field: "program",
                    // CLONE_REASON: PlanDiff sở hữu chuỗi để báo cáo sau khi mượn xong
                    golden: g.program.clone(),
                    // CLONE_REASON: PlanDiff sở hữu chuỗi để báo cáo sau khi mượn xong
                    actual: a.program.clone(),
                });
            }
            if g.args != a.args {
                diffs.push(PlanDiff {
                    step_index: idx,
                    field: "args",
                    golden: format!("{:?}", g.args),
                    actual: format!("{:?}", a.args),
                });
            }
            if g.needs_gpu != a.needs_gpu {
                diffs.push(PlanDiff {
                    step_index: idx,
                    field: "needs_gpu",
                    golden: g.needs_gpu.to_string(),
                    actual: a.needs_gpu.to_string(),
                });
            }
        }
        diffs
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_step(label: &str, needs_gpu: bool) -> Step {
        Step {
            label: label.to_string(),
            program: "python".to_string(),
            args: vec!["script.py".to_string()],
            cwd: PathBuf::from("."),
            needs_gpu,
            timeout_s: 600,
            inputs: Vec::new(),
            outputs: Vec::new(),
        }
    }

    fn sample_plan() -> BuildPlan {
        BuildPlan {
            lesson_id: "try-n2-96-99".to_string(),
            stage: BuildStage::Full,
            steps: vec![
                sample_step("tts", true),
                sample_step("words", true),
                sample_step("scenes", false),
                sample_step("render", true),
            ],
        }
    }

    #[test]
    fn validates_good_plan_and_rejects_empty_or_duplicate() {
        assert!(sample_plan().validate().is_ok());

        let mut empty = sample_plan();
        empty.steps.clear();
        assert!(empty.validate().is_err());

        let mut dup = sample_plan();
        dup.steps.push(sample_step("tts", false));
        assert!(dup.validate().is_err());

        let mut zero_timeout = sample_plan();
        zero_timeout.steps[0].timeout_s = 0;
        assert!(zero_timeout.validate().is_err());
    }

    #[test]
    fn slice_from_starts_at_requested_step_case_insensitive() {
        let plan = sample_plan();
        let sliced = plan.slice_from("SCENES").expect("slice_from");
        assert_eq!(sliced.len(), 2);
        assert_eq!(sliced[0].label, "scenes");
        assert_eq!(sliced[1].label, "render");
        assert!(plan.slice_from("nonexistent").is_err());
    }

    #[test]
    fn diff_against_golden_detects_mismatches() {
        let golden = sample_plan();
        assert!(golden.diff_against_golden(&golden).is_empty());

        let mut actual = sample_plan();
        actual.steps[1].needs_gpu = false;
        actual.steps[2].args = vec!["other.py".to_string()];
        let diffs = actual.diff_against_golden(&golden);
        assert_eq!(diffs.len(), 2);
        assert_eq!(diffs[0].field, "needs_gpu");
        assert_eq!(diffs[1].field, "args");
    }
}
