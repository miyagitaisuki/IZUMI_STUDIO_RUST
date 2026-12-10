//! Phát lại `visuals.ops.json` (schema `izumi.vislib.ops/1`): port của `recorder.py` (`_Codec`, `_apply`,
//! `_replay_op`, `replay`) (Chặng 4 · mục 4.4 PR 2).
//!
//! Bất biến:
//! - Thư viện không đọc đĩa và không đọc biến môi trường: caller truyền văn bản kịch bản, `splits`, hàm nạp
//!   `AudioManifest`, danh sách trang phục/accent và [`AssetFs`]. Đầu ra là [`OutFile`] trong bộ nhớ.
//! - Kiểm kết quả so bằng giá trị ([`PyValue::py_eq`]), không so danh tính đối tượng như Python. Đầu ra file
//!   (sha256) là cổng chính; xem báo cáo PR 2.
//! - Mọi đối tượng Python được phát lại (`Lesson`, `AudioManifest`, `TimeAnchor`, `TimePoint`, `Utterance`) nằm
//!   trong một arena theo `opid`; dict/list kết quả nằm cùng arena dưới dạng [`PyValue`].

use std::collections::BTreeMap;
use std::path::PathBuf;

use sha2::{Digest, Sha256};

use crate::assets_fs::AssetFs;
use crate::boards;
use crate::builder::{
    AccentAt, AnchorArg, ConvArgs, CueRef, CustomSceneArgs, KeyRef, Lesson, OutFile, SaveOpts,
    SceneSpan, TriggerArg, VnArgs,
};
use crate::error::VislibError;
use crate::presets::{self, PresetsState, DEFAULT_INTRO_BG, DEFAULT_OUTRO_BG};
use crate::py::{py_float, PyDict, PyValue};
use crate::timelock::manifest::UtteranceRef;
use crate::timelock::{AudioManifest, ManifestOptions, TimeAnchor};
use crate::timepoint::TimePoint;

/// Schema của file ops (`recorder.SCHEMA`).
pub const SCHEMA: &str = "izumi.vislib.ops/1";

type RR<T> = Result<T, VislibError>;

/// Đầu vào của một lần phát lại. Caller (CLI hoặc test) chuẩn bị sẵn mọi thứ đọc từ đĩa.
pub struct ReplayInput<'a> {
    /// Thư mục làm việc của bài (`<work>/<tên>`); chuỗi `$lesson_path` được neo tại đây.
    pub lesson_dir: PathBuf,
    /// Nội dung `<tên>.script.vi.txt` (chuỗi rỗng nếu không có).
    pub script_text: String,
    /// `splits.json` (rỗng nếu không có).
    pub splits: Vec<i64>,
    /// Trang phục hợp lệ (`OUTFITS`), đọc từ `izumi-vn/`.
    pub outfits: Vec<String>,
    /// `ACCENTS` (tên `lottie/*.json`), đọc từ `lottie/`.
    pub accents: Vec<String>,
    /// Thư mục `public` của intro.
    pub public_dir: PathBuf,
    /// Truy cập đĩa (fake trong test).
    pub fs: &'a dyn AssetFs,
    /// Nạp `AudioManifest` từ dòng kịch bản và bảng `by_old` đã phân tích (như `Lesson.audio`).
    pub load_audio: &'a LoadAudio,
}

/// Kiểu hàm nạp audio (`ReplayInput::load_audio`).
pub type LoadAudio =
    dyn Fn(&[crate::builder::ScriptLine], &BTreeMap<i64, Vec<i64>>) -> RR<AudioManifest>;

/// Hàm nạp `AudioManifest` theo thư mục bài (`AudioManifest.from_lesson_dir`, như `Lesson.audio`).
///
/// Đọc `<name>.words.json` và các nguồn khác trong `dir` qua [`AudioManifest::from_lesson_dir`].
pub fn audio_from_lesson_dir(
    dir: PathBuf,
    name: String,
) -> impl Fn(&[crate::builder::ScriptLine], &BTreeMap<i64, Vec<i64>>) -> RR<AudioManifest> {
    move |lines, by_old| {
        let line_dicts: Vec<PyValue> = lines
            .iter()
            .map(|l| {
                let mut d = PyDict::new();
                d.insert("who", PyValue::Str(l.who.clone())); // CLONE_REASON: dict dựng cho nạp words.
                d.insert("role", PyValue::Str(l.role.clone())); // CLONE_REASON: như trên.
                d.insert("text", PyValue::Str(l.text.clone())); // CLONE_REASON: như trên.
                d.insert("vi", PyValue::Str(l.vi.clone())); // CLONE_REASON: như trên.
                PyValue::Dict(d)
            })
            .collect();
        let pairs: Vec<(i64, Vec<i64>)> = by_old.iter().map(|(k, v)| (*k, v.clone())).collect(); // CLONE_REASON: API nhận lát cắt.
        AudioManifest::from_lesson_dir(&dir, &name, Some(&line_dicts), &pairs)
    }
}

/// Một kiểm tra đầu ra: sha256 kỳ vọng và thực tế (`None` nếu không có op nào ghi file đó).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputCheck {
    /// Tên file trong thư mục bài.
    pub path: String,
    /// sha256 trong ops (sau khi chuẩn hóa CRLF → LF).
    pub expected: String,
    /// sha256 thực tế.
    pub actual: Option<String>,
    /// Khớp hay không.
    pub ok: bool,
}

/// Báo cáo phát lại (khớp trường của `recorder.replay`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplayReport {
    /// Tên bài.
    pub lesson: String,
    /// Số op đã phát lại khớp.
    pub ops: usize,
    /// Thông điệp op đầu tiên lệch (nếu có).
    pub mismatch: Option<String>,
    /// Kiểm tra từng file đầu ra.
    pub outputs: Vec<OutputCheck>,
    /// Các file đã ghi, theo thứ tự (lần ghi sau cùng thắng khi cùng tên).
    pub files: Vec<OutFile>,
    /// `true` khi không lệch và mọi file đầu ra khớp.
    pub ok: bool,
}

/// Đối tượng trong arena (theo `opid`).
enum Obj<'a> {
    Val(PyValue),
    Lesson(Box<Lesson<'a>>),
    Audio(Box<AudioManifest>),
    Anchor(Box<TimeAnchor>),
    Point(Box<TimePoint>),
    /// Chỉ cần tên kiểu để so `$opaque` (kết quả `AudioManifest.utterance`).
    Utterance,
}

impl Obj<'_> {
    fn type_name(&self) -> &'static str {
        match self {
            Obj::Val(v) => v.type_name(),
            Obj::Lesson(_) => "Lesson",
            Obj::Audio(_) => "AudioManifest",
            Obj::Anchor(_) => "TimeAnchor",
            Obj::Point(_) => "TimePoint",
            Obj::Utterance => "Utterance",
        }
    }
}

/// Kết quả của một op: giá trị thường hoặc đối tượng (`$opaque`).
enum Ret<'a> {
    Val(PyValue),
    Obj(Obj<'a>),
}

