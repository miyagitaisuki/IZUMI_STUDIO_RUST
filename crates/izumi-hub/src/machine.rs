//! Machine provisioning, directory junctions/symlinks, off-git data seeding, and secret checks.
//!
//! Ports `hub/izumi/machine.py` to Rust: resolves `{repo:<key>}`, `{studio}`, `{workspace}`,
//! `{home}`, `{appdata}`, `{localappdata}` templates, manages Windows junctions / Unix symlinks
//! without ever deleting real directories, seeds/moves off-git data safely with `.izumi-old`
//! backups, checks `.env` keys without ever returning values, and blocks shell injection in
//! install commands.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, ExitStatus};

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use thiserror::Error;

use crate::capacity::{dir_size, SCAN_BUDGET_S};
use crate::registry::{Registry, RegistryError};

const PUB: &str = "{repo:opencut}/apps/intro/public";
const CHAR: &str = "{repo:imeji}/assets/characters";

const UNSAFE_SHELL_TOKENS: &[&str] = &["&&", "||", ";", "|", ">", "<", "`", "$("];
const SAFE_INSTALL_BINS: &[&str] = &[
    "uv", "pip", "pip3", "python", "python3", "py", "bun", "npm", "cargo", "winget",
];
const DEFAULT_REPO_KEYS: &[&str] = &[
    "studio",
    "opencut",
    "line_cut",
    "imeji",
    "textts",
    "izumi_blender",
    "qbank",
];

/// Errors returned by machine setup, seeding, and safe command execution.
#[derive(Debug, Error)]
pub enum MachineError {
    /// Install command failed shell-injection or allowlist validation.
    #[error("{0}")]
    UnsafeCommand(String),

    /// Registry configuration error (e.g. while building legacy workspace registry).
    #[error(transparent)]
    Registry(#[from] RegistryError),

    /// Filesystem I/O failure.
    #[error("lỗi I/O tại {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
}

/// Link specification (`links` array in `izumi.json` or [`default_links`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkSpec {
    pub link: String,
    pub target: String,
    #[serde(default)]
    pub optional: bool,
    #[serde(default)]
    pub layout: Option<String>,
}

/// Off-git data directory/file specification (`data` array in `izumi.json` or [`default_data`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataSpec {
    pub name: String,
    pub path: String,
    #[serde(default)]
    pub note: String,
}

/// Secret `.env` file specification (`secrets` array in `izumi.json` or [`default_secrets`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecretSpec {
    pub file: String,
    #[serde(default)]
    pub keys: Vec<String>,
    #[serde(default)]
    pub why: String,
}

/// Status row returned by [`link_status`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkStatusRow {
    pub link: String,
    pub target: String,
    pub name: String,
    pub optional: bool,
    pub state: String,
    pub detail: String,
}

/// Action outcome row returned by [`make_links`] and [`seed_data`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MachineActionRow {
    pub name: String,
    pub action: String,
    pub ok: bool,
    pub detail: String,
}

/// Off-git data item report returned by [`data_report`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataReportRow {
    pub name: String,
    pub path: String,
    pub note: String,
    pub exists: bool,
    pub bytes: Option<u64>,
    pub approx: bool,
}

/// Secret presence row returned by [`secret_status`] (never contains secret values).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecretStatusRow {
    pub key: String,
    pub file: String,
    pub state: String,
    pub why: String,
}

