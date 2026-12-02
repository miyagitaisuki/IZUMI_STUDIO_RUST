// Schema trường `ink` trong mỗi cảnh của visuals.json.
// Toạ độ là tỉ lệ 0..1 theo khung hình (ngang theo width, dọc theo height).

export const INK_PRESETS = ['chalk-white', 'chalk-yellow'] as const;
export const MARK_KINDS = ['underline', 'circle', 'arrow', 'highlight'] as const;
export const ARROW_FROM = ['left', 'right', 'top', 'bottom'] as const;
export const INK_TOOLS = ['chalk', 'marker', 'pen'] as const;

export type InkPreset = (typeof INK_PRESETS)[number];
export type InkTool = (typeof INK_TOOLS)[number];
export type MarkKind = (typeof MARK_KINDS)[number];
export type ArrowFrom = (typeof ARROW_FROM)[number];

export interface InkStyle {
  /** Dụng cụ: chalk (phấn), marker (bút dạ), pen (bút bi). Mặc định chalk. */
  tool?: InkTool;
  preset?: InkPreset;
  /** Biên độ rung tay, đơn vị px (0..6). */
  jitter?: number;
  /** Số nguyên dùng làm seed; mặc định 1. */
  seed?: number;
}

export interface WriteInk {
  type: 'write';
  text: string;
  /** Mốc bắt đầu (giây, tính từ đầu cảnh). */
  cue: number;
  /** Thời lượng viết (giây). Bỏ trống thì tự tính theo độ dài chữ. */
  duration?: number;
  /** Vị trí góc trái-trên của dòng chữ, tỉ lệ 0..1. */
  x: number;
  y: number;
  /** Cỡ chữ, tỉ lệ theo chiều cao khung hình (0..1). */
  size?: number;
  style?: InkStyle;
  /** Đánh dấu để xuất mốc thời gian nét trong events.json (OpenCut trộn âm thanh). Mặc định false. */
  sound?: boolean;
}

