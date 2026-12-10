//! Port của `scripts/vislib/builder.py` (Chặng 4 · mục 4.4, PR 1): lớp [`Lesson`] với `N`, `E`, `vn`,
//! `practice`, `dialogue`, `conv`, `intro`, `outro`, `compile`.
//!
//! Chưa có trong PR 1 (sẽ đến ở PR 2 cùng bộ phát lại): `custom_scene`, `check`, `save`, `short` (ghi file).
//! Mọi đầu ra là [`PyValue`] giữ đúng thứ tự khoá của Python; so khớp byte qua `dumps_indent2`.
//!
//! Bất biến: không đọc file bài (đầu vào là chuỗi kịch bản, danh sách `splits`, [`AudioManifest`] và
//! [`PresetsState`] truyền vào); tài nguyên chỉ đọc qua [`AssetFs`].

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::assets_fs::AssetFs;
use crate::enrichment::{self, EnrichAudio, SpriteCtx};
use crate::error::VislibError;
use crate::guardrails::{validate_visuals, Findings, ValidateOptions};
use crate::layout_solver::LayoutSolver;
use crate::presets::{
    bg_for_outfit, cast, izumi_prefix, lookup, resolve_sprite, PresetsState, SPEAKER_IZUMI, WHO,
};
use crate::py::fmt::{py_repr_str, py_round};
use crate::py::{py_float, py_index, unpack_exact, PyDict, PyValue};
use crate::timelock::manifest::UtteranceRef;
use crate::timelock::save::dumps_indent2;
use crate::timelock::{AudioManifest, TimeAnchor};
use crate::timepoint::TimePoint;

type R<T> = Result<T, VislibError>;

/// Một dòng kịch bản đã phân tích (`{"who", "role", "text", "vi"}` trong Python).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptLine {
    /// Tên hiển thị của vai (`WHO[role]`).
    pub who: String,
    /// Số vai (`"1"`, `"2"`, `"3"`).
    pub role: String,
    /// Lời thoại (có ruby, bookmark).
    pub text: String,
    /// Bản dịch tiếng Việt.
    pub vi: String,
}

/// Tham chiếu cue đầu vào: số cue gốc (`int`) hoặc mã câu (`str`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CueRef {
    /// Cue gốc (đi qua bảng `by_old`).
    Orig(i64),
    /// Mã câu (`u01`).
    Uid(String),
}

impl CueRef {
    fn to_utterance_ref(&self) -> UtteranceRef {
        match self {
            CueRef::Orig(c) => UtteranceRef::Cue(*c),
            CueRef::Uid(s) => UtteranceRef::Id(s.clone()), // CLONE_REASON: `UtteranceRef` sở hữu mã câu.
        }
    }
}

/// Khoá của `danmaku`/`bubbles`: cue gốc hoặc mã câu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyRef {
    /// Cue gốc.
    Orig(i64),
    /// Mã câu.
    Uid(String),
}

/// Tham số `anchor=` của các hàm dựng cảnh.
#[derive(Debug, Clone)]
pub enum AnchorArg {
    /// Đã có `TimeAnchor` (kết quả `L.audio.span(...)`).
    Resolved(TimeAnchor),
    /// `(start, end)`: `L.audio.span(start, end)`.
    Pair(UtteranceRef, UtteranceRef),
    /// Một đầu mút: `L.audio.span(x)`.
    Single(UtteranceRef),
}

/// Mốc `trigger_line_cut=` / `trigger_red_circle=`.
#[derive(Debug, Clone)]
pub enum TriggerArg {
    /// Đã là `TimePoint`.
    Point(TimePoint),
    /// Mã câu hoặc cue, tra qua `L.audio.at(x)`.
    Ref(UtteranceRef),
}

/// `accent_at=`: mốc thời gian hoặc giá trị thô (giữ nguyên).
#[derive(Debug, Clone)]
pub enum AccentAt {
    /// `TimePoint` hoặc mã câu (tra qua `L.audio.at`).
    Point(TimePoint),
    /// Mã câu.
    Uid(String),
    /// Giá trị thô đi thẳng vào scene.
    Raw(PyValue),
}

/// Đối số của [`Lesson::vn`]. Mặc định khớp Python: `sprite="explaining.png"`, không ẩn sprite.
#[derive(Debug, Clone)]
pub struct VnArgs {
    /// `cue`.
    pub cue: Option<CueRef>,
    /// `until`.
    pub until: Option<CueRef>,
    /// `bg`; `None` hoặc rỗng thì lấy nền mặc định của trang phục.
    pub bg: Option<PyValue>,
    /// `sprite`; `None` là hide (như `sprite=None` Python).
    pub sprite: Option<String>,
    /// `danmaku`: `{khoá: (word, meaning) | [(word, meaning), ...]}`.
    pub danmaku: Vec<(KeyRef, PyValue)>,
    /// `bubbles`: `{khoá: (word, meaning) | {...}}`.
    pub bubbles: Vec<(KeyRef, PyValue)>,
    /// `ink` (đã dựng bởi `chalk(...)`), `None` nếu không có.
    pub ink: Option<PyValue>,
    /// `camera`, `choice`, `accent`, `overlay`, `sfx`, `accent_pos`: giữ nguyên.
    pub camera: Option<PyValue>,
    /// `choice`.
    pub choice: Option<PyValue>,
    /// `accent`.
    pub accent: Option<PyValue>,
    /// `accent_at`.
    pub accent_at: Option<AccentAt>,
    /// `accent_duration`.
    pub accent_duration: Option<f64>,
    /// `accent_pos`.
    pub accent_pos: Option<PyValue>,
    /// `overlay`.
    pub overlay: Option<PyValue>,
    /// `sfx`.
    pub sfx: Option<PyValue>,
    /// `hide_sprite`.
    pub hide_sprite: bool,
    /// `board` (dict giữ thứ tự khoá, xem [`Lesson::vn`]).
    pub board: Option<PyValue>,
    /// `anchor=`.
    pub anchor: Option<AnchorArg>,
    /// `trigger_line_cut=`.
    pub trigger_line_cut: Option<TriggerArg>,
    /// `trigger_red_circle=`.
    pub trigger_red_circle: Option<TriggerArg>,
}

impl Default for VnArgs {
    fn default() -> Self {
        Self {
            cue: None,
            until: None,
            bg: None,
            sprite: Some("explaining.png".to_owned()),
            danmaku: Vec::new(),
            bubbles: Vec::new(),
            ink: None,
            camera: None,
            choice: None,
            accent: None,
            accent_at: None,
            accent_duration: None,
            accent_pos: None,
            overlay: None,
            sfx: None,
            hide_sprite: false,
            board: None,
            anchor: None,
            trigger_line_cut: None,
            trigger_red_circle: None,
        }
    }
}

/// Đối số của [`Lesson::compile`].
#[derive(Debug, Clone)]
pub struct CompileOpts {
    /// `aspect`: `"16:9"` hoặc `"9:16"`.
    pub aspect: String,
    /// `auto_enrich`.
    pub auto_enrich: bool,
}

impl Default for CompileOpts {
    fn default() -> Self {
        Self {
            aspect: "16:9".to_owned(),
            auto_enrich: true,
        }
    }
}

