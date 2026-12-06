//! Khóa phiên bản renderer theo nội dung (Mục 5.3, quyết định 2).
//!
//! Thay cho `RENDERER_VERSION = "v1"` cố định: băm toàn bộ `apps/intro/src` cùng phiên bản Remotion.
//! Sửa mã TSX/props bất kỳ trong `src` sẽ đổi khóa và buộc render lại; golden vẫn dùng `"v1"`.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

/// Băm có thứ tự của mọi file dưới `src_dir` (đường dẫn tương đối dùng `/`, sắp xếp theo byte).
///
/// Mỗi file đóng góp `path NUL content NUL` vào băm, nên đổi tên, thêm, xóa hay sửa nội dung đều đổi kết quả.
pub fn source_tree_sha256(src_dir: &Path) -> io::Result<String> {
    let mut files: Vec<(String, PathBuf)> = Vec::new();
    collect_files(src_dir, src_dir, &mut files)?;
    files.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));

    let mut hasher = Sha256::new();
    for (rel, path) in &files {
        hasher.update(rel.as_bytes());
        hasher.update([0u8]);
        hasher.update(fs::read(path)?);
        hasher.update([0u8]);
    }
    Ok(hex::encode(hasher.finalize()))
}

/// Khóa phiên bản renderer: băm cây mã nguồn kết hợp phiên bản Remotion.
pub fn renderer_fingerprint(src_dir: &Path, remotion_version: &str) -> io::Result<String> {
    let tree = source_tree_sha256(src_dir)?;
    let mut hasher = Sha256::new();
    hasher.update(b"remotion=");
    hasher.update(remotion_version.as_bytes());
    hasher.update(b"\n");
    hasher.update(b"src=");
    hasher.update(tree.as_bytes());
    Ok(format!("src-{}", &hex::encode(hasher.finalize())[..24]))
}

fn collect_files(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let file_type = entry.file_type()?;
        if file_type.is_dir() {
            collect_files(root, &path, out)?;
        } else if file_type.is_file() {
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/");
            out.push((rel, path));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_tree(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("izumi-fp-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("sub")).unwrap();
        fs::write(dir.join("a.tsx"), "export const A = 1;").unwrap();
        fs::write(dir.join("sub/b.ts"), "export const B = 2;").unwrap();
        dir
    }

    #[test]
    fn fingerprint_changes_when_source_or_remotion_changes() {
        let dir = temp_tree("change");
        let base = renderer_fingerprint(&dir, "4.0.540").unwrap();
        assert_eq!(
            base,
            renderer_fingerprint(&dir, "4.0.540").unwrap(),
            "ổn định"
        );
        assert_ne!(
            base,
            renderer_fingerprint(&dir, "4.0.541").unwrap(),
            "đổi Remotion"
        );

        fs::write(dir.join("sub/b.ts"), "export const B = 3;").unwrap();
        assert_ne!(
            base,
            renderer_fingerprint(&dir, "4.0.540").unwrap(),
            "đổi nội dung"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn fingerprint_changes_on_rename() {
        let dir = temp_tree("rename");
        let base = source_tree_sha256(&dir).unwrap();
        fs::rename(dir.join("a.tsx"), dir.join("c.tsx")).unwrap();
        assert_ne!(base, source_tree_sha256(&dir).unwrap());
        let _ = fs::remove_dir_all(&dir);
    }
}