/// Returns the default junction/symlink list, including `.agents/skills -> .claude/skills`.
#[must_use]
pub fn default_links() -> Vec<LinkSpec> {
    let mk = |link: String, target: String, optional: bool, layout: Option<&str>| LinkSpec {
        link,
        target,
        optional,
        layout: layout.map(ToString::to_string),
    };
    vec![
        mk(
            format!("{PUB}/izumi-vn"),
            format!("{CHAR}/izumi/outfits"),
            false,
            None,
        ),
        mk(
            format!("{PUB}/izumi-thumbs"),
            format!("{CHAR}/izumi/thumbnails"),
            true,
            None,
        ),
        mk(
            format!("{PUB}/fumi-vn"),
            format!("{CHAR}/fumi/outfits"),
            false,
            None,
        ),
        mk(
            format!("{PUB}/hana-vn"),
            format!("{CHAR}/hana/outfits"),
            false,
            None,
        ),
        mk(
            format!("{PUB}/hana-thumbs"),
            format!("{CHAR}/hana/thumbnails"),
            true,
            None,
        ),
        mk(
            format!("{PUB}/izumi-layers"),
            format!("{CHAR}/izumi/layers"),
            false,
            None,
        ),
        mk(
            format!("{PUB}/scenes"),
            "{repo:imeji}/assets/scenes".to_string(),
            false,
            None,
        ),
        mk(
            format!("{PUB}/video"),
            "{repo:opencut}/assets/video".to_string(),
            false,
            None,
        ),
        mk(
            format!("{PUB}/avatars/chibi-dialogue"),
            "{repo:imeji}/assets/illustrations/chibi_dialogue_v1".to_string(),
            false,
            None,
        ),
        mk(
            format!("{PUB}/avatars/fumi"),
            format!("{CHAR}/fumi/chibi"),
            false,
            None,
        ),
        mk(
            format!("{PUB}/avatars/hana"),
            format!("{CHAR}/hana/chibi"),
            false,
            None,
        ),
        mk(
            format!("{PUB}/cast/fumi"),
            format!("{CHAR}/fumi/outfits"),
            false,
            None,
        ),
        mk(
            format!("{PUB}/cast/hana"),
            format!("{CHAR}/hana/outfits"),
            false,
            None,
        ),
        mk(
            format!("{PUB}/illustrations"),
            "{repo:imeji}/assets/illustrations".to_string(),
            false,
            None,
        ),
        mk(
            format!("{PUB}/imeji-images"),
            "{repo:imeji}/assets/images".to_string(),
            false,
            None,
        ),
        mk(
            format!("{PUB}/imeji-audio"),
            "{repo:imeji}/assets/audio".to_string(),
            false,
            None,
        ),
        mk(
            "{repo:opencut}/apps/intro/node_modules/line_cut".to_string(),
            "{repo:line_cut}".to_string(),
            false,
            Some("workspace"),
        ),
        mk(
            format!("{PUB}/backgrounds"),
            "{repo:imeji}/raw/google_flow/background".to_string(),
            true,
            None,
        ),
        mk(
            "{repo:opencut}/.agents/skills".to_string(),
            "{repo:opencut}/.claude/skills".to_string(),
            false,
            None,
        ),
    ]
}

/// Returns the default off-git data inventory, including `{repo:imeji}/tools/realesrgan`.
#[must_use]
pub fn default_data() -> Vec<DataSpec> {
    let mk = |name: &str, path: &str, note: &str| DataSpec {
        name: name.to_string(),
        path: path.to_string(),
        note: note.to_string(),
    };
    vec![
        mk("IMEJI database", "{repo:imeji}/imeji.db", ""),
        mk(
            "IMEJI assets (nhân vật, cảnh; ảnh nằm ngoài git)",
            "{repo:imeji}/assets",
            "",
        ),
        mk(
            "IMEJI bối cảnh Google Flow",
            "{repo:imeji}/raw/google_flow/background",
            "",
        ),
        mk(
            "IMEJI model sinh ảnh/nhạc",
            "{repo:imeji}/models",
            "tải lại được, không bắt buộc chép",
        ),
        mk("IMEJI .env (khóa API)", "{repo:imeji}/.env", ""),
        mk("IMEJI v2 sd.cpp (Vulkan)", "{repo:imeji}/tools/sd_cpp", ""),
        mk(
            "IMEJI v2 acestep.cpp (Vulkan)",
            "{repo:imeji}/tools/acestep_cpp",
            "",
        ),
        mk(
            "IMEJI Real-ESRGAN (promo/upscale.py)",
            "{repo:imeji}/tools/realesrgan",
            "chứa realesrgan-ncnn-vulkan.exe; tùy chọn nếu không dùng promo/upscale.py",
        ),
        mk(
            "OpenCut lessons (bài, render)",
            "{repo:opencut}/lessons",
            "",
        ),
        mk(
            "OpenCut workspace (DB lesson_jobs)",
            "{repo:opencut}/workspace",
            "",
        ),
        mk("OpenCut cache cảnh", "{repo:opencut}/cache", ""),
        mk(
            "OpenCut whisper (QC)",
            "{repo:opencut}/.cache/whisper",
            "tải lại được",
        ),
        mk(
            "OpenCut style clones",
            "{repo:opencut}/.cache/style_clones",
            "",
        ),
        mk(
            "OpenCut FFmpeg ghim (build Rust)",
            "{repo:opencut}/.cache/media",
            "tải lại được bằng moon run media:setup",
        ),
        mk("textts bài đã xuất", "{repo:textts}/output", ""),
        mk(
            "textts ngân hàng giọng",
            "{appdata}/textts-gui/voice-bank.json",
            "",
        ),
        mk(
            "textts thư viện âm thanh",
            "{appdata}/textts-gui/sound-library",
            "",
        ),
        mk(
            "AivisSpeech engine + model giọng",
            "{appdata}/textts-gui/aivis",
            "",
        ),
        mk("OpenCut video assets", "{repo:opencut}/assets/video", ""),
        mk(
            "OpenCut BGM chính thức (Google Lyria)",
            "{repo:opencut}/assets/audio/bgm",
            "",
        ),
        mk("OpenCut OAuth YouTube", "{repo:opencut}/.cache/youtube", ""),
    ]
}