/// Bài đang dựng: kịch bản đã phân tích, bảng cue, audio và preset.
pub struct Lesson<'a> {
    /// Tên bài (tên thư mục).
    pub name: String,
    /// Trang phục Izumi.
    pub outfit: String,
    /// Nền mặc định của trang phục (`bg_for_outfit`).
    pub default_bg: PyValue,
    /// Các dòng kịch bản (chỉ số = cue mới).
    pub lines: Vec<ScriptLine>,
    /// Cue gốc -> danh sách chỉ số dòng mới (`by_old`).
    pub by_old: BTreeMap<i64, Vec<i64>>,
    /// Bảng thời gian AivisSpeech.
    pub audio: AudioManifest,
    /// Ba dict preset mà bài có thể sửa.
    pub presets: PresetsState,
    /// Danh sách trang phục hợp lệ (`OUTFITS`).
    pub outfits: Vec<String>,
    /// Thư mục `public` của intro (`_PUBLIC_DIR`).
    pub public_dir: PathBuf,
    /// Thư mục bài (`Lesson.dir`), nơi có `custom_scenes/`. Rỗng nếu chưa gán qua [`Lesson::with_dir`].
    pub dir: PathBuf,
    /// `_FALLBACK_BG_DIR` của `guardrails.py` (dùng khi kiểm nền).
    pub fallback_bg_dir: PathBuf,
    /// `ACCENTS` (tên file `lottie/*.json` không đuôi), dùng khi kiểm `accent`.
    pub accents: Vec<String>,
    fs: &'a dyn AssetFs,
}

/// Phân tích một dòng `[n] nội dung // vi` như `re.match(r"^\[([0-9])\] (.*?) // (.*)$")`.
fn parse_script_line(raw: &str) -> Option<(String, String, String)> {
    let line = raw.trim_end_matches('\n');
    let rest = line.strip_prefix('[')?;
    let mut chars = rest.chars();
    let role = chars.next()?;
    if !role.is_ascii_digit() {
        return None;
    }
    let after = chars.as_str().strip_prefix("] ")?;
    let sep = after.find(" // ")?;
    Some((
        role.to_string(),
        after[..sep].to_owned(),
        after[sep + 4..].to_owned(),
    ))
}

