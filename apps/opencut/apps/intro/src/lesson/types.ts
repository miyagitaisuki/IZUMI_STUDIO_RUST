/**
 * Lesson visuals: what a teacher (or Claude) writes in `<lesson>.visuals.json`.
 * Each scene is tied to a subtitle cue (`cue`), so the picture changes with
 * the sentence being read.
 *
 * Text may carry furigana in textts syntax: `食{た}べる`, `勉強{べんきょう}`.
 */

import type { TextLayout, Ink, KanjiInk, MarkInk, WriteInk } from "line_cut/core";
import type { PreparedKanji } from "line_cut/node";

export type Tone = "pink" | "navy" | "mint" | "sun" | "sky";
export type Aspect = "16:9" | "9:16";

export type TimeTriggerRef = {
  utterance_id?: string;
  cue?: number;
  abs_s?: number;
  at_s?: number;
  offset_s?: number;
  word?: string;
  word_text?: string;
  resolved?: boolean;
};

export type TimeAnchorRef = {
  start_utterance?: string;
  end_utterance?: string;
  cue?: number;
  until_cue?: number;
  start_s?: number;
  end_s?: number;
  duration_s?: number;
  beats?: number[];
  triggers?: Record<string, TimeTriggerRef>;
  resolved?: boolean;
};

export type SceneLayoutMeta = {
  aspect?: Aspect;
  strategy?: string;
  font_scale?: number;
  has_furigana?: boolean;
  line_height_factor?: number;
  estimated_height_px?: number;
  safe_height_px?: number;
  split_index?: number;
  split_total?: number;
  columns?: number;
  max_visible?: number;
  callout_position?: "right" | "bottom";
  focus_section?: string;
  render_mode?: string;
};

export type OverlaySpec = {
  kind:
    | "dust_particles"
    | "progress_pill"
    | "white_flash"
    | "god_ray"
    | "luminous_ribbon"
    | "speedlines"
    | "impact_flash"
    | "camera_viewfinder"
    | "magical_transition"
    | "grid_notebook"
    | "washi_paper"
    | "next_stop_hud"
    | "line_badge"
    | "shutter_flash"
    | "eye_blink_reveal"
    | "chromatic_pulse"
    | "striped_iris_wipe";
  opacity?: number;
  current?: number;
  total?: number;
  label?: string;
  color?: string;
};

export type SfxCue = {
  kind:
    | "whoosh"
    | "pop"
    | "ting"
    | "click"
    | "chalk"
    | "camera_shutter"
    | "sub_bass_drop"
    | "ui_window_snap"
    | "anime_speed_whoosh"
    | "ethereal_swell"
    | "impact_flash_hit";
  at_s?: number;
  utterance_id?: string;
  duration_s?: number;
  at_reveal?: boolean;
  source?: string;
};

/** File name (without .json) in `public/lottie/`; `validate.ts` checks that it exists. */
export type AccentKind = string;

export type AccentPos = {
  left?: number;
  top?: number;
  right?: number;
  bottom?: number;
  scale?: number;
};

type Timing = {
  /** line_cut ink drawn over the scene (one or a list). Times are seconds from the scene start. */
  ink?: Ink | Ink[];
  /** Index of the first subtitle cue (0-based) the scene is shown for. */
  cue: number;
  /** Last cue (inclusive). Default: until the next scene's cue. */
  until_cue?: number;
  /** A small animated Lottie sticker (`public/lottie/<kind>.json`). */
  accent?: AccentKind;
  /** Seconds into the scene when the accent pops. Default 0.8. */
  accent_at?: number;
  /** Optional display duration in seconds before fading out. */
  accent_duration?: number;
  /** Optional explicit screen coordinates for board-targeting accents (arrows, underlines, highlights). */
  accent_pos?: AccentPos;
  /** Optional photo/video background under `public/` for standalone board scenes. */
  background?: string;
  /** Optional character sprite under `public/` standing beside the board on 16:9. */
  sprite?: string;
  /** Optional per-line character sprites (from `cue` to `until_cue`) so BoardStage swaps speaker on cast turns. */
  lineSprites?: string[];
  /** Optional listener sprite under `public/` standing dimmed beside the speaker on 16:9. */
  listenerSprite?: string;
  /** When true, hides the chibi character sprite (e.g. full-frame 2.5D/3D Blender artwork scenes). */
  hide_sprite?: boolean;
  /** Optional Audio-First Time-Lock anchor metadata from `vislib`. */
  anchor?: TimeAnchorRef;
  /** Optional Dual-Aspect LayoutSolver metadata from `vislib`. */
  layout?: SceneLayoutMeta;
  /** Optional Auto-Enrichment overlay layer. */
  overlay?: OverlaySpec;
  /** Optional Auto-Enrichment SFX cues. */
  sfx?: SfxCue[];
};

export type TitleScene = Timing & {
  template: "title";
  title: string;
  subtitle?: string;
  /** Small round badge, e.g. `N4`. */
  badge?: string;
  tone?: Tone;
};