/// Returns the default secret check specifications.
#[must_use]
pub fn default_secrets() -> Vec<SecretSpec> {
    vec![SecretSpec {
        file: "{repo:imeji}/.env".to_string(),
        keys: vec!["GEMINI_API_KEY".to_string()],
        why: "imeji sinh ảnh bằng Gemini".to_string(),
    }]
}

/// Resolves `{repo:<key>}`, `{studio}`, `{workspace}`, `{home}`, `{appdata}`, `{localappdata}`
/// placeholders inside `template`. Returns `None` if any referenced repo or env var is missing.
#[must_use]
pub fn resolve(reg: &Registry, template: &str) -> Option<PathBuf> {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after_open = &rest[open + 1..];
        let Some(close) = after_open.find('}') else {
            out.push('{');
            rest = after_open;
            continue;
        };
        let token = &after_open[..close];
        let replacement = match token.split_once(':') {
            Some(("repo", key)) => {
                let repo = reg.repo(key)?;
                let path = repo.path.as_ref()?;
                path.to_string_lossy().into_owned()
            }
            Some(_) => return None,
            None => match token {
                "studio" => reg.studio().to_string_lossy().into_owned(),
                "workspace" => reg.workspace().to_string_lossy().into_owned(),
                "home" => home_dir()?.to_string_lossy().into_owned(),
                "appdata" => non_empty_env("APPDATA")?,
                "localappdata" => non_empty_env("LOCALAPPDATA")?,
                _ => {
                    out.push('{');
                    out.push_str(token);
                    out.push('}');
                    rest = &after_open[close + 1..];
                    continue;
                }
            },
        };
        out.push_str(&replacement);
        rest = &after_open[close + 1..];
    }
    out.push_str(rest);
    Some(normalize_separators(Path::new(&out)))
}

/// Returns the link target of a junction or symlink, or `None` if `path` is not a link.
#[must_use]
pub fn link_target(path: &Path) -> Option<PathBuf> {
    fs::read_link(path).ok()
}

/// Creates a directory junction (Windows) or directory symlink (Unix) at `link` pointing to
/// `target`.
///
/// # Errors
///
/// Returns an error message if creating parent directories or the link fails.
pub fn create_link(link: &Path, target: &Path) -> Result<(), String> {
    if let Some(parent) = link.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    #[cfg(windows)]
    {
        let link_norm = normalize_separators(link);
        let target_norm = normalize_separators(target);
        let out = Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(&link_norm)
            .arg(&target_norm)
            .output()
            .map_err(|e| e.to_string())?;
        if out.status.success() {
            Ok(())
        } else {
            let stdout = String::from_utf8_lossy(&out.stdout);
            let stderr = String::from_utf8_lossy(&out.stderr);
            let msg = if !stderr.trim().is_empty() {
                stderr.trim().to_string()
            } else {
                stdout.trim().to_string()
            };
            Err(msg)
        }
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link).map_err(|e| e.to_string())
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (link, target);
        Err("unsupported platform".to_string())
    }
}

/// Removes a junction (Windows `remove_dir`) or symlink (Unix `remove_file`) without touching
/// the target directory contents.
fn remove_link(link: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        fs::remove_dir(link)
    }
    #[cfg(not(windows))]
    {
        fs::remove_file(link)
    }
}

