//! `asset_index.py`: media đang có trên đĩa (quét thư mục, không cần khai báo), cho `build/assets.md` của
//! `pipeline/1_get_brief.py` và `python -m scripts.vislib assets`.
//!
//! Mức sàn là Python (golden `vislib_core/asset_index/`): cùng tệp chọn, cùng thứ tự, cùng Markdown. Khác biệt
//! có chủ đích (D10, D7): vòng symlink là [`VislibError::Walk`] (Python lặp mãi), tên file không phải UTF-8 là
//! [`VislibError::Unsupported`].

use std::collections::BTreeMap;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use walkdir::WalkDir;

use crate::error::VislibError;
use crate::py::py_lower;

/// Đuôi ảnh, theo thứ tự ưu tiên (webp thắng png/jpg cùng tên).
pub const IMAGES: &[&str] = &[".webp", ".png", ".jpg", ".jpeg", ".svg"];
/// Đuôi âm thanh, theo thứ tự ưu tiên.
pub const AUDIO: &[&str] = &[".mp3", ".m4a", ".ogg", ".wav"];
/// Thư mục `public` của Remotion, tương đối gốc repo.
pub const PUBLIC: &str = "apps/opencut/apps/intro/public";
/// Nhánh có nhóm riêng: bỏ qua ở mọi tầng khi quét nhóm "Minh họa khác".
pub const LISTED_ELSEWHERE: &[&str] = &["anime_bg_sd15_v1"];

/// Một nhóm asset: tiêu đề, thư mục (tương đối gốc repo), đuôi nhận, cách dùng.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AssetGroup {
    /// Tiêu đề mục trong Markdown.
    pub title: &'static str,
    /// Thư mục quét, tương đối gốc repo, phân cách `/`.
    pub folder: &'static str,
    /// Đuôi nhận (chữ thường), thứ tự là thứ hạng ưu tiên.
    pub extensions: &'static [&'static str],
    /// Cách dùng trong `make_visuals.py`/storyboard.
    pub usage: &'static str,
    /// Tên thư mục con bỏ qua ở mọi tầng: `illustrations` (như Python) và cache `_scaled` của `izumi-vn`.
    pub prune: &'static [&'static str],
}

const fn group(
    title: &'static str,
    folder: &'static str,
    extensions: &'static [&'static str],
    usage: &'static str,
) -> AssetGroup {
    AssetGroup {
        title,
        folder,
        extensions,
        usage,
        prune: &[],
    }
}

/// `GROUPS` của Python, cùng thứ tự.
pub const GROUPS: &[AssetGroup] = &[
    group(
        "Ảnh nền",
        "apps/opencut/apps/intro/public/scenes/background",
        IMAGES,
        "background=\"scenes/background/<file>\"",
    ),
    group(
        "Ảnh nền anime (SD)",
        "apps/opencut/apps/intro/public/illustrations/anime_bg_sd15_v1",
        IMAGES,
        "background=\"illustrations/anime_bg_sd15_v1/<file>\"",
    ),
    group(
        "B-roll / loop / hook",
        "apps/opencut/apps/intro/public/video",
        &[".mp4", ".webm"],
        "background=\"video/<đường dẫn>\"",
    ),
    group(
        "Video intro",
        "apps/opencut/apps/intro/public/scenes/intro",
        &[".mp4"],
        "video_bg=\"scenes/intro/<file>\"",
    ),
    group(
        "Video outro",
        "apps/opencut/apps/intro/public/scenes/outro",
        &[".mp4"],
        "video_bg=\"scenes/outro/<file>\"",
    ),
    // `_scaled/` là cache của `sprite_prescale`, không phải pose để chọn.
    AssetGroup {
        prune: &["_scaled"],
        ..group(
            "Nhân vật Izumi (trang phục/pose)",
            "apps/opencut/apps/intro/public/izumi-vn",
            IMAGES,
            "outfit=\"<thư mục>\", sprite=\"<pose>.png\" (bỏ tiền tố O01_)",
        )
    },
    group(
        "Nhân vật phụ",
        "apps/opencut/apps/intro/public/cast",
        IMAGES,
        "sprite=\"cast/<đường dẫn>\"",
    ),
    AssetGroup {
        prune: LISTED_ELSEWHERE,
        ..group(
            "Minh họa khác",
            "apps/opencut/apps/intro/public/illustrations",
            IMAGES,
            "\"illustrations/<đường dẫn>\"",
        )
    },
    group(
        "Nhạc nền",
        "apps/opencut/assets/audio/bgm",
        AUDIO,
        "\"bgm\": \"<mood hoặc tên file>\" trong storyboard.json (chỉ lyria_*)",
    ),
    group(
        "Đồ vật 3D",
        "packages/izumi_blender/assets/props",
        &[".glb", ".gltf", ".obj"],
        "props trong blender_shots/*.json (đường dẫn file)",
    ),
];

