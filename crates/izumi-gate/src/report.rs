use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GateViolation {
    pub code: String,
    pub severity: Severity,
    pub file: Option<String>,
    pub line: Option<u32>,
    pub column: Option<u32>,
    pub message: String,
    pub hint: Option<String>,
}

impl GateViolation {
    pub fn error(
        code: impl Into<String>,
        file: Option<String>,
        line: Option<u32>,
        column: Option<u32>,
        message: impl Into<String>,
        hint: Option<&str>,
    ) -> Self {
        Self {
            code: code.into(),
            severity: Severity::Error,
            file,
            line,
            column,
            message: message.into(),
            hint: hint.map(ToString::to_string),
        }
    }

    pub fn warning(
        code: impl Into<String>,
        file: Option<String>,
        line: Option<u32>,
        column: Option<u32>,
        message: impl Into<String>,
        hint: Option<&str>,
    ) -> Self {
        Self {
            code: code.into(),
            severity: Severity::Warning,
            file,
            line,
            column,
            message: message.into(),
            hint: hint.map(ToString::to_string),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GateMetrics {
    pub total_scenes: usize,
    pub vislib_scenes: usize,
    pub custom_scenes: usize,
    pub custom_ratio: f64,
    pub hash_ok: Option<bool>,
}

impl GateMetrics {
    pub fn compute_ratio(&mut self) {
        if self.total_scenes == 0 {
            self.custom_ratio = 0.0;
        } else {
            let ratio = (self.custom_scenes as f64) / (self.total_scenes as f64);
            self.custom_ratio = if ratio.is_finite() { ratio } else { 0.0 };
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GateReport {
    pub gate: String,
    pub lesson_dir: String,
    pub passed: bool,
    pub error_count: usize,
    pub warning_count: usize,
    pub duration_ms: u64,
    pub metrics: GateMetrics,
    pub violations: Vec<GateViolation>,
}

impl GateReport {
    pub fn build(
        gate: impl Into<String>,
        lesson_dir: impl Into<String>,
        strict: bool,
        duration_ms: u64,
        mut metrics: GateMetrics,
        violations: Vec<GateViolation>,
    ) -> Self {
        metrics.compute_ratio();
        let error_count = violations
            .iter()
            .filter(|v| v.severity == Severity::Error)
            .count();
        let warning_count = violations
            .iter()
            .filter(|v| v.severity == Severity::Warning)
            .count();
        let passed = error_count == 0 && (!strict || warning_count == 0);

        Self {
            gate: gate.into(),
            lesson_dir: lesson_dir.into(),
            passed,
            error_count,
            warning_count,
            duration_ms,
            metrics,
            violations,
        }
    }
}