/// Đối số đã tách: `pos` là đối số vị trí (sau `self`), `kw` là đối số từ khóa, `names` là thứ tự tham số.
struct Call<'p> {
    pos: &'p [PyValue],
    kw: &'p PyDict,
    names: &'static [&'static str],
}

impl Call<'_> {
    fn get(&self, name: &str) -> Option<&PyValue> {
        let idx = self.names.iter().position(|n| *n == name)?;
        if idx < self.pos.len() {
            self.pos.get(idx)
        } else {
            self.kw.get(name)
        }
    }

    fn check_all_known(&self, extra: &[&str]) -> RR<()> {
        if self.pos.len() > self.names.len() {
            return Err(unsupported("quá nhiều đối số vị trí"));
        }
        for key in self.kw.keys() {
            if !self.names.contains(&key) && !extra.contains(&key) {
                return Err(unsupported(&format!("tham số từ khóa lạ: {key}")));
            }
        }
        Ok(())
    }
}

fn unsupported(what: &str) -> VislibError {
    VislibError::Unsupported {
        what: what.to_owned(),
    }
}

/// Tên ngoại lệ Python tương ứng với lỗi Rust (để so với `raises` trong ops).
fn py_exc_name(err: &VislibError) -> &str {
    match err {
        VislibError::PyValueError(_) => "ValueError",
        VislibError::PyKeyError(_) => "KeyError",
        VislibError::PyTypeError { py_type, .. } => py_type,
        VislibError::Io { source, .. } if source.kind() == std::io::ErrorKind::NotFound => {
            "FileNotFoundError"
        }
        VislibError::Io { .. } => "OSError",
        _ => "Unsupported",
    }
}

/// Lấy id của `{"$ref": n}` nếu có.
fn clip(text: &str) -> String {
    text.chars().take(20_000).collect()
}

fn ref_id(raw: &PyValue) -> Option<i64> {
    match raw {
        PyValue::Dict(d) if d.len() == 1 => match d.get("$ref") {
            Some(PyValue::Int(n)) => Some(*n),
            _ => None,
        },
        _ => None,
    }
}

/// `{"$opaque": T}` → `T`.
fn opaque_name(raw: &PyValue) -> Option<&str> {
    match raw {
        PyValue::Dict(d) if d.len() == 1 => match d.get("$opaque") {
            Some(PyValue::Str(s)) => Some(s.as_str()),
            _ => None,
        },
        _ => None,
    }
}

fn is_none_raw(raw: &PyValue) -> bool {
    matches!(raw, PyValue::None)
}

/// Mã hoá/giải mã và arena phát lại.
struct Ctx<'a> {
    root: PathBuf,
    arena: BTreeMap<i64, Obj<'a>>,
    presets: PresetsState,
    outfits: Vec<String>,
    accents: Vec<String>,
    public_dir: PathBuf,
    fs: &'a dyn AssetFs,
    emit_short: bool,
    files: Vec<OutFile>,
    /// `false` khi phát lại ops không có `result` (đường biên dịch `visuals.toml`): bỏ so kết quả.
    verify: bool,
}

impl<'a> Ctx<'a> {
    fn val(&self, raw: &PyValue) -> RR<PyValue> {
        match raw {
            PyValue::List(items) => items
                .iter()
                .map(|x| self.val(x))
                .collect::<RR<Vec<_>>>()
                .map(PyValue::List),
            PyValue::Dict(d) if d.len() == 1 => {
                let (key, body) = d.iter().next().ok_or_else(|| unsupported("dict rỗng"))?;
                match key {
                    "$ref" => {
                        let id = body
                            .as_int_strict()
                            .ok_or_else(|| unsupported("$ref không phải số"))?;
                        match self.arena.get(&id) {
                            Some(Obj::Val(v)) => Ok(v.clone()), // CLONE_REASON: giá trị arena được dùng làm đối số.
                            Some(Obj::Point(p)) => Ok(PyValue::TimePoint(p.clone())), // CLONE_REASON: builder (chalk) nhận TimePoint sở hữu.
                            Some(other) => Err(unsupported(&format!(
                                "đối tượng {} dùng như giá trị",
                                other.type_name()
                            ))),
                            None => Err(unsupported(&format!("$ref {id} chưa có"))),
                        }
                    }
                    "$tuple" => {
                        let items = match body {
                            PyValue::List(items) => items,
                            _ => return Err(unsupported("$tuple không phải list")),
                        };
                        items
                            .iter()
                            .map(|x| self.val(x))
                            .collect::<RR<Vec<_>>>()
                            .map(PyValue::Tuple)
                    }
                    "$lit" => {
                        let fields = body
                            .as_dict()
                            .ok_or_else(|| unsupported("$lit không phải dict"))?;
                        let mut out = PyDict::new();
                        for (k, x) in fields.iter() {
                            out.insert(k, self.val(x)?);
                        }
                        Ok(PyValue::Dict(out))
                    }
                    "$lesson_path" => {
                        let rel = body
                            .as_str()
                            .ok_or_else(|| unsupported("$lesson_path không phải chuỗi"))?;
                        Ok(PyValue::Str(
                            self.root.join(rel).to_string_lossy().into_owned(),
                        ))
                    }
                    "$opaque" | "$unsupported" | "$dict" | "$lesson_file" => {
                        Err(unsupported(&format!("{key} không dùng như giá trị ở đây")))
                    }
                    _ => self.plain_dict(d),
                }
            }
            PyValue::Dict(d) => self.plain_dict(d),
            other => Ok(other.clone()), // CLONE_REASON: số, chuỗi, bool, null là giá trị.
        }
    }

    fn plain_dict(&self, d: &PyDict) -> RR<PyValue> {
        let mut out = PyDict::new();
        for (k, x) in d.iter() {
            out.insert(k, self.val(x)?);
        }
        Ok(PyValue::Dict(out))
    }

    /// Cặp `(khóa, giá trị)` của `$dict` (khóa không phải chuỗi) hoặc dict chuỗi thường.
    fn pairs(&self, raw: &PyValue) -> RR<Vec<(PyValue, PyValue)>> {
        match raw {
            PyValue::Dict(d) if d.len() == 1 && d.contains_key("$dict") => {
                let body = d.get("$dict").ok_or_else(|| unsupported("$dict"))?;
                let items = match body {
                    PyValue::List(items) => items,
                    _ => return Err(unsupported("$dict không phải list")),
                };
                let mut out = Vec::with_capacity(items.len());
                for pair in items {
                    let p = crate::py::unpack_exact(pair, 2)?;
                    out.push((self.val(&p[0])?, self.val(&p[1])?));
                }
                Ok(out)
            }
            PyValue::Dict(d) => {
                let mut out = Vec::with_capacity(d.len());
                for (k, x) in d.iter() {
                    out.push((PyValue::Str(k.to_owned()), self.val(x)?)); // CLONE_REASON: khóa chuỗi làm PyValue.
                }
                Ok(out)
            }
            _ => Err(unsupported("không phải dict")),
        }
    }

    fn opt_val(&self, raw: Option<&PyValue>) -> RR<Option<PyValue>> {
        match raw {
            None => Ok(None),
            Some(r) => self.val(r).map(Some),
        }
    }