/// Một file đã chọn: đường dẫn tương đối thư mục nhóm (`/`) và `mtime` (giây, như `st_mtime`).
#[derive(Debug, Clone, PartialEq)]
pub struct AssetFile {
    /// Đường dẫn tương đối, phân cách `/`.
    pub rel: String,
    /// Thời điểm sửa cuối, giây kể từ epoch.
    pub mtime: f64,
}

/// Kết quả quét một nhóm.
#[derive(Debug, Clone, PartialEq)]
pub struct ScannedGroup {
    /// Tiêu đề nhóm.
    pub title: &'static str,
    /// Cách dùng.
    pub usage: &'static str,
    /// File đã chọn, sắp theo `(rel, mtime)`.
    pub files: Vec<AssetFile>,
}

/// `os.path.splitext(name)[1]` trên tên file (không có dấu phân cách): dấu chấm đầu tên không tính.
fn splitext_ext(name: &str) -> &str {
    match name.rfind('.') {
        Some(dot) if !name[..dot].chars().all(|c| c == '.') => &name[dot..],
        _ => "",
    }
}

fn mtime_secs(t: SystemTime) -> f64 {
    match t.duration_since(UNIX_EPOCH) {
        Ok(d) => d.as_secs_f64(),
        Err(before) => -before.duration().as_secs_f64(),
    }
}

/// `scan_group(folder, extensions)`: `(rel, mtime)`, mỗi tên một mục (đuôi đứng trước trong `extensions` thắng).
///
/// Theo symlink như `os.walk(followlinks=True)`; thư mục con tên trong `prune` bị bỏ ở mọi tầng. Thư mục không
/// tồn tại (hoặc là file) cho danh sách rỗng, như Python. Ownership: mượn đường dẫn, trả `Vec` mới.
/// Complexity: O(số mục trong cây · log).
///
/// # Errors
///
/// - [`VislibError::Walk`] khi gặp vòng symlink (Python lặp vô hạn, D10);
/// - [`VislibError::Io`] khi không đọc được `mtime` của một file được chọn (Python cũng crash ở `stat()`);
/// - [`VislibError::Unsupported`] khi tên không phải UTF-8 (D7).
pub fn scan_group(
    folder: &Path,
    extensions: &[&str],
    prune: &[&str],
) -> Result<Vec<AssetFile>, VislibError> {
    if !folder.is_dir() {
        return Ok(Vec::new());
    }
    let walker = WalkDir::new(folder)
        .follow_links(true)
        .min_depth(1)
        .into_iter()
        .filter_entry(|e| {
            !(e.file_type().is_dir() && e.file_name().to_str().is_some_and(|n| prune.contains(&n)))
        });
    // key (rel bỏ đuôi) -> (thứ hạng, rel, mtime). BTreeMap để kết quả không phụ thuộc thứ tự đọc thư mục.
    let mut best: BTreeMap<String, (usize, String, f64)> = BTreeMap::new();
    for entry in walker {
        let entry = match entry {
            Ok(e) => e,
            Err(err) if err.loop_ancestor().is_some() => {
                return Err(VislibError::Walk {
                    path: folder.to_path_buf(),
                    message: err.to_string(),
                });
            }
            Err(err) => {
                // `os.walk` bỏ qua thư mục không đọc được; file hỏng (symlink gãy) chỉ làm Python crash khi
                // đuôi của nó được nhận (lúc `stat()`).
                let wanted = err
                    .path()
                    .and_then(|p| p.file_name())
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| extensions.contains(&py_lower(splitext_ext(n)).as_str()));
                if wanted {
                    return Err(VislibError::Walk {
                        path: folder.to_path_buf(),
                        message: err.to_string(),
                    });
                }
                continue;
            }
        };
        if entry.file_type().is_dir() {
            continue;
        }
        let name = entry.file_name().to_str().ok_or_else(|| {
            VislibError::unsupported(format!("tên file không phải UTF-8: {:?}", entry.path()))
        })?;
        let raw_ext = splitext_ext(name);
        let ext = py_lower(raw_ext);
        let Some(rank) = extensions.iter().position(|e| *e == ext) else {
            continue;
        };
        let rel = relative_posix(folder, entry.path())?;
        // `os.path.splitext(rel)[0]`: tên là thành phần cuối của `rel` nên `rel` kết thúc bằng `raw_ext`.
        let key = rel.strip_suffix(raw_ext).unwrap_or(&rel).to_owned();
        if best.get(&key).is_some_and(|(r, _, _)| *r <= rank) {
            continue;
        }
        let modified = entry
            .metadata()
            .map_err(|err| VislibError::Walk {
                path: entry.path().to_path_buf(),
                message: err.to_string(),
            })?
            .modified()
            .map_err(|source| VislibError::Io {
                path: entry.path().to_path_buf(),
                source,
            })?;
        best.insert(key, (rank, rel, mtime_secs(modified)));
    }
    let mut out: Vec<AssetFile> = best
        .into_values()
        .map(|(_, rel, mtime)| AssetFile { rel, mtime })
        .collect();
    out.sort_by(|a, b| a.rel.cmp(&b.rel).then(a.mtime.total_cmp(&b.mtime)));
    Ok(out)
}