/// Inspects every configured junction/symlink for the active layout (`mono` vs `workspace`).
#[must_use]
pub fn link_status(reg: &Registry) -> Vec<LinkStatusRow> {
    let layout = if reg.is_mono_layout() {
        "mono"
    } else {
        "workspace"
    };
    let specs = load_specs(reg, "links", default_links);
    let mut rows = Vec::new();

    for spec in specs {
        if spec.layout.as_deref().unwrap_or(layout) != layout {
            continue;
        }
        let link = resolve(reg, &spec.link);
        let target = resolve(reg, &spec.target);
        let link_str = match link.as_ref() {
            Some(p) => p.to_string_lossy().into_owned(),
            // CLONE_REASON: keep raw link template when repo cannot be resolved
            None => spec.link.clone(),
        };
        let target_str = match target.as_ref() {
            Some(p) => p.to_string_lossy().into_owned(),
            // CLONE_REASON: keep raw target template when repo cannot be resolved
            None => spec.target.clone(),
        };
        let name = match link.as_ref() {
            Some(p) => short_path(reg, p),
            // CLONE_REASON: keep raw link template as display name when unresolved
            None => spec.link.clone(),
        };

        let (state, detail) = match (link.as_deref(), target.as_deref()) {
            (None, _) | (_, None) => (
                "unresolved".to_string(),
                "thiếu repo trong registry".to_string(),
            ),
            (Some(_), Some(t)) if !t.exists() => (
                "no_target".to_string(),
                format!("đích chưa có: {}", t.display()),
            ),
            (Some(l), Some(t)) => match link_target(l) {
                None if !l.exists() => ("missing".to_string(), "chưa tạo".to_string()),
                None => (
                    "real_dir".to_string(),
                    "là thư mục thật, không phải junction (không tự sửa)".to_string(),
                ),
                Some(cur) if norm_path(&cur) != norm_path(t) => {
                    ("wrong".to_string(), format!("trỏ sai: {}", cur.display()))
                }
                Some(_) => ("ok".to_string(), format!("→ {}", short_path(reg, t))),
            },
        };

        rows.push(LinkStatusRow {
            link: link_str,
            target: target_str,
            name,
            optional: spec.optional,
            state,
            detail,
        });
    }
    rows
}

/// Creates missing junctions and repoints wrong junctions without ever modifying real directories.
#[must_use]
pub fn make_links(reg: &Registry, include_optional: bool, dry_run: bool) -> Vec<MachineActionRow> {
    let mut out = Vec::new();
    for row in link_status(reg) {
        if row.state == "ok" {
            out.push(MachineActionRow {
                name: row.name,
                action: "giữ".to_string(),
                ok: true,
                detail: row.detail,
            });
            continue;
        }
        if row.optional && !include_optional {
            out.push(MachineActionRow {
                name: row.name,
                action: "bỏ qua".to_string(),
                ok: true,
                detail: "tùy chọn (dùng --all)".to_string(),
            });
            continue;
        }
        if matches!(row.state.as_str(), "unresolved" | "no_target" | "real_dir") {
            let hint = if row.state == "no_target" {
                " → chép dữ liệu (xem `izumi data`) rồi chạy lại"
            } else {
                ""
            };
            out.push(MachineActionRow {
                name: row.name,
                action: "bỏ qua".to_string(),
                ok: row.state != "unresolved" && row.optional,
                detail: format!("{}{hint}", row.detail),
            });
            continue;
        }

        let link = PathBuf::from(&row.link);
        let target = PathBuf::from(&row.target);
        if dry_run {
            let action = if row.state == "missing" {
                "sẽ tạo"
            } else {
                "sẽ sửa"
            };
            out.push(MachineActionRow {
                name: row.name,
                action: action.to_string(),
                ok: true,
                detail: format!("→ {}", target.display()),
            });
            continue;
        }

        if row.state == "wrong" {
            if let Err(err) = remove_link(&link) {
                out.push(MachineActionRow {
                    name: row.name,
                    action: "sửa".to_string(),
                    ok: false,
                    detail: err.to_string(),
                });
                continue;
            }
        }
        let action = if row.state == "missing" {
            "tạo"
        } else {
            "sửa"
        };
        match create_link(&link, &target) {
            Ok(()) => out.push(MachineActionRow {
                name: row.name,
                action: action.to_string(),
                ok: true,
                detail: format!("→ {}", short_path(reg, &target)),
            }),
            Err(msg) => out.push(MachineActionRow {
                name: row.name,
                action: action.to_string(),
                ok: false,
                detail: msg,
            }),
        }
    }
    out
}

