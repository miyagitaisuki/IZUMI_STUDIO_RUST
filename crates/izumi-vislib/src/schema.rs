//! Schema `<bài>.visuals.json` (Chặng 4 · 4.1).
//!
//! Cấu trúc khớp `apps/opencut/apps/intro/src/lesson/types.ts`. Quy ước kiểu:
//! - Số nguyên dùng `i32` (ts-rs xuất `number`, không xuất `bigint`); số thực dùng `f64`.
//! - Enum dạng chuỗi (`tone`, `overlay.kind`, `sfx.kind`, `aspect`...) giữ là `String`:
//!   giá trị lạ phải được `validate` báo bằng thông điệp có ngữ cảnh, không bị lỗi parse trơ trọi.
//! - Mọi trường đều `Option` trừ những trường mà `validate.ts` coi là bắt buộc qua parse
//!   (`cue`, `scenes`). Luật "bắt buộc theo ngữ cảnh" nằm trong `validate`.
//! - Khóa lạ không làm hỏng parse; `validate` cảnh báo chúng theo danh sách khóa đã biết.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

/// Gốc của một file `visuals.json`.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
pub struct VisualsFile {
    pub schema_version: Option<i32>,
    pub aspect: Option<String>,
    pub audio_manifest: Option<String>,
    pub scenes: Vec<Scene>,
    /// Khối `vn` cấp gốc của định dạng cũ (53 file trong kho). Không còn dùng cho bài mới.
    pub vn: Option<Vec<LegacyVnBlock>>,
}

/// Một cảnh, phân biệt theo `template`.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(tag = "template", rename_all = "snake_case")]
pub enum Scene {
    Title(TitleScene),
    Grammar(GrammarScene),
    Compare(CompareScene),
    Chart(ChartScene),
    Dialogue(DialogueScene),
    /// Boxed: biến thể lớn nhất, tránh `large_enum_variant` (mọi cảnh đều nằm trong `Vec<Scene>`).
    Email(Box<EmailScene>),
    Image(ImageScene),
    Practice(PracticeScene),
    Examples(ExamplesScene),
    Vn(Box<VnScene>),
    CustomScene(CustomSceneSpec),
}