export type GrammarScene = Timing & {
  template: "grammar";
  title?: string;
  /** Pieces of the pattern, left to right. */
  parts: { text: string; label?: string; tone?: Tone }[];
  /** Joins the parts: `+` (default) or an arrow. */
  join?: "+" | "→";
  /** What the parts make. */
  result?: { text: string; label?: string };
  note?: string;
  background?: string;
};

export type CompareScene = Timing & {
  template: "compare";
  title?: string;
  left: { title: string; items: string[]; tone?: Tone; style?: "sequence" | "scatter" };
  right: { title: string; items: string[]; tone?: Tone; style?: "sequence" | "scatter" };
  /** A wrong sentence shown first with a red cross, then struck through; the columns follow. */
  wrong?: string;
};

export type ChartScene = Timing & {
  template: "chart";
  title?: string;
  kind: "bar" | "donut";
  items: { label: string; value: number; tone?: Tone }[];
  unit?: string;
  /** Index of the item to stress (the right answer). */
  highlight?: number;
};

export type DialogueScene = Omit<Timing, "layout"> & {
  template: "dialogue";
  title?: string;
  background?: string;
  /** `bubbles`: a chat; `timeline`: steps in a row, in order. */
  layout?: "bubbles" | "timeline";
  layout_meta?: SceneLayoutMeta;
  lines: { who?: string; text: string; vi?: string; cue?: number; side?: "left" | "right" }[];
};

export type EmailFieldKey = "to" | "cc" | "bcc" | "subject" | "attachment" | "body" | "signature";

export type EmailWindowSpec = {
  /** Header bar title (e.g. "新規メール作成 — ビジネスメール基本の書式"). */
  windowTitle?: string;
  to?: string;
  cc?: string;
  bcc?: string;
  subject?: string;
  attachment?: string;
  /** Body lines or labelled sections (A あて名, B あいさつ, C 主文, D 結びの文, E 自分の名前). */
  body: (string | { tag?: string; text: string; tone?: Tone; atLine?: number })[];
  /** Optional signature lines separated by a dashed divider. */
  signature?: string[];
  /** Which field or section tag ("to", "cc", "subject", "attachment", "body", "signature", "A", "B", ...) to highlight/zoom. */
  focus?: string;
  /** Numbered callout badges (①..⑤) shown on fields. */
  badges?: Partial<Record<EmailFieldKey, string>>;
  /** Optional side or bottom pop-up tip / bad-vs-good comparison card. */
  callout?: {
    badge?: string;
    bad?: string;
    good?: string;
    note?: string;
    tone?: Tone;
  };
};

export type EmailScene = Timing &
  EmailWindowSpec & {
    template: "email";
    title?: string;
    camera?: { scale: number; from: number; to: number };
    ring?: { x: number; y: number; w: number; h: number; at?: number };
  };

/**
 * Visual novel: a sprite stands beside a text box, and each line names the speaker.
 * Lines play in order over the first part of the scene; then an optional choice card
 * shows the options, and the right one lights up at the end.
 */
export type VnScene = Timing & {
  template: "vn";
  /** Sprite file under `public/`. Used until a line names another (optional when `hide_sprite` is true). */
  sprite?: string;
  /** Background file under `public/`. Absent: a soft gradient. */
  background?: string;
  lines: {
    who: string;
    text: string;
    vi?: string;
    sprite?: string;
    bubble?: { word: string; meaning?: string };
    danmaku?: { word: string; meaning: string; lane?: number; duration?: number }[];
  }[];
  board?: {
    title?: string;
    formula?: string;
    meaning?: string;
    note?: string;
    style?: "card" | "chalkboard" | "email" | "cards";
    email?: EmailWindowSpec;
    /**
     * Listed items. With `style: "cards"` each row is a big numbered card in rotating tones;
     * `atLine` (index into `lines`) makes the card light up when that line is spoken.
     */
    rows?: { jp: string; to?: string; vi?: string; icon?: string; atLine?: number }[];
    /** Rows / kaiwa turns stay hidden until their `atLine` is spoken. */
    reveal?: boolean;
    /** Cards lean left and right like photos in an album (`style: "cards"`). */
    tilt?: boolean;
    /** Small instant photos under a kaiwa, each popping in at `atLine`. */
    photos?: { src: string; caption?: string; atLine?: number }[];
    /** A paper document (ringisho, report, minutes…) whose parts light up as they are explained. */
    document?: DocumentSpec;
    analogy?: "basket" | "switch" | "bus";
    image?: string;
    kaiwa?: {
      who: string;
      text: string;
      vi?: string;
      side?: "left" | "right";
      atLine?: number;
      emotion?: "neutral_smile" | "happy_cheer" | "surprised" | "thinking";
    }[];
    drills?: {
      word?: string;
      tail?: string;
      prompt?: string;
      answer?: string;
      atLine?: number;
      answerLine?: number;
      mode?: "attach" | "quiz";
    }[];
    mode?: "attach" | "quiz";
  };
  choice?: { question: string; options: string[]; answer: number };
  /** Virtual camera: zoom to `scale` while the focus pans from `from` to `to` (0..1 across the frame). */
  camera?: { scale: number; from: number; to: number };
  /** Red circle drawn over the frame (fractions 0..1), drawn in starting at `at` seconds. */
  ring?: { x: number; y: number; w: number; h: number; at?: number };
};

