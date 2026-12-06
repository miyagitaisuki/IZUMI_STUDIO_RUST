//! Git status and fast-forward pull inspection across all registered repositories
//! (ported from `hub/izumi/repos.py`, Chặng 6.2d).

use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

use crate::registry::{Registry, Repo};

/// Git working-tree state of a registered repository.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RepoGitState {
    /// Working tree has no uncommitted or untracked changes.
    Clean,
    /// Working tree has modified or untracked files.
    Dirty,
    /// Repository path is not resolved / missing.
    Missing,
    /// Directory exists but does not contain a `.git` entry.
    NotGit,
}

impl RepoGitState {
    /// Returns the lowercase wire name (`"clean"`, `"dirty"`, `"missing"`, `"not_git"`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Clean => "clean",
            Self::Dirty => "dirty",
            Self::Missing => "missing",
            Self::NotGit => "not_git",
        }
    }
}

/// Summary of the most recent Git commit (`git log -1`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LastCommit {
    /// Abbreviated commit hash (`%h`).
    pub hash: String,
    /// Short commit date (`%cs`).
    pub date: String,
    /// Commit subject line (`%s`).
    pub subject: String,
}

/// Read-only Git status row for a single repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoStatus {
    /// Repository key in [`Registry`].
    pub key: String,
    /// Human-readable title.
    pub title: String,
    /// Resolved directory path, if present.
    pub path: Option<PathBuf>,
    /// Working-tree state (`clean`, `dirty`, `missing`, `not_git`).
    pub state: RepoGitState,
    /// Current branch name (`HEAD` abbrev ref).
    pub branch: Option<String>,
    /// Number of dirty/untracked entries reported by `git status --porcelain`.
    pub changed: usize,
    /// Commits ahead of upstream, when an upstream branch is configured.
    pub ahead: Option<usize>,
    /// Commits behind upstream, when an upstream branch is configured.
    pub behind: Option<usize>,
    /// Whether an upstream tracking branch exists.
    pub upstream: bool,
    /// Most recent commit metadata, if available.
    pub last_commit: Option<LastCommit>,
}

/// Outcome of a fast-forward `git pull --ff-only` attempt on a single repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullResult {
    /// Repository key.
    pub key: String,
    /// `true` when already up to date or fast-forward pull succeeded.
    pub ok: bool,
    /// Short diagnostic message.
    pub detail: String,
}

/// Inspects Git status for a single [`Repo`], optionally running `git fetch --quiet` first.
#[must_use]
pub fn status_one(repo: &Repo, fetch: bool) -> RepoStatus {
    let Some(path) = repo.path.as_deref() else {
        return RepoStatus {
            // CLONE_REASON: populate owned RepoStatus DTO
            key: repo.key.clone(),
            // CLONE_REASON: populate owned RepoStatus DTO
            title: repo.title.clone(),
            path: None,
            state: RepoGitState::Missing,
            branch: None,
            changed: 0,
            ahead: None,
            behind: None,
            upstream: false,
            last_commit: None,
        };
    };

    if !path.join(".git").exists() {
        return RepoStatus {
            // CLONE_REASON: populate owned RepoStatus DTO
            key: repo.key.clone(),
            // CLONE_REASON: populate owned RepoStatus DTO
            title: repo.title.clone(),
            path: Some(path.to_path_buf()),
            state: RepoGitState::NotGit,
            branch: None,
            changed: 0,
            ahead: None,
            behind: None,
            upstream: false,
            last_commit: None,
        };
    }

    if fetch {
        let _ = run_git(path, &["fetch", "--quiet"]);
    }

    let (_, branch) = run_git(path, &["rev-parse", "--abbrev-ref", "HEAD"]);
    let (_, porcelain) = run_git(path, &["status", "--porcelain"]);
    let changed = porcelain.lines().filter(|ln| !ln.trim().is_empty()).count();

    let (rev_code, counts) = run_git(
        path,
        &["rev-list", "--left-right", "--count", "@{upstream}...HEAD"],
    );
    let (behind, ahead) = if rev_code == 0 {
        parse_ahead_behind(&counts)
    } else {
        (None, None)
    };

    let (_, last_raw) = run_git(path, &["log", "-1", "--format=%h|%cs|%s"]);
    let last_commit = parse_last_commit(&last_raw);

    RepoStatus {
        // CLONE_REASON: populate owned RepoStatus DTO
        key: repo.key.clone(),
        // CLONE_REASON: populate owned RepoStatus DTO
        title: repo.title.clone(),
        path: Some(path.to_path_buf()),
        state: if changed > 0 {
            RepoGitState::Dirty
        } else {
            RepoGitState::Clean
        },
        branch: Some(branch),
        changed,
        ahead,
        behind,
        upstream: rev_code == 0,
        last_commit,
    }
}

/// Inspects Git status for all standalone Git repositories in `reg`.
#[must_use]
pub fn status_all(reg: &Registry, fetch: bool) -> Vec<RepoStatus> {
    reg.git_repos()
        .into_iter()
        .map(|repo| status_one(repo, fetch))
        .collect()
}

/// Runs `git pull --ff-only` on every clean repository in `reg` that is behind its upstream.
#[must_use]
pub fn pull_all(reg: &Registry) -> Vec<PullResult> {
    let mut out = Vec::new();
    for row in status_all(reg, true) {
        if row.state != RepoGitState::Clean {
            out.push(PullResult {
                key: row.key,
                ok: false,
                detail: format!("bỏ qua ({})", row.state.as_str()),
            });
            continue;
        }
        if row.behind.unwrap_or(0) == 0 {
            out.push(PullResult {
                key: row.key,
                ok: true,
                detail: "đã mới nhất".to_string(),
            });
            continue;
        }
        let Some(path) = row.path.as_deref() else {
            out.push(PullResult {
                key: row.key,
                ok: false,
                detail: "thiếu đường dẫn".to_string(),
            });
            continue;
        };
        let (code, msg) = run_git(path, &["pull", "--ff-only"]);
        let detail = msg.lines().last().unwrap_or("").to_string();
        out.push(PullResult {
            key: row.key,
            ok: code == 0,
            detail,
        });
    }
    out
}

fn run_git(path: &Path, args: &[&str]) -> (i32, String) {
    let mut cmd = Command::new("git");
    cmd.arg("-C").arg(path).args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    match cmd.output() {
        Ok(out) => {
            let code = out.status.code().unwrap_or(1);
            let raw = if code == 0 { out.stdout } else { out.stderr };
            let text = String::from_utf8_lossy(&raw).trim().to_string();
            (code, text)
        }
        Err(err) => (1, err.to_string()),
    }
}

fn parse_ahead_behind(counts: &str) -> (Option<usize>, Option<usize>) {
    let mut parts = counts.split_whitespace();
    let behind = parts.next().and_then(|s| s.parse::<usize>().ok());
    let ahead = parts.next().and_then(|s| s.parse::<usize>().ok());
    (behind, ahead)
}

fn parse_last_commit(raw: &str) -> Option<LastCommit> {
    if raw.is_empty() {
        return None;
    }
    let mut parts = raw.splitn(3, '|');
    let hash = parts.next().unwrap_or("").to_string();
    let date = parts.next().unwrap_or("").to_string();
    let subject = parts.next().unwrap_or("").to_string();
    Some(LastCommit {
        hash,
        date,
        subject,
    })
}