    fn opt_str(&self, raw: Option<&PyValue>) -> RR<Option<String>> {
        match raw {
            None => Ok(None),
            Some(r) if is_none_raw(r) => Ok(None),
            Some(r) => match self.val(r)? {
                PyValue::Str(s) => Ok(Some(s)),
                other => Err(VislibError::PyTypeError {
                    py_type: "TypeError",
                    context: format!("cần chuỗi, nhận {}", other.type_name()),
                }),
            },
        }
    }

    fn str_or(&self, raw: Option<&PyValue>, default: &str) -> RR<String> {
        Ok(self.opt_str(raw)?.unwrap_or_else(|| default.to_owned())) // CLONE_REASON: mặc định là hằng.
    }

    fn bool_or(&self, raw: Option<&PyValue>, default: bool) -> RR<bool> {
        match raw {
            None => Ok(default),
            Some(r) => Ok(self.val(r)?.truthy()),
        }
    }

    fn cue_ref(&self, raw: Option<&PyValue>) -> RR<Option<CueRef>> {
        match raw {
            None => Ok(None),
            Some(r) if is_none_raw(r) => Ok(None),
            Some(PyValue::Int(c)) => Ok(Some(CueRef::Orig(*c))),
            Some(PyValue::Str(s)) => Ok(Some(CueRef::Uid(s.clone()))), // CLONE_REASON: CueRef sở hữu mã câu.
            Some(_) => Err(VislibError::PyTypeError {
                py_type: "TypeError",
                context: "cue phải là số hoặc mã câu".to_owned(),
            }),
        }
    }

    fn utt_ref(raw: &PyValue) -> RR<UtteranceRef> {
        match raw {
            PyValue::Int(c) => Ok(UtteranceRef::Cue(*c)),
            PyValue::Str(s) => Ok(UtteranceRef::Id(s.clone())), // CLONE_REASON: UtteranceRef sở hữu chuỗi.
            _ => Err(VislibError::PyTypeError {
                py_type: "TypeError",
                context: "mốc phải là cue hoặc mã câu".to_owned(),
            }),
        }
    }

    fn key_ref(k: &PyValue) -> RR<KeyRef> {
        match k {
            PyValue::Int(c) => Ok(KeyRef::Orig(*c)),
            PyValue::Str(s) => Ok(KeyRef::Uid(s.clone())), // CLONE_REASON: KeyRef sở hữu mã câu.
            _ => Err(unsupported("khóa không phải cue hoặc mã câu (D7)")),
        }
    }

    fn keyed(&self, raw: &PyValue) -> RR<Vec<(KeyRef, PyValue)>> {
        self.pairs(raw)?
            .into_iter()
            .map(|(k, v)| Ok((Self::key_ref(&k)?, v)))
            .collect()
    }

    fn obj(&self, raw: &PyValue) -> RR<Option<&Obj<'a>>> {
        match ref_id(raw) {
            None => Ok(None),
            Some(id) => self
                .arena
                .get(&id)
                .map(Some)
                .ok_or_else(|| unsupported(&format!("$ref {id} chưa có"))),
        }
    }

    fn lesson(&self, raw: &PyValue) -> RR<&Lesson<'a>> {
        match self.obj(raw)? {
            Some(Obj::Lesson(l)) => Ok(l),
            _ => Err(unsupported("self không phải Lesson")),
        }
    }

    fn audio(&self, raw: &PyValue) -> RR<&AudioManifest> {
        match self.obj(raw)? {
            Some(Obj::Audio(a)) => Ok(a),
            _ => Err(unsupported("self không phải AudioManifest")),
        }
    }

    fn point_of(&self, raw: &PyValue) -> RR<Option<TimePoint>> {
        Ok(match self.obj(raw)? {
            Some(Obj::Point(p)) => Some((**p).clone()), // CLONE_REASON: builder nhận TimePoint sở hữu.
            _ => None,
        })
    }

    fn anchor_arg(&self, raw: Option<&PyValue>) -> RR<Option<AnchorArg>> {
        let Some(r) = raw else { return Ok(None) };
        if is_none_raw(r) {
            return Ok(None);
        }
        match self.obj(r)? {
            Some(Obj::Anchor(a)) => Ok(Some(AnchorArg::Resolved((**a).clone()))), // CLONE_REASON: như trên.
            _ => Err(unsupported("anchor chỉ hỗ trợ TimeAnchor đã giải")),
        }
    }

    fn trigger_arg(&self, raw: Option<&PyValue>) -> RR<Option<TriggerArg>> {
        let Some(r) = raw else { return Ok(None) };
        if is_none_raw(r) {
            return Ok(None);
        }
        if let Some(p) = self.point_of(r)? {
            return Ok(Some(TriggerArg::Point(p)));
        }
        Ok(Some(TriggerArg::Ref(Self::utt_ref(r)?)))
    }

    fn accent_at(&self, raw: Option<&PyValue>) -> RR<Option<AccentAt>> {
        let Some(r) = raw else { return Ok(None) };
        if is_none_raw(r) {
            return Ok(None);
        }
        if let Some(p) = self.point_of(r)? {
            return Ok(Some(AccentAt::Point(p)));
        }
        match r {
            PyValue::Str(s) => Ok(Some(AccentAt::Uid(s.clone()))), // CLONE_REASON: AccentAt sở hữu mã câu.
            other => Ok(Some(AccentAt::Raw(self.val(other)?))),
        }
    }

    fn float_opt(&self, raw: Option<&PyValue>) -> RR<Option<f64>> {
        match raw {
            None => Ok(None),
            Some(r) if is_none_raw(r) => Ok(None),
            Some(r) => py_float(&self.val(r)?).map(Some),
        }
    }

    fn scene_span(&self, raw: &PyValue) -> RR<SceneSpan> {
        match raw {
            PyValue::Dict(d) if d.len() == 1 && d.contains_key("$tuple") => {
                let items = match d.get("$tuple") {
                    Some(PyValue::List(items)) => items,
                    _ => return Err(unsupported("$tuple span")),
                };
                if items.len() != 2 {
                    return Err(VislibError::PyValueError(
                        "custom_scene() tuple span must be (start_cue_or_utt, end_cue_or_utt)"
                            .to_owned(),
                    ));
                }
                Ok(SceneSpan::Pair(
                    self.cue_ref(Some(&items[0]))?
                        .ok_or_else(|| unsupported("span rỗng"))?,
                    self.cue_ref(Some(&items[1]))?
                        .ok_or_else(|| unsupported("span rỗng"))?,
                ))
            }
            _ => match self.obj(raw)? {
                Some(Obj::Anchor(a)) => Ok(SceneSpan::Anchor((**a).clone())), // CLONE_REASON: như trên.
                Some(_) => Err(unsupported("span: TimePoint chưa port (xem báo cáo PR 2)")),
                None => match raw {
                    PyValue::Int(_) | PyValue::Str(_) => Ok(SceneSpan::Single(
                        self.cue_ref(Some(raw))?
                            .ok_or_else(|| unsupported("span rỗng"))?,
                    )),
                    _ => Err(unsupported("span: kiểu không hỗ trợ")),
                },
            },
        }
    }

    /// Áp các thao tác `replace` (kiểu JSON Pointer) lên giá trị đích tại chỗ (`recorder._apply`).
    fn apply_patch(&self, target: &mut PyValue, patch: &[PyValue]) -> RR<()> {
        for item in patch {
            let d = item
                .as_dict()
                .ok_or_else(|| unsupported("patch item không phải dict"))?;
            let path = d
                .get("path")
                .and_then(PyValue::as_str)
                .ok_or_else(|| unsupported("patch thiếu path"))?;
            let value = self.val(
                d.get("value")
                    .ok_or_else(|| unsupported("patch thiếu value"))?,
            )?;
            if path.is_empty() {
                *target = value;
                continue;
            }
            let parts: Vec<String> = path.split('/').skip(1).map(unescape_pointer).collect();
            set_path(target, &parts, value)?;
        }
        Ok(())
    }
}

