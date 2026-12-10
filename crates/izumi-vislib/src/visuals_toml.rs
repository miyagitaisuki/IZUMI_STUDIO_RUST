//! `visuals.toml`: định dạng viết tay cho bài giảng (Chặng 4 · mục 4.5 PR 1).
//!
//! Dữ liệu thuần (không biểu thức, không vòng lặp; D1). Mỗi `[[scene]]` là một lời gọi `Lesson.<hàm>`,
//! `[intro]`/`[outro]`/`[short]`/`[save]` là các lời gọi còn lại. Mọi thứ được dịch sang đúng chuỗi ops của
//! mục 4.4 (`izumi.vislib.ops/1`) rồi phát lại qua [`crate::replay::compile_ops`], nên `visuals.json` sinh ra
//! đi cùng đường với bộ golden 4.4.
//!
//! ```toml
//! schema = "izumi.visuals.toml/1"
//! outfit = "izumi_teacher"          # mặc định izumi_teacher
//!
//! [[scene]]
//! call = "vn"                        # vn | dialogue | practice | conv | custom_scene
//! cue = 0
//! until = 1
//! bg = "class"                       # tên trong BG (presets.py) hoặc đường dẫn có "/"
//! danmaku = { "0" = [["寒い", "lạnh"], ["暑い", "nóng"]] }
//! overlay = { kind = "dust_particles", opacity = 0.5 }
//!
//! [[scene]]
//! call = "vn"
//! anchor = { span = [0, 1] }         # hoặc { at = 2, offset = 0.25 }
//!
//! [intro]
//! title = "Mở đầu"  subtitle = "Phụ đề"  text = "こんにちは"  translation = "Xin chào"
//!
//! [short]
//! start = [0, 1]
//! grammar = { cue = 4, title = "Mẫu câu", parts = [["A", "a", "sky"]], result = ["AB", "kết quả"] }
//! examples = [["これは本です", "đây là sách", 4]]
//!
//! [save]
//! check = true
//! ```
//!
//! Quy tắc kiểu: mảng toàn vô hướng thành `tuple` ở các chỗ Python dùng tuple (`danmaku`/`bubbles` theo khoá,
//! `span`, `start`, `result`, `parts`, `examples`); mảng còn lại (`options`, `props`...) thành `list`.
//! Khoá bảng là số (`"4"`) thành khoá cue int; khoá khác là chuỗi (mã câu `u04`).
//!
//! Lỗi: mọi lỗi cú pháp/khoá lạ/kiểu sai là [`VislibError::PyValueError`] với tiền tố `visuals.toml:`.
//! Đây là luật Rust (không có bản Python để so); Python-raise của builder đi qua replay như cũ.

use std::path::Path;

use toml_edit::{DocumentMut, Item, Value};

use crate::assets_fs::AssetFs;
use crate::error::VislibError;
use crate::py::{PyDict, PyValue};
use crate::replay::{audio_from_lesson_dir, compile_ops, ReplayInput, ReplayReport};
use crate::{guardrails, presets};

/// Khoá `schema` bắt buộc của file.
pub const SCHEMA: &str = "izumi.visuals.toml/1";
/// Schema của chuỗi ops mà file được dịch sang (mục 4.4).
const OPS_SCHEMA: &str = "izumi.vislib.ops/1";
/// Tên file kịch bản giả định cho `$lesson_file` (replay không đọc nội dung).
const LESSON_FILE: &str = "visuals.toml";

type R<T> = Result<T, VislibError>;

