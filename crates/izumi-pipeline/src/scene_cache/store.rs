//! Kho clip cảnh trên đĩa (`cache/scenes/<hash>.mp4` + `<hash>.json`) và bảng `scene_cache` của izumi-db.
//! Port `SceneCacheStore` (không gồm concat/mux: vẫn do TS và ffmpeg đảm nhiệm).

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use izumi_db::{DbError, IzumiDb, SceneClipRecord};

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("I/O lỗi với kho cảnh: {0}")]
    Io(#[from] std::io::Error),

    #[error("không thể cache clip rỗng hoặc thiếu: {}", .0.display())]
    EmptyClip(PathBuf),

    #[error("izumi-db: {0}")]
    Db(#[from] DbError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PruneReport {
    pub removed: usize,
    pub freed_bytes: u64,
}

pub struct SceneClipStore<'a> {
    db: &'a IzumiDb,
    dir: PathBuf,
}

impl<'a> SceneClipStore<'a> {
    pub fn new(db: &'a IzumiDb, dir: impl Into<PathBuf>) -> Result<Self, StoreError> {
        let dir = dir.into();
        fs::create_dir_all(&dir)?;
        Ok(Self { db, dir })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn clip_path(&self, scene_hash: &str) -> PathBuf {
        self.dir.join(format!("{scene_hash}.mp4"))
    }

    fn meta_path(&self, scene_hash: &str) -> PathBuf {
        self.dir.join(format!("{scene_hash}.json"))
    }

    /// Có clip (không rỗng) cho khóa này trên đĩa chưa.
    pub fn has(&self, scene_hash: &str) -> bool {
        fs::metadata(self.clip_path(scene_hash))
            .map(|m| m.is_file() && m.len() > 0)
            .unwrap_or(false)
    }

    /// Chép clip vừa render vào kho (ghi tạm rồi đổi tên, như Python), ghi meta và hàng DB.
    pub fn put(
        &self,
        scene_hash: &str,
        src: &Path,
        lesson_code: &str,
        aspect: &str,
    ) -> Result<PathBuf, StoreError> {
        let size = fs::metadata(src).map(|m| m.len()).unwrap_or(0);
        if size == 0 {
            return Err(StoreError::EmptyClip(src.to_path_buf()));
        }
        let dest = self.clip_path(scene_hash);
        let tmp = self
            .dir
            .join(format!("{scene_hash}.{}.tmp.mp4", std::process::id()));
        let copied = fs::copy(src, &tmp).and_then(|_| fs::rename(&tmp, &dest));
        if let Err(error) = copied {
            let _ = fs::remove_file(&tmp);
            return Err(error.into());
        }
        let size_bytes = fs::metadata(&dest)?.len();
        let meta = serde_json::json!({
            "scene_hash": scene_hash,
            "size_bytes": size_bytes,
            "lesson_code": lesson_code,
            "aspect": aspect,
        });
        let meta_tmp = self
            .dir
            .join(format!("{scene_hash}.{}.tmp.json", std::process::id()));
        let text = serde_json::to_string_pretty(&meta).unwrap_or_else(|_| "{}".to_string()) + "\n";
        if let Err(error) = fs::write(&meta_tmp, text)
            .and_then(|_| fs::rename(&meta_tmp, self.meta_path(scene_hash)))
        {
            let _ = fs::remove_file(&meta_tmp);
            return Err(error.into());
        }
        self.db.put_scene_clip(&SceneClipRecord {
            scene_hash: scene_hash.to_string(),
            lesson_code: lesson_code.to_string(),
            output_path: dest.display().to_string(),
            size_bytes: size_bytes as i64,
            aspect: aspect.to_string(),
        })?;
        Ok(dest)
    }

    /// Đánh dấu clip vừa dùng: cập nhật mtime (LRU trên đĩa) và `last_used_at` trong DB.
    pub fn touch(&self, scene_hash: &str) -> Result<(), StoreError> {
        let path = self.clip_path(scene_hash);
        if path.exists() {
            let file = fs::OpenOptions::new().write(true).open(&path)?;
            file.set_modified(SystemTime::now())?;
            self.db.touch_scene_clip(scene_hash)?;
        }
        Ok(())
    }

    /// Xóa file tạm còn sót (`*.tmp*`) sau một lần render bị ngắt.
    pub fn cleanup_orphan_temps(&self) -> Result<usize, StoreError> {
        let mut removed = 0;
        for entry in fs::read_dir(&self.dir)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.contains(".tmp") && fs::remove_file(entry.path()).is_ok() {
                removed += 1;
            }
        }
        Ok(removed)
    }