/// Reports existence and optional sizes for every configured off-git data path.
#[must_use]
pub fn data_report(reg: &Registry, sizes: bool) -> Vec<DataReportRow> {
    let specs = load_specs(reg, "data", default_data);
    let mut rows = Vec::with_capacity(specs.len());

    for spec in specs {
        let resolved = resolve(reg, &spec.path);
        let exists = resolved.as_ref().is_some_and(|p| p.exists());
        let mut bytes = None;
        let mut approx = false;
        if let Some(ref p) = resolved {
            if exists && sizes {
                if p.is_file() {
                    bytes = fs::metadata(p).ok().map(|m| m.len());
                } else {
                    let sz = dir_size(p, SCAN_BUDGET_S);
                    bytes = Some(sz.bytes);
                    approx = sz.approx;
                }
            }
        }
        rows.push(DataReportRow {
            name: spec.name,
            path: resolved
                .as_ref()
                .map_or(spec.path, |p| p.to_string_lossy().into_owned()),
            note: spec.note,
            exists,
            bytes,
            approx,
        });
    }
    rows
}

/// Copies or moves off-git data from a legacy workspace layout into the unified monorepo.
///
/// # Errors
///
/// Returns [`MachineError`] if constructing the legacy registry or moving/copying files fails.
pub fn seed_data(
    reg: &Registry,
    source_workspace: &Path,
    include_optional: bool,
    dry_run: bool,
    move_files: bool,
) -> Result<Vec<MachineActionRow>, MachineError> {
    // CLONE_REASON: copy merged config map to build legacy workspace Registry
    let mut old_cfg = reg.config().clone();
    old_cfg.insert("layout".to_string(), json!("workspace"));
    old_cfg.insert(
        "workspace".to_string(),
        json!(source_workspace.to_string_lossy()),
    );
    let mut extra_repos = Map::new();
    if let Some(repos_obj) = reg.config().get("repos").and_then(Value::as_object) {
        for (k, v) in repos_obj {
            if !DEFAULT_REPO_KEYS.contains(&k.as_str()) {
                // CLONE_REASON: preserve non-default repo overrides when seeding from old workspace
                let key = k.clone();
                // CLONE_REASON: preserve custom repo config value for legacy Registry
                let val = v.clone();
                extra_repos.insert(key, val);
            }
        }
    }
    old_cfg.insert("repos".to_string(), Value::Object(extra_repos));

    let old_reg = Registry::from_value(Value::Object(old_cfg), reg.hub_root().to_path_buf())?;
    let old_paths: BTreeMap<String, String> = data_report(&old_reg, false)
        .into_iter()
        .map(|r| (r.name, r.path))
        .collect();

    let mut out = Vec::new();
    for row in data_report(reg, false) {
        let dst = PathBuf::from(&row.path);
        if !reg.is_mono_layout() || !is_inside(&dst, reg.studio()) {
            continue;
        }
        if !row.note.is_empty() && !include_optional {
            out.push(MachineActionRow {
                name: row.name,
                action: "bỏ qua".to_string(),
                ok: true,
                detail: format!("{} (dùng --all)", row.note),
            });
            continue;
        }
        let src = old_paths.get(&row.name).map(PathBuf::from);
        let Some(src_path) = src.filter(|p| p.exists()) else {
            out.push(MachineActionRow {
                name: row.name,
                action: "bỏ qua".to_string(),
                ok: true,
                detail: "nguồn không có".to_string(),
            });
            continue;
        };
        if norm_path(&src_path) == norm_path(&dst) {
            continue;
        }

        if move_files && !dst.exists() {
            if !dry_run {
                if let Some(parent) = dst.parent() {
                    create_dir_checked(parent)?;
                }
                move_entry(&src_path, &dst)?;
            }
            out.push(MachineActionRow {
                name: row.name,
                action: if dry_run { "sẽ dời" } else { "dời" }.to_string(),
                ok: true,
                detail: format!(
                    "cả mục · {} → {}",
                    src_path.display(),
                    short_path(reg, &dst)
                ),
            });
            continue;
        }

        let pairs = collect_file_pairs(&src_path, &dst)?;
        let tracked = if dst.exists() {
            git_tracked(reg.studio(), &dst)
        } else {
            HashSet::new()
        };

        let mut copied = 0usize;
        let mut skipped = 0usize;
        let mut replaced = 0usize;
        for (s, d) in pairs {
            if d.exists() && tracked.contains(&norm_path(&d)) {
                skipped += 1;
                continue;
            }
            if d.exists() {
                if !move_files || same_file(&s, &d) {
                    skipped += 1;
                    continue;
                }
                replaced += 1;
                if !dry_run {
                    let old_name = format!(
                        "{}.izumi-old",
                        d.file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default()
                    );
                    let old_copy = d.with_file_name(old_name);
                    if old_copy.exists() {
                        fs::remove_file(&old_copy).map_err(|source| MachineError::Io {
                            path: old_copy.to_path_buf(),
                            source,
                        })?;
                    }
                    fs::rename(&d, &old_copy).map_err(|source| MachineError::Io {
                        path: d.to_path_buf(),
                        source,
                    })?;
                }
            }
            copied += 1;
            if !dry_run {
                if let Some(parent) = d.parent() {
                    create_dir_checked(parent)?;
                }
                if move_files {
                    move_entry(&s, &d)?;
                } else {
                    fs::copy(&s, &d).map_err(|source| MachineError::Io {
                        path: d.to_path_buf(),
                        source,
                    })?;
                }
            }
        }

        let verb = match (move_files, dry_run) {
            (true, true) => "sẽ dời",
            (true, false) => "dời",
            (false, true) => "sẽ chép",
            (false, false) => "chép",
        };
        let extra = if replaced > 0 {
            format!(", {replaced} file thay bản cũ (giữ .izumi-old)")
        } else {
            String::new()
        };
        out.push(MachineActionRow {
            name: row.name,
            action: verb.to_string(),
            ok: true,
            detail: format!(
                "{copied} file mới{extra}, {skipped} file giống hệt/đã có · {} → {}",
                src_path.display(),
                short_path(reg, &dst)
            ),
        });
    }
    Ok(out)
}