/// `path.relative_to(folder).as_posix()`.
fn relative_posix(folder: &Path, path: &Path) -> Result<String, VislibError> {
    let rel = path.strip_prefix(folder).map_err(|_| VislibError::Walk {
        path: path.to_path_buf(),
        message: format!("không nằm trong {}", folder.display()),
    })?;
    let mut parts = Vec::new();
    for comp in rel.components() {
        let part = comp.as_os_str().to_str().ok_or_else(|| {
            VislibError::unsupported(format!("tên không phải UTF-8: {}", path.display()))
        })?;
        parts.push(part);
    }
    Ok(parts.join("/"))
}

/// `scan()`: quét mọi nhóm trong [`GROUPS`] dưới `repo_root`.
///
/// # Errors
///
/// Như [`scan_group`].
pub fn scan(repo_root: &Path) -> Result<Vec<ScannedGroup>, VislibError> {
    GROUPS
        .iter()
        .map(|g| {
            Ok(ScannedGroup {
                title: g.title,
                usage: g.usage,
                files: scan_group(&repo_root.join(g.folder), g.extensions, g.prune)?,
            })
        })
        .collect()
}

/// `newest(groups, limit=15)`: dòng `nhóm: ` + rel trong dấu backtick, của các file mới nhất (hoà `mtime` thì theo tiêu đề rồi
/// đường dẫn, giảm dần, như `sorted(..., reverse=True)`).
pub fn newest(groups: &[ScannedGroup], limit: usize) -> Vec<String> {
    let mut items: Vec<(f64, &str, &str)> = groups
        .iter()
        .flat_map(|g| g.files.iter().map(|f| (f.mtime, g.title, f.rel.as_str())))
        .collect();
    items.sort_by(|a, b| {
        b.0.total_cmp(&a.0)
            .then_with(|| b.1.cmp(a.1))
            .then_with(|| b.2.cmp(a.2))
    });
    items
        .into_iter()
        .take(limit)
        .map(|(_, title, rel)| format!("{title}: `{rel}`"))
        .collect()
}

/// `_compact(files)`: mỗi thư mục một dòng.
fn compact(files: &[AssetFile]) -> Vec<String> {
    let mut folders: Vec<(&str, Vec<&str>)> = Vec::new();
    for f in files {
        let (folder, name) = f.rel.rsplit_once('/').unwrap_or(("", f.rel.as_str()));
        match folders.iter_mut().find(|(k, _)| *k == folder) {
            Some((_, names)) => names.push(name),
            None => folders.push((folder, vec![name])),
        }
    }
    folders
        .into_iter()
        .map(|(folder, names)| {
            let prefix = if folder.is_empty() {
                String::new()
            } else {
                format!("`{folder}/`: ")
            };
            format!("- {prefix}{}", names.join(", "))
        })
        .collect()
}