/** One line of a paper document. `id` is what a mark points at. */
export type DocLine = {
  id?: string;
  text: string;
  align?: "left" | "center" | "right";
  /** title: big centred heading; small: notes, dates. */
  size?: "title" | "normal" | "small";
  /** Indent in characters (記 items). */
  indent?: number;
};

export type DocumentSpec = {
  /** Shown on the paper's top edge, e.g. 稟議書. */
  kind?: string;
  /** Stamp boxes (押印欄): labels in a row, each with an empty seal cell. */
  stamps?: { id?: string; labels: string[] };
  /** Decision boxes (認可・保留・否決…), drawn left of the stamps. */
  decision?: { id?: string; labels: string[] };
  lines: DocLine[];
  /** Highlights: when line `atLine` of the scene starts, `target` lights up, numbered, with `label` as the callout. */
  marks: { target: string; label: string; atLine: number }[];
};

/** Used when no scene covers a cue: the cue's key word, big. */
export type KeywordScene = {
  template: "keyword";
  keyword: string;
  caption?: string;
};

export type ImageScene = Timing & {
  template: "image";
  title?: string;
  /** One to three pictures side by side. `src` is a file next to the visuals file, or an absolute path. */
  images: { src: string; caption?: string }[];
  tone?: Tone;
  note?: string;
};

/** A quiz: question, choices, a countdown to think, then the answer lights up. */
export type PracticeScene = Timing & {
  template: "practice";
  title?: string;
  question: string;
  /** Two to four choices. */
  options: string[];
  /** Index of the right choice. */
  answer: number;
  /** Seconds to think before the answer shows. Default 5. */
  think?: number;
  /** Seconds to wait for the teacher to finish reading the question before countdown starts. */
  delay?: number;
  /** Shown with the answer: why it is right. */
  explain?: string;
};

/**
 * Example sentences, one card each (picture + Japanese + Vietnamese). Each card pops
 * in when its sentence is read: card i at cue `scene.cue + i`, or at `items[i].cue`.
 */
export type ExamplesScene = Timing & {
  template: "examples";
  title?: string;
  /** One to four examples. */
  items: { text: string; translation?: string; picture?: string; cue?: number }[];
  note?: string;
};

export type CustomSceneSpec = Timing & {
  template: "custom_scene";
  kind?: "custom_scene";
  id?: string;
  lesson_id?: string;
  custom_component: string;
  custom_props?: Record<string, unknown>;
  caption_safe?: boolean;
  allow_static?: boolean;
  background?: string;
};

export type LessonScene =
  | TitleScene
  | ExamplesScene
  | PracticeScene
  | ImageScene
  | GrammarScene
  | CompareScene
  | ChartScene
  | DialogueScene
  | EmailScene
  | VnScene
  | KeywordScene
  | CustomSceneSpec;

/** What a teacher writes (`cue` is needed on every scene but the default). */
export type AuthoredScene = Exclude<LessonScene, KeywordScene>;

export type VisualsFile = {
  /** Optional v2 metadata. */
  schema_version?: number;
  aspect?: Aspect;
  audio_manifest?: string;
  /** Scenes in cue order. */
  scenes: AuthoredScene[];
};

/** One scene placed on the body's clock (seconds from the body start). */
export type Segment = {
  start: number;
  end: number;
  /** First and last cue the segment covers. */
  cues: [number, number];
  /** When each of those cues starts, in seconds from the segment start. */
  beats?: number[];
  /** When each of those cues ends, in seconds from the segment start. */
  beatEnds?: number[];
  scene: LessonScene;
  /** `ink` of the scene, laid out in pixels of the 1920×1080 frame (line_cut). Filled by buildProps. */
  inks?: InkLayout[];
  /** `mark` inks of the scene (underline, circle, arrow, highlight). Times are seconds from the scene start. */
  marks?: MarkInk[];
  /** `kanji` inks with their KanjiVG strokes (or glyph fallback) prepared in Node. */
  kanjis?: { ink: KanjiInk; prep: PreparedKanji }[];
};

/** A write ink with its glyph layout, computed in Node (fonts need `fs`). */
export type InkLayout = { ink: WriteInk; layout: TextLayout };

export type LessonProps = {
  segments: Segment[];
  /** Length of the body video in seconds. */
  duration: number;
  /** Subtitles drawn word by word (karaoke) in the picture. Absent: none. */
  captions?: KaraokeCue[];
  /** Target aspect ratio (`16:9` default, `9:16` for Shorts). */
  aspect?: Aspect;
  /** When true, mounts DomAuditProbe to measure real DOM bounding boxes. */
  auditMode?: boolean;
};

export type Cue = { start: number; end: number; text: string; translation?: string; role?: string; who?: string };

/** A piece of a subtitle that lights up as one: a kanji word with its reading, or a character. */
export type Unit = { base: string; reading?: string; start: number; end: number };

/** A subtitle with the time each unit is spoken, in seconds from the start of the body. */
export type KaraokeCue = { start: number; end: number; units: Unit[]; translation?: string; role?: string; who?: string };