    /// Số clip và tổng byte trên đĩa (không tính file tạm).
    pub fn stats(&self) -> Result<(usize, u64), StoreError> {
        let mut count = 0;
        let mut bytes = 0;
        for clip in self.clips()? {
            count += 1;
            bytes += clip.1;
        }
        Ok((count, bytes))
    }

    /// Xóa clip cũ nhất (theo mtime) cho tới khi tổng dung lượng `<= max_bytes`; không xóa khóa trong `protect`.
    pub fn prune_lru(&self, max_bytes: u64, protect: &[&str]) -> Result<PruneReport, StoreError> {
        let mut clips = self.clips_with_mtime()?;
        clips.sort_by_key(|c| c.2);
        let mut total: u64 = clips.iter().map(|c| c.1).sum();
        let mut report = PruneReport::default();
        for (hash, size, _) in clips {
            if total <= max_bytes {
                break;
            }
            if protect.contains(&hash.as_str()) {
                continue;
            }
            fs::remove_file(self.clip_path(&hash))?;
            let _ = fs::remove_file(self.meta_path(&hash));
            self.db.delete_scene_clip(&hash)?;
            total -= size;
            report.removed += 1;
            report.freed_bytes += size;
        }
        Ok(report)
    }

    fn clips(&self) -> Result<Vec<(String, u64)>, StoreError> {
        Ok(self
            .clips_with_mtime()?
            .into_iter()
            .map(|(h, s, _)| (h, s))
            .collect())
    }

    fn clips_with_mtime(&self) -> Result<Vec<(String, u64, SystemTime)>, StoreError> {
        let mut out = Vec::new();
        for entry in fs::read_dir(&self.dir)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let Some(hash) = name.strip_suffix(".mp4") else {
                continue;
            };
            if name.contains(".tmp") {
                continue;
            }
            let meta = entry.metadata()?;
            let mtime = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            out.push((hash.to_string(), meta.len(), mtime));
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("izumi-store-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("scratch dir");
        dir
    }

    fn source(dir: &Path, name: &str, bytes: usize) -> PathBuf {
        let path = dir.join(name);
        fs::write(&path, vec![7u8; bytes]).expect("source clip");
        path
    }

    #[test]
    fn put_has_and_empty_source_rejected() {
        let root = scratch("put");
        let db = IzumiDb::open_in_memory().expect("db");
        let store = SceneClipStore::new(&db, root.join("cache/scenes")).expect("store");
        let src = source(&root, "render.mp4", 64);
        assert!(!store.has("abc"));
        store.put("abc", &src, "lesson-a", "16:9").expect("put");
        assert!(store.has("abc"));
        assert!(store.clip_path("abc").is_file());
        assert!(store.meta_path("abc").is_file());
        assert_eq!(db.scene_clip_totals().expect("totals"), (1, 64));

        let empty = source(&root, "empty.mp4", 0);
        assert!(matches!(
            store.put("def", &empty, "lesson-a", "16:9"),
            Err(StoreError::EmptyClip(_))
        ));
        assert!(!store.has("def"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn prune_lru_respects_protected_keys_and_budget() {
        let root = scratch("prune");
        let db = IzumiDb::open_in_memory().expect("db");
        let store = SceneClipStore::new(&db, root.join("scenes")).expect("store");
        for (hash, size) in [("old", 100usize), ("mid", 100), ("new", 100)] {
            let src = source(&root, &format!("{hash}.src"), size);
            store.put(hash, &src, "lesson-a", "16:9").expect("put");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        // "old" có mtime cũ nhất nhưng được bảo vệ, nên phải xóa "mid" trước.
        let report = store.prune_lru(150, &["old"]).expect("prune");
        assert_eq!(
            report,
            PruneReport {
                removed: 2,
                freed_bytes: 200
            }
        );
        assert!(store.has("old"));
        assert!(!store.has("mid"));
        assert!(!store.has("new"));
        assert_eq!(db.scene_clip_totals().expect("totals"), (1, 100));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn cleanup_removes_only_temp_files() {
        let root = scratch("temps");
        let db = IzumiDb::open_in_memory().expect("db");
        let store = SceneClipStore::new(&db, root.join("scenes")).expect("store");
        fs::write(store.dir().join("abc.123.tmp.mp4"), b"partial").expect("tmp");
        fs::write(store.dir().join("abc.123.tmp.json"), b"{}").expect("tmp json");
        let src = source(&root, "ok.src", 10);
        store.put("keep", &src, "lesson-a", "16:9").expect("put");
        assert_eq!(store.cleanup_orphan_temps().expect("cleanup"), 2);
        assert!(store.has("keep"));
        let _ = fs::remove_dir_all(&root);
    }
}
