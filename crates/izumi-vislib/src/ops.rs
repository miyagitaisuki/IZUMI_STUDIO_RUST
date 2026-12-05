//! `visuals.ops.json` (Chặng 4 · mục 4.2): kiểu dữ liệu và luật kiểm cấu trúc.
//!
//! Ops do `apps/opencut/scripts/vislib/recorder.py` ghi (schema [`OPS_SCHEMA`]). Crate này chỉ đọc và kiểm
//! cấu trúc. Phát lại ops là việc của Python (công cụ kiểm chứng, không nối vào `4_build.py`).
//! Hằng số ở đây phải khớp `recorder.py`; test drift trong `tests/ops_fixtures.rs` kiểm việc đó.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Schema hiện tại; khớp `SCHEMA` của `recorder.py`.
pub const OPS_SCHEMA: &str = "izumi.vislib.ops/1";

/// Loại op; khớp `OP_KINDS` của `recorder.py`.
pub const OP_KINDS: &[&str] = &["ctor", "call", "prop", "patch", "global_patch"];

/// Biến môi trường được ghi vào `env`; khớp `ENV_KEYS` của `recorder.py`.
pub const ENV_KEYS: &[&str] = &["OPENCUT_SHORT", "IMEJI_BG_DIR"];

/// Một file `visuals.ops.json` đã đọc.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpsFile {
    /// Luôn là [`OPS_SCHEMA`].
    pub schema: String,
    /// Phiên bản vislib và Python đã ghi.
    pub recorder: Recorder,
    /// Bài nguồn.
    pub lesson: LessonRef,
    /// Biến môi trường lúc ghi (`null` khi không đặt).
    pub env: BTreeMap<String, Option<String>>,
    /// Băm các file đầu vào của bài.
    pub inputs: Vec<FileHash>,
    /// Chuỗi op theo thứ tự chạy; `id` của op thứ i là i+1.
    pub ops: Vec<Op>,
    /// Các file đầu ra (chỉ top-level `*.json` đổi trong lúc chạy).
    pub outputs: Vec<OutputRef>,
    /// Tên lớp lỗi nếu script ném lỗi, còn không thì `null`.
    pub raised: Option<String>,
    /// `true` khi mọi op ghi được đầy đủ.
    pub complete: bool,
    /// Các vấn đề ghi nhận lúc ghi (ví dụ đối số không tuần tự hóa được).
    pub issues: Vec<String>,
}

/// Phiên bản bộ ghi.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recorder {
    /// Băm SHA-256 của mã `vislib` lúc ghi.
    pub vislib_sha256: String,
    /// Phiên bản Python.
    pub python: String,
}

/// Bài nguồn: tên thư mục và file script.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LessonRef {
    /// Tên thư mục bài.
    pub name: String,
    /// Tên file script (thường `make_visuals.py`).
    pub file: String,
}

/// Một file kèm băm SHA-256 (hex, 64 ký tự).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileHash {
    /// Đường dẫn tương đối trong thư mục bài.
    pub path: String,
    /// Băm SHA-256 hex.
    pub sha256: String,
}

/// Một đầu ra do op ghi ra.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OutputRef {
    /// Đường dẫn tương đối trong thư mục bài.
    pub path: String,
    /// Băm SHA-256 hex sau khi chạy.
    pub sha256: String,
    /// `id` của op đã ghi file này; phải là op `call`.
    pub op: u64,
}

/// Một thao tác đã ghi, phân biệt theo khóa `kind`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Op {
    /// Dựng đối tượng: `fn(*args, **kwargs)` trả `result`.
    Ctor {
        /// Số thứ tự op, bắt đầu từ 1.
        id: u64,
        /// Đường dẫn `module:Qual.name`.
        #[serde(rename = "fn")]
        func: String,
        /// Đối số vị trí đã mã hóa.
        args: Vec<Value>,
        /// Đối số từ khóa đã mã hóa.
        kwargs: BTreeMap<String, Value>,
        /// Giá trị trả về đã mã hóa.
        result: Value,
    },
    /// Gọi hàm hoặc phương thức; có thể kèm `raises` nếu ném lỗi.
    Call {
        /// Số thứ tự op, bắt đầu từ 1.
        id: u64,
        /// Đường dẫn `module:Qual.name`.
        #[serde(rename = "fn")]
        func: String,
        /// Đối số vị trí đã mã hóa (đối số đầu có thể là `$ref` tới đối tượng).
        args: Vec<Value>,
        /// Đối số từ khóa đã mã hóa.
        kwargs: BTreeMap<String, Value>,
        /// Giá trị trả về đã mã hóa; vắng khi có `raises`.
        #[serde(default)]
        result: Option<Value>,
        /// Tên lớp lỗi nếu lời gọi ném lỗi.
        #[serde(default)]
        raises: Option<String>,
    },
    /// Đọc thuộc tính (property) của đối tượng.
    Prop {
        /// Số thứ tự op, bắt đầu từ 1.
        id: u64,
        /// Đường dẫn `module:Qual.name`.
        #[serde(rename = "fn")]
        func: String,
        /// Đối số vị trí đã mã hóa.
        args: Vec<Value>,
        /// Đối số từ khóa đã mã hóa.
        kwargs: BTreeMap<String, Value>,
        /// Giá trị đọc được đã mã hóa.
        result: Value,
    },
    /// Sửa đối tượng đã ghi tại chỗ, bằng JSON Patch.
    Patch {
        /// Số thứ tự op, bắt đầu từ 1.
        id: u64,
        /// Đối tượng bị sửa (`$ref` tới op trước đó).
        target: Value,
        /// Các thay đổi.
        patch: Vec<PatchOp>,
    },
    /// Sửa biến toàn cục (dict trong module) bằng JSON Patch.
    GlobalPatch {
        /// Số thứ tự op, bắt đầu từ 1.
        id: u64,
        /// Module chứa biến.
        module: String,
        /// Tên biến.
        name: String,
        /// Các thay đổi.
        patch: Vec<PatchOp>,
    },
}

