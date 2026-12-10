//! Repo layering rules (docs/ARCHITECTURE.md) that `cargo metadata` cannot see. Port of
//! `tools/test_architecture.py`, removed in `0f421cf`. Crate layering itself is checked by
//! `crates/izumi-cli/tests/arch_guard.rs`.
//!
//! 1. `hub/`, `tools/` and `packages/izumi_blender/cli.py` use only the Python standard library.
//! 2. `apps/opencut/scripts/` imports third-party modules only inside a function, `try` or `if`.
//! 3. `services` does not import the hub (`izumi`); `apps` imports neither services nor the hub.
//! 4. A file in `apps` that makes HTTP calls is listed in `HTTP_CLIENTS` with a reason.
//! 5. The Drive pack matches the files `build_pack.ps1` copies from the repo.

#[path = "repo_arch/python.rs"]
mod python;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use python::{imports, Import};
use regex::Regex;

/// `sys.stdlib_module_names`, one per line. Regenerate with
/// `python -c "import sys; print('\n'.join(sorted(sys.stdlib_module_names)))"`.
const STDLIB: &str = include_str!("repo_arch/python_stdlib.txt");

const SERVICE_PACKAGES: [&str; 3] = ["imeji", "textts", "ai_tools"];
const HUB_PACKAGE: &str = "izumi";
const HTTP_MODULES: [&str; 5] = [
    "urllib.request",
    "http.client",
    "requests",
    "httpx",
    "aiohttp",
];
/// `(file, reason)` for every file in `apps` that talks HTTP itself. External APIs belong here;
/// textts and IMEJI v2 are reached through `izumi_client`.
const HTTP_CLIENTS: &[(&str, &str)] = &[];

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("crate lives in <root>/crates/<name>")
        .to_path_buf()
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

/// Python files tracked by git under `dirs`, as `(repo-relative path, source)`.
fn tracked_python(root: &Path, dirs: &[&str]) -> Vec<(String, String)> {
    let output = Command::new("git")
        .args(["ls-files", "-z", "--"])
        .args(dirs)
        .current_dir(root)
        .output()
        .expect("run git ls-files");
    assert!(output.status.success(), "git ls-files failed");
    String::from_utf8(output.stdout)
        .expect("utf-8 paths")
        .split('\0')
        .filter(|p| p.ends_with(".py"))
        .map(|p| (p.to_owned(), read(&root.join(p))))
        .collect()
}

fn is_stdlib(module: &str) -> bool {
    module == "__future__" || STDLIB.lines().any(|m| m == module)
}

/// Modules and packages sitting in `dirs`, so sibling imports are not taken for third-party.
fn local_names(dirs: &[&Path]) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for entry in dirs.iter().filter_map(|d| fs::read_dir(d).ok()).flatten() {
        let path = entry.expect("directory entry").path();
        let name = if path.extension().is_some_and(|e| e == "py") {
            path.file_stem()
        } else if path.is_dir() {
            path.file_name()
        } else {
            None
        };
        if let Some(name) = name.and_then(|n| n.to_str()) {
            if !name.starts_with('.') && !name.starts_with("__") {
                names.insert(name.to_owned());
            }
        }
    }
    names
}

/// One message per import of `source` that `forbidden` rejects.
fn violations(rel: &str, source: &str, forbidden: impl Fn(&Import) -> bool) -> Vec<String> {
    imports(source)
        .iter()
        .filter(|i| forbidden(i))
        .map(|i| format!("{rel}:{}: import {}", i.line, i.module))
        .collect()
}

fn uses_http(source: &str) -> bool {
    let is_http = |name: &str| {
        HTTP_MODULES.iter().any(|m| {
            name.strip_prefix(m)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
        })
    };
    imports(source).iter().any(|i| {
        is_http(&i.module)
            || i.names
                .iter()
                .any(|n| is_http(&format!("{}.{n}", i.module)))
    })
}

/// A textts or IMEJI v2 address used without going through `izumi_client`.
fn bypasses_izumi_client(source: &str) -> bool {
    let url = Regex::new(r"127\.0\.0\.1:(8000|8002)\b|\b(TEXTTS_URL|IMEJI_V2_URL)\b")
        .expect("constant regex");
    let call = Regex::new(r"\b(_izumi|izumi_client)\.call(_or)?\(").expect("constant regex");
    url.is_match(source) && !call.is_match(source)
}