/// Bảng `BG` của `presets.py` (tên → đường dẫn nền). Đồng bộ bằng tay, có test so với golden.
const BG_NAMES: &[(&str, &str)] = &[
    (
        "OFFICE",
        "scenes/background/modern_japanese_office_interior_b299132a.webp",
    ),
    (
        "OFFICE2",
        "scenes/background/modern_japanese_office_interior___667ad3de.webp",
    ),
    (
        "SEMINAR",
        "scenes/background/japanese_corporate_seminar_class__b111b3da.webp",
    ),
    (
        "LOBBY",
        "scenes/background/japanese_corporate_reception_lob__15d3f439.webp",
    ),
    (
        "DESK",
        "scenes/background/japanese_office_desk_workstation_765512d1.webp",
    ),
    (
        "DESK2",
        "scenes/background/japanese_office_desk_workstation_f19018e5.webp",
    ),
    (
        "MEETING",
        "scenes/background/modern_office_meeting_room_illus__26bbfe21.webp",
    ),
    (
        "MEETING2",
        "scenes/background/modern_japanese_company_meeting___a688a78f.webp",
    ),
    (
        "LOUNGE",
        "scenes/background/modern_office_lounge_illustration_edc3d104.webp",
    ),
    (
        "WORKSPACE",
        "scenes/background/modern_workspace_illustration_4e302e95.webp",
    ),
    (
        "CLASS",
        "scenes/background/empty_classroom_with_sunlight_st__cea25e80.webp",
    ),
    (
        "LIBRARY",
        "scenes/background/school_library_illustration_3735c31f.webp",
    ),
    (
        "TRACK",
        "scenes/background/japanese_school_athletic_field_b__f5e7c7ce.webp",
    ),
    (
        "KITCHEN",
        "scenes/background/clean_pastel_anime_home_kitchen_071a3224.webp",
    ),
    (
        "BEDROOM",
        "scenes/background/cozy_japanese_bedroom_at_night_9a47bb12.webp",
    ),
    (
        "CAFE_BG",
        "scenes/background/cozy_japanese_cafe_interior_illu__40279dfc.webp",
    ),
    (
        "SHOPPING",
        "scenes/background/daytime_japanese_shopping_street__d8b2ad45.webp",
    ),
    (
        "CLINIC",
        "scenes/background/clinic_consultation_room_interior_9e2fb753.webp",
    ),
    (
        "SHRINE",
        "scenes/background/shrine_entrance_with_cherry_blos__ea2df22e.webp",
    ),
    (
        "RAINY",
        "scenes/background/rainy_japanese_street_illustration_45b6d544.webp",
    ),
    (
        "SNOWY",
        "scenes/background/snowy_japanese_neighborhood_stre__deda92c2.webp",
    ),
    (
        "BEACH",
        "scenes/background/sunny_japanese_summer_beach_illu__02fe9d65.webp",
    ),
    ("PARK", "scenes/background/bg_park_sunny.webp"),
    (
        "STATION_BG",
        "scenes/background/japanese_train_station_platform___837bf4c0.webp",
    ),
    ("CAFE", "video/broll/16x9/broll_cafe_study.mp4"),
    (
        "STATION",
        "video/broll/16x9/broll_train_station_platform.mp4",
    ),
    ("SAKURA_WALK", "video/broll/16x9/broll_sakura_walk.mp4"),
    ("CLINIC_WAIT", "video/broll/16x9/broll_clinic_waiting.mp4"),
    ("TICKET_GATE", "video/broll/16x9/broll_ticket_gate.mp4"),
    (
        "SUPERMARKET",
        "video/broll/16x9/broll_supermarket_checkout.mp4",
    ),
];

/// Tên hàm `boards` hợp lệ (đồng bộ với `izumi_vislib::boards::FUNCTIONS`).
fn izumi_boards_has(name: &str) -> bool {
    crate::boards::FUNCTIONS.contains(&name)
}

