//! Truy cập đĩa cho các module port (Chặng 4 · 4.3a).
//!
//! Python đọc đĩa lúc import (`ACCENTS`, `OUTFITS`) và trong lúc kiểm (`os.path.exists`). Rust gom mọi lần
//! đọc qua trait [`AssetFs`] để test dùng cây giả trong bộ nhớ, và thư viện không tự đọc biến môi trường.

use std::io;
use std::path::Path;

/// Các phép đọc đĩa mà `vislib` cần.
pub trait AssetFs {
    /// `os.path.exists(path)`.
    fn exists(&self, path: &Path) -> bool;
    /// `os.path.isdir(path)`.
    fn is_dir(&self, path: &Path) -> bool;
    /// `os.listdir(path)`: tên mục con (thứ tự bất kỳ).
    ///
    /// # Errors
    ///
    /// Không đọc được thư mục, hoặc có tên không phải UTF-8 (`io::ErrorKind::InvalidData`, quyết định D7).
    fn list_dir(&self, path: &Path) -> io::Result<Vec<String>>;
}

/// Đĩa thật.
#[derive(Debug, Clone, Copy, Default)]
pub struct RealFs;

impl AssetFs for RealFs {
    fn exists(&self, path: &Path) -> bool {
        path.exists()
    }

    fn is_dir(&self, path: &Path) -> bool {
        path.is_dir()
    }

    fn list_dir(&self, path: &Path) -> io::Result<Vec<String>> {
        let mut names = Vec::new();
        for entry in std::fs::read_dir(path)? {
            let name = entry?.file_name().into_string().map_err(|raw| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("tên file không phải UTF-8: {raw:?}"),
                )
            })?;
            names.push(name);
        }
        Ok(names)
    }
}