fn unescape_pointer(part: &str) -> String {
    part.replace("~1", "/").replace("~0", "~")
}

fn set_path(target: &mut PyValue, parts: &[String], value: PyValue) -> RR<()> {
    let Some((last, head)) = parts.split_last() else {
        *target = value;
        return Ok(());
    };
    let mut cur = target;
    for part in head {
        cur = match cur {
            PyValue::List(items) => {
                let idx = part
                    .parse::<usize>()
                    .map_err(|_| unsupported("chỉ số patch"))?;
                items
                    .get_mut(idx)
                    .ok_or_else(|| unsupported("chỉ số patch ngoài mảng"))?
            }
            PyValue::Dict(d) => d
                .get_mut(part)
                .ok_or_else(|| unsupported("khóa patch không có"))?,
            _ => return Err(unsupported("patch đi qua giá trị không phải container")),
        };
    }
    match cur {
        PyValue::List(items) => {
            let idx = last
                .parse::<usize>()
                .map_err(|_| unsupported("chỉ số patch"))?;
            *items
                .get_mut(idx)
                .ok_or_else(|| unsupported("chỉ số patch ngoài mảng"))? = value;
        }
        PyValue::Dict(d) => d.insert(last.clone(), value), // CLONE_REASON: khóa patch thuộc dict.
        _ => return Err(unsupported("patch ghi vào giá trị không phải container")),
    }
    Ok(())
}

fn sha256_text(text: &str) -> String {
    let mut h = Sha256::new();
    h.update(text.as_bytes());
    format!("{:x}", h.finalize())
}

/// Phát lại `doc` (đã parse bằng [`PyValue::from_json_str`]). Lỗi chung trả `Err`; lệch op được ghi vào
/// [`ReplayReport::mismatch`] như `ReplayMismatch` của Python.
///
/// # Errors
///
/// Schema sai, JSON ops thiếu trường, hoặc `load_audio`/`Lesson::new` lỗi trước khi phát op đầu tiên.
pub fn replay<'a>(doc: &PyValue, input: &ReplayInput<'a>) -> RR<ReplayReport> {
    replay_ops(doc, input, true)
}

/// Biên dịch ops không có `result` (ops do `visuals.toml` sinh ra): chạy như [`replay`] nhưng không so
/// kết quả với bản ghi. Chỉ dùng cho đường đầu vào viết tay; ops ghi từ Python luôn đi qua [`replay`].
///
/// # Errors
///
/// Như [`replay`].
pub fn compile_ops<'a>(doc: &PyValue, input: &ReplayInput<'a>) -> RR<ReplayReport> {
    replay_ops(doc, input, false)
}

fn replay_ops<'a>(doc: &PyValue, input: &ReplayInput<'a>, verify: bool) -> RR<ReplayReport> {
    let d = doc
        .as_dict()
        .ok_or_else(|| unsupported("ops không phải dict"))?;
    let schema = d.get("schema").and_then(PyValue::as_str).unwrap_or("");
    if schema != SCHEMA {
        return Err(VislibError::PyValueError(format!(
            "schema không khớp: {schema:?}"
        )));
    }
    let lesson_info = d
        .get("lesson")
        .and_then(PyValue::as_dict)
        .ok_or_else(|| unsupported("thiếu lesson"))?;
    let name = lesson_info
        .get("name")
        .and_then(PyValue::as_str)
        .ok_or_else(|| unsupported("thiếu lesson.name"))?
        .to_owned(); // CLONE_REASON: báo cáo sở hữu tên bài.
    let env = d.get("env").and_then(PyValue::as_dict);
    let emit_short_env = env
        .and_then(|e| e.get("OPENCUT_SHORT"))
        .and_then(PyValue::as_str)
        == Some("1");
    let ops = match d.get("ops") {
        Some(PyValue::List(items)) => items,
        _ => return Err(unsupported("thiếu ops")),
    };

    let mut ctx = Ctx {
        root: input.lesson_dir.clone(), // CLONE_REASON: neo `$lesson_path`.
        arena: BTreeMap::new(),
        presets: PresetsState::default(),
        outfits: input.outfits.clone(), // CLONE_REASON: Lesson giữ bản riêng.
        accents: input.accents.clone(), // CLONE_REASON: như trên.
        public_dir: input.public_dir.clone(), // CLONE_REASON: như trên.
        fs: input.fs,
        emit_short: emit_short_env,
        files: Vec::new(),
        verify,
    };
    let mut report = ReplayReport {
        lesson: name.clone(), // CLONE_REASON: báo cáo giữ tên.
        ops: 0,
        mismatch: None,
        outputs: Vec::new(),
        files: Vec::new(),
        ok: false,
    };

    for op in ops {
        match replay_op(&mut ctx, input, op, &name) {
            Ok(()) => report.ops += 1,
            Err(msg) => {
                report.mismatch = Some(msg);
                break;
            }
        }
    }
    report.files = last_wins(&ctx.files);
    if report.mismatch.is_none() {
        for out in array_items(d.get("outputs"))? {
            let od = out.as_dict().ok_or_else(|| unsupported("outputs item"))?;
            let path = od
                .get("path")
                .and_then(PyValue::as_str)
                .ok_or_else(|| unsupported("outputs.path"))?;
            let expected = od
                .get("sha256")
                .and_then(PyValue::as_str)
                .ok_or_else(|| unsupported("outputs.sha256"))?;
            let actual = report
                .files
                .iter()
                .find(|f| f.name == path)
                .map(|f| sha256_text(&f.text));
            let ok = actual.as_deref() == Some(expected);
            report.outputs.push(OutputCheck {
                path: path.to_owned(),         // CLONE_REASON: báo cáo sở hữu tên.
                expected: expected.to_owned(), // CLONE_REASON: như trên.
                actual,
                ok,
            });
        }
        report.ok = report.outputs.iter().all(|o| o.ok);
    }
    Ok(report)
}

fn array_items(value: Option<&PyValue>) -> RR<Vec<PyValue>> {
    match value {
        Some(PyValue::List(items)) => Ok(items.clone()), // CLONE_REASON: mục ops được duyệt một lần.
        _ => Err(unsupported("thiếu danh sách")),
    }
}

