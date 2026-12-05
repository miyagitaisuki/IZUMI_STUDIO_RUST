//! Lỗi của `izumi-vislib` (thư viện dùng `thiserror`, R7).

use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum VislibError {
    #[error("không đọc được {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("không quét được thư mục {path}: {message}")]
    Walk { path: PathBuf, message: String },

    #[error("không ghi được TypeScript bindings: {0}")]
    TsExport(#[from] ts_rs::ExportError),
}