export interface Target {
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface MarkInk {
  type: 'mark';
  kind: MarkKind;
  target: Target;
  cue: number;
  duration?: number;
  /** Chỉ dùng cho arrow: mũi tên đi tới target từ phía nào. */
  from?: ArrowFrom;
  color?: string;
  style?: InkStyle;
  /** Đánh dấu để xuất mốc thời gian nét trong events.json (OpenCut trộn âm thanh). Mặc định false. */
  sound?: boolean;
}

export interface KanjiInk {
  type: 'kanji';
  /** Đúng một ký tự kanji hoặc kana. Từ nhiều chữ: dùng nhiều cảnh. */
  text: string;
  cue: number;
  /** Thời lượng vẽ (giây). Bỏ trống thì tự tính theo số nét. */
  duration?: number;
  x: number;
  y: number;
  /** Cỡ ô chữ, tỉ lệ theo chiều cao khung hình (0..1). */
  size?: number;
  /** Furigana hiện dần sau nét cuối. */
  furigana?: string;
  style?: InkStyle;
  /** Đánh dấu để xuất mốc thời gian nét trong events.json (OpenCut trộn âm thanh). Mặc định false. */
  sound?: boolean;
}

export interface DrawInk {
  type: 'draw';
  /** Đường dẫn file SVG, tương đối với thư mục dự án. */
  svg: string;
  cue: number;
  duration?: number;
  x: number;
  y: number;
  /** Chiều rộng hình vẽ, tỉ lệ theo chiều rộng khung hình (0..1). */
  size?: number;
  style?: InkStyle;
  /** Đánh dấu để xuất mốc thời gian nét trong events.json (OpenCut trộn âm thanh). Mặc định false. */
  sound?: boolean;
}

export type Ink = WriteInk | MarkInk | KanjiInk | DrawInk;

export interface ValidateOptions {
  /** Trả về true nếu font có glyph cho ký tự. Bỏ trống thì không kiểm glyph. */
  hasGlyph?: (char: string) => boolean;
}

export type ValidationResult = { ok: true; ink: Ink } | { ok: false; errors: string[] };

const WRITE_KEYS = ['type', 'text', 'cue', 'duration', 'x', 'y', 'size', 'style', 'sound'];
const DRAW_KEYS = ['type', 'svg', 'cue', 'duration', 'x', 'y', 'size', 'style', 'sound'];
const KANJI_KEYS = ['type', 'text', 'cue', 'duration', 'x', 'y', 'size', 'furigana', 'style', 'sound'];
const MARK_KEYS = ['type', 'kind', 'target', 'cue', 'duration', 'from', 'color', 'style', 'sound'];
const STYLE_KEYS = ['tool', 'preset', 'jitter', 'seed'];
const TARGET_KEYS = ['x', 'y', 'w', 'h'];
const EPS = 1e-9;

const isObj = (v: unknown): v is Record<string, unknown> =>
  typeof v === 'object' && v !== null && !Array.isArray(v);
const isNum = (v: unknown): v is number => typeof v === 'number' && Number.isFinite(v);
const unitRange = (v: unknown): boolean => isNum(v) && v >= 0 && v <= 1;

function unknownKeys(obj: Record<string, unknown>, allowed: readonly string[], path: string, errors: string[]) {
  for (const key of Object.keys(obj)) {
    if (!allowed.includes(key)) errors.push(`${path}: trường không hợp lệ "${key}"`);
  }
}

function checkStyle(style: unknown, path: string, errors: string[]) {
  if (style === undefined) return;
  if (!isObj(style)) return void errors.push(`${path}: phải là object`);
  unknownKeys(style, STYLE_KEYS, path, errors);
  if (style.tool !== undefined && !INK_TOOLS.includes(style.tool as InkTool))
    errors.push(`${path}.tool: phải là một trong ${INK_TOOLS.join(', ')}`);
  if (style.preset !== undefined && !INK_PRESETS.includes(style.preset as InkPreset))
    errors.push(`${path}.preset: phải là một trong ${INK_PRESETS.join(', ')}`);
  if (style.jitter !== undefined && !(isNum(style.jitter) && style.jitter >= 0 && style.jitter <= 6))
    errors.push(`${path}.jitter: phải là số trong [0, 6]`);
  if (style.seed !== undefined && !(Number.isInteger(style.seed) && (style.seed as number) >= 0))
    errors.push(`${path}.seed: phải là số nguyên không âm`);
}

function checkTiming(obj: Record<string, unknown>, path: string, errors: string[]) {
  if (obj.sound !== undefined && typeof obj.sound !== 'boolean') errors.push(`${path}.sound: phải là true hoặc false`);
  if (!(isNum(obj.cue) && obj.cue >= 0)) errors.push(`${path}.cue: phải là số giây ≥ 0`);
  if (obj.duration !== undefined && !(isNum(obj.duration) && obj.duration > 0))
    errors.push(`${path}.duration: phải là số giây > 0`);
}

function checkWrite(obj: Record<string, unknown>, errors: string[], opts: ValidateOptions) {
  unknownKeys(obj, WRITE_KEYS, 'ink', errors);
  checkTiming(obj, 'ink', errors);
  if (typeof obj.text !== 'string' || obj.text.trim() === '') {
    errors.push('ink.text: phải là chuỗi không rỗng');
  } else if (opts.hasGlyph) {
    const missing = new Set<string>();
    for (const ch of obj.text) {
      if (/\s/.test(ch)) continue;
      if (!opts.hasGlyph(ch)) missing.add(ch);
    }
    if (missing.size > 0)
      errors.push(`ink.text: font Yomogi thiếu glyph cho: ${[...missing].join(' ')}`);
  }
  if (!unitRange(obj.x)) errors.push('ink.x: phải là số trong [0, 1]');
  if (!unitRange(obj.y)) errors.push('ink.y: phải là số trong [0, 1]');
  if (obj.size !== undefined && !(isNum(obj.size) && obj.size > 0 && obj.size <= 1))
    errors.push('ink.size: phải là số trong (0, 1]');
  checkStyle(obj.style, 'ink.style', errors);
}

function checkKanji(obj: Record<string, unknown>, errors: string[]) {
  unknownKeys(obj, KANJI_KEYS, 'ink', errors);
  checkTiming(obj, 'ink', errors);
  if (typeof obj.text !== 'string' || [...obj.text].length !== 1) {
    errors.push('ink.text: phải là đúng một ký tự kanji hoặc kana');
  }
  if (!unitRange(obj.x)) errors.push('ink.x: phải là số trong [0, 1]');
  if (!unitRange(obj.y)) errors.push('ink.y: phải là số trong [0, 1]');
  if (obj.size !== undefined && !(isNum(obj.size) && obj.size > 0 && obj.size <= 1))
    errors.push('ink.size: phải là số trong (0, 1]');
  if (obj.furigana !== undefined && (typeof obj.furigana !== 'string' || obj.furigana.trim() === ''))
    errors.push('ink.furigana: phải là chuỗi không rỗng');
  checkStyle(obj.style, 'ink.style', errors);
}

function checkDraw(obj: Record<string, unknown>, errors: string[]) {
  unknownKeys(obj, DRAW_KEYS, 'ink', errors);
  checkTiming(obj, 'ink', errors);
  if (typeof obj.svg !== 'string' || !obj.svg.endsWith('.svg') || obj.svg.includes('..') || obj.svg.startsWith('/'))
    errors.push('ink.svg: phải là đường dẫn tương đối tới file .svg (không chứa ".." hoặc bắt đầu bằng "/")');
  if (!unitRange(obj.x)) errors.push('ink.x: phải là số trong [0, 1]');
  if (!unitRange(obj.y)) errors.push('ink.y: phải là số trong [0, 1]');
  if (obj.size !== undefined && !(isNum(obj.size) && obj.size > 0 && obj.size <= 1))
    errors.push('ink.size: phải là số trong (0, 1]');
  checkStyle(obj.style, 'ink.style', errors);
}

function checkMark(obj: Record<string, unknown>, errors: string[]) {
  unknownKeys(obj, MARK_KEYS, 'ink', errors);
  checkTiming(obj, 'ink', errors);
  if (!MARK_KINDS.includes(obj.kind as MarkKind))
    errors.push(`ink.kind: phải là một trong ${MARK_KINDS.join(', ')}`);
  if (!isObj(obj.target)) {
    errors.push('ink.target: phải là object {x, y, w, h}');
  } else {
    const t = obj.target;
    unknownKeys(t, TARGET_KEYS, 'ink.target', errors);
    if (!unitRange(t.x) || !unitRange(t.y)) errors.push('ink.target: x, y phải nằm trong [0, 1]');
    if (!(isNum(t.w) && t.w > 0) || !(isNum(t.h) && t.h > 0))
      errors.push('ink.target: w, h phải > 0');
    else if ((t.x as number) + (t.w as number) > 1 + EPS || (t.y as number) + (t.h as number) > 1 + EPS)
      errors.push('ink.target: vùng target vượt khỏi khung hình');
  }
  if (obj.from !== undefined && obj.kind !== 'arrow')
    errors.push('ink.from: chỉ dùng cho kind "arrow"');
  if (obj.from !== undefined && !ARROW_FROM.includes(obj.from as ArrowFrom))
    errors.push(`ink.from: phải là một trong ${ARROW_FROM.join(', ')}`);
  if (obj.color !== undefined && (typeof obj.color !== 'string' || !/^#[0-9a-fA-F]{6}$/.test(obj.color)))
    errors.push('ink.color: phải có dạng #rrggbb');
  checkStyle(obj.style, 'ink.style', errors);
}

/** Kiểm tra trường `ink`. Không ném lỗi; trả về danh sách lỗi tiếng Việt. */
export function validateInk(value: unknown, opts: ValidateOptions = {}): ValidationResult {
  if (!isObj(value)) return { ok: false, errors: ['ink: phải là object'] };
  const errors: string[] = [];
  if (value.type === 'write') checkWrite(value, errors, opts);
  else if (value.type === 'mark') checkMark(value, errors);
  else if (value.type === 'kanji') checkKanji(value, errors);
  else if (value.type === 'draw') checkDraw(value, errors);
  else errors.push('ink.type: phải là "write", "mark", "kanji" hoặc "draw"');
  return errors.length === 0 ? { ok: true, ink: value as unknown as Ink } : { ok: false, errors };
}

/** Như validateInk nhưng ném lỗi nếu không hợp lệ. */
export function parseInk(value: unknown, opts: ValidateOptions = {}): Ink {
  const result = validateInk(value, opts);
  if (!result.ok) throw new Error(result.errors.join('\n'));
  return result.ink;
}