/// Giữ lần ghi sau cùng cho mỗi tên file, theo thứ tự xuất hiện cuối.
fn last_wins(files: &[OutFile]) -> Vec<OutFile> {
    let mut out: Vec<OutFile> = Vec::new();
    for f in files.iter().rev() {
        if !out.iter().any(|g| g.name == f.name) {
            out.push(f.clone()); // CLONE_REASON: báo cáo sở hữu bản cuối.
        }
    }
    out.reverse();
    out
}

fn replay_op<'a>(
    ctx: &mut Ctx<'a>,
    input: &ReplayInput<'a>,
    op: &PyValue,
    lesson_name: &str,
) -> Result<(), String> {
    let od = op.as_dict().ok_or("op không phải dict")?;
    let opid = od
        .get("id")
        .and_then(PyValue::as_int_strict)
        .ok_or("op thiếu id")?;
    let kind = od
        .get("kind")
        .and_then(PyValue::as_str)
        .ok_or("op thiếu kind")?
        .to_owned(); // CLONE_REASON: giữ qua mượn.
    if kind == "patch" {
        let target = od
            .get("target")
            .and_then(ref_id)
            .ok_or("patch thiếu target")?;
        let patch = match od.get("patch") {
            Some(PyValue::List(items)) => items.clone(), // CLONE_REASON: áp patch trên arena đang mượn.
            _ => return Err(format!("op {opid}: patch không phải list")),
        };
        let mut value = match ctx.arena.remove(&target) {
            Some(Obj::Val(v)) => v,
            Some(other) => {
                let name = other.type_name();
                ctx.arena.insert(target, other);
                return Err(format!("op {opid}: patch vào {name} chưa hỗ trợ"));
            }
            None => return Err(format!("op {opid}: target chưa có")),
        };
        let res = ctx.apply_patch(&mut value, &patch);
        ctx.arena.insert(target, Obj::Val(value));
        return res.map_err(|e| format!("op {opid}: {e}"));
    }
    if kind == "global_patch" {
        let name = od
            .get("name")
            .and_then(PyValue::as_str)
            .ok_or("global_patch thiếu name")?
            .to_owned();
        let patch = match od.get("patch") {
            Some(PyValue::List(items)) => items.clone(), // CLONE_REASON: như trên.
            _ => return Err(format!("op {opid}: patch không phải list")),
        };
        let mut value = match name.as_str() {
            "CAST" => PyValue::Dict(std::mem::take(&mut ctx.presets.cast)),
            "WHO" => PyValue::Dict(std::mem::take(&mut ctx.presets.who)),
            "OUTFIT_DEFAULT_BG" => {
                PyValue::Dict(std::mem::take(&mut ctx.presets.outfit_default_bg))
            }
            other => return Err(format!("op {opid}: global {other} chưa hỗ trợ")),
        };
        let res = ctx.apply_patch(&mut value, &patch);
        if let PyValue::Dict(d) = value {
            match name.as_str() {
                "CAST" => ctx.presets.cast = d,
                "WHO" => ctx.presets.who = d,
                _ => ctx.presets.outfit_default_bg = d,
            }
        }
        // Lesson đã dựng giữ bản sao presets: đồng bộ để lần tra sau đó thấy giá trị mới.
        for obj in ctx.arena.values_mut() {
            if let Obj::Lesson(l) = obj {
                l.presets = ctx.presets.clone(); // CLONE_REASON: Python dùng chung một dict toàn cục.
            }
        }
        return res.map_err(|e| format!("op {opid}: {e}"));
    }

    let fn_name = od
        .get("fn")
        .and_then(PyValue::as_str)
        .ok_or("op thiếu fn")?
        .to_owned();
    let args = match od.get("args") {
        Some(PyValue::List(items)) => items.clone(), // CLONE_REASON: args của op được mượn lâu hơn ctx.
        _ => Vec::new(),
    };
    let kwargs = match od.get("kwargs") {
        Some(PyValue::Dict(d)) => d.clone(), // CLONE_REASON: như trên.
        _ => PyDict::new(),
    };
    let raises = od
        .get("raises")
        .and_then(PyValue::as_str)
        .map(str::to_owned); // CLONE_REASON: giữ tên lỗi.
    let expected = od.get("result").cloned(); // CLONE_REASON: so với kết quả ghi.

    let outcome = if kind == "ctor" {
        build_lesson(ctx, input, &kwargs, lesson_name).map(Ret::Obj)
    } else {
        dispatch(ctx, &fn_name, &args, &kwargs)
    };

    match (outcome, raises) {
        (Err(err), Some(want)) => {
            if py_exc_name(&err) == want {
                Ok(())
            } else {
                Err(format!(
                    "op {opid} ({fn_name}) lỗi {}: {err}",
                    py_exc_name(&err)
                ))
            }
        }
        (Err(err), None) => Err(format!(
            "op {opid} ({fn_name}) lỗi {}: {err}",
            py_exc_name(&err)
        )),
        (Ok(_), Some(_)) => Err(format!("op {opid} ({fn_name}) phải lỗi nhưng không lỗi")),
        (Ok(ret), None) => {
            let expected = expected.unwrap_or(PyValue::None);
            let same = !ctx.verify
                || match (opaque_name(&expected), &ret) {
                    (Some(name), Ret::Obj(o)) => o.type_name() == name,
                    (Some(_), Ret::Val(_)) => false,
                    (None, _) => match (ctx.val(&expected), &ret) {
                        (Ok(want), Ret::Val(v)) => want.py_eq(v),
                        _ => false,
                    },
                };
            if !same {
                let want = match ctx.val(&expected) {
                    Ok(v) => format!("{v:?}"),
                    Err(e) => format!("<không giải được: {e}>"),
                };
                let got = match &ret {
                    Ret::Val(v) => format!("{v:?}"),
                    Ret::Obj(o) => format!("<{}>", o.type_name()),
                };
                return Err(format!(
                    "op {opid} ({fn_name}): kết quả khác bản ghi
  ghi: {}
  phát: {}",
                    clip(&want),
                    clip(&got)
                ));
            }
            match ret {
                Ret::Val(v) => {
                    if matches!(v, PyValue::Dict(_) | PyValue::List(_)) {
                        ctx.arena.insert(opid, Obj::Val(v));
                    }
                }
                Ret::Obj(o) => {
                    ctx.arena.insert(opid, o);
                }
            }
            Ok(())
        }
    }
}