/// Checks presence of configured `.env` secret keys without ever returning or logging values.
#[must_use]
pub fn secret_status(reg: &Registry) -> Vec<SecretStatusRow> {
    let specs = load_specs(reg, "secrets", default_secrets);
    let mut rows = Vec::new();
    for spec in specs {
        let resolved = resolve(reg, &spec.file);
        let have = resolved
            .as_deref()
            .filter(|p| p.is_file())
            .map(env_file_keys)
            .unwrap_or_default();
        let file_str = match resolved.as_ref() {
            Some(p) => p.to_string_lossy().into_owned(),
            // CLONE_REASON: preserve raw file template when repo is unresolved
            None => spec.file.clone(),
        };
        for key in spec.keys {
            let state = match resolved.as_deref() {
                None => "unresolved",
                Some(p) if !p.is_file() => "no_file",
                Some(_) => {
                    if have.get(&key).copied().unwrap_or(false) {
                        "ok"
                    } else {
                        "empty"
                    }
                }
            };
            rows.push(SecretStatusRow {
                key,
                // CLONE_REASON: populate file path in each secret status row
                file: file_str.clone(),
                state: state.to_string(),
                // CLONE_REASON: populate explanation in each secret status row
                why: spec.why.clone(),
            });
        }
    }
    rows
}

