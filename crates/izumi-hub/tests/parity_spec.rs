//! Khung đặc tả parity: 106 ca của `hub/tests` (Python) được ghi trong `tests/parity/*.json`.
//! Test này khóa số lượng, tính duy nhất và trạng thái hợp lệ của từng ca; các ca sẽ được
//! port dần ở 6.2–6.5 (mỗi PR đổi `state` sang `ported` khi có test Rust tương ứng).

use std::collections::HashSet;

use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct SpecFile {
    count: usize,
    cases: Vec<Case>,
}

#[derive(Debug, Deserialize)]
struct Case {
    id: String,
    source: String,
    target: String,
    state: String,
}

const SPEC_FILES: [(&str, &str); 6] = [
    ("6.0-machine.json", include_str!("parity/6.0-machine.json")),
    (
        "6.2-registry-supervisor.json",
        include_str!("parity/6.2-registry-supervisor.json"),
    ),
    (
        "6.3-commands-contracts.json",
        include_str!("parity/6.3-commands-contracts.json"),
    ),
    (
        "6.4-lesson-jobs.json",
        include_str!("parity/6.4-lesson-jobs.json"),
    ),
    (
        "6.5-dashboard-mcp.json",
        include_str!("parity/6.5-dashboard-mcp.json"),
    ),
    (
        "1.x-da-co-hoac-bo.json",
        include_str!("parity/1.x-da-co-hoac-bo.json"),
    ),
];

const ALLOWED_TARGETS: [&str; 8] = ["6.0", "6.2", "6.3", "6.4", "6.5", "1.2", "1.3", "bo-Q5"];
const ALLOWED_STATES: [&str; 3] = ["chua-port", "ported", "bo"];

fn load_all() -> Vec<(String, Case)> {
    let mut out = Vec::new();
    for (name, raw) in SPEC_FILES {
        let spec: SpecFile = serde_json::from_str(raw)
            .unwrap_or_else(|err| panic!("{name} không parse được: {err}"));
        assert_eq!(spec.count, spec.cases.len(), "{name}: count lệch số ca");
        for case in spec.cases {
            out.push((name.to_string(), case));
        }
    }
    out
}

#[test]
fn spec_covers_all_106_python_hub_tests() {
    let all = load_all();
    assert_eq!(all.len(), 106, "phải đúng 106 ca của hub/tests");

    let ids: HashSet<&str> = all.iter().map(|(_, c)| c.id.as_str()).collect();
    assert_eq!(ids.len(), 106, "id ca phải duy nhất");
}

#[test]
fn every_case_has_a_known_target_and_state() {
    for (file, case) in load_all() {
        assert!(
            ALLOWED_TARGETS.contains(&case.target.as_str()),
            "{file}: {} có target lạ '{}'",
            case.id,
            case.target
        );
        assert!(
            ALLOWED_STATES.contains(&case.state.as_str()),
            "{file}: {} có state lạ '{}'",
            case.id,
            case.state
        );
        assert!(
            case.source.starts_with("hub/tests/test_") && case.source.ends_with(".py"),
            "{file}: {} có source lạ '{}'",
            case.id,
            case.source
        );
    }
}

#[test]
fn bo_cases_are_only_the_qwen_ones_dropped_by_q5() {
    // Q5 (2026-12-03): bỏ Aoi/Ollama. Chỉ test_qwen và ca qwen của test_phase4b được bỏ.
    let dropped: Vec<String> = load_all()
        .into_iter()
        .filter(|(_, c)| c.state == "bo")
        .map(|(_, c)| c.id)
        .collect();
    assert_eq!(dropped.len(), 3, "bo: {dropped:?}");
    assert!(dropped
        .iter()
        .all(|id| id.starts_with("test_qwen::") || id.starts_with("test_phase4b::test_qwen_chat")));
}

#[test]
fn all_non_dropped_hub_cases_are_ported() {
    let remaining: Vec<String> = load_all()
        .into_iter()
        .filter(|(_, c)| c.state == "chua-port")
        .map(|(f, c)| format!("{f}: {}", c.id))
        .collect();
    assert!(
        remaining.is_empty(),
        "expected 103/103 ported (+3 bo-Q5), still unported: {remaining:?}"
    );
}