fn build_lesson<'a>(
    ctx: &mut Ctx<'a>,
    input: &ReplayInput<'a>,
    kwargs: &PyDict,
    lesson_name: &str,
) -> RR<Obj<'a>> {
    // Đường dẫn file (`$lesson_file`) bỏ qua: đầu vào đã do caller chuẩn bị.
    let outfit = match kwargs.get("outfit") {
        Some(PyValue::Str(s)) => s.clone(), // CLONE_REASON: Lesson sở hữu trang phục.
        None => "izumi_teacher".to_owned(),
        Some(_) => return Err(unsupported("outfit không phải chuỗi")),
    };
    let splits = input.splits.clone(); // CLONE_REASON: Lesson::new nhận lát cắt, giữ bản riêng ở đây.
                                       // Python đọc kịch bản ở chế độ văn bản (CRLF -> LF); làm y hệt để byte khớp.
    let script = input.script_text.replace("\r\n", "\n");
    let mut lesson = Lesson::new(
        lesson_name,
        &script,
        &splits,
        &outfit,
        ctx.outfits.clone(),    // CLONE_REASON: Lesson sở hữu danh sách.
        ctx.presets.clone(),    // CLONE_REASON: như trên.
        ctx.public_dir.clone(), // CLONE_REASON: như trên.
        AudioManifest::new(Vec::new(), ManifestOptions::default()),
        ctx.fs,
    )?;
    lesson.audio = (input.load_audio)(&lesson.lines, &lesson.by_old)?;
    lesson = lesson
        .with_dir(ctx.root.clone()) // CLONE_REASON: thư mục bài.
        .with_check_env(input.public_dir.clone(), ctx.accents.clone()); // CLONE_REASON: như trên.
    Ok(Obj::Lesson(Box::new(lesson)))
}

fn dispatch<'a>(
    ctx: &mut Ctx<'a>,
    fn_name: &str,
    args: &[PyValue],
    kwargs: &PyDict,
) -> RR<Ret<'a>> {
    let (module, qual) = fn_name
        .split_once(':')
        .ok_or_else(|| unsupported(fn_name))?;
    let first_is_self = args.first().and_then(ref_id).is_some();
    match (module, qual) {
        ("scripts.vislib.boards", name) => {
            let pos = args.iter().map(|a| ctx.val(a)).collect::<RR<Vec<_>>>()?;
            let mut kw = PyDict::new();
            for (k, v) in kwargs.iter() {
                kw.insert(k, ctx.val(v)?);
            }
            boards::call(name, &pos, &kw).map(Ret::Val)
        }
        ("scripts.vislib.presets", "resolve_sprite") => {
            let outfit = str_arg(ctx, args, 0)?;
            let pose = str_arg(ctx, args, 1)?;
            presets::resolve_sprite(ctx.fs, &ctx.public_dir, &ctx.outfits, &outfit, &pose)
                .map(|s| Ret::Val(PyValue::Str(s)))
        }
        ("scripts.vislib.builder", "short") => call_short(ctx, args, kwargs),
        ("scripts.vislib.builder", "Lesson.audio") if first_is_self => {
            let lesson = ctx.lesson(&args[0])?;
            Ok(Ret::Obj(Obj::Audio(Box::new(lesson.audio.clone())))) // CLONE_REASON: arena giữ bản sao.
        }
        ("scripts.vislib.builder", m) if m.starts_with("Lesson.") && first_is_self => {
            call_lesson(ctx, &args[0], &m[7..], &args[1..], kwargs)
        }
        ("scripts.vislib.timelock", m) if m.starts_with("AudioManifest.") && first_is_self => {
            call_audio(ctx, &args[0], &m[14..], &args[1..], kwargs)
        }
        ("scripts.vislib.timelock", "TimePoint.relative_to") if first_is_self => {
            let point = match ctx.obj(&args[0])? {
                Some(Obj::Point(p)) => (**p).clone(), // CLONE_REASON: chỉ đọc.
                _ => return Err(unsupported("self không phải TimePoint")),
            };
            let x = py_float(
                &ctx.val(
                    args.get(1)
                        .ok_or_else(|| unsupported("relative_to thiếu đối số"))?,
                )?,
            )?;
            Ok(Ret::Val(PyValue::Float(point.relative_to(x))))
        }
        _ => Err(unsupported(fn_name)),
    }
}

fn str_arg(ctx: &Ctx<'_>, args: &[PyValue], idx: usize) -> RR<String> {
    let raw = args.get(idx).ok_or_else(|| unsupported("thiếu đối số"))?;
    match ctx.val(raw)? {
        PyValue::Str(s) => Ok(s),
        other => Err(VislibError::PyTypeError {
            py_type: "TypeError",
            context: format!("cần chuỗi, nhận {}", other.type_name()),
        }),
    }
}

fn call_audio<'a>(
    ctx: &Ctx<'a>,
    self_raw: &PyValue,
    method: &str,
    rest: &[PyValue],
    kwargs: &PyDict,
) -> RR<Ret<'a>> {
    if !kwargs.is_empty() {
        return Err(unsupported("AudioManifest: đối số từ khóa chưa hỗ trợ"));
    }
    let audio = ctx.audio(self_raw)?;
    match method {
        "at" => {
            let uid = Ctx::utt_ref(&rest[0])?;
            let offset = match rest.get(1) {
                Some(r) => py_float(&ctx.val(r)?)?,
                None => 0.0, // offset_s mặc định của AudioManifest.at
            };
            audio
                .at(&uid, offset)
                .map(|p| Ret::Obj(Obj::Point(Box::new(p))))
        }
        "span" => {
            let start = Ctx::utt_ref(&rest[0])?;
            let end = match rest.get(1) {
                None => None,
                Some(r) => Some(Ctx::utt_ref(r)?),
            };
            audio
                .span(&start, end.as_ref())
                .map(|a| Ret::Obj(Obj::Anchor(Box::new(a))))
        }
        "utterance" => {
            let uid = Ctx::utt_ref(&rest[0])?;
            audio.utterance(&uid).map(|_| Ret::Obj(Obj::Utterance))
        }
        other => Err(unsupported(&format!("AudioManifest.{other}"))),
    }
}

fn call_short<'a>(ctx: &mut Ctx<'a>, args: &[PyValue], kwargs: &PyDict) -> RR<Ret<'a>> {
    const NAMES: &[&str] = &[
        "start",
        "grammar",
        "examples",
        "bg",
        "sprite",
        "examples_title",
    ];
    let self_raw = args.first().ok_or_else(|| unsupported("short thiếu L"))?;
    let call = Call {
        pos: &args[1..],
        kw: kwargs,
        names: NAMES,
    };
    call.check_all_known(&[])?;
    let start_raw = call
        .get("start")
        .ok_or_else(|| unsupported("short thiếu start"))?;
    let start = match ctx.val(start_raw)? {
        PyValue::Tuple(items) if items.len() == 2 => (
            items[0]
                .as_int_strict()
                .ok_or_else(|| unsupported("start"))?,
            items[1]
                .as_int_strict()
                .ok_or_else(|| unsupported("start"))?,
        ),
        _ => return Err(unsupported("start phải là tuple hai số")),
    };
    let grammar = match ctx.val(
        call.get("grammar")
            .ok_or_else(|| unsupported("short thiếu grammar"))?,
    )? {
        PyValue::Dict(d) => d,
        _ => return Err(unsupported("grammar phải là dict")),
    };
    let examples = match ctx.val(
        call.get("examples")
            .ok_or_else(|| unsupported("short thiếu examples"))?,
    )? {
        PyValue::List(items) => items,
        _ => return Err(unsupported("examples phải là list")),
    };
    let bg = match call.get("bg") {
        Some(r) => ctx.val(r)?,
        None => PyValue::Str(
            presets::lookup(presets::BG, "OFFICE")
                .ok_or_else(|| unsupported("BG.OFFICE"))?
                .to_string(), // CLONE_REASON: giá trị mặc định của BG.OFFICE.
        ),
    };
    let sprite = match call.get("sprite") {
        Some(r) => str_arg_val(ctx, r)?,
        None => "explaining.png".to_owned(),
    };
    let title = match call.get("examples_title") {
        Some(r) if !is_none_raw(r) => Some(str_arg_val(ctx, r)?),
        _ => None,
    };
    let lesson = ctx.lesson(self_raw)?;
    let (cue, file) = lesson.short(start, &grammar, &examples, &bg, &sprite, title.as_deref())?;
    ctx.files.push(file);
    Ok(Ret::Val(PyValue::Int(cue)))
}