/// Khoá được phép trong mỗi `[[scene]]`, theo `call`.
const VN_KEYS: &[&str] = &[
    "call",
    "id",
    "board",
    "ink",
    "cue",
    "until",
    "bg",
    "sprite",
    "hide_sprite",
    "danmaku",
    "bubbles",
    "overlay",
    "accent",
    "anchor",
    "accent_at",
];
const DIALOGUE_KEYS: &[&str] = &[
    "call",
    "id",
    "bg",
    "overlay",
    "cue",
    "until",
    "background",
    "title",
    "layout",
    "hide_sprite",
];
const PRACTICE_KEYS: &[&str] = &[
    "call", "cue", "until", "question", "options", "answer", "explain", "delay", "title", "think",
    "anchor", "id",
];
const CONV_KEYS: &[&str] = &[
    "call",
    "id",
    "overlay",
    "accent",
    "data",
    "cue",
    "until",
    "accent_at",
    "anchor",
    "hide_sprite",
];
const CUSTOM_KEYS: &[&str] = &[
    "call",
    "bg",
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
const CARD_KEYS: &[&str] = &[
    "title",
    "subtitle",
    "text",
    "translation",
    "sprite",
    "video_bg",
];
const SHORT_KEYS: &[&str] = &[
    "start",
    "grammar",
    "examples",
    "examples_title",
    "bg",
    "sprite",
];
const SAVE_KEYS: &[&str] = &["check", "strict"];
const ROOT_KEYS: &[&str] = &[
    "schema", "outfit", "scene", "intro", "outro", "short", "save",
];

fn bad(msg: impl Into<String>) -> VislibError {
    VislibError::PyValueError(format!("visuals.toml: {}", msg.into()))
}

/// Dịch văn bản `visuals.toml` sang dict ops `izumi.vislib.ops/1` (chưa có `result`).
///
/// # Errors
///
/// Cú pháp TOML sai, thiếu `schema`, khoá lạ, kiểu sai, hoặc bảng nền không có tên.
pub fn to_ops(text: &str, name: &str) -> R<PyValue> {
    let doc: DocumentMut = text
        .parse()
        .map_err(|e| bad(format!("cú pháp TOML: {e}")))?;
    let root = plain_table(doc.as_table())?;
    check_keys(&root, ROOT_KEYS, "gốc")?;
    match root.get("schema").and_then(PyValue::as_str) {
        Some(SCHEMA) => {}
        other => return Err(bad(format!("schema phải là {SCHEMA:?}, nhận {other:?}"))),
    }
    let outfit = match root.get("outfit") {
        None => "izumi_teacher".to_owned(),
        Some(v) => v
            .as_str()
            .ok_or_else(|| bad("outfit phải là chuỗi"))?
            .to_owned(), // CLONE_REASON: lệnh ctor sở hữu chuỗi.
    };

    let mut b = Ops::new();
    let lesson = b.op(
        "ctor",
        "scripts.vislib.builder:Lesson",
        vec![dict(vec![(
            "$lesson_file",
            list(vec![s(name), s(LESSON_FILE)]),
        )])],
        kw(vec![("outfit", s(&outfit))]),
    );
    let mut scene_refs = Vec::new();
    for (i, item) in array(root.get("scene"), "scene")?.iter().enumerate() {
        let table = item
            .as_dict()
            .ok_or_else(|| bad(format!("scene #{} phải là bảng", i + 1)))?;
        scene_refs.push(b.scene(lesson, table, i + 1)?);
    }
    if let Some(v) = root.get("intro") {
        b.card(lesson, v, "intro")?;
    }
    if let Some(v) = root.get("outro") {
        b.card(lesson, v, "outro")?;
    }
    if let Some(v) = root.get("short") {
        b.short(lesson, v)?;
    }
    let (check, strict) = match root.get("save") {
        None => (true, false),
        Some(v) => {
            let t = v.as_dict().ok_or_else(|| bad("save phải là bảng"))?;
            check_keys(t, SAVE_KEYS, "save")?;
            let flag = |key: &str, default: bool| -> R<bool> {
                match t.get(key) {
                    None => Ok(default),
                    Some(PyValue::Bool(c)) => Ok(*c),
                    Some(_) => Err(bad(format!("save.{key} phải là true/false"))),
                }
            };
            (flag("check", true)?, flag("strict", false)?)
        }
    };
    b.op(
        "call",
        "scripts.vislib.builder:Lesson.save",
        vec![r(lesson), list(scene_refs.into_iter().map(r).collect())],
        kw(vec![
            ("check", PyValue::Bool(check)),
            ("strict", PyValue::Bool(strict)),
        ]),
    );

    Ok(dict(vec![
        ("schema", s(OPS_SCHEMA)),
        (
            "lesson",
            dict(vec![("name", s(name)), ("file", s(LESSON_FILE))]),
        ),
        (
            "env",
            dict(vec![
                ("OPENCUT_SHORT", PyValue::None),
                ("IMEJI_BG_DIR", PyValue::None),
            ]),
        ),
        ("ops", list(b.list)),
        ("outputs", list(Vec::new())),
    ]))
}

/// Dịch rồi phát lại `visuals.toml` trên thư mục bài `lesson_dir` (kịch bản, `splits.json`, `custom_scenes/`).
/// Không ghi đĩa: file đầu ra nằm trong [`ReplayReport::files`].
///
/// # Errors
///
/// Như [`to_ops`], hoặc lỗi nạp tài nguyên/builder (thông điệp như Python, qua `mismatch`).
pub fn build(
    text: &str,
    lesson_dir: &Path,
    name: &str,
    public_dir: &Path,
    fs: &dyn AssetFs,
) -> R<ReplayReport> {
    let doc = to_ops(text, name)?;
    let script_text = std::fs::read_to_string(lesson_dir.join(format!("{name}.script.vi.txt")))
        .map(|t| t.strip_prefix('\u{feff}').map(str::to_owned).unwrap_or(t))
        .unwrap_or_default();
    let splits = match std::fs::read_to_string(lesson_dir.join("splits.json")) {
        Ok(text) => {
            match PyValue::from_json_str(&text).map_err(|e| bad(format!("splits.json: {e}")))? {
                PyValue::List(items) => items.iter().filter_map(PyValue::as_int_strict).collect(),
                _ => Vec::new(),
            }
        }
        Err(_) => Vec::new(),
    };
    let outfits = presets::outfits(fs, &public_dir.join("izumi-vn"))?;
    let accents = guardrails::accents(fs, &public_dir.join("lottie"))?;
    let load_audio = audio_from_lesson_dir(lesson_dir.to_path_buf(), name.to_owned()); // CLONE_REASON: hàm nạp giữ đường dẫn.
    let input = ReplayInput {
        lesson_dir: lesson_dir.to_path_buf(), // CLONE_REASON: neo `$lesson_path`.
        script_text,
        splits,
        outfits,
        accents,
        public_dir: public_dir.to_path_buf(), // CLONE_REASON: đường dẫn sở hữu.
        fs,
        load_audio: &load_audio,
    };
    let report = compile_ops(&doc, &input)?;
    if let Some(msg) = &report.mismatch {
        return Err(bad(msg.clone())); // CLONE_REASON: thông điệp sở hữu.
    }
    Ok(report)
}

// ---------- đọc TOML thành PyValue (giữ thứ tự khoá) ----------

fn plain_table(t: &toml_edit::Table) -> R<PyDict> {
    let mut out = PyDict::new();
    for (k, item) in t.iter() {
        out.insert(k, plain_item(item)?);
    }
    Ok(out)
}

fn plain_item(item: &Item) -> R<PyValue> {
    match item {
        Item::Value(v) => plain_value(v),
        Item::Table(t) => Ok(PyValue::Dict(plain_table(t)?)),
        Item::ArrayOfTables(a) => Ok(PyValue::List(
            a.iter()
                .map(|t| plain_table(t).map(PyValue::Dict))
                .collect::<R<Vec<_>>>()?,
        )),
        Item::None => Err(bad("giá trị rỗng")),
    }
}

fn plain_value(v: &Value) -> R<PyValue> {
    Ok(match v {
        Value::String(f) => PyValue::Str(f.value().clone()), // CLONE_REASON: giá trị sở hữu chuỗi.
        Value::Integer(f) => PyValue::Int(*f.value()),
        Value::Float(f) => PyValue::Float(*f.value()),
        Value::Boolean(f) => PyValue::Bool(*f.value()),
        Value::Array(a) => PyValue::List(a.iter().map(plain_value).collect::<R<Vec<_>>>()?),
        Value::InlineTable(t) => {
            let mut out = PyDict::new();
            for (k, val) in t.iter() {
                out.insert(k, plain_value(val)?);
            }
            PyValue::Dict(out)
        }
        Value::Datetime(_) => return Err(bad("không hỗ trợ kiểu ngày giờ")),
    })
}

// ---------- dựng ops ----------

/// Bộ ghi ops: cấp id tuần tự từ 1 như recorder Python; `audio` là id của `Lesson.audio` (dựng một lần).
struct Ops {
    list: Vec<PyValue>,
    next: i64,
    audio: Option<i64>,
}

impl Ops {
    fn new() -> Self {
        Self {
            list: Vec::new(),
            next: 1,
            audio: None,
        }
    }

    fn op(&mut self, kind: &str, func: &str, args: Vec<PyValue>, kwargs: PyDict) -> i64 {
        let id = self.next;
        self.next += 1;
        self.list.push(dict(vec![
            ("id", PyValue::Int(id)),
            ("kind", s(kind)),
            ("fn", s(func)),
            ("args", list(args)),
            ("kwargs", PyValue::Dict(kwargs)),
        ]));
        id
    }

    fn audio_id(&mut self, lesson: i64) -> i64 {
        if let Some(id) = self.audio {
            return id;
        }
        let id = self.op(
            "prop",
            "scripts.vislib.builder:Lesson.audio",
            vec![r(lesson)],
            PyDict::new(),
        );
        self.audio = Some(id);
        id
    }

    /// `[[scene]]`: thêm neo (nếu có) rồi lời gọi cảnh; trả về id của lời gọi.
    fn scene(&mut self, lesson: i64, t: &PyDict, index: usize) -> R<i64> {
        let call = t
            .get("call")
            .and_then(PyValue::as_str)
            .ok_or_else(|| bad(format!("scene #{index}: thiếu call")))?;
        let (keys, func) = match call {
            "vn" => (VN_KEYS, "vn"),
            "dialogue" => (DIALOGUE_KEYS, "dialogue"),
            "practice" => (PRACTICE_KEYS, "practice"),
            "conv" => (CONV_KEYS, "conv"),
            "custom_scene" => (CUSTOM_KEYS, "custom_scene"),
            other => return Err(bad(format!("scene #{index}: call {other:?} không hỗ trợ"))),
        };
        check_keys(t, keys, &format!("scene #{index}"))?;
        let ctx = format!("scene #{index} ({call})");

        let mut args = vec![r(lesson)];
        let mut kwargs = PyDict::new();
        match call {
            "conv" => {
                let data = t
                    .get("data")
                    .ok_or_else(|| bad(format!("{ctx}: thiếu data")))?;
                args.push(self.board_arg(data, &ctx)?);
                push_span_args(&mut args, t, &ctx)?;
            }
            "custom_scene" => {
                let id = t
                    .get("id")
                    .cloned()
                    .ok_or_else(|| bad(format!("{ctx}: thiếu id")))?;
                let comp = t
                    .get("component")
                    .cloned()
                    .ok_or_else(|| bad(format!("{ctx}: thiếu component")))?;
                args.push(id);
                args.push(comp);
            }
            _ => push_span_args(&mut args, t, &ctx)?,
        }

        for (k, v) in t.iter() {
            let (kw, value) = match k {
                "call" | "cue" | "until" | "data" | "id" | "component" => continue,
                // `dialogue()` và `custom_scene()` chỉ có `background`; `bg` là tên quen dùng ở các cảnh khác.
                "bg" if matches!(call, "dialogue" | "custom_scene") => {
                    if t.get("background").is_some() {
                        return Err(bad(format!("{ctx}: chỉ dùng một trong bg / background")));
                    }
                    ("background", bg_value(v, &ctx)?)
                }
                "bg" | "background" => (k, bg_value(v, &ctx)?),
                "danmaku" => (k, Self::keyed(v, &ctx, true)?),
                "bubbles" => (k, Self::keyed(v, &ctx, false)?),
                "anchor" | "accent_at" => (k, self.anchor(lesson, v, &ctx)?),
                "board" | "ink" => (k, self.board_arg(v, &ctx)?),
                "span" => (k, tuple_of(v, &ctx)?),
                _ => (k, v.clone()), // CLONE_REASON: giá trị thô sang ops.
            };
            kwargs.insert(kw, value);
        }
        Ok(self.op(
            "call",
            &format!("scripts.vislib.builder:Lesson.{func}"),
            args,
            kwargs,
        ))
    }

    /// Giá trị kiểu bảng/cảnh (`board`, `ink`, `data`, đối số của boards): bảng có `fn` là lời gọi
    /// `scripts.vislib.boards:<fn>`; bảng có `tuple` là bộ; còn lại dựng đệ quy theo [`Ops::board_item`].
    fn board_arg(&mut self, v: &PyValue, ctx: &str) -> R<PyValue> {
        match v {
            PyValue::Dict(d) if d.get("fn").is_some() => self.board_call(d, ctx),
            PyValue::Dict(d) if d.get("tuple").is_some() => {
                let inner = d.get("tuple").cloned().unwrap_or(PyValue::None); // CLONE_REASON: giá trị sang tuple_of.
                tuple_of(&inner, ctx)
            }
            PyValue::Dict(d) => {
                let mut out = PyDict::new();
                for (k, val) in d.iter() {
                    out.insert(k, self.board_arg(val, ctx)?);
                }
                Ok(PyValue::Dict(out))
            }
            PyValue::List(items) => Ok(list(
                items
                    .iter()
                    .map(|x| self.board_item(x, ctx))
                    .collect::<R<Vec<_>>>()?,
            )),
            other => Ok(other.clone()), // CLONE_REASON: giá trị vô hướng sang ops.
        }
    }

    /// Phần tử của mảng: mảng toàn vô hướng thành bộ (như `(jp, vi, icon, at)` của Python); mảng khác thành list.
    fn board_item(&mut self, x: &PyValue, ctx: &str) -> R<PyValue> {
        match x {
            PyValue::List(items)
                if items
                    .iter()
                    .all(|y| !matches!(y, PyValue::List(_) | PyValue::Dict(_))) =>
            {
                tuple_of(x, ctx)
            }
            _ => self.board_arg(x, ctx),
        }
    }

    /// Lời gọi `boards.<fn>(*args, **kwargs)`: trả về `$ref` của kết quả (dict/list của boards).
    fn board_call(&mut self, d: &PyDict, ctx: &str) -> R<PyValue> {
        check_keys(d, &["fn", "args", "kwargs"], ctx)?;
        let name = d
            .get("fn")
            .and_then(PyValue::as_str)
            .ok_or_else(|| bad(format!("{ctx}: fn phải là chuỗi")))?;
        if !izumi_boards_has(name) {
            return Err(bad(format!("{ctx}: board {name:?} không có trong boards")));
        }
        let raw_args: &[PyValue] = match d.get("args") {
            None => &[],
            Some(PyValue::List(xs)) => xs,
            Some(_) => return Err(bad(format!("{ctx}: args phải là mảng"))),
        };
        let chalk = name == "chalk";
        let mut args = Vec::new();
        for a in raw_args {
            args.push(if chalk {
                // `chalk(*items)`: mỗi đối số là một bộ (như Python).
                match a {
                    PyValue::List(_) => tuple_of(a, ctx)?,
                    other => self.board_arg(other, ctx)?,
                }
            } else {
                self.board_arg(a, ctx)?
            });
        }
        let mut kwargs = PyDict::new();
        if let Some(kw) = d.get("kwargs") {
            let kw = kw
                .as_dict()
                .ok_or_else(|| bad(format!("{ctx}: kwargs phải là bảng")))?;
            for (k, val) in kw.iter() {
                kwargs.insert(k, self.board_arg(val, ctx)?);
            }
        }
        let id = self.op(
            "call",
            &format!("scripts.vislib.boards:{name}"),
            args,
            kwargs,
        );
        Ok(r(id))
    }

    fn card(&mut self, lesson: i64, v: &PyValue, kind: &str) -> R<i64> {
        let t = v
            .as_dict()
            .ok_or_else(|| bad(format!("{kind} phải là bảng")))?;
        check_keys(t, CARD_KEYS, kind)?;
        let mut args = vec![r(lesson)];
        for key in ["title", "subtitle", "text", "translation"] {
            let val = t
                .get(key)
                .cloned()
                .ok_or_else(|| bad(format!("{kind}: thiếu {key}")))?;
            args.push(val);
        }
        let mut kwargs = PyDict::new();
        kwargs.insert("save", PyValue::Bool(true));
        for key in ["sprite", "video_bg"] {
            if let Some(val) = t.get(key) {
                kwargs.insert(key, val.clone()); // CLONE_REASON: giá trị thô sang ops.
            }
        }
        Ok(self.op(
            "call",
            &format!("scripts.vislib.builder:Lesson.{kind}"),
            args,
            kwargs,
        ))
    }

    fn short(&mut self, lesson: i64, v: &PyValue) -> R<i64> {
        let t = v.as_dict().ok_or_else(|| bad("short phải là bảng"))?;
        check_keys(t, SHORT_KEYS, "short")?;
        let start = t.get("start").ok_or_else(|| bad("short: thiếu start"))?;
        let grammar = t
            .get("grammar")
            .ok_or_else(|| bad("short: thiếu grammar"))?;
        let examples = t
            .get("examples")
            .ok_or_else(|| bad("short: thiếu examples"))?;
        let g = grammar
            .as_dict()
            .ok_or_else(|| bad("short.grammar phải là bảng"))?;
        let mut gram = PyDict::new();
        for (k, val) in g.iter() {
            let enc = match k {
                "parts" => list_of_tuples(val, "short.grammar.parts")?,
                "result" => tuple_of(val, "short.grammar.result")?,
                _ => val.clone(), // CLONE_REASON: giá trị thô sang ops.
            };
            gram.insert(k, enc);
        }
        let mut kwargs = PyDict::new();
        if let Some(val) = t.get("examples_title") {
            kwargs.insert("examples_title", val.clone()); // CLONE_REASON: như trên.
        }
        if let Some(val) = t.get("bg") {
            kwargs.insert("bg", bg_value(val, "short")?);
        }
        if let Some(val) = t.get("sprite") {
            kwargs.insert("sprite", val.clone()); // CLONE_REASON: như trên.
        }
        Ok(self.op(
            "call",
            "scripts.vislib.builder:short",
            vec![
                r(lesson),
                tuple_of(start, "short.start")?,
                PyValue::Dict(gram),
                list_of_tuples(examples, "short.examples")?,
            ],
            kwargs,
        ))
    }

    /// `danmaku` (giá trị là bộ hoặc danh sách bộ) hoặc `bubbles` (giá trị là bảng): khoá số thành int.
    fn keyed(v: &PyValue, ctx: &str, pairs: bool) -> R<PyValue> {
        let d = v
            .as_dict()
            .ok_or_else(|| bad(format!("{ctx}: danmaku/bubbles phải là bảng")))?;
        let mut entries = Vec::new();
        let mut any_int = false;
        for (k, val) in d.iter() {
            let key = match k.parse::<i64>() {
                Ok(n) => {
                    any_int = true;
                    PyValue::Int(n)
                }
                Err(_) => PyValue::Str(k.to_owned()), // CLONE_REASON: khoá chuỗi (mã câu).
            };
            let enc = if pairs {
                tuple_or_list(val, ctx)?
            } else {
                val.clone()
            }; // CLONE_REASON: giá trị thô.
            entries.push((key, enc));
        }
        if any_int {
            Ok(dict(vec![(
                "$dict",
                list(
                    entries
                        .into_iter()
                        .map(|(k, val)| list(vec![k, val]))
                        .collect(),
                ),
            )]))
        } else {
            let mut out = PyDict::new();
            for (key, val) in entries {
                if let PyValue::Str(ks) = key {
                    out.insert(ks, val);
                }
            }
            Ok(PyValue::Dict(out))
        }
    }

    /// `anchor = { span = [a, b] }` hoặc `{ at = x, offset = f }`: thêm op neo rồi trả về `$ref` của nó.
    fn anchor(&mut self, lesson: i64, v: &PyValue, ctx: &str) -> R<PyValue> {
        let d = v
            .as_dict()
            .ok_or_else(|| bad(format!("{ctx}: anchor/accent_at phải là bảng")))?;
        let audio = self.audio_id(lesson);
        let id = if let Some(span) = d.get("span") {
            let items = span
                .as_list()
                .filter(|xs| !xs.is_empty() && xs.len() <= 2)
                .ok_or_else(|| bad(format!("{ctx}: span phải là mảng 1–2 phần tử")))?;
            let mut args = vec![r(audio)];
            args.extend(items.iter().cloned()); // CLONE_REASON: đối số sang ops.
            self.op(
                "call",
                "scripts.vislib.timelock:AudioManifest.span",
                args,
                PyDict::new(),
            )
        } else if let Some(at) = d.get("at") {
            let mut args = vec![r(audio), at.clone()]; // CLONE_REASON: đối số sang ops.
            if let Some(off) = d.get("offset") {
                args.push(off.clone()); // CLONE_REASON: như trên.
            }
            self.op(
                "call",
                "scripts.vislib.timelock:AudioManifest.at",
                args,
                PyDict::new(),
            )
        } else {
            return Err(bad(format!("{ctx}: anchor cần span hoặc at")));
        };
        Ok(r(id))
    }
}

/// `span`/`start` đứng sau cue (`cue`, `until` là đối số vị trí khi có mặt).
fn push_span_args(args: &mut Vec<PyValue>, t: &PyDict, ctx: &str) -> R<()> {
    match (t.get("cue"), t.get("until")) {
        (None, None) => Ok(()),
        (Some(c), None) => {
            args.push(c.clone()); // CLONE_REASON: đối số sang ops.
            Ok(())
        }
        (Some(c), Some(u)) => {
            args.push(c.clone()); // CLONE_REASON: như trên.
            args.push(u.clone()); // CLONE_REASON: như trên.
            Ok(())
        }
        (None, Some(_)) => Err(bad(format!("{ctx}: until cần đi kèm cue"))),
    }
}

/// `bg`/`background`: tên trong [`BG_NAMES`] hoặc đường dẫn (có `/` hoặc `.`).
fn bg_value(v: &PyValue, ctx: &str) -> R<PyValue> {
    let text = v
        .as_str()
        .ok_or_else(|| bad(format!("{ctx}: bg phải là chuỗi")))?;
    if let Some((_, path)) = BG_NAMES.iter().find(|(k, _)| k.eq_ignore_ascii_case(text)) {
        return Ok(s(path));
    }
    if text.contains('/') || text.contains('.') {
        return Ok(s(text));
    }
    Err(bad(format!("{ctx}: nền {text:?} không có trong BG")))
}

/// Mảng toàn vô hướng → tuple; mảng chứa mảng → list các tuple; còn lại giữ nguyên.
fn tuple_or_list(v: &PyValue, ctx: &str) -> R<PyValue> {
    match v {
        PyValue::List(items)
            if items
                .iter()
                .all(|x| !matches!(x, PyValue::List(_) | PyValue::Dict(_))) =>
        {
            Ok(dict(vec![("$tuple", list(items.clone()))])) // CLONE_REASON: bộ sang ops.
        }
        PyValue::List(items) => Ok(list(
            items
                .iter()
                .map(|x| tuple_of(x, ctx))
                .collect::<R<Vec<_>>>()?,
        )),
        other => Ok(other.clone()), // CLONE_REASON: giá trị thô sang ops.
    }
}

/// Bắt buộc là mảng vô hướng → tuple.
fn tuple_of(v: &PyValue, ctx: &str) -> R<PyValue> {
    match v {
        PyValue::List(items)
            if items
                .iter()
                .all(|x| !matches!(x, PyValue::List(_) | PyValue::Dict(_))) =>
        {
            Ok(dict(vec![("$tuple", list(items.clone()))])) // CLONE_REASON: bộ sang ops.
        }
        _ => Err(bad(format!("{ctx}: phải là mảng giá trị đơn"))),
    }
}

/// Mảng các bộ (mỗi phần tử là mảng vô hướng).
fn list_of_tuples(v: &PyValue, ctx: &str) -> R<PyValue> {
    let items = v
        .as_list()
        .ok_or_else(|| bad(format!("{ctx}: phải là mảng")))?;
    Ok(list(
        items
            .iter()
            .map(|x| tuple_of(x, ctx))
            .collect::<R<Vec<_>>>()?,
    ))
}

fn array<'a>(v: Option<&'a PyValue>, key: &str) -> R<&'a [PyValue]> {
    match v {
        None => Ok(&[]),
        Some(PyValue::List(items)) => Ok(items),
        Some(_) => Err(bad(format!("{key} phải là mảng bảng"))),
    }
}