/// Một thay đổi JSON Patch. Schema v1 chỉ dùng `replace`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PatchOp {
    /// Loại thay đổi.
    pub op: PatchAction,
    /// JSON Pointer (RFC 6901) tới vị trí sửa.
    pub path: String,
    /// Giá trị mới.
    pub value: Value,
}

/// Loại thay đổi JSON Patch được phép trong schema v1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PatchAction {
    /// Thay giá trị tại `path`.
    Replace,
}

impl Op {
    /// Số thứ tự của op.
    #[must_use]
    pub fn id(&self) -> u64 {
        match self {
            Self::Ctor { id, .. }
            | Self::Call { id, .. }
            | Self::Prop { id, .. }
            | Self::Patch { id, .. }
            | Self::GlobalPatch { id, .. } => *id,
        }
    }

    /// Tên khóa `kind` của op, khớp một phần tử của [`OP_KINDS`].
    #[must_use]
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Ctor { .. } => "ctor",
            Self::Call { .. } => "call",
            Self::Prop { .. } => "prop",
            Self::Patch { .. } => "patch",
            Self::GlobalPatch { .. } => "global_patch",
        }
    }

    /// Các giá trị đầu vào có thể chứa `$ref` (đối số, đối số từ khóa hoặc đích sửa).
    fn inputs(&self) -> Vec<&Value> {
        match self {
            Self::Ctor { args, kwargs, .. }
            | Self::Call { args, kwargs, .. }
            | Self::Prop { args, kwargs, .. } => args.iter().chain(kwargs.values()).collect(),
            Self::Patch { target, .. } => vec![target],
            Self::GlobalPatch { .. } => Vec::new(),
        }
    }
}

/// Đọc văn bản JSON của một file ops. Bỏ BOM đầu nếu có.
///
/// # Errors
///
/// Trả lỗi `serde_json` khi JSON sai cú pháp, thiếu trường bắt buộc, có khóa lạ hoặc `kind` ngoài
/// [`OP_KINDS`].
pub fn parse_ops(text: &str) -> Result<OpsFile, serde_json::Error> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    serde_json::from_str(text)
}

/// Kiểm cấu trúc một file ops đã đọc; trả danh sách lỗi (rỗng nghĩa là hợp lệ).
///
/// Luật: schema đúng; `id` tuần tự từ 1; `$ref` chỉ trỏ tới op trước đó; op `call` không vừa
/// `raises` vừa có `result`; `outputs` trỏ tới op `call`; băm là hex 64 ký tự; `env` chỉ dùng
/// [`ENV_KEYS`]. Không đọc đĩa; không kiểm nội dung kết quả (việc đó do phát lại Python).
#[must_use]
pub fn validate_ops(file: &OpsFile) -> Vec<String> {
    let mut issues = Vec::new();
    if file.schema != OPS_SCHEMA {
        issues.push(format!("schema lạ: {} (cần {OPS_SCHEMA})", file.schema));
    }
    for key in file.env.keys() {
        if !ENV_KEYS.contains(&key.as_str()) {
            issues.push(format!("biến môi trường lạ trong env: {key}"));
        }
    }
    for input in &file.inputs {
        if !is_sha256(&input.sha256) {
            issues.push(format!(
                "đầu vào {}: băm không phải SHA-256 hex",
                input.path
            ));
        }
    }

    let mut call_ids = Vec::new();
    for (index, op) in file.ops.iter().enumerate() {
        let expected = u64::try_from(index + 1).unwrap_or(u64::MAX);
        if op.id() != expected {
            issues.push(format!(
                "op thứ {} có id {} (cần {expected})",
                index + 1,
                op.id()
            ));
        }
        if let Op::Call {
            id, result, raises, ..
        } = op
        {
            if raises.is_some() && result.is_some() {
                issues.push(format!("op {id} vừa ném lỗi vừa có kết quả"));
            }
            call_ids.push(*id);
        }
        let mut refs = Vec::new();
        for value in op.inputs() {
            collect_refs(value, &mut refs);
        }
        for target in refs {
            if target == 0 || target >= op.id() {
                issues.push(format!("op {} tham chiếu $ref {target} chưa có", op.id()));
            }
        }
    }
    for output in &file.outputs {
        if !is_sha256(&output.sha256) {
            issues.push(format!(
                "đầu ra {}: băm không phải SHA-256 hex",
                output.path
            ));
        }
        if !call_ids.contains(&output.op) {
            issues.push(format!(
                "đầu ra {} trỏ tới op {} không phải call",
                output.path, output.op
            ));
        }
    }
    issues
}

fn is_sha256(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Gom mọi `{"$ref": n}` trong một giá trị JSON (đệ quy).
fn collect_refs(value: &Value, out: &mut Vec<u64>) {
    match value {
        Value::Object(map) => {
            if let Some(n) = map.get("$ref").and_then(Value::as_u64) {
                out.push(n);
            }
            for child in map.values() {
                collect_refs(child, out);
            }
        }
        Value::Array(items) => {
            for child in items {
                collect_refs(child, out);
            }
        }
        _ => {}
    }
}