/// Validates and parses an install command, blocking shell metacharacters and non-allowlisted
/// executables (while permitting quoted paths to existing binaries such as `"C:\...\python.exe"`).
///
/// # Errors
///
/// Returns [`MachineError::UnsafeCommand`] if the command is empty, contains shell
/// metacharacters, or targets an executable outside the allowlist that does not exist on disk.
pub fn parse_install_cmd(cmd: &str) -> Result<Vec<String>, MachineError> {
    let text = cmd.trim();
    if text.is_empty() || UNSAFE_SHELL_TOKENS.iter().any(|tok| text.contains(tok)) {
        return Err(MachineError::UnsafeCommand(format!(
            "Lệnh install không hợp lệ hoặc chứa ký tự shell nguy hiểm: {cmd:?}"
        )));
    }
    let mut parts = split_shell_args(text)?;
    if parts.is_empty() {
        return Err(MachineError::UnsafeCommand("Lệnh install rỗng".to_string()));
    }
    let program = parts[0].trim_matches('"').trim_matches('\'').to_string();
    let stem = Path::new(&program)
        .file_stem()
        .map(|s| s.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if !SAFE_INSTALL_BINS.contains(&stem.as_str()) && !Path::new(&program).is_file() {
        return Err(MachineError::UnsafeCommand(format!(
            "Chương trình install không nằm trong allowlist: {program:?}"
        )));
    }
    parts[0] = program;
    Ok(parts)
}

/// Validates and executes a single `repo.install` command without invoking a shell.
///
/// # Errors
///
/// Returns [`MachineError::UnsafeCommand`] on rejected commands or [`MachineError::Io`] on
/// process spawn failure.
pub fn run_install_cmd(cmd: &str, cwd: &Path) -> Result<ExitStatus, MachineError> {
    let parts = parse_install_cmd(cmd)?;
    let Some((prog, args)) = parts.split_first() else {
        return Err(MachineError::UnsafeCommand("Lệnh install rỗng".to_string()));
    };
    Command::new(prog)
        .args(args)
        .current_dir(cwd)
        .status()
        .map_err(|source| MachineError::Io {
            path: PathBuf::from(prog),
            source,
        })
}

/// Returns the shared environment map exported by `izumi env`.
#[must_use]
pub fn env_vars(reg: &Registry) -> BTreeMap<String, String> {
    let mut env = reg.shared_env();
    for (k, v) in reg.service_urls() {
        env.insert(k, v);
    }
    env.insert("PYTHONUTF8".to_string(), "1".to_string());
    env
}

fn load_specs<T, F>(reg: &Registry, key: &str, default_fn: F) -> Vec<T>
where
    T: for<'de> Deserialize<'de>,
    F: FnOnce() -> Vec<T>,
{
    if let Some(arr) = reg.config().get(key).and_then(Value::as_array) {
        let parsed: Vec<T> = arr
            .iter()
            .filter_map(|v| {
                // CLONE_REASON: deserialize spec entry from Registry JSON config
                let owned = v.clone();
                serde_json::from_value(owned).ok()
            })
            .collect();
        return parsed;
    }
    default_fn()
}

fn env_file_keys(path: &Path) -> BTreeMap<String, bool> {
    let mut out = BTreeMap::new();
    let Ok(raw) = fs::read(path) else {
        return out;
    };
    let text = String::from_utf8_lossy(&raw);
    for line in text.lines() {
        let s = line.trim();
        if s.is_empty() || s.starts_with('#') {
            continue;
        }
        let Some((raw_k, raw_v)) = s.split_once('=') else {
            continue;
        };
        let key = raw_k.trim().strip_prefix("export ").unwrap_or(raw_k).trim();
        let val = raw_v.trim().trim_matches(|c| c == '\'' || c == '"');
        out.insert(key.to_string(), !val.is_empty());
    }
    out
}

fn split_shell_args(input: &str) -> Result<Vec<String>, MachineError> {
    let mut args = Vec::new();
    let mut cur = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut chars = input.chars().peekable();

    while let Some(ch) = chars.next() {
        match ch {
            '\'' if !in_double => in_single = !in_single,
            '"' if !in_single => in_double = !in_double,
            '\\' if !in_single && cfg!(unix) => {
                if let Some(next) = chars.next() {
                    cur.push(next);
                }
            }
            c if c.is_whitespace() && !in_single && !in_double => {
                if !cur.is_empty() {
                    args.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    if in_single || in_double {
        return Err(MachineError::UnsafeCommand(
            "Dấu ngoặc kép/đơn không khép kín trong lệnh install".to_string(),
        ));
    }
    if !cur.is_empty() {
        args.push(cur);
    }
    Ok(args)
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

fn non_empty_env(key: &str) -> Option<String> {
    std::env::var(key).ok().filter(|v| !v.is_empty())
}

fn short_path(reg: &Registry, path: &Path) -> String {
    for base in [reg.studio(), reg.workspace()] {
        if let Ok(rel) = path.strip_prefix(base) {
            return rel
                .components()
                .filter_map(|c| match c {
                    Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("/");
        }
    }
    path.to_string_lossy().into_owned()
}

fn normalize_separators(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        out.push(comp.as_os_str());
    }
    out
}

fn norm_path(path: &Path) -> String {
    let s = path.to_string_lossy();
    let stripped = s
        .strip_prefix(r"\\?\")
        .or_else(|| s.strip_prefix(r"\??\"))
        .unwrap_or(&s);
    let mut out = PathBuf::new();
    for comp in Path::new(stripped).components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    let normalized = out.to_string_lossy().into_owned();
    if cfg!(windows) {
        normalized.to_ascii_lowercase()
    } else {
        normalized
    }
}

fn is_inside(path: &Path, base: &Path) -> bool {
    let p_norm = resolve_lexical(path);
    let b_norm = resolve_lexical(base);
    p_norm.starts_with(&b_norm)
}

fn resolve_lexical(path: &Path) -> PathBuf {
    let anchored = if path.is_absolute() {
        path.to_path_buf()
    } else if let Ok(cwd) = std::env::current_dir() {
        cwd.join(path)
    } else {
        path.to_path_buf()
    };
    let mut out = PathBuf::new();
    for comp in anchored.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn collect_file_pairs(src: &Path, dst: &Path) -> Result<Vec<(PathBuf, PathBuf)>, MachineError> {
    if src.is_file() {
        return Ok(vec![(src.to_path_buf(), dst.to_path_buf())]);
    }
    let mut pairs = Vec::new();
    let mut stack = vec![src.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let reader = fs::read_dir(&dir).map_err(|source| MachineError::Io {
            path: dir.to_path_buf(),
            source,
        })?;
        for entry in reader.flatten() {
            let p = entry.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.is_file() {
                let rel = p.strip_prefix(src).unwrap_or(&p);
                pairs.push((p.to_path_buf(), dst.join(rel)));
            }
        }
    }
    Ok(pairs)
}

fn git_tracked(repo: &Path, under: &Path) -> HashSet<String> {
    let Ok(out) = Command::new("git")
        .args(["-C"])
        .arg(repo)
        .args(["ls-files", "-z", "--"])
        .arg(under)
        .output()
    else {
        return HashSet::new();
    };
    if !out.status.success() {
        return HashSet::new();
    }
    out.stdout
        .split(|&b| b == 0)
        .filter(|slice| !slice.is_empty())
        .map(|slice| {
            let rel = String::from_utf8_lossy(slice);
            norm_path(&repo.join(rel.as_ref()))
        })
        .collect()
}

fn same_file(a: &Path, b: &Path) -> bool {
    let (Ok(ma), Ok(mb)) = (fs::metadata(a), fs::metadata(b)) else {
        return false;
    };
    if ma.len() != mb.len() {
        return false;
    }
    let (Ok(mut fa), Ok(mut fb)) = (fs::File::open(a), fs::File::open(b)) else {
        return false;
    };
    let mut buf_a = vec![0u8; 64 * 1024];
    let mut buf_b = vec![0u8; 64 * 1024];
    loop {
        let (Ok(na), Ok(nb)) = (fa.read(&mut buf_a), fb.read(&mut buf_b)) else {
            return false;
        };
        if na != nb || buf_a[..na] != buf_b[..nb] {
            return false;
        }
        if na == 0 {
            return true;
        }
    }
}

fn create_dir_checked(dir: &Path) -> Result<(), MachineError> {
    fs::create_dir_all(dir).map_err(|source| MachineError::Io {
        path: dir.to_path_buf(),
        source,
    })
}

fn move_entry(src: &Path, dst: &Path) -> Result<(), MachineError> {
    if fs::rename(src, dst).is_ok() {
        return Ok(());
    }
    if src.is_file() {
        fs::copy(src, dst).map_err(|source| MachineError::Io {
            path: dst.to_path_buf(),
            source,
        })?;
        fs::remove_file(src).map_err(|source| MachineError::Io {
            path: src.to_path_buf(),
            source,
        })?;
    } else if src.is_dir() {
        copy_dir_recursive(src, dst)?;
        fs::remove_dir_all(src).map_err(|source| MachineError::Io {
            path: src.to_path_buf(),
            source,
        })?;
    }
    Ok(())
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), MachineError> {
    create_dir_checked(dst)?;
    let reader = fs::read_dir(src).map_err(|source| MachineError::Io {
        path: src.to_path_buf(),
        source,
    })?;
    for entry in reader.flatten() {
        let child_src = entry.path();
        let child_dst = dst.join(entry.file_name());
        if child_src.is_dir() {
            copy_dir_recursive(&child_src, &child_dst)?;
        } else {
            fs::copy(&child_src, &child_dst).map_err(|source| MachineError::Io {
                path: child_dst,
                source,
            })?;
        }
    }
    Ok(())
}