/// Trường chung của mọi cảnh (`Timing` trong `types.ts`), gộp vào từng template bằng `flatten`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
pub struct Timing {
    pub cue: i32,
    pub until_cue: Option<i32>,
    pub accent: Option<String>,
    pub accent_at: Option<f64>,
    pub accent_duration: Option<f64>,
    pub accent_pos: Option<Value>,
    pub background: Option<String>,
    pub sprite: Option<String>,
    #[serde(rename = "lineSprites")]
    pub line_sprites: Option<Vec<String>>,
    #[serde(rename = "listenerSprite")]
    pub listener_sprite: Option<String>,
    pub tone: Option<String>,
    pub hide_sprite: Option<bool>,
    pub anchor: Option<TimeAnchor>,
    pub overlay: Option<Overlay>,
    pub sfx: Option<Vec<SfxCue>>,
    /// Lược đồ thuộc line_cut (`validateInk`); đợt 1 chưa kiểm nội dung.
    pub ink: Option<Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
pub struct TimeAnchor {
    pub start_utterance: Option<String>,
    pub end_utterance: Option<String>,
    pub cue: Option<i32>,
    pub until_cue: Option<i32>,
    pub start_s: Option<f64>,
    pub end_s: Option<f64>,
    pub duration_s: Option<f64>,
    pub beats: Option<Vec<f64>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
pub struct Overlay {
    pub kind: Option<String>,
    pub opacity: Option<f64>,
    pub label: Option<String>,
    pub color: Option<String>,
    pub total: Option<i32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
pub struct SfxCue {
    pub kind: Option<String>,
    pub at_s: Option<f64>,
    pub source: Option<String>,
    pub utterance_id: Option<String>,
    pub duration_s: Option<f64>,
    pub at_reveal: Option<bool>,
}

/// `layout` của cảnh (trừ `dialogue`, dùng chuỗi `layout` và `layout_meta`).
#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
pub struct SceneLayoutMeta {
    pub aspect: Option<String>,
    pub strategy: Option<String>,
    pub font_scale: Option<f64>,
    pub has_furigana: Option<bool>,
    pub line_height_factor: Option<f64>,
    pub estimated_height_px: Option<f64>,
    pub safe_height_px: Option<f64>,
    pub split_index: Option<i32>,
    pub split_total: Option<i32>,
    pub focus_section: Option<String>,
    pub max_visible: Option<i32>,
    pub columns: Option<i32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
pub struct LabeledText {
    pub text: Option<String>,
    pub label: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
pub struct GrammarPart {
    pub text: Option<String>,
    pub label: Option<String>,
    pub tone: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
pub struct CompareSide {
    pub title: Option<String>,
    pub items: Option<Vec<String>>,
    pub tone: Option<String>,
    pub style: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
pub struct ChartItem {
    pub label: Option<String>,
    pub value: Option<f64>,
    pub tone: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
pub struct DialogueLine {
    pub who: Option<String>,
    pub text: Option<String>,
    pub side: Option<String>,
    pub vi: Option<String>,
    pub cue: Option<i32>,
}

/// Thân email là chuỗi hoặc object (`EmailBodyLine` trong `validate.ts`).
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(untagged)]
pub enum EmailBodyLine {
    Text(String),
    Line {
        tag: Option<String>,
        text: Option<String>,
        tone: Option<String>,
        #[serde(rename = "atLine")]
        at_line: Option<i32>,
    },
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
pub struct EmailCallout {
    pub badge: Option<String>,
    pub bad: Option<String>,
    pub good: Option<String>,
    pub note: Option<String>,
    pub tone: Option<String>,
}

/// Cửa sổ email. Dùng cho cảnh `email` (flatten) và cho `board.email` của `vn`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
pub struct EmailWindow {
    #[serde(rename = "windowTitle")]
    pub window_title: Option<String>,
    pub to: Option<String>,
    pub cc: Option<String>,
    pub subject: Option<String>,
    pub attachment: Option<String>,
    pub focus: Option<String>,
    pub badges: Option<BTreeMap<String, String>>,
    pub body: Option<Vec<EmailBodyLine>>,
    pub signature: Option<Vec<String>>,
    pub callout: Option<EmailCallout>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
pub struct ImageItem {
    pub src: Option<String>,
    pub caption: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
pub struct ExampleItem {
    pub text: Option<String>,
    pub translation: Option<String>,
    pub cue: Option<i32>,
    pub picture: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
pub struct Choice {
    pub question: Option<String>,
    pub options: Option<Vec<String>>,
    pub answer: Option<i32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
pub struct Bubble {
    pub word: Option<String>,
    pub meaning: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
pub struct Danmaku {
    pub word: Option<String>,
    pub meaning: Option<String>,
    pub lane: Option<i32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
pub struct VnLine {
    pub who: Option<String>,
    pub text: Option<String>,
    pub vi: Option<String>,
    pub sprite: Option<String>,
    /// Chỉ có ở khối `vn` cấp gốc (định dạng cũ).
    pub cue: Option<i32>,
    pub bubble: Option<Bubble>,
    pub danmaku: Option<Vec<Danmaku>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
pub struct BoardRow {
    pub jp: Option<String>,
    pub vi: Option<String>,
    pub icon: Option<String>,
    #[serde(rename = "atLine")]
    pub at_line: Option<i32>,
    pub to: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
pub struct KaiwaLine {
    pub who: Option<String>,
    pub text: Option<String>,
    pub vi: Option<String>,
    #[serde(rename = "atLine")]
    pub at_line: Option<i32>,
    pub side: Option<String>,
    pub emotion: Option<String>,
}

/// Một dòng luyện tập. Hai dạng cùng tồn tại trong kho: (`prompt`, `answer`) và (`word`, `tail`, `mode`).
#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
pub struct DrillItem {
    pub prompt: Option<String>,
    pub answer: Option<String>,
    pub word: Option<String>,
    pub tail: Option<String>,
    pub mode: Option<String>,
    #[serde(rename = "atLine")]
    pub at_line: Option<i32>,
    #[serde(rename = "answerLine")]
    pub answer_line: Option<i32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
pub struct DocLine {
    pub text: Option<String>,
    pub id: Option<String>,
    pub align: Option<String>,
    pub size: Option<String>,
    pub indent: Option<i32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
pub struct DocMark {
    pub target: Option<String>,
    pub label: Option<String>,
    #[serde(rename = "atLine")]
    pub at_line: Option<i32>,
}

/// Ô đóng dấu hoặc ô quyết định của tài liệu (`stamps`, `decision`).
#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
pub struct DocChoiceBox {
    pub id: Option<String>,
    pub labels: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
pub struct DocumentSpec {
    pub kind: Option<String>,
    pub lines: Option<Vec<DocLine>>,
    pub marks: Option<Vec<DocMark>>,
    pub stamps: Option<DocChoiceBox>,
    pub decision: Option<DocChoiceBox>,
}

/// Bảng phụ của cảnh `vn` (`board`).
#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
pub struct VnBoard {
    pub title: Option<String>,
    pub meaning: Option<String>,
    pub note: Option<String>,
    pub style: Option<String>,
    pub formula: Option<String>,
    pub reveal: Option<bool>,
    pub mode: Option<String>,
    pub template: Option<String>,
    pub image: Option<String>,
    pub join: Option<String>,
    pub result: Option<LabeledText>,
    pub parts: Option<Vec<GrammarPart>>,
    pub left: Option<CompareSide>,
    pub right: Option<CompareSide>,
    pub rows: Option<Vec<BoardRow>>,
    pub kaiwa: Option<Vec<KaiwaLine>>,
    pub drills: Option<Vec<DrillItem>>,
    pub document: Option<DocumentSpec>,
    pub email: Option<EmailWindow>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
pub struct TitleScene {
    #[serde(flatten)]
    pub timing: Timing,
    pub title: Option<String>,
    pub subtitle: Option<String>,
    pub badge: Option<String>,
    pub layout: Option<SceneLayoutMeta>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
pub struct GrammarScene {
    #[serde(flatten)]
    pub timing: Timing,
    pub title: Option<String>,
    pub parts: Option<Vec<GrammarPart>>,
    pub join: Option<String>,
    pub result: Option<LabeledText>,
    pub note: Option<String>,
    pub layout: Option<SceneLayoutMeta>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
pub struct CompareScene {
    #[serde(flatten)]
    pub timing: Timing,
    pub title: Option<String>,
    pub left: Option<CompareSide>,
    pub right: Option<CompareSide>,
    pub layout: Option<SceneLayoutMeta>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
pub struct ChartScene {
    #[serde(flatten)]
    pub timing: Timing,
    pub title: Option<String>,
    pub kind: Option<String>,
    pub items: Option<Vec<ChartItem>>,
    pub highlight: Option<i32>,
    pub unit: Option<String>,
    pub layout: Option<SceneLayoutMeta>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
pub struct DialogueScene {
    #[serde(flatten)]
    pub timing: Timing,
    pub title: Option<String>,
    pub lines: Option<Vec<DialogueLine>>,
    /// Dialogue dùng chuỗi `layout` (`"bubbles"` | `"timeline"`), không phải object.
    pub layout: Option<String>,
    pub layout_meta: Option<SceneLayoutMeta>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
pub struct EmailScene {
    #[serde(flatten)]
    pub timing: Timing,
    pub title: Option<String>,
    #[serde(flatten)]
    pub window: EmailWindow,
    pub layout: Option<SceneLayoutMeta>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
pub struct ImageScene {
    #[serde(flatten)]
    pub timing: Timing,
    pub title: Option<String>,
    pub images: Option<Vec<ImageItem>>,
    pub note: Option<String>,
    pub layout: Option<SceneLayoutMeta>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
pub struct PracticeScene {
    #[serde(flatten)]
    pub timing: Timing,
    pub title: Option<String>,
    pub question: Option<String>,
    pub options: Option<Vec<String>>,
    pub answer: Option<i32>,
    pub think: Option<f64>,
    pub explain: Option<String>,
    pub delay: Option<f64>,
    pub layout: Option<SceneLayoutMeta>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
pub struct ExamplesScene {
    #[serde(flatten)]
    pub timing: Timing,
    pub title: Option<String>,
    pub items: Option<Vec<ExampleItem>>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
pub struct VnScene {
    #[serde(flatten)]
    pub timing: Timing,
    pub lines: Option<Vec<VnLine>>,
    pub board: Option<VnBoard>,
    pub choice: Option<Choice>,
    pub layout: Option<SceneLayoutMeta>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
pub struct CustomSceneSpec {
    #[serde(flatten)]
    pub timing: Timing,
    pub id: Option<String>,
    pub lesson_id: Option<String>,
    pub kind: Option<String>,
    pub custom_component: Option<String>,
    pub custom_props: Option<BTreeMap<String, Value>>,
    pub caption_safe: Option<bool>,
    pub allow_static: Option<bool>,
    pub layout: Option<SceneLayoutMeta>,
}

/// Khối `vn` cấp gốc của định dạng cũ.
#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
pub struct LegacyVnBlock {
    pub position: Option<String>,
    pub cue: Option<i32>,
    pub until_cue: Option<i32>,
    pub background: Option<String>,
    pub sprite: Option<String>,
    pub lines: Option<Vec<VnLine>>,
}

impl Scene {
    /// Tên `template` như trong file.
    pub fn template(&self) -> &'static str {
        match self {
            Scene::Title(_) => "title",
            Scene::Grammar(_) => "grammar",
            Scene::Compare(_) => "compare",
            Scene::Chart(_) => "chart",
            Scene::Dialogue(_) => "dialogue",
            Scene::Email(_) => "email",
            Scene::Image(_) => "image",
            Scene::Practice(_) => "practice",
            Scene::Examples(_) => "examples",
            Scene::Vn(_) => "vn",
            Scene::CustomScene(_) => "custom_scene",
        }
    }