fn str_arg_val(ctx: &Ctx<'_>, raw: &PyValue) -> RR<String> {
    match ctx.val(raw)? {
        PyValue::Str(s) => Ok(s),
        other => Err(VislibError::PyTypeError {
            py_type: "TypeError",
            context: format!("cần chuỗi, nhận {}", other.type_name()),
        }),
    }
}

/// Gọi phương thức của `Lesson`; `rest` là đối số sau `self`.
fn call_lesson<'a>(
    ctx: &mut Ctx<'a>,
    self_raw: &PyValue,
    method: &str,
    rest: &[PyValue],
    kwargs: &PyDict,
) -> RR<Ret<'a>> {
    match method {
        "vn" => {
            const NAMES: &[&str] = &[
                "cue",
                "until",
                "bg",
                "sprite",
                "board",
                "danmaku",
                "ink",
                "camera",
                "bubbles",
                "choice",
                "accent",
                "accent_at",
                "accent_duration",
                "accent_pos",
                "overlay",
                "sfx",
                "hide_sprite",
            ];
            let c = Call {
                pos: rest,
                kw: kwargs,
                names: NAMES,
            };
            c.check_all_known(&["anchor", "trigger_line_cut", "trigger_red_circle"])?;
            let lesson = ctx.lesson(self_raw)?;
            let sprite = match c.get("sprite") {
                None => Some("explaining.png".to_owned()),
                Some(r) if is_none_raw(r) => None,
                Some(r) => Some(str_arg_val(ctx, r)?),
            };
            let args_vn = VnArgs {
                cue: ctx.cue_ref(c.get("cue"))?,
                until: ctx.cue_ref(c.get("until"))?,
                bg: ctx.opt_val(c.get("bg"))?,
                sprite,
                danmaku: match c.get("danmaku") {
                    None => Vec::new(),
                    Some(r) => ctx.keyed(r)?,
                },
                bubbles: match c.get("bubbles") {
                    None => Vec::new(),
                    Some(r) => ctx.keyed(r)?,
                },
                ink: ctx.opt_val(c.get("ink"))?,
                camera: ctx.opt_val(c.get("camera"))?,
                choice: ctx.opt_val(c.get("choice"))?,
                accent: ctx.opt_val(c.get("accent"))?,
                accent_at: ctx.accent_at(c.get("accent_at"))?,
                accent_duration: ctx.float_opt(c.get("accent_duration"))?,
                accent_pos: ctx.opt_val(c.get("accent_pos"))?,
                overlay: ctx.opt_val(c.get("overlay"))?,
                sfx: ctx.opt_val(c.get("sfx"))?,
                hide_sprite: ctx.bool_or(c.get("hide_sprite"), false)?,
                board: ctx.opt_val(c.get("board"))?,
                anchor: ctx.anchor_arg(kwargs.get("anchor"))?,
                trigger_line_cut: ctx.trigger_arg(kwargs.get("trigger_line_cut"))?,
                trigger_red_circle: ctx.trigger_arg(kwargs.get("trigger_red_circle"))?,
            };
            lesson.vn(&args_vn).map(Ret::Val)
        }
        "practice" => {
            const NAMES: &[&str] = &[
                "cue", "until", "question", "options", "answer", "explain", "delay", "title",
                "think",
            ];
            let c = Call {
                pos: rest,
                kw: kwargs,
                names: NAMES,
            };
            c.check_all_known(&["anchor"])?;
            let lesson = ctx.lesson(self_raw)?;
            let question = ctx.str_or(c.get("question"), "")?;
            let options = match ctx.opt_val(c.get("options"))? {
                Some(PyValue::List(items)) => items,
                Some(PyValue::None) | None => Vec::new(),
                Some(other) => crate::py::py_iter(&other)?.into_owned(),
            };
            let answer = ctx.opt_val(c.get("answer"))?.unwrap_or(PyValue::Int(0));
            let explain = ctx.str_or(c.get("explain"), "")?;
            let delay = ctx.opt_val(c.get("delay"))?.unwrap_or(PyValue::Int(1));
            let title = ctx.str_or(c.get("title"), "Trắc nghiệm")?;
            let think = ctx.opt_val(c.get("think"))?.unwrap_or(PyValue::Int(5));
            let cue = ctx.cue_ref(c.get("cue"))?;
            let until = ctx.cue_ref(c.get("until"))?;
            let anchor = ctx.anchor_arg(kwargs.get("anchor"))?;
            lesson
                .practice(
                    cue.as_ref(),
                    until.as_ref(),
                    &question,
                    options,
                    answer,
                    &explain,
                    delay,
                    &title,
                    think,
                    anchor.as_ref(),
                )
                .map(Ret::Val)
        }
        "dialogue" => {
            const NAMES: &[&str] = &[
                "cue",
                "until",
                "background",
                "title",
                "layout",
                "hide_sprite",
            ];
            let c = Call {
                pos: rest,
                kw: kwargs,
                names: NAMES,
            };
            c.check_all_known(&["anchor", "overlay"])?;
            let lesson = ctx.lesson(self_raw)?;
            let layout = ctx.str_or(c.get("layout"), "bubbles")?;
            let title = ctx.opt_str(c.get("title"))?;
            let cue = ctx.cue_ref(c.get("cue"))?;
            let until = ctx.cue_ref(c.get("until"))?;
            let background = ctx.opt_val(c.get("background"))?;
            let hide = ctx.bool_or(c.get("hide_sprite"), false)?;
            let anchor = ctx.anchor_arg(kwargs.get("anchor"))?;
            let mut scene = lesson.dialogue(
                cue.as_ref(),
                until.as_ref(),
                background,
                title.as_deref(),
                &layout,
                hide,
                anchor.as_ref(),
            )?;
            if let (Some(v), PyValue::Dict(d)) = (ctx.opt_val(kwargs.get("overlay"))?, &mut scene) {
                d.insert("overlay", v);
            }
            Ok(Ret::Val(scene))
        }
        "conv" => {
            const NAMES: &[&str] = &["d", "cue", "until"];
            let c = Call {
                pos: rest,
                kw: kwargs,
                names: NAMES,
            };
            c.check_all_known(&[
                "anchor",
                "trigger_line_cut",
                "trigger_red_circle",
                "ink",
                "overlay",
                "sfx",
                "accent",
                "accent_at",
                "accent_duration",
                "accent_pos",
                "hide_sprite",
            ])?;
            let lesson = ctx.lesson(self_raw)?;
            let d = match ctx.val(c.get("d").ok_or_else(|| unsupported("conv thiếu d"))?)? {
                PyValue::Dict(d) => d,
                _ => return Err(unsupported("conv: d phải là dict")),
            };
            let opts = ConvArgs {
                cue: ctx.cue_ref(c.get("cue"))?,
                until: ctx.cue_ref(c.get("until"))?,
                anchor: ctx.anchor_arg(kwargs.get("anchor"))?,
                trigger_line_cut: ctx.trigger_arg(kwargs.get("trigger_line_cut"))?,
                trigger_red_circle: ctx.trigger_arg(kwargs.get("trigger_red_circle"))?,
                ink: ctx.opt_val(kwargs.get("ink"))?,
                overlay: ctx.opt_val(kwargs.get("overlay"))?,
                sfx: ctx.opt_val(kwargs.get("sfx"))?,
                accent: ctx.opt_val(kwargs.get("accent"))?,
                accent_at: ctx.accent_at(kwargs.get("accent_at"))?,
                accent_duration: ctx.float_opt(kwargs.get("accent_duration"))?,
                accent_pos: ctx.opt_val(kwargs.get("accent_pos"))?,
                hide_sprite: ctx.bool_or(kwargs.get("hide_sprite"), false)?,
            };
            let out = lesson.conv(d, &opts)?;
            // Python sửa `d` tại chỗ rồi trả chính nó: cập nhật đối tượng đã đăng ký của đối số.
            if let Some(id) = rest.first().and_then(ref_id) {
                ctx.arena.insert(id, Obj::Val(out.clone())); // CLONE_REASON: arena giữ bản đã sửa.
            }
            Ok(Ret::Val(out))
        }
        "intro" | "outro" => {
            const NAMES: &[&str] = &[
                "title",
                "subtitle",
                "text",
                "translation",
                "sprite",
                "video_bg",
                "speaker",
                "save",
            ];
            let c = Call {
                pos: rest,
                kw: kwargs,
                names: NAMES,
            };
            c.check_all_known(&[])?;
            let is_intro = method == "intro";
            let lesson = ctx.lesson(self_raw)?;
            let title = ctx.str_or(c.get("title"), "")?;
            let subtitle = ctx.str_or(c.get("subtitle"), "")?;
            let text = ctx.str_or(c.get("text"), "")?;
            let translation = ctx.str_or(c.get("translation"), "")?;
            let sprite = ctx.str_or(
                c.get("sprite"),
                if is_intro { "wave.png" } else { "cheer.png" },
            )?;
            let video_bg = ctx.str_or(
                c.get("video_bg"),
                if is_intro {
                    DEFAULT_INTRO_BG
                } else {
                    DEFAULT_OUTRO_BG
                },
            )?;
            if let Some(sp) = c.get("speaker") {
                if !ctx
                    .val(sp)?
                    .py_eq(&PyValue::Int(crate::presets::SPEAKER_IZUMI))
                {
                    return Err(unsupported("speaker khác mặc định chưa hỗ trợ"));
                }
            }
            let save = ctx.bool_or(c.get("save"), false)?;
            let data = if is_intro {
                lesson.intro(&title, &subtitle, &text, &translation, &sprite, &video_bg)?
            } else {
                lesson.outro(&title, &subtitle, &text, &translation, &sprite, &video_bg)?
            };
            if save {
                let file = lesson.card_file(method, &data)?;
                ctx.files.push(file);
            }
            Ok(Ret::Val(data))
        }
        "custom_scene" => {
            const NAMES: &[&str] = &[
                "id",
                "component",
                "span",
                "props",
                "caption_safe",
                "allow_static",
                "background",
                "hide_sprite",
                "overlay",
                "accent",
                "notes",
            ];
            let c = Call {
                pos: rest,
                kw: kwargs,
                names: NAMES,
            };
            c.check_all_known(&[])?;
            let lesson = ctx.lesson(self_raw)?;
            let id = str_arg_val(
                ctx,
                c.get("id")
                    .ok_or_else(|| unsupported("custom_scene thiếu id"))?,
            )?;
            let component = str_arg_val(
                ctx,
                c.get("component")
                    .ok_or_else(|| unsupported("custom_scene thiếu component"))?,
            )?;
            let span = ctx.scene_span(
                c.get("span")
                    .ok_or_else(|| unsupported("custom_scene thiếu span"))?,
            )?;
            let args_cs = CustomSceneArgs {
                id,
                component,
                span,
                props: ctx.opt_val(c.get("props"))?,
                caption_safe: ctx.bool_or(c.get("caption_safe"), true)?,
                allow_static: ctx.bool_or(c.get("allow_static"), false)?,
                background: ctx.opt_val(c.get("background"))?,
                hide_sprite: ctx.bool_or(c.get("hide_sprite"), false)?,
                overlay: ctx.opt_val(c.get("overlay"))?,
                accent: ctx.opt_str(c.get("accent"))?,
                notes: ctx.opt_str(c.get("notes"))?,
            };
            lesson.custom_scene(&args_cs).map(Ret::Val)
        }
        "save" => {
            const NAMES: &[&str] = &["scenes", "check", "strict"];
            let c = Call {
                pos: rest,
                kw: kwargs,
                names: NAMES,
            };
            c.check_all_known(&[])?;
            let lesson = ctx.lesson(self_raw)?;
            let scenes = ctx.val(
                c.get("scenes")
                    .ok_or_else(|| unsupported("save thiếu scenes"))?,
            )?;
            let opts = SaveOpts {
                check: ctx.bool_or(c.get("check"), true)?,
                strict: ctx.bool_or(c.get("strict"), false)?,
                auto_enrich: true,
                aspect: "16:9".to_owned(),
                emit_short: ctx.emit_short,
            };
            let out = lesson.save(&scenes, &opts)?;
            let main_path = ctx.root.join(&out.main.name).to_string_lossy().into_owned();
            let result = match &out.short {
                None => PyValue::Str(main_path),
                Some(s) => PyValue::Tuple(vec![
                    PyValue::Str(main_path),
                    PyValue::Str(ctx.root.join(&s.name).to_string_lossy().into_owned()),
                ]),
            };
            ctx.files.push(out.main);
            if let Some(s) = out.short {
                ctx.files.push(s);
            }
            Ok(Ret::Val(result))
        }
        "N" | "E" => {
            let c = Call {
                pos: rest,
                kw: kwargs,
                names: &["c"],
            };
            c.check_all_known(&[])?;
            let lesson = ctx.lesson(self_raw)?;
            let cue = ctx.val(c.get("c").ok_or_else(|| unsupported("N thiếu c"))?)?;
            let cue = cue
                .as_int_strict()
                .ok_or_else(|| unsupported("N: c phải là số"))?;
            let v = if method == "N" {
                lesson.n(cue)?
            } else {
                lesson.e(cue)?
            };
            Ok(Ret::Val(PyValue::Int(v)))
        }
        other => Err(unsupported(&format!("Lesson.{other}"))),
    }
}