impl<'a> Lesson<'a> {
    /// Dựng bài từ chuỗi kịch bản (`<tên>.script.vi.txt`) và danh sách `splits` (`splits.json`).
    ///
    /// # Errors
    ///
    /// [`VislibError::PyValueError`] khi trang phục không hợp lệ (thông điệp như Python);
    /// [`VislibError::PyKeyError`] khi vai không thuộc `WHO` (chỉ số 0 hoặc 4–9).
    #[expect(
        clippy::too_many_arguments,
        reason = "khớp chữ ký Python Lesson.__init__ (đầu vào tách file)"
    )]
    pub fn new(
        name: &str,
        script: &str,
        splits: &[i64],
        outfit: &str,
        outfits: Vec<String>,
        presets: PresetsState,
        public_dir: PathBuf,
        audio: AudioManifest,
        fs: &'a dyn AssetFs,
    ) -> R<Self> {
        let default_bg = bg_for_outfit(&presets, &outfits, outfit)?.clone(); // CLONE_REASON: nền thuộc preset đang sở hữu.
        let _ = izumi_prefix(&outfits, outfit)?;
        let mut lines = Vec::new();
        let mut by_old: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
        let mut old: i64 = 0;
        for raw in script.split_inclusive('\n') {
            let Some((role, text, vi)) = parse_script_line(raw) else {
                continue;
            };
            let who = lookup(WHO, &role)
                .ok_or_else(|| VislibError::PyKeyError(format!("'{role}'")))?
                .to_string(); // CLONE_REASON: `ScriptLine` sở hữu tên vai.
            let idx = lines.len() as i64;
            lines.push(ScriptLine {
                who,
                role,
                text,
                vi,
            });
            let slot = by_old.entry(old).or_default();
            slot.push(idx);
            let split_here = splits.contains(&old) && slot.len() < 2;
            if !split_here {
                old += 1;
            }
        }
        let fallback_bg_dir = public_dir.clone(); // CLONE_REASON: mặc định; gán lại qua `with_check_env`.
        Ok(Self {
            name: name.to_owned(),     // CLONE_REASON: `Lesson` sở hữu tên bài.
            outfit: outfit.to_owned(), // CLONE_REASON: như trên.
            default_bg,
            lines,
            by_old,
            audio,
            presets,
            outfits,
            public_dir,
            dir: PathBuf::new(),
            fallback_bg_dir,
            accents: Vec::new(),
            fs,
        })
    }

    /// `N(c)`: dòng mới đầu tiên của cue gốc `c`.
    ///
    /// # Errors
    ///
    /// [`VislibError::PyKeyError`] khi `c` không có trong `by_old`.
    pub fn n(&self, c: i64) -> R<i64> {
        self.by_old_get(c)?
            .first()
            .copied()
            .ok_or_else(|| VislibError::PyKeyError(c.to_string()))
    }

    /// `E(c)`: dòng mới cuối cùng của cue gốc `c`.
    ///
    /// # Errors
    ///
    /// [`VislibError::PyKeyError`] khi `c` không có trong `by_old`.
    pub fn e(&self, c: i64) -> R<i64> {
        self.by_old_get(c)?
            .last()
            .copied()
            .ok_or_else(|| VislibError::PyKeyError(c.to_string()))
    }

    fn by_old_get(&self, c: i64) -> R<&Vec<i64>> {
        self.by_old
            .get(&c)
            .ok_or_else(|| VislibError::PyKeyError(c.to_string()))
    }

    fn line_index(&self, cue: i64, o: i64) -> R<i64> {
        let mut total = 0i64;
        for k in cue..o {
            total += self.by_old_get(k)?.len() as i64;
        }
        Ok(total)
    }

    fn line_at(&self, i: i64) -> R<&ScriptLine> {
        let len = self.lines.len() as i64;
        let idx = if i < 0 { i + len } else { i };
        if idx < 0 || idx >= len {
            return Err(VislibError::PyTypeError {
                py_type: "IndexError",
                context: format!("list index {i} out of range"),
            });
        }
        Ok(&self.lines[idx as usize])
    }

    fn resolve_anchor(&self, anchor: &AnchorArg) -> R<TimeAnchor> {
        match anchor {
            AnchorArg::Resolved(a) => Ok(a.clone()), // CLONE_REASON: `TimeAnchor` được trả ra cho scene.
            AnchorArg::Pair(a, b) => self.audio.span(a, Some(b)),
            AnchorArg::Single(a) => self.audio.span(a, None),
        }
    }

    /// `_resolve_anchor_and_cues`: trả `(cue_mới, until_mới, anchor?)`.
    fn resolve_anchor_and_cues(
        &self,
        cue: Option<&CueRef>,
        until: Option<&CueRef>,
        anchor: Option<&AnchorArg>,
        trig_lc: Option<&TriggerArg>,
        trig_rc: Option<&TriggerArg>,
    ) -> R<(i64, i64, Option<TimeAnchor>)> {
        let mut resolved: Option<TimeAnchor> = None;
        let (start_new, end_new);
        if let Some(anchor) = anchor {
            let a = self.resolve_anchor(anchor)?;
            start_new = a.cue;
            end_new = a.until_cue;
            resolved = Some(a);
        } else {
            let Some(cue) = cue else {
                return Err(VislibError::PyValueError(
                    "Provide either (cue, until) or anchor=L.audio.span(...)".to_owned(),
                ));
            };
            match cue {
                CueRef::Uid(uid) => {
                    let a = self.audio.span(
                        &UtteranceRef::Id(uid.clone()), // CLONE_REASON: `UtteranceRef` sở hữu mã câu.
                        until.map(CueRef::to_utterance_ref).as_ref(),
                    )?;
                    start_new = a.cue;
                    end_new = a.until_cue;
                    resolved = Some(a);
                }
                CueRef::Orig(c) => {
                    let end_orig = match until {
                        None => *c,
                        Some(CueRef::Orig(u)) => *u,
                        Some(CueRef::Uid(u)) => {
                            return Err(VislibError::PyKeyError(py_repr_str(u)));
                        }
                    };
                    start_new = self.n(*c)?;
                    end_new = self.e(end_orig)?;
                    if (self.audio.utterance_count() as i64) > end_new {
                        resolved = self
                            .audio
                            .span(&UtteranceRef::Cue(*c), Some(&UtteranceRef::Cue(end_orig)))
                            .ok();
                    }
                }
            }
        }
        if let Some(a) = resolved.as_mut() {
            if let Some(t) = trig_lc {
                let pt = self.trigger_point(t)?;
                *a = a.with_trigger("line_cut", &pt);
            }
            if let Some(t) = trig_rc {
                let pt = self.trigger_point(t)?;
                *a = a.with_trigger("red_circle", &pt);
            }
        }
        Ok((start_new, end_new, resolved))
    }

    fn trigger_point(&self, t: &TriggerArg) -> R<TimePoint> {
        match t {
            TriggerArg::Point(p) => Ok(p.clone()), // CLONE_REASON: `with_trigger` nhận tham chiếu, giữ bản gốc của bài.
            TriggerArg::Ref(u) => self.audio.at(u, 0.0),
        }
    }

    /// `_resolve_at_line`: `at` (cue gốc, mã câu hoặc `TimePoint`) thành `atLine` 0-based.
    fn resolve_at_line(&self, at: &PyValue, scene_start: i64, orig_start: Option<i64>) -> R<i64> {
        match at {
            PyValue::TimePoint(p) => Ok((p.cue - scene_start).max(0)),
            PyValue::Str(s) => {
                let u = self.audio.utterance(&UtteranceRef::Id(s.clone()))?;
                Ok((u.cue - scene_start).max(0))
            }
            PyValue::Int(i) => {
                if let Some(os) = orig_start {
                    if self.by_old.contains_key(i) {
                        return self.line_index(os, *i);
                    }
                }
                Ok((i - scene_start).max(0))
            }
            _ => Ok(0),
        }
    }

    /// `_resolve_ink_times`: đổi `anchor_ref` của ink thành `cue` tương đối (giây).
    fn resolve_ink_times(&self, ink: &PyValue, anchor: Option<&TimeAnchor>) -> R<PyValue> {
        let scene_start_s = anchor.map_or(0.0, |a| a.start_s);
        let mut out = ink.clone(); // CLONE_REASON: Python deep-copy `ink` trước khi ghi.
        let items: Vec<&mut PyValue> = match &mut out {
            PyValue::List(v) => v.iter_mut().collect(),
            other => vec![other],
        };
        for item in items {
            let PyValue::Dict(ik) = item else { continue };
            let Some(PyValue::Dict(ref_dict)) = ik.get("anchor_ref").cloned() else {
                continue;
            };
            let mut rd = ref_dict;
            let abs_s = if let Some(v) = rd.get("abs_s") {
                py_float(v)?
            } else if let Some(uid) = rd.get("utterance_id").and_then(PyValue::as_str) {
                let off = match rd.get("offset_s") {
                    Some(v) => py_float(v)?,
                    None => 0.0,
                };
                let pt = self.audio.at(&UtteranceRef::Id(uid.to_owned()), off)?; // CLONE_REASON: khoá tra cứu.
                rd.insert("abs_s", PyValue::Float(pt.abs_s));
                rd.insert("cue", PyValue::Int(pt.cue));
                pt.abs_s
            } else {
                continue;
            };
            ik.insert("anchor_ref", PyValue::Dict(rd.clone())); // CLONE_REASON: ghi lại bản đã cập nhật.
            ik.insert(
                "cue",
                PyValue::Float(py_round((abs_s - scene_start_s).max(0.0), 3)),
            );
        }
        Ok(out)
    }

    fn sprite_for(&self, sprite: &str) -> R<String> {
        resolve_sprite(
            self.fs,
            &self.public_dir,
            &self.outfits,
            &self.outfit,
            sprite,
        )
    }

    fn sprite_ctx(&self) -> SpriteCtx<'_> {
        SpriteCtx {
            presets: &self.presets,
            outfits: &self.outfits,
            fs: self.fs,
            public_dir: &self.public_dir,
        }
    }

    /// `vn(...)`: một cảnh VN trên các cue gốc `[cue..until]` hoặc theo `anchor`.
    ///
    /// # Errors
    ///
    /// Lỗi tra cứu cue/mã câu (`PyKeyError`, `PyValueError`), đầu vào sai kiểu (`PyTypeError`).
    pub fn vn(&self, a: &VnArgs) -> R<PyValue> {
        let (start_new, end_new, resolved) = self.resolve_anchor_and_cues(
            a.cue.as_ref(),
            a.until.as_ref(),
            a.anchor.as_ref(),
            a.trigger_line_cut.as_ref(),
            a.trigger_red_circle.as_ref(),
        )?;
        let orig_start = match (&a.anchor, &a.cue) {
            (None, Some(CueRef::Orig(c))) => Some(*c),
            _ => None,
        };
        let bg = match &a.bg {
            Some(b) if b.truthy() => b.clone(), // CLONE_REASON: nền trả ra scene.
            _ => self.default_bg.clone(),       // CLONE_REASON: như trên.
        };
        let hide = a.hide_sprite || a.sprite.is_none();
        let izumi_sprite = match (&a.sprite, hide) {
            (Some(sp), false) => Some(self.sprite_for(sp)?),
            _ => None,
        };

        let mut dm_by_new: BTreeMap<i64, PyValue> = BTreeMap::new();
        for (k, v) in &a.danmaku {
            let target = self.key_target(k)?;
            dm_by_new.insert(target, v.clone()); // CLONE_REASON: giữ giá trị vào bảng.
        }
        let mut bub_by_new: BTreeMap<i64, PyValue> = BTreeMap::new();
        for (k, v) in &a.bubbles {
            let target = self.key_target(k)?;
            bub_by_new.insert(target, v.clone()); // CLONE_REASON: như trên.
        }

        let mut ls = Vec::new();
        for i in start_new..=end_new {
            let raw = self.line_at(i)?;
            let mut d = PyDict::new();
            d.insert("who", PyValue::Str(raw.who.clone())); // CLONE_REASON: dòng dựng ra scene.
            d.insert("text", PyValue::Str(raw.text.clone())); // CLONE_REASON: như trên.
            d.insert("vi", PyValue::Str(raw.vi.clone())); // CLONE_REASON: như trên.
            if !hide {
                if self.presets.cast.contains_key(&raw.who) {
                    d.insert(
                        "sprite",
                        PyValue::Str(cast(&self.presets, &raw.who, &raw.text)?),
                    );
                } else {
                    d.insert("sprite", opt_str(izumi_sprite.as_deref()));
                }
            }
            if let Some(v) = dm_by_new.get(&i) {
                let items: Vec<PyValue> = match v {
                    PyValue::List(xs) => xs.clone(), // CLONE_REASON: duyệt danh sách mục.
                    other => vec![other.clone()],    // CLONE_REASON: như trên.
                };
                let mut entries = Vec::new();
                for (j, item) in items.iter().enumerate() {
                    let pair = unpack_exact(item, 2)?;
                    let mut e = PyDict::new();
                    e.insert("word", pair[0].clone()); // CLONE_REASON: giá trị thô của mục.
                    e.insert("meaning", pair[1].clone()); // CLONE_REASON: như trên.
                    e.insert("lane", PyValue::Int((j % 2) as i64));
                    entries.push(PyValue::Dict(e));
                }
                d.insert("danmaku", PyValue::List(entries));
            }
            if let Some(b) = bub_by_new.get(&i) {
                let bubble = match b {
                    PyValue::Dict(_) => b.clone(), // CLONE_REASON: giữ nguyên dict bong bóng.
                    other => {
                        let mut e = PyDict::new();
                        e.insert("word", py_index(other, 0)?.into_owned());
                        e.insert("meaning", py_index(other, 1)?.into_owned());
                        PyValue::Dict(e)
                    }
                };
                d.insert("bubble", bubble);
            }
            ls.push(PyValue::Dict(d));
        }

        let mut s = PyDict::new();
        s.insert("template", PyValue::Str("vn".to_owned()));
        s.insert("cue", PyValue::Int(start_new));
        s.insert("until_cue", PyValue::Int(end_new));
        s.insert("background", bg);
        s.insert("lines", PyValue::List(ls));
        if hide {
            s.insert("hide_sprite", PyValue::Bool(true));
        } else {
            s.insert("sprite", opt_str(izumi_sprite.as_deref()));
        }
        if let Some(anchor) = &resolved {
            if a.anchor.is_some() || a.trigger_line_cut.is_some() || a.trigger_red_circle.is_some()
            {
                s.insert("anchor", PyValue::Dict(anchor.to_dict()));
            }
        }

        if let Some(board) = a.board.as_ref().filter(|b| b.truthy()) {
            s.insert("board", self.copy_board(board, start_new, orig_start)?);
        }
        if let Some(ink) = a.ink.as_ref().filter(|x| x.truthy()) {
            s.insert("ink", self.resolve_ink_times(ink, resolved.as_ref())?);
        }
        if let Some(v) = a.camera.as_ref().filter(|x| x.truthy()) {
            s.insert("camera", v.clone()); // CLONE_REASON: giá trị thô đi vào scene.
        }
        if let Some(v) = a.choice.as_ref().filter(|x| x.truthy()) {
            s.insert("choice", v.clone()); // CLONE_REASON: như trên.
        }
        if let Some(v) = a.accent.as_ref().filter(|x| x.truthy()) {
            s.insert("accent", v.clone()); // CLONE_REASON: như trên.
        }
        if let Some(v) = a.overlay.as_ref().filter(|x| x.truthy()) {
            s.insert("overlay", v.clone()); // CLONE_REASON: như trên.
        }
        if let Some(v) = a.sfx.as_ref().filter(|x| x.truthy()) {
            s.insert("sfx", v.clone()); // CLONE_REASON: như trên.
        }
        if let Some(at) = &a.accent_at {
            let base = resolved.as_ref().map_or(0.0, |r| r.start_s);
            let v = match at {
                AccentAt::Point(p) => PyValue::Float(p.relative_to(base)),
                AccentAt::Uid(u) => PyValue::Float(
                    self.audio
                        .at(&UtteranceRef::Id(u.clone()), 0.0)?
                        .relative_to(base),
                ),
                AccentAt::Raw(v) => v.clone(), // CLONE_REASON: giá trị thô đi vào scene.
            };
            s.insert("accent_at", v);
        }
        if let Some(d) = a.accent_duration {
            s.insert("accent_duration", PyValue::Float(d));
        }
        if let Some(v) = &a.accent_pos {
            s.insert("accent_pos", v.clone()); // CLONE_REASON: giá trị thô đi vào scene.
        }
        Ok(PyValue::Dict(s))
    }

    fn key_target(&self, k: &KeyRef) -> R<i64> {
        match k {
            KeyRef::Uid(u) => Ok(self
                .audio
                .utterance(&UtteranceRef::Id(u.clone()))? // CLONE_REASON: khoá tra cứu.
                .cue),
            KeyRef::Orig(c) => {
                if self.by_old.contains_key(c) {
                    self.n(*c)
                } else {
                    Ok(*c)
                }
            }
        }
    }

    /// Sao chép `board` và đổi `at`/`answerAt`/`marks[].at` thành `atLine`/`answerLine` (khoá cũ bị bỏ).
    fn copy_board(&self, board: &PyValue, start_new: i64, orig_start: Option<i64>) -> R<PyValue> {
        let mut b = board.clone(); // CLONE_REASON: Python deep-copy `board` trước khi sửa.
        let PyValue::Dict(bd) = &mut b else {
            return Ok(b);
        };
        for key in ["rows", "kaiwa", "drills", "photos"] {
            let Some(PyValue::List(rows)) = bd.get(key).cloned() else {
                continue;
            };
            let mut new_rows = Vec::with_capacity(rows.len());
            for r in rows {
                let PyValue::Dict(mut rd) = r else {
                    new_rows.push(r);
                    continue;
                };
                if let Some(at) = rd.remove("at") {
                    let line = self.resolve_at_line(&at, start_new, orig_start)?;
                    rd.insert("atLine", PyValue::Int(line));
                }
                if let Some(at) = rd.remove("answerAt") {
                    let line = self.resolve_at_line(&at, start_new, orig_start)?;
                    rd.insert("answerLine", PyValue::Int(line));
                }
                new_rows.push(PyValue::Dict(rd));
            }
            bd.insert(key, PyValue::List(new_rows));
        }
        if let Some(PyValue::Dict(doc)) = bd.get("document").cloned() {
            let mut doc = doc;
            if let Some(PyValue::List(marks)) = doc.get("marks").cloned() {
                let mut new_marks = Vec::with_capacity(marks.len());
                for m in marks {
                    let PyValue::Dict(mut md) = m else {
                        new_marks.push(m);
                        continue;
                    };
                    if let Some(at) = md.remove("at") {
                        let line = self.resolve_at_line(&at, start_new, orig_start)?;
                        md.insert("atLine", PyValue::Int(line));
                    }
                    new_marks.push(PyValue::Dict(md));
                }
                doc.insert("marks", PyValue::List(new_marks));
            }
            bd.insert("document", PyValue::Dict(doc));
        }
        Ok(b)
    }

    /// `practice(...)`: câu trắc nghiệm trên khoảng cue.
    ///
    /// # Errors
    ///
    /// Như [`Lesson::vn`] cho phần tra cứu cue.
    #[expect(clippy::too_many_arguments, reason = "khớp chữ ký Python practice()")]
    pub fn practice(
        &self,
        cue: Option<&CueRef>,
        until: Option<&CueRef>,
        question: &str,
        options: Vec<PyValue>,
        answer: PyValue,
        explain: &str,
        delay: PyValue,
        title: &str,
        think: PyValue,
        anchor: Option<&AnchorArg>,
    ) -> R<PyValue> {
        let (start_new, end_new, resolved) =
            self.resolve_anchor_and_cues(cue, until, anchor, None, None)?;
        let mut s = PyDict::new();
        s.insert("template", PyValue::Str("practice".to_owned()));
        s.insert("cue", PyValue::Int(start_new));
        s.insert("until_cue", PyValue::Int(end_new));
        s.insert("title", PyValue::Str(title.to_owned())); // CLONE_REASON: chuỗi thuộc scene.
        s.insert("question", PyValue::Str(question.to_owned())); // CLONE_REASON: như trên.
        s.insert("options", PyValue::List(options));
        s.insert("answer", answer);
        s.insert("think", think);
        s.insert("delay", delay);
        s.insert("explain", PyValue::Str(explain.to_owned())); // CLONE_REASON: như trên.
        if let (Some(a), Some(_)) = (&resolved, anchor) {
            s.insert("anchor", PyValue::Dict(a.to_dict()));
        }
        Ok(PyValue::Dict(s))
    }

    /// `dialogue(...)`: khung hội thoại (không sprite).
    ///
    /// # Errors
    ///
    /// Như [`Lesson::vn`] cho phần tra cứu cue.
    #[expect(clippy::too_many_arguments, reason = "khớp chữ ký Python dialogue()")]
    pub fn dialogue(
        &self,
        cue: Option<&CueRef>,
        until: Option<&CueRef>,
        background: Option<PyValue>,
        title: Option<&str>,
        layout: &str,
        hide_sprite: bool,
        anchor: Option<&AnchorArg>,
    ) -> R<PyValue> {
        let (start_new, end_new, resolved) =
            self.resolve_anchor_and_cues(cue, until, anchor, None, None)?;
        let mut ls = Vec::new();
        for i in start_new..=end_new {
            let raw = self.line_at(i)?;
            let mut d = PyDict::new();
            d.insert("who", PyValue::Str(raw.who.clone())); // CLONE_REASON: dòng dựng ra scene.
            d.insert("text", PyValue::Str(raw.text.clone())); // CLONE_REASON: như trên.
            d.insert("vi", PyValue::Str(raw.vi.clone())); // CLONE_REASON: như trên.
            d.insert("cue", PyValue::Int(i));
            ls.push(PyValue::Dict(d));
        }
        let mut s = PyDict::new();
        s.insert("template", PyValue::Str("dialogue".to_owned()));
        s.insert("cue", PyValue::Int(start_new));
        s.insert("until_cue", PyValue::Int(end_new));
        s.insert("lines", PyValue::List(ls));
        s.insert("layout", PyValue::Str(layout.to_owned())); // CLONE_REASON: chuỗi thuộc scene.
        if let Some(bg) = background.filter(PyValue::truthy) {
            s.insert("background", bg);
        }
        if let Some(t) = title.filter(|t| !t.is_empty()) {
            s.insert("title", PyValue::Str(t.to_owned())); // CLONE_REASON: chuỗi thuộc scene.
        }
        if hide_sprite {
            s.insert("hide_sprite", PyValue::Bool(true));
        }
        if let (Some(a), Some(_)) = (&resolved, anchor) {
            s.insert("anchor", PyValue::Dict(a.to_dict()));
        }
        Ok(PyValue::Dict(s))
    }

    /// `conv(d, ...)`: gắn `cue`/`until_cue` (và tuỳ chọn `anchor`) vào một dict cảnh có sẵn.
    ///
    /// # Errors
    ///
    /// Lỗi tra cứu cue hoặc tra cứu sprite/mốc thời gian.
    pub fn conv(&self, mut d: PyDict, opts: &ConvArgs) -> R<PyValue> {
        let (start_new, end_new, resolved) = self.resolve_anchor_and_cues(
            opts.cue.as_ref(),
            opts.until.as_ref(),
            opts.anchor.as_ref(),
            opts.trigger_line_cut.as_ref(),
            opts.trigger_red_circle.as_ref(),
        )?;
        d.insert("cue", PyValue::Int(start_new));
        d.insert("until_cue", PyValue::Int(end_new));
        if opts.hide_sprite {
            d.insert("hide_sprite", PyValue::Bool(true));
            d.remove("sprite");
            d.remove("lineSprites");
        }
        let template_is_dialogue =
            matches!(d.get("template"), Some(PyValue::Str(t)) if t == "dialogue");
        let hidden = matches!(d.get("hide_sprite"), Some(v) if v.truthy());
        if !hidden
            && !template_is_dialogue
            && !d.contains_key("lineSprites")
            && !self.lines.is_empty()
            && 0 <= start_new
            && start_new <= end_new
            && end_new < self.lines.len() as i64
            && (start_new..=end_new)
                .any(|i| self.presets.cast.contains_key(&self.lines[i as usize].who))
        {
            let base_sp = match d.get("sprite") {
                Some(v) if v.truthy() => v.clone(), // CLONE_REASON: sprite gốc của scene.
                _ => PyValue::Str(self.sprite_for("explaining.png")?),
            };
            let mut sprites = Vec::new();
            for i in start_new..=end_new {
                let raw = &self.lines[i as usize];
                if self.presets.cast.contains_key(&raw.who) {
                    sprites.push(PyValue::Str(cast(&self.presets, &raw.who, &raw.text)?));
                } else {
                    sprites.push(base_sp.clone()); // CLONE_REASON: sprite nền dùng chung.
                }
            }
            d.insert("lineSprites", PyValue::List(sprites));
        }
        if let Some(a) = &resolved {
            if opts.anchor.is_some()
                || opts.trigger_line_cut.is_some()
                || opts.trigger_red_circle.is_some()
            {
                d.insert("anchor", PyValue::Dict(a.to_dict()));
            }
        }
        if let Some(ink) = &opts.ink {
            d.insert("ink", self.resolve_ink_times(ink, resolved.as_ref())?);
        }
        if let Some(v) = &opts.overlay {
            d.insert("overlay", v.clone()); // CLONE_REASON: giá trị thô đi vào scene.
        }
        if let Some(v) = &opts.sfx {
            d.insert("sfx", v.clone()); // CLONE_REASON: như trên.
        }
        if let Some(v) = &opts.accent {
            d.insert("accent", v.clone()); // CLONE_REASON: như trên.
        }
        if let Some(at) = &opts.accent_at {
            let base = resolved.as_ref().map_or(0.0, |r| r.start_s);
            let v = match at {
                AccentAt::Point(p) => PyValue::Float(p.relative_to(base)),
                AccentAt::Uid(u) => PyValue::Float(
                    self.audio
                        .at(&UtteranceRef::Id(u.clone()), 0.0)?
                        .relative_to(base),
                ),
                AccentAt::Raw(v) => v.clone(), // CLONE_REASON: giá trị thô đi vào scene.
            };
            d.insert("accent_at", v);
        }
        if let Some(v) = opts.accent_duration {
            d.insert("accent_duration", PyValue::Float(v));
        }
        if let Some(v) = &opts.accent_pos {
            d.insert("accent_pos", v.clone()); // CLONE_REASON: như trên.
        }
        Ok(PyValue::Dict(d))
    }

    /// `intro(...)`: dữ liệu intro. Ghi `<bài>.intro.json` qua [`Lesson::card_file`] khi `save=True`.
    ///
    /// # Errors
    ///
    /// Lỗi tra cứu sprite theo trang phục.
    pub fn intro(
        &self,
        title: &str,
        subtitle: &str,
        text: &str,
        translation: &str,
        sprite: &str,
        video_bg: &str,
    ) -> R<PyValue> {
        self.scene_card(
            "intro",
            title,
            subtitle,
            text,
            translation,
            sprite,
            video_bg,
        )
    }

    /// `outro(...)`: dữ liệu outro. Ghi `<bài>.outro.json` qua [`Lesson::card_file`] khi `save=True`.
    ///
    /// # Errors
    ///
    /// Lỗi tra cứu sprite theo trang phục.
    pub fn outro(
        &self,
        title: &str,
        subtitle: &str,
        text: &str,
        translation: &str,
        sprite: &str,
        video_bg: &str,
    ) -> R<PyValue> {
        self.scene_card(
            "outro",
            title,
            subtitle,
            text,
            translation,
            sprite,
            video_bg,
        )
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "khớp chữ ký Python của intro/outro"
    )]
    fn scene_card(
        &self,
        kind: &str,
        title: &str,
        subtitle: &str,
        text: &str,
        translation: &str,
        sprite: &str,
        video_bg: &str,
    ) -> R<PyValue> {
        let mut d = PyDict::new();
        d.insert("scene_type", PyValue::Str(kind.to_owned()));
        d.insert("avatar", PyValue::Str("izumi-vn".to_owned()));
        d.insert("sprite", PyValue::Str(self.sprite_for(sprite)?));
        d.insert("video_bg", PyValue::Str(video_bg.to_owned()));
        d.insert("subtitle", PyValue::Str(subtitle.to_owned())); // CLONE_REASON: chuỗi thuộc scene.
        d.insert("title", PyValue::Str(title.to_owned())); // CLONE_REASON: như trên.
        d.insert("text", PyValue::Str(text.to_owned())); // CLONE_REASON: như trên.
        d.insert("translation", PyValue::Str(translation.to_owned())); // CLONE_REASON: như trên.
        d.insert("speaker", PyValue::Int(SPEAKER_IZUMI));
        Ok(PyValue::Dict(d))
    }

    /// `compile(scenes, aspect, auto_enrich)`: enrichment rồi bố cục theo tỷ lệ, trả payload `visuals.json`.
    ///
    /// # Errors
    ///
    /// Lỗi enrichment hoặc bố cục (`LayoutSolver`), như Python.
    pub fn compile(&self, scenes: &PyValue, opts: &CompileOpts) -> R<PyValue> {
        let audio_ref: Option<&dyn EnrichAudio> = if self.lines.is_empty() {
            None
        } else {
            Some(&self.audio)
        };
        let mut work = if opts.auto_enrich {
            enrichment::enrich_scenes(scenes, &self.outfit, audio_ref, &self.sprite_ctx())?
        } else {
            scenes.clone() // CLONE_REASON: Python deep-copy `scenes` khi không enrich.
        };
        if let PyValue::List(items) = &mut work {
            for sc in items.iter_mut() {
                let PyValue::Dict(sd) = sc else { continue };
                match sd.get("ink").cloned() {
                    Some(PyValue::Dict(mut ik)) => {
                        ik.remove("anchor_ref");
                        sd.insert("ink", PyValue::Dict(ik));
                    }
                    Some(PyValue::List(mut iks)) => {
                        for ik in iks.iter_mut() {
                            if let PyValue::Dict(d) = ik {
                                d.remove("anchor_ref");
                            }
                        }
                        sd.insert("ink", PyValue::List(iks));
                    }
                    _ => {}
                }
            }
        }
        let solved = LayoutSolver::new(&opts.aspect)?.solve_scenes(&work)?;
        let mut payload = PyDict::new();
        payload.insert("schema_version", PyValue::Int(2));
        payload.insert("aspect", PyValue::Str(opts.aspect.clone())); // CLONE_REASON: chuỗi thuộc payload.
        payload.insert("scenes", PyValue::List(solved));
        if let Some(src) = self
            .audio
            .source_path
            .as_deref()
            .filter(|_| !self.lines.is_empty())
        {
            let base = Path::new(src)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            payload.insert("audio_manifest", PyValue::Str(base));
        }
        Ok(PyValue::Dict(payload))
    }
}