/// Expands a leading `$var` of a PowerShell path.
fn expand(value: &str, vars: &BTreeMap<String, PathBuf>) -> PathBuf {
    let end = value
        .char_indices()
        .skip(1)
        .find(|&(_, c)| !(c.is_alphanumeric() || c == '_'))
        .map_or(value.len(), |(at, _)| at);
    let (name, rest) = value.split_at(end);
    match vars.get(name) {
        Some(base) => {
            let rest = rest.replace('\\', "/");
            let rest = rest.trim_start_matches('/');
            if rest.is_empty() {
                base.clone()
            } else {
                base.join(rest)
            }
        }
        None => PathBuf::from(value),
    }
}

/// Files matching `path`, whose file name may hold one `*`.
fn matching(path: &Path) -> Vec<PathBuf> {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let Some((prefix, suffix)) = name.split_once('*') else {
        return vec![path.to_path_buf()];
    };
    let mut found: Vec<PathBuf> = path
        .parent()
        .and_then(|dir| fs::read_dir(dir).ok())
        .into_iter()
        .flatten()
        .map(|e| e.expect("directory entry").path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(prefix) && n.ends_with(suffix))
        })
        .collect();
    found.sort();
    found
}

/// `(source, copy)` for each `CopyTo` line of `build_pack.ps1`, except the sample lessons.
fn pack_copies(root: &Path, pack: &Path, script: &str) -> Vec<(PathBuf, PathBuf)> {
    let assignment = Regex::new(r#"(?m)^(\$\w+)\s*=\s*"([^"]+)""#).expect("constant regex");
    let copy =
        Regex::new(r#"(?m)^\s*CopyTo\s+"([^"]+)"\s+"?([^"\s]+)"?\s*$"#).expect("constant regex");
    let mut vars = BTreeMap::from([
        ("$root".to_owned(), root.to_path_buf()),
        ("$pack".to_owned(), pack.to_path_buf()),
    ]);
    for found in assignment.captures_iter(script) {
        let value = expand(&found[2], &vars);
        vars.entry(found[1].to_owned()).or_insert(value);
    }
    let mut pairs = Vec::new();
    for found in copy.captures_iter(script) {
        if found[1].contains("$d\\") {
            continue; // sample lessons under lessons/, outside git
        }
        let target = expand(&found[2], &vars);
        for source in matching(&expand(&found[1], &vars)) {
            let Some(name) = source.file_name() else {
                continue;
            };
            let copied = target.join(name);
            pairs.push((source, copied));
        }
    }
    pairs
}

/// Copies that differ from their source, ignoring CRLF. Missing files are skipped: some
/// sources are untracked sample assets and some copies are not built yet.
fn stale_copies(pairs: &[(PathBuf, PathBuf)]) -> Vec<String> {
    let text = |p: &Path| {
        fs::read(p)
            .ok()
            .map(|b| String::from_utf8_lossy(&b).replace("\r\n", "\n"))
    };
    pairs
        .iter()
        .filter(|(source, copy)| matches!((text(source), text(copy)), (Some(a), Some(b)) if a != b))
        .map(|(source, copy)| format!("{} <- {}", copy.display(), source.display()))
        .collect()
}

#[test]
fn hub_tools_and_blender_cli_use_only_the_standard_library() {
    let root = repo_root();
    let files = tracked_python(&root, &["hub", "tools", "packages/izumi_blender/cli.py"]);
    assert!(!files.is_empty(), "nothing scanned");
    let problems: Vec<String> = files
        .iter()
        .flat_map(|(rel, source)| {
            let dir = root.join(rel);
            let local = local_names(&[dir.parent().expect("file has a directory")]);
            violations(rel, source, |i| {
                !is_stdlib(i.root()) && !local.contains(i.root())
            })
        })
        .collect();
    assert!(problems.is_empty(), "third-party imports:\n{problems:#?}");
}

#[test]
fn opencut_scripts_import_third_party_modules_lazily() {
    let root = repo_root();
    let scripts = root.join("apps/opencut/scripts");
    let problems: Vec<String> = tracked_python(&root, &["apps/opencut/scripts"])
        .iter()
        .filter(|(rel, _)| {
            !Path::new(rel)
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("test_"))
        })
        .flat_map(|(rel, source)| {
            let file = root.join(rel);
            let dir = file.parent().expect("file has a directory");
            let local = local_names(&[dir, &scripts]);
            violations(rel, source, |i| {
                i.top_level
                    && !is_stdlib(i.root())
                    && !local.contains(i.root())
                    && !matches!(i.root(), "scripts" | "pipeline")
            })
        })
        .collect();
    assert!(
        problems.is_empty(),
        "import third-party modules inside the function that needs them:\n{problems:#?}"
    );
}

#[test]
fn dependencies_point_the_right_way() {
    let root = repo_root();
    let services = tracked_python(&root, &["services"]);
    assert!(!services.is_empty(), "nothing scanned");
    let mut problems: Vec<String> = services
        .iter()
        .flat_map(|(rel, source)| violations(rel, source, |i| i.root() == HUB_PACKAGE))
        .collect();
    problems.extend(
        tracked_python(&root, &["apps"])
            .iter()
            .flat_map(|(rel, source)| {
                violations(rel, source, |i| {
                    i.root() == HUB_PACKAGE || SERVICE_PACKAGES.contains(&i.root())
                })
            }),
    );
    assert!(
        problems.is_empty(),
        "services must not import the hub, apps must not import the hub or services:\n{problems:#?}"
    );
}

#[test]
fn apps_have_no_stray_http_client() {
    let root = repo_root();
    let clients: BTreeMap<String, String> = tracked_python(&root, &["apps"])
        .into_iter()
        .filter(|(rel, source)| {
            let test_file = rel
                .rsplit('/')
                .next()
                .is_some_and(|n| n.starts_with("test_"));
            !test_file && uses_http(source)
        })
        .collect();
    let listed: BTreeSet<&str> = HTTP_CLIENTS.iter().map(|&(file, _)| file).collect();
    let unlisted: Vec<&String> = clients
        .keys()
        .filter(|c| !listed.contains(c.as_str()))
        .collect();
    assert!(
        unlisted.is_empty(),
        "add to HTTP_CLIENTS with a reason: {unlisted:?}"
    );
    let stale: Vec<&&str> = listed
        .iter()
        .filter(|l| !clients.contains_key(**l))
        .collect();
    assert!(
        stale.is_empty(),
        "no longer uses HTTP, remove from HTTP_CLIENTS: {stale:?}"
    );
    let direct: Vec<&String> = clients
        .iter()
        .filter(|(_, source)| bypasses_izumi_client(source))
        .map(|(rel, _)| rel)
        .collect();
    assert!(
        direct.is_empty(),
        "reach textts/IMEJI through izumi_client: {direct:?}"
    );
}

#[test]
fn drive_pack_matches_its_sources() {
    let root = repo_root();
    let pack = root.join("workspace/gemini-drive-pack");
    let script = read(&pack.join("build_pack.ps1"));
    let pairs = pack_copies(&root, &pack, &script);
    assert!(
        pairs.len() > 5,
        "could not read the CopyTo list in build_pack.ps1"
    );
    let stale = stale_copies(&pairs);
    assert!(
        stale.is_empty(),
        "run build_pack.ps1 then upload_pack.ps1 -Update (CLAUDE.md rule 2):\n{stale:#?}"
    );
    // assets.md depends on media outside git, so only its origin and shape are checked.
    assert!(
        script.contains("vislib assets"),
        "assets.md must be generated"
    );
    assert!(
        pairs
            .iter()
            .all(|(source, _)| !source.ends_with("assets.md")),
        "assets.md must not be copied"
    );
    assert!(
        read(&pack.join("01_QUY-TAC/assets.md")).starts_with("# Asset"),
        "01_QUY-TAC/assets.md is empty or malformed: run build_pack.ps1"
    );
}

/// `(module, top_level)` of every import, for compact assertions.
fn seen(source: &str) -> Vec<(String, bool)> {
    imports(source)
        .into_iter()
        .map(|i| (i.module, i.top_level))
        .collect()
}

fn expected(pairs: &[(&str, bool)]) -> Vec<(String, bool)> {
    pairs.iter().map(|&(m, t)| (m.to_owned(), t)).collect()
}

#[test]
fn scanner_tells_guarded_imports_from_top_level_ones() {
    let source = "\
import os, sys as system
def f():
    import a
if True:
    import b
elif x:
    import c
else:
    import d
try:
    import e
except ImportError:
    import f
else:
    import g
finally:
    import h
for x in y:
    import i
else:
    import j
with open(p) as fh:
    import k
class C:
    for x in y:
        import l
import m
";
    let guarded = ["a", "b", "c", "d", "e", "f", "g", "h", "l"];
    let all = [
        "os", "sys", "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m",
    ];
    let want: Vec<(&str, bool)> = all.map(|m| (m, !guarded.contains(&m))).to_vec();
    assert_eq!(seen(source), expected(&want));
}

#[test]
fn scanner_ignores_strings_comments_and_relative_imports() {
    let source = "\u{feff}\"\"\"Doc.\nimport fake1\n\"\"\"\n# import fake2\n\
        s = 'import fake3'; import real1\nfrom . import fake4\nfrom ..x import fake5\n\
        t = \"\"\"\n\\\"\"\"\nimport fake6\n\"\"\"\ntry: import real2\nexcept E: pass\n\
        from p.q import (\n    r as s,  # why\n    t,\n)\nx = 1 + \\\n    2\nimportlib.reload(x)\n";
    assert_eq!(
        seen(source),
        expected(&[("real1", true), ("real2", false), ("p.q", true)])
    );
    assert_eq!(imports(source)[2].names, ["r", "t"]);
    assert_eq!(imports(source)[2].line, 14);
    assert!(imports("").is_empty());
}

#[test]
fn scanner_handles_import_prefixed_modules_and_lazy_imports() {
    let source = "from importlib.util import find_spec\nfrom importlib import(abc)\n\
        lazy import copy\nlazy from inspect import isclass\nlazy = 1\n";
    assert_eq!(
        seen(source),
        expected(&[
            ("importlib.util", true),
            ("importlib", true),
            ("copy", true),
            ("inspect", true),
        ])
    );
}

#[test]
fn rules_catch_what_they_forbid() {
    assert_eq!(
        violations("s.py", "def f():\n    from izumi.hub import x\n", |i| {
            i.root() == HUB_PACKAGE
        }),
        ["s.py:2: import izumi.hub"]
    );
    assert!(is_stdlib("pathlib") && is_stdlib("__future__") && !is_stdlib("numpy"));
    for source in [
        "import requests",
        "from urllib import request",
        "def f():\n    import http.client as h",
        "from httpx import Client",
    ] {
        assert!(uses_http(source), "{source}");
    }
    assert!(!uses_http(
        "from urllib.parse import quote\nimport requests_mock"
    ));
    assert!(bypasses_izumi_client("u = 'http://127.0.0.1:8002/x'"));
    assert!(bypasses_izumi_client("os.environ['TEXTTS_URL']"));
    assert!(!bypasses_izumi_client(
        "izumi_client.call_or(c)  # TEXTTS_URL"
    ));
    assert!(!bypasses_izumi_client("u = 'http://127.0.0.1:8700'"));
}

#[test]
fn drive_pack_check_reports_a_stale_copy() {
    let root = std::env::temp_dir().join(format!("izumi_repo_arch_{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let pack = root.join("pack");
    for dir in [root.join("rules"), pack.join("out")] {
        fs::create_dir_all(dir).expect("mkdir");
    }
    fs::write(root.join("rules/a.md"), "one\r\n").expect("write");
    fs::write(root.join("rules/b.md"), "new").expect("write");
    fs::write(pack.join("out/a.md"), "one\n").expect("write");
    fs::write(pack.join("out/b.md"), "old").expect("write");
    let script = "$r    = \"$root\\rules\"\nCopyTo \"$r\\*.md\" \"$pack\\out\"\n\
        CopyTo \"$d\\x.md\" $dir\n";
    let stale = stale_copies(&pack_copies(&root, &pack, script));
    fs::remove_dir_all(&root).expect("cleanup");
    assert_eq!(stale.len(), 1, "{stale:?}");
    assert!(stale[0].ends_with("b.md"), "{stale:?}");
}
