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
        /// Tên ngoại lệ Python tương ứng (`TypeError`, `AttributeError` hoặc `IndexError`).
        py_type: &'static str,
        /// Mô tả ngắn chỗ hỏng (không so với Python).
        context: String,
    },

    /// Đầu vào Python chạy được nhưng Rust cố ý không hỗ trợ (quyết định D7, Rust nghiêm hơn Python): vd khóa
    /// dict không phải chuỗi, chuỗi số có chữ số Unicode ngoài ASCII trong `float()`, hàm `vislib` không tồn tại.
    #[error("chưa hỗ trợ (D7): {what}")]
    Unsupported {
        /// Mô tả đầu vào bị từ chối.
        what: String,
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

    /// Lỗi chỉ số Python (`x[i]` vượt độ dài).
    pub(crate) fn index_error(context: impl Into<String>) -> Self {
        VislibError::PyTypeError {
            py_type: "IndexError",
            context: context.into(),
        }
    }

    /// Đầu vào cố ý không hỗ trợ (D7).
    pub(crate) fn unsupported(what: impl Into<String>) -> Self {
        VislibError::Unsupported { what: what.into() }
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