/// Đối số của [`Lesson::conv`].
#[derive(Debug, Clone, Default)]
pub struct ConvArgs {
    /// `cue`.
    pub cue: Option<CueRef>,
    /// `until`.
    pub until: Option<CueRef>,
    /// `anchor=`.
    pub anchor: Option<AnchorArg>,
    /// `trigger_line_cut=`.
    pub trigger_line_cut: Option<TriggerArg>,
    /// `trigger_red_circle=`.
    pub trigger_red_circle: Option<TriggerArg>,
    /// `ink` (`is not None`, như Python `conv`).
    pub ink: Option<PyValue>,
    /// `overlay`.
    pub overlay: Option<PyValue>,
    /// `sfx`.
    pub sfx: Option<PyValue>,
    /// `accent`.
    pub accent: Option<PyValue>,
    /// `accent_at`.
    pub accent_at: Option<AccentAt>,
    /// `accent_duration`.
    pub accent_duration: Option<f64>,
    /// `accent_pos`.
    pub accent_pos: Option<PyValue>,
    /// `hide_sprite`.
    pub hide_sprite: bool,
}

fn opt_str(s: Option<&str>) -> PyValue {
    match s {
        Some(v) => PyValue::Str(v.to_owned()), // CLONE_REASON: chuỗi thuộc scene.
        None => PyValue::None,
    }
}

