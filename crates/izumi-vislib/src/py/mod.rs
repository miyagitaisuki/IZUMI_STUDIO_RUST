//! Ngữ nghĩa Python mà các module port của `vislib` cần giữ y hệt (Chặng 4 · 4.3a, quyết định Q9).
//!
//! - [`PyValue`]/[`PyDict`]: giá trị JSON kiểu Python, giữ thứ tự khóa (dict chèn theo thứ tự), phân biệt
//!   `1` với `1.0` và tuple với list (D1: không bật `serde_json/preserve_order` cho cả workspace).
//! - [`text`]: `str.strip()`, `str.split()`, `len()`, `str.lower()` theo bảng khoảng trắng của Python.
//! - [`fmt`]: `repr()`/`str()` (số thực `1e-05`, `1.0`; chuỗi có `'`/`"`) và `round(x, n)`.
//! - [`seq`]: `iter()`, unpack tuple, `x[i]`, `dict.update`, `float()` cho `boards` (đúng loại ngoại lệ Python).
//!
//! Golden: `tests/golden_lessons/fixtures/vislib_core/py/expected.json` (sinh từ chính Python).

pub mod fmt;
pub mod seq;
pub mod text;
mod value;

pub use fmt::{py_float_repr, py_repr, py_repr_str, py_round, py_str, py_str_or_empty};
pub use seq::{dict_update, py_float, py_index, py_iter, unpack_at_least, unpack_exact};
pub use text::{py_isspace, py_len, py_lower, py_prefix_chars, py_split, py_strip};
pub use value::{PyDict, PyValue};