/// Markdown `build/assets.md` từ kết quả quét.
pub fn markdown_of(groups: &[ScannedGroup]) -> String {
    let mut lines: Vec<String> = vec![
        "# Asset đang có trên máy (tự quét, không cần khai báo)".into(),
        String::new(),
        "## Mới thêm gần đây".into(),
    ];
    lines.extend(
        newest(groups, 15)
            .into_iter()
            .map(|item| format!("- {item}")),
    );
    lines.push(String::new());
    for g in groups {
        lines.push(format!("## {} ({})", g.title, g.files.len()));
        lines.push(format!("Dùng: `{}`", g.usage));
        lines.extend(compact(&g.files));
        lines.push(String::new());
    }
    lines.join("\n")
}

/// `markdown()`: quét [`GROUPS`] dưới `repo_root` rồi dựng Markdown.
///
/// # Errors
///
/// Như [`scan_group`].
pub fn markdown(repo_root: &Path) -> Result<String, VislibError> {
    Ok(markdown_of(&scan(repo_root)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splitext_matches_python() {
        assert_eq!(splitext_ext("a.png"), ".png");
        assert_eq!(splitext_ext("a..png"), ".png");
        assert_eq!(splitext_ext("..png"), "");
        assert_eq!(splitext_ext(".hidden"), "");
        assert_eq!(splitext_ext("noext"), "");
        assert_eq!(splitext_ext("a.b.C"), ".C");
    }

    #[test]
    fn missing_folder_is_empty() {
        let got = scan_group(Path::new("khong/ton/tai"), IMAGES, &[]).unwrap();
        assert!(got.is_empty());
    }

    #[test]
    fn newest_orders_ties_descending() {
        let g = ScannedGroup {
            title: "T",
            usage: "u",
            files: vec![
                AssetFile {
                    rel: "a".into(),
                    mtime: 1.0,
                },
                AssetFile {
                    rel: "b".into(),
                    mtime: 1.0,
                },
                AssetFile {
                    rel: "c".into(),
                    mtime: 0.5,
                },
            ],
        };
        assert_eq!(newest(&[g], 2), ["T: `b`", "T: `a`"]);
    }

    #[test]
    fn compact_groups_by_folder_in_first_seen_order() {
        let files: Vec<AssetFile> = ["a.png", "d/x.png", "z.png"]
            .iter()
            .map(|r| AssetFile {
                rel: (*r).into(),
                mtime: 0.0,
            })
            .collect();
        assert_eq!(compact(&files), ["- a.png, z.png", "- `d/`: x.png"]);
    }

    #[test]
    fn only_listed_groups_prune() {
        for g in GROUPS {
            let expect: &[&str] = if g.folder == format!("{PUBLIC}/illustrations") {
                LISTED_ELSEWHERE
            } else if g.folder == format!("{PUBLIC}/izumi-vn") {
                &["_scaled"]
            } else {
                &[]
            };
            assert_eq!(g.prune, expect, "{}", g.title);
        }
    }

    #[test]
    fn scan_skips_the_prescaled_sprite_cache() {
        let root = std::env::temp_dir().join(format!("izumi_vislib_scaled_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let sprites = root.join(PUBLIC).join("izumi-vn");
        for dir in ["izumi_winter", "_scaled/240/izumi_winter"] {
            std::fs::create_dir_all(sprites.join(dir)).unwrap();
            std::fs::write(sprites.join(dir).join("O01_smile.png"), b"png").unwrap();
        }
        let groups = scan(&root).unwrap();
        std::fs::remove_dir_all(&root).unwrap();
        let files: Vec<&str> = groups
            .iter()
            .flat_map(|g| g.files.iter().map(|f| f.rel.as_str()))
            .collect();
        assert_eq!(files, ["izumi_winter/O01_smile.png"]);
    }
}