impl EnrichAudio for AudioManifest {
    fn utterance(&self, index: i64) -> Option<enrichment::Utterance> {
        self.utterance(&UtteranceRef::Cue(index))
            .ok()
            .map(|u| enrichment::Utterance {
                id: u.id.clone(), // CLONE_REASON: enrichment sở hữu mã câu.
                start_s: u.start_s,
            })
    }
}

/// Tệp do `save`, `intro`/`outro` (khi `save=True`) hoặc `short` ghi: tên tương đối với thư mục bài.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutFile {
    /// Tên file trong thư mục bài, ví dụ `bai.visuals.json`.
    pub name: String,
    /// Nội dung đúng như `json.dump(..., indent=2, ensure_ascii=False)` (không có dòng mới cuối).
    pub text: String,
}

/// Đối số `span` của [`Lesson::custom_scene`].
#[derive(Debug, Clone)]
pub enum SceneSpan {
    /// `(start, end)`: hai cue gốc hoặc mã câu.
    Pair(CueRef, CueRef),
    /// Một cue gốc hoặc mã câu.
    Single(CueRef),
    /// `TimeAnchor` đã giải (`L.audio.span(...)`).
    Anchor(TimeAnchor),
}

/// Đối số của [`Lesson::custom_scene`] (khớp chữ ký Python).
#[derive(Debug, Clone)]
pub struct CustomSceneArgs {
    /// `id`.
    pub id: String,
    /// `component`: tên PascalCase của file `custom_scenes/<component>.tsx`.
    pub component: String,
    /// `span`.
    pub span: SceneSpan,
    /// `props`.
    pub props: Option<PyValue>,
    /// `caption_safe`.
    pub caption_safe: bool,
    /// `allow_static`.
    pub allow_static: bool,
    /// `background`; `None` hoặc rỗng thì lấy nền mặc định của trang phục.
    pub background: Option<PyValue>,
    /// `hide_sprite`.
    pub hide_sprite: bool,
    /// `overlay`.
    pub overlay: Option<PyValue>,
    /// `accent`.
    pub accent: Option<String>,
    /// `notes`.
    pub notes: Option<String>,
}

