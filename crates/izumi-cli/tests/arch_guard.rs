//! Rust workspace architecture layer checker (replaces `.github/scripts/check_rust_arch.py`).
//!
//! Invokes `cargo metadata --no-deps --format-version 1` and enforces strict crate layering rules
//! plus directed cycle checks across all workspace members.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::process::Command;

use serde_json::Value;

fn allowed_internal_deps() -> BTreeMap<&'static str, BTreeSet<&'static str>> {
    BTreeMap::from([
        ("izumi-gate", BTreeSet::new()),
        ("izumi-db", BTreeSet::new()),
        ("izumi-media", BTreeSet::new()),
        ("izumi-sync", BTreeSet::new()),
        ("izumi-vislib", BTreeSet::new()),
        ("izumi-hub", BTreeSet::from(["izumi-db"])),
        (
            "izumi-mcp",
            BTreeSet::from(["izumi-db", "izumi-gate", "izumi-hub", "izumi-media"]),
        ),
        // `opencut-render` is optional (behind `--features native-render`).
        (
            "izumi-pipeline",
            BTreeSet::from([
                "izumi-db",
                "izumi-gate",
                "izumi-hub",
                "izumi-media",
                "izumi-sync",
                "izumi-vislib",
                "opencut-render",
            ]),
        ),
        (
            "izumi-cli",
            BTreeSet::from([
                "izumi-db",
                "izumi-gate",
                "izumi-hub",
                "izumi-mcp",
                "izumi-media",
                "izumi-pipeline",
                "izumi-sync",
                "izumi-vislib",
            ]),
        ),
        // OpenCut crates must remain strictly decoupled from `izumi-*`.
        ("opencut-media", BTreeSet::new()),
        ("opencut-project", BTreeSet::new()),
        (
            "opencut-render",
            BTreeSet::from(["opencut-media", "opencut-project"]),
        ),
        (
            "opencut-cli",
            BTreeSet::from(["opencut-media", "opencut-project", "opencut-render"]),
        ),
    ])
}

fn extract_workspace_graph(metadata: &Value) -> BTreeMap<String, BTreeSet<String>> {
    let packages = metadata
        .get("packages")
        .and_then(Value::as_array)
        .expect("cargo metadata packages array");
    let workspace_names: BTreeSet<&str> = packages
        .iter()
        .filter_map(|p| p.get("name").and_then(Value::as_str))
        .collect();

    let mut graph: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for pkg in packages {
        let Some(name) = pkg.get("name").and_then(Value::as_str) else {
            continue;
        };
        let mut deps = BTreeSet::new();
        if let Some(arr) = pkg.get("dependencies").and_then(Value::as_array) {
            for dep in arr {
                let dep_name = dep.get("name").and_then(Value::as_str);
                let dep_kind = dep.get("kind").and_then(Value::as_str);
                if let Some(dn) = dep_name {
                    if workspace_names.contains(dn) && dep_kind != Some("dev") {
                        deps.insert(dn.to_string());
                    }
                }
            }
        }
        graph.insert(name.to_string(), deps);
    }
    graph
}

fn find_cycles(graph: &BTreeMap<String, BTreeSet<String>>) -> Vec<Vec<String>> {
    fn dfs(
        node: &str,
        graph: &BTreeMap<String, BTreeSet<String>>,
        visited: &mut BTreeSet<String>,
        in_stack: &mut BTreeSet<String>,
        stack: &mut Vec<String>,
        cycles: &mut Vec<Vec<String>>,
    ) {
        visited.insert(node.to_string());
        in_stack.insert(node.to_string());
        stack.push(node.to_string());
        if let Some(neighbors) = graph.get(node) {
            for nxt in neighbors {
                if !visited.contains(nxt.as_str()) {
                    dfs(nxt, graph, visited, in_stack, stack, cycles);
                } else if in_stack.contains(nxt.as_str()) {
                    if let Some(idx) = stack.iter().position(|s| s == nxt) {
                        let mut cycle = stack[idx..].to_vec();
                        cycle.push(nxt.to_string());
                        cycles.push(cycle);
                    }
                }
            }
        }
        stack.pop();
        in_stack.remove(node);
    }

    let mut visited = BTreeSet::new();
    let mut in_stack = BTreeSet::new();
    let mut stack = Vec::new();
    let mut cycles = Vec::new();
    for node in graph.keys() {
        if !visited.contains(node.as_str()) {
            dfs(
                node,
                graph,
                &mut visited,
                &mut in_stack,
                &mut stack,
                &mut cycles,
            );
        }
    }
    cycles
}

fn check_architecture(metadata: &Value) -> Vec<String> {
    let graph = extract_workspace_graph(metadata);
    let allowed_map = allowed_internal_deps();
    let mut violations = Vec::new();

    for (crate_name, deps) in &graph {
        let Some(allowed) = allowed_map.get(crate_name.as_str()) else {
            violations.push(format!(
                "UNREGISTERED_CRATE: '{crate_name}' is not listed in allowed_internal_deps \
                 (crates/izumi-cli/tests/arch_guard.rs)."
            ));
            continue;
        };
        for dep in deps {
            if !allowed.contains(dep.as_str()) {
                violations.push(format!(
                    "LAYER_VIOLATION: '{crate_name}' must NOT depend on '{dep}' \
                     (allowed: {allowed:?})."
                ));
            }
        }
    }

    for cycle in find_cycles(&graph) {
        violations.push(format!("CYCLE_DETECTED: {}", cycle.join(" -> ")));
    }
    violations
}

#[test]
fn workspace_architecture_layers_are_valid() {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .expect("workspace root")
        .join("Cargo.toml");
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let output = Command::new(cargo)
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .arg("--manifest-path")
        .arg(&manifest)
        .output()
        .expect("run cargo metadata");
    assert!(
        output.status.success(),
        "cargo metadata failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let metadata: Value =
        serde_json::from_slice(&output.stdout).expect("parse cargo metadata json");
    let violations = check_architecture(&metadata);
    assert!(
        violations.is_empty(),
        "Architecture check FAILED:\n{}",
        violations.join("\n")
    );
}

#[test]
fn detects_layer_violation_and_cycle() {
    let bad_meta = serde_json::json!({
        "packages": [
            {
                "name": "izumi-db",
                "dependencies": [{ "name": "izumi-hub", "kind": null }]
            },
            {
                "name": "izumi-hub",
                "dependencies": [{ "name": "izumi-db", "kind": null }]
            }
        ]
    });
    let violations = check_architecture(&bad_meta);
    assert!(violations.iter().any(|v| v.contains("LAYER_VIOLATION")));
    assert!(violations.iter().any(|v| v.contains("CYCLE_DETECTED")));
}