fn check_keys(t: &PyDict, allowed: &[&str], ctx: &str) -> R<()> {
    for k in t.keys() {
        if !allowed.contains(&k) {
            return Err(bad(format!("{ctx}: khoá lạ {k:?}")));
        }
    }
    Ok(())
}

fn s(text: &str) -> PyValue {
    PyValue::Str(text.to_owned()) // CLONE_REASON: giá trị sở hữu chuỗi.
}

fn r(id: i64) -> PyValue {
    dict(vec![("$ref", PyValue::Int(id))])
}

fn list(items: Vec<PyValue>) -> PyValue {
    PyValue::List(items)
}

fn dict(entries: Vec<(&str, PyValue)>) -> PyValue {
    let mut d = PyDict::new();
    for (k, v) in entries {
        d.insert(k, v);
    }
    PyValue::Dict(d)
}

fn kw(entries: Vec<(&str, PyValue)>) -> PyDict {
    let mut d = PyDict::new();
    for (k, v) in entries {
        d.insert(k, v);
    }
    d
}

// ---------- kiểm (Gate Coder) ----------

use crate::guardrails::{accents, validate_visuals, Findings, ValidateOptions};

/// Gate Coder cho `visuals.toml` (mục 4.5 PR 1): dịch rồi kiểm mọi `*.visuals.json` sinh ra bằng
/// [`validate_visuals`] (bất đối xứng đi lên). Lỗi dịch là lỗi chặn. Chưa nối vào `3_gate_coder.py`.
pub fn check(
    text: &str,
    lesson_dir: &Path,
    name: &str,
    public_dir: &Path,
    lane: &str,
    fs: &dyn AssetFs,
) -> Findings {
    let report = match build(text, lesson_dir, name, public_dir, fs) {
        Ok(report) => report,
        Err(err) => {
            return Findings {
                errors: vec![err.to_string()],
                warnings: Vec::new(),
            }
        }
    };
    let accent_list = match accents(fs, &public_dir.join("lottie")) {
        Ok(list) => list,
        Err(err) => {
            return Findings {
                errors: vec![err.to_string()],
                warnings: Vec::new(),
            }
        }
    };
    let mut out = Findings::default();
    for file in report
        .files
        .iter()
        .filter(|f| f.name.ends_with(".visuals.json") || f.name.ends_with(".visuals_9x16.json"))
    {
        let data = match PyValue::from_json_str(&file.text) {
            Ok(data) => data,
            Err(err) => {
                out.errors
                    .push(format!("{}: JSON sinh ra không đọc được: {err}", file.name));
                continue;
            }
        };
        let opts = ValidateOptions {
            cue_count: None,
            public_dir,
            check_assets: true,
            skip_asset_check: false,
            fallback_bg_dir: public_dir,
            lane,
            accents: &accent_list,
        };
        match validate_visuals(&data, &opts, fs) {
            Ok(findings) => {
                out.errors.extend(
                    findings
                        .errors
                        .into_iter()
                        .map(|e| format!("{}: {e}", file.name)),
                );
                out.warnings.extend(
                    findings
                        .warnings
                        .into_iter()
                        .map(|w| format!("{}: {w}", file.name)),
                );
            }
            Err(err) => out.errors.push(format!("{}: {err}", file.name)),
        }
    }
    out
}

/// Nhãn từng cảnh của `visuals.toml` theo thứ tự (`id`, không có thì `template`, không có thì rỗng).
/// Dùng cho log của bước native `vislib_toml` (Mục 4.6): chỉ số cảnh + nhãn, không dựa vào dòng TOML.
pub fn scene_labels(text: &str) -> Vec<String> {
    let Ok(doc) = text.parse::<DocumentMut>() else {
        return Vec::new();
    };
    let label = |get: &dyn Fn(&str) -> Option<String>| -> String {
        get("id").or_else(|| get("template")).unwrap_or_default()
    };
    let Some(item) = doc.get("scene") else {
        return Vec::new();
    };
    if let Some(tables) = item.as_array_of_tables() {
        return tables
            .iter()
            .map(|t| label(&|k| t.get(k).and_then(Item::as_str).map(str::to_owned)))
            .collect();
    }
    if let Some(values) = item.as_array() {
        return values
            .iter()
            .map(|v| {
                label(&|k| {
                    v.as_inline_table()
                        .and_then(|t| t.get(k))
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                })
            })
            .collect();
    }
    Vec::new()
}