/// Đối số `grammar` của [`Lesson::short`] (dict Python giữ nguyên thứ tự khóa).
pub type GrammarSpec = PyDict;

/// Tùy chọn của [`Lesson::save`] (khớp chữ ký Python).
#[derive(Debug, Clone)]
pub struct SaveOpts {
    /// `check`.
    pub check: bool,
    /// `strict`.
    pub strict: bool,
    /// `auto_enrich`.
    pub auto_enrich: bool,
    /// `aspect`.
    pub aspect: String,
    /// `emit_short` hoặc `OPENCUT_SHORT=1` (caller đọc môi trường, thư viện không đọc).
    pub emit_short: bool,
}

impl Default for SaveOpts {
    fn default() -> Self {
        Self {
            check: true,
            strict: false,
            auto_enrich: true,
            aspect: "16:9".to_owned(),
            emit_short: false,
        }
    }
}

/// Kết quả [`Lesson::save`]: `visuals.json` và (nếu có) `visuals_9x16.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveOutput {
    /// `<bài>.visuals.json`.
    pub main: OutFile,
    /// `<bài>.visuals_9x16.json` khi `emit_short`.
    pub short: Option<OutFile>,
}

/// `re.match(r"^[A-Z][A-Za-z0-9]*$", s)`.
fn is_pascal_identifier(s: &str) -> bool {
    let mut chars = s.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_uppercase())
        && chars.all(|c| c.is_ascii_alphanumeric())
}

