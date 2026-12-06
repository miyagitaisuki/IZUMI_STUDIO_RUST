//! Integration tests porting all 3 cases from `hub/tests/test_doctor_repos.py` (Chặng 6.2d).

use std::collections::HashMap;
use std::fs;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use izumi_hub::doctor::{self, CheckLevel};
use izumi_hub::registry::Registry;
use izumi_hub::repos::{self, RepoGitState};
use serde_json::{json, Value};

static TEMP_SEQ: AtomicU64 = AtomicU64::new(1);

struct TempWorkspace {
    root: PathBuf,
    fake_repo: PathBuf,
}

impl TempWorkspace {
    fn new(label: &str) -> Self {
        let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let root = std::env::temp_dir().join(format!("izumi_hub_doc_{label}_{pid}_{seq}"));
        let _ = fs::remove_dir_all(&root);
        let fake_repo = root.join("FakeRepo");
        fs::create_dir_all(&fake_repo).expect("create FakeRepo");
        fs::write(fake_repo.join("server.py"), "print('ok')\n").expect("write server.py");
        fs::write(fake_repo.join("mcp.py"), "print('mcp')\n").expect("write mcp.py");
        Self { root, fake_repo }
    }

    fn fake_repo(&self) -> &Path {
        &self.fake_repo
    }

    fn registry(&self) -> Registry {
        let port = free_port();
        let mut svc_map = serde_json::Map::new();
        for disabled in [
            "aivis",
            "qbank",
            "textts",
            "imeji",
            "imeji_v2",
            "lesson_jobs",
            "opencut",
            "line_cut",
            "blender",
        ] {
            svc_map.insert(disabled.to_string(), json!({ "enabled": false }));
        }
        svc_map.insert(
            "fake".to_string(),
            json!({
                "title": "Fake",
                "kind": "daemon",
                "repo": "fake",
                "command": ["python", "server.py", port.to_string()],
                "port": port,
                "health": "/health"
            }),
        );
        let cfg = json!({
            "layout": "workspace",
            "workspace": self.root.to_string_lossy(),
            "state_dir": self.root.join(".izumi").to_string_lossy(),
            "repos": {
                "fake": {
                    "title": "FakeRepo",
                    "path": self.fake_repo.to_string_lossy()
                }
            },
            "services": Value::Object(svc_map)
        });
        Registry::from_value(cfg, self.root.join("hub")).expect("build registry")
    }
}

impl Drop for TempWorkspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn free_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
    listener.local_addr().expect("local addr").port()
}

#[test]
fn doctor_reports_and_hides_secrets() {
    let ws = TempWorkspace::new("secrets");
    let reg = ws.registry();
    let checks = doctor::run_with_env(&reg, false, |key| {
        if key == "ANTHROPIC_API_KEY" {
            Some("sk-bi-mat".to_string())
        } else {
            None
        }
    });

    let by: HashMap<(&str, &str), _> = checks
        .iter()
        .map(|c| ((c.group.as_str(), c.name.as_str()), c))
        .collect();

    assert_eq!(by[&("services", "fake")].level, CheckLevel::Ok);
    assert_eq!(by[&("env", "ANTHROPIC_API_KEY")].detail, "đã đặt");
    assert_eq!(by[&("env", "ANTHROPIC_API_KEY")].level, CheckLevel::Ok);

    let debug_repr = format!("{checks:?}");
    assert!(
        !debug_repr.contains("sk-bi-mat"),
        "secret value leaked into doctor output"
    );

    let sum = doctor::summary(&checks);
    let total: usize = sum.values().sum();
    assert_eq!(total, checks.len());
}

#[test]
fn doctor_flags_missing_entry_file() {
    let ws = TempWorkspace::new("missing_entry");
    let reg = ws.registry();
    fs::remove_file(ws.fake_repo().join("server.py")).expect("remove server.py");

    let checks = doctor::run_with_env(&reg, false, |_| None);
    let fake = checks
        .iter()
        .find(|c| c.group == "services" && c.name == "fake")
        .expect("fake service check");
    assert_eq!(fake.level, CheckLevel::Fail);
    assert!(
        fake.detail.contains("server.py"),
        "expected missing entry file in detail, got: {}",
        fake.detail
    );
}

#[test]
fn repos_status_reports_branch_dirty_and_last_commit() {
    if Command::new("git").arg("--version").output().is_err() {
        return;
    }

    let ws = TempWorkspace::new("git_status");
    let reg = ws.registry();
    let path = ws.fake_repo();

    let run_git = |args: &[&str]| {
        let status = Command::new("git")
            .arg("-C")
            .arg(path)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(args)
            .status()
            .expect("spawn git");
        assert!(status.success(), "git {args:?} failed");
    };

    run_git(&["init", "-q", "-b", "main"]);
    run_git(&["add", "server.py"]);
    run_git(&["commit", "-qm", "đầu tiên"]);

    let rows: HashMap<String, _> = repos::status_all(&reg, false)
        .into_iter()
        .map(|r| (r.key.clone(), r))
        .collect();
    let fake = rows.get("fake").expect("fake repo status");
    assert_eq!(fake.branch.as_deref(), Some("main"));
    assert_eq!(fake.state, RepoGitState::Dirty); // mcp.py is untracked
    assert_eq!(fake.changed, 1);
    assert_eq!(
        fake.last_commit.as_ref().map(|c| c.subject.as_str()),
        Some("đầu tiên")
    );
    assert!(!fake.upstream);
}