    /// Trường chung của cảnh.
    pub fn timing(&self) -> &Timing {
        match self {
            Scene::Title(s) => &s.timing,
            Scene::Grammar(s) => &s.timing,
            Scene::Compare(s) => &s.timing,
            Scene::Chart(s) => &s.timing,
            Scene::Dialogue(s) => &s.timing,
            Scene::Email(s) => &s.timing,
            Scene::Image(s) => &s.timing,
            Scene::Practice(s) => &s.timing,
            Scene::Examples(s) => &s.timing,
            Scene::Vn(s) => &s.timing,
            Scene::CustomScene(s) => &s.timing,
        }
    }

    /// `layout` dạng object. `None` với `dialogue` (dùng chuỗi) và với `examples` (không có khóa này).
    pub fn layout(&self) -> Option<&SceneLayoutMeta> {
        match self {
            Scene::Title(s) => s.layout.as_ref(),
            Scene::Grammar(s) => s.layout.as_ref(),
            Scene::Compare(s) => s.layout.as_ref(),
            Scene::Chart(s) => s.layout.as_ref(),
            Scene::Dialogue(_) => None,
            Scene::Email(s) => s.layout.as_ref(),
            Scene::Image(s) => s.layout.as_ref(),
            Scene::Practice(s) => s.layout.as_ref(),
            Scene::Examples(_) => None,
            Scene::Vn(s) => s.layout.as_ref(),
            Scene::CustomScene(s) => s.layout.as_ref(),
        }
    }
}