/// Lấy cue gốc của một tuple ví dụ `(text, translation, cue)`.
fn example_cue(item: &PyValue) -> R<i64> {
    let parts = unpack_exact(item, 3)?;
    parts[2]
        .as_int_strict()
        .ok_or_else(|| VislibError::PyTypeError {
            py_type: "TypeError",
            context: "cue ví dụ phải là số nguyên".to_owned(),
        })
}

fn dict_req<'d>(d: &'d PyDict, key: &str) -> R<&'d PyValue> {
    d.get(key)
        .ok_or_else(|| VislibError::PyKeyError(py_repr_str(key)))
}

impl<'a> Lesson<'a> {
    /// Gán thư mục bài (`Lesson.dir`): nơi `custom_scenes/` nằm.
    #[must_use]
    pub fn with_dir(mut self, dir: PathBuf) -> Self {
        self.dir = dir;
        self
    }

    /// Gán tham số kiểm (`_FALLBACK_BG_DIR`, `ACCENTS`) đọc lúc import ở Python.
    #[must_use]
    pub fn with_check_env(mut self, fallback_bg_dir: PathBuf, accents: Vec<String>) -> Self {
        self.fallback_bg_dir = fallback_bg_dir;
        self.accents = accents;
        self
    }

    /// `custom_scene(...)`: dựng một cảnh tham chiếu `custom_scenes/<component>.tsx`.
    ///
    /// Lane luôn là `creative` (không đọc `project.yaml`, xem báo cáo PR 2).
    ///
    /// # Errors
    ///
    /// [`VislibError::PyValueError`] khi `component` không phải PascalCase;
    /// [`VislibError::Io`] (`NotFound`) khi thiếu file `custom_scenes/<component>.tsx` (đúng chữ hoa/thường);
    /// [`VislibError::Unsupported`] khi `span` là `TimePoint` (chưa port, xem báo cáo).
    pub fn custom_scene(&self, a: &CustomSceneArgs) -> R<PyValue> {
        if !is_pascal_identifier(&a.component) {
            return Err(VislibError::PyValueError(format!(
                "custom_scene component must be PascalCase identifier (got {})",
                py_repr_str(&a.component)
            )));
        }
        let custom_dir = self.dir.join("custom_scenes");
        let expected = format!("{}.tsx", a.component);
        // Thư mục bài là đĩa thật (Python: os.listdir), không đi qua đĩa tài nguyên dùng chung.
        let lesson_fs = crate::assets_fs::RealFs;
        let present = lesson_fs.is_dir(&custom_dir)
            && lesson_fs
                .list_dir(&custom_dir)
                .map(|names| names.contains(&expected))
                .unwrap_or(false);
        if !present {
            let path = custom_dir.join(&expected);
            return Err(VislibError::Io {
                source: std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    format!(
                        "Missing custom scene component (exact case required): {}",
                        path.display()
                    ),
                ),
                path,
            });
        }
        let (start_new, end_new, anchor) = match &a.span {
            SceneSpan::Pair(s, e) => {
                self.resolve_anchor_and_cues(Some(s), Some(e), None, None, None)?
            }
            SceneSpan::Single(s) => {
                self.resolve_anchor_and_cues(Some(s), None, None, None, None)?
            }
            SceneSpan::Anchor(t) => {
                let arg = AnchorArg::Resolved(t.clone()); // CLONE_REASON: `AnchorArg` sở hữu bản sao.
                self.resolve_anchor_and_cues(None, None, Some(&arg), None, None)?
            }
        };
        let mut d = PyDict::new();
        d.insert("template", PyValue::Str("custom_scene".to_owned()));
        d.insert("kind", PyValue::Str("custom_scene".to_owned()));
        d.insert("id", PyValue::Str(a.id.clone())); // CLONE_REASON: chuỗi thuộc scene.
        d.insert("lesson_id", PyValue::Str(self.name.clone())); // CLONE_REASON: như trên.
        d.insert("cue", PyValue::Int(start_new));
        d.insert("until_cue", PyValue::Int(end_new));
        d.insert("custom_component", PyValue::Str(a.component.clone())); // CLONE_REASON: như trên.
        let props = match &a.props {
            Some(p) if p.truthy() => p.clone(), // CLONE_REASON: deepcopy của Python.
            _ => PyValue::Dict(PyDict::new()),
        };
        d.insert("custom_props", props);
        d.insert("caption_safe", PyValue::Bool(a.caption_safe));
        d.insert("allow_static", PyValue::Bool(a.allow_static));
        let background = match &a.background {
            Some(b) if b.truthy() => b.clone(), // CLONE_REASON: nền trả ra scene.
            _ => self.default_bg.clone(),       // CLONE_REASON: như trên.
        };
        d.insert("background", background);
        if a.hide_sprite {
            d.insert("hide_sprite", PyValue::Bool(true));
        }
        if let Some(t) = &anchor {
            d.insert("anchor", PyValue::Dict(t.to_dict()));
        }
        if let Some(o) = &a.overlay {
            d.insert("overlay", o.clone()); // CLONE_REASON: deepcopy của Python.
        }
        if let Some(acc) = &a.accent {
            d.insert("accent", PyValue::Str(acc.clone())); // CLONE_REASON: như trên.
        }
        if let Some(n) = &a.notes {
            d.insert("notes", PyValue::Str(n.clone())); // CLONE_REASON: như trên.
        }
        Ok(PyValue::Dict(d))
    }

    /// `check(scenes, strict)`: kiểm guardrail. Trả lỗi và cảnh báo; `strict` và có lỗi thì báo lỗi như Python.
    ///
    /// # Errors
    ///
    /// [`VislibError::PyValueError`] khi `strict` và có lỗi kiểm (thông điệp như `ValueError` của Python).
    pub fn check(&self, scenes: &PyValue, strict: bool, check_assets: bool) -> R<Findings> {
        let mut data = PyDict::new();
        data.insert("scenes", scenes.clone()); // CLONE_REASON: `validate_visuals` nhận `PyValue` sở hữu.
        let data = PyValue::Dict(data);
        let opts = ValidateOptions {
            cue_count: if self.lines.is_empty() {
                None
            } else {
                Some(self.lines.len() as i64)
            },
            public_dir: &self.public_dir,
            check_assets,
            skip_asset_check: false,
            fallback_bg_dir: &self.fallback_bg_dir,
            lane: "creative",
            accents: &self.accents,
        };
        let findings = validate_visuals(&data, &opts, self.fs)?;
        if strict && !findings.errors.is_empty() {
            return Err(VislibError::PyValueError(format!(
                "vislib guardrail failed with {} error(s): {}",
                findings.errors.len(),
                findings.errors[0]
            )));
        }
        Ok(findings)
    }

    /// `save(scenes, check, strict, auto_enrich, aspect, emit_short)`: kiểm, dựng, trả nội dung các file cần ghi.
    ///
    /// Thư viện không ghi đĩa; caller ghi [`SaveOutput`] vào thư mục bài.
    ///
    /// # Errors
    ///
    /// Lỗi kiểm (khi `strict`), enrichment, bố cục, hoặc ghi JSON (`NaN`/`Infinity`).
    pub fn save(&self, scenes: &PyValue, opts: &SaveOpts) -> R<SaveOutput> {
        if opts.check {
            self.check(scenes, opts.strict, true)?;
        }
        let payload = self.compile(
            scenes,
            &CompileOpts {
                aspect: opts.aspect.clone(), // CLONE_REASON: tùy chọn dùng hai lần.
                auto_enrich: opts.auto_enrich,
            },
        )?;
        let main = OutFile {
            name: format!("{}.visuals.json", self.name),
            text: dumps_indent2(&payload)?,
        };
        let short = if opts.emit_short {
            let p = self.compile(
                scenes,
                &CompileOpts {
                    aspect: "9:16".to_owned(),
                    auto_enrich: opts.auto_enrich,
                },
            )?;
            Some(OutFile {
                name: format!("{}.visuals_9x16.json", self.name),
                text: dumps_indent2(&p)?,
            })
        } else {
            None
        };
        Ok(SaveOutput { main, short })
    }

    /// Ghi `<bài>.<kind>.json` cho intro/outro khi `save=True` (`kind` là `"intro"` hoặc `"outro"`).
    ///
    /// # Errors
    ///
    /// Lỗi ghi JSON (`NaN`/`Infinity`).
    pub fn card_file(&self, kind: &str, data: &PyValue) -> R<OutFile> {
        Ok(OutFile {
            name: format!("{}.{kind}.json", self.name),
            text: dumps_indent2(data)?,
        })
    }

    /// `short(L, start, grammar, examples, bg, sprite, examples_title)`: dựng `<bài>.short.visuals.json`.
    ///
    /// Trả về cue của grammar (`g["cue"]`, như Python) và file cần ghi.
    ///
    /// # Errors
    ///
    /// [`VislibError::PyValueError`] khi ví dụ bắt đầu trước grammar, hoặc mở đầu VN không kết thúc trước grammar;
    /// [`VislibError::PyKeyError`] khi thiếu khóa grammar hoặc cue không có trong `by_old`.
    pub fn short(
        &self,
        start: (i64, i64),
        grammar: &GrammarSpec,
        examples: &[PyValue],
        bg: &PyValue,
        sprite: &str,
        examples_title: Option<&str>,
    ) -> R<(i64, OutFile)> {
        let (a, b) = start;
        let first = examples.first().ok_or_else(|| VislibError::PyTypeError {
            py_type: "IndexError",
            context: "list index out of range".to_owned(),
        })?;
        let grammar_cue =
            dict_req(grammar, "cue")?
                .as_int_strict()
                .ok_or_else(|| VislibError::PyTypeError {
                    py_type: "TypeError",
                    context: "cue grammar phải là số nguyên".to_owned(),
                })?;
        if example_cue(first)? < grammar_cue {
            return Err(VislibError::PyValueError(format!(
                "short(): examples start at cue {}, before the grammar cue {grammar_cue}",
                example_cue(first)?
            )));
        }
        if b >= grammar_cue {
            return Err(VislibError::PyValueError(format!(
                "short(): opening VN span ({a}..{b}) must end before grammar cue {grammar_cue}"
            )));
        }
        let mut lines = Vec::new();
        for o in a..=b {
            for &i in self.by_old_get(o)? {
                let ln = self.line_at(i)?;
                let who = if ln.who == "いずみ先生" {
                    "いずみ先生{せんせい}".to_owned()
                } else {
                    ln.who.clone() // CLONE_REASON: entry sở hữu tên vai.
                };
                let mut entry = PyDict::new();
                entry.insert("cue", PyValue::Int(i));
                entry.insert("who", PyValue::Str(who));
                entry.insert("text", PyValue::Str(ln.text.clone())); // CLONE_REASON: như trên.
                entry.insert("vi", PyValue::Str(ln.vi.clone())); // CLONE_REASON: như trên.
                if self.presets.cast.contains_key(&ln.who) {
                    let sp = cast(&self.presets, &ln.who, &ln.text)?;
                    entry.insert("sprite", PyValue::Str(sp));
                }
                lines.push(PyValue::Dict(entry));
            }
        }
        let mut parts = Vec::new();
        for part in py_iter_of(dict_req(grammar, "parts")?)? {
            let p = unpack_exact(&part, 3)?;
            let mut pd = PyDict::new();
            pd.insert("text", p[0].clone()); // CLONE_REASON: giá trị thuộc scene.
            pd.insert("label", p[1].clone()); // CLONE_REASON: như trên.
            pd.insert("tone", p[2].clone()); // CLONE_REASON: như trên.
            parts.push(PyValue::Dict(pd));
        }
        let mut g = PyDict::new();
        g.insert("template", PyValue::Str("grammar".to_owned()));
        g.insert("cue", PyValue::Int(self.n(grammar_cue)?));
        g.insert("background", bg.clone()); // CLONE_REASON: nền thuộc scene.
        g.insert("title", dict_req(grammar, "title")?.clone()); // CLONE_REASON: như trên.
        g.insert("parts", PyValue::List(parts));
        let join = match grammar.get("join") {
            Some(v) => v.clone(), // CLONE_REASON: giá trị thuộc scene.
            None => PyValue::Str("+".to_owned()),
        };
        g.insert("join", join);
        if let Some(res) = grammar.get("result").filter(|v| v.truthy()) {
            let r = unpack_exact(res, 2)?;
            let mut rd = PyDict::new();
            rd.insert("text", r[0].clone()); // CLONE_REASON: giá trị thuộc scene.
            rd.insert("label", r[1].clone()); // CLONE_REASON: như trên.
            g.insert("result", PyValue::Dict(rd));
        }
        if let Some(note) = grammar.get("note").filter(|v| v.truthy()) {
            g.insert("note", note.clone()); // CLONE_REASON: giá trị thuộc scene.
        }
        let last = examples.last().ok_or_else(|| VislibError::PyTypeError {
            py_type: "IndexError",
            context: "list index out of range".to_owned(),
        })?;
        let mut items = Vec::new();
        for item in examples {
            let p = unpack_exact(item, 3)?;
            let mut idict = PyDict::new();
            idict.insert("text", p[0].clone()); // CLONE_REASON: giá trị thuộc scene.
            idict.insert("translation", p[1].clone()); // CLONE_REASON: như trên.
            idict.insert("cue", PyValue::Int(self.n(example_cue(item)?)?));
            items.push(PyValue::Dict(idict));
        }
        let mut ex = PyDict::new();
        ex.insert("template", PyValue::Str("examples".to_owned()));
        ex.insert("cue", PyValue::Int(self.n(example_cue(first)?)?));
        ex.insert("until_cue", PyValue::Int(self.e(example_cue(last)?)?));
        let title = match examples_title {
            Some(t) if !t.is_empty() => t,
            _ => "Ví dụ",
        };
        ex.insert("title", PyValue::Str(title.to_owned())); // CLONE_REASON: chuỗi thuộc scene.
        ex.insert("items", PyValue::List(items));
        let mut vn = PyDict::new();
        vn.insert("position", PyValue::Str("start".to_owned()));
        vn.insert("cue", PyValue::Int(self.n(a)?));
        vn.insert("until_cue", PyValue::Int(self.e(b)?));
        vn.insert("background", bg.clone()); // CLONE_REASON: nền thuộc scene.
        vn.insert("sprite", PyValue::Str(self.sprite_for(sprite)?));
        vn.insert("lines", PyValue::List(lines));
        let mut data = PyDict::new();
        data.insert(
            "scenes",
            PyValue::List(vec![PyValue::Dict(g), PyValue::Dict(ex)]),
        );
        data.insert("vn", PyValue::List(vec![PyValue::Dict(vn)]));
        let data = PyValue::Dict(data);
        let file = OutFile {
            name: format!("{}.short.visuals.json", self.name),
            text: dumps_indent2(&data)?,
        };
        Ok((self.n(grammar_cue)?, file))
    }
}

/// Lặp một list Python (lỗi `TypeError` nếu không phải list/tuple).
fn py_iter_of(value: &PyValue) -> R<Vec<PyValue>> {
    Ok(crate::py::py_iter(value)?.into_owned())
}
