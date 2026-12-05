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

    /// Python ném `ValueError` với đúng thông điệp này (vd `Unknown outfit 'x'; expected one of ...`).
    /// Thông điệp giữ nguyên chữ Python vì Nagi đọc nó (golden so từng ký tự).
    #[error("{0}")]
    PyValueError(String),

    /// Python ném `KeyError(key)`; giữ `repr(key)` như `str(KeyError)` của Python.
    #[error("{0}")]
    PyKeyError(String),

    /// Python sẽ ném `TypeError`/`AttributeError` (đầu vào sai kiểu, quyết định D2): Rust trả lỗi thay vì panic.
    #[error("{py_type}: {context}")]
    PyTypeError {
        /// Tên ngoại lệ Python tương ứng (`TypeError` hoặc `AttributeError`).
        py_type: &'static str,
        /// Mô tả ngắn chỗ hỏng (không so với Python).
        context: String,
    },
}

impl VislibError {
    /// Lỗi kiểu Python tại `context`.
    pub(crate) fn type_error(context: impl Into<String>) -> Self {
        VislibError::PyTypeError {
            py_type: "TypeError",
            context: context.into(),
        }
    }

    /// Lỗi thuộc tính Python (`x.get` trên giá trị không phải dict, `x.strip` trên không phải str).
    pub(crate) fn attribute_error(context: impl Into<String>) -> Self {
        VislibError::PyTypeError {
            py_type: "AttributeError",
            context: context.into(),
        }
    }

    /// Tên ngoại lệ Python tương ứng, nếu lỗi này mô phỏng một ngoại lệ Python (dùng cho golden).
    pub fn py_exception_type(&self) -> Option<&'static str> {
        match self {
            VislibError::PyValueError(_) => Some("ValueError"),
            VislibError::PyKeyError(_) => Some("KeyError"),
            VislibError::PyTypeError { py_type, .. } => Some(py_type),
            _ => None,
        }
    }
}
