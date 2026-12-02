// Chuẩn bị một file cảnh (JSON) để render: kiểm tra, bố cục chữ, đọc KanjiVG và SVG,
// kiểm vùng tránh UI của Shorts. Chạy phía Node.
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import type { Font } from 'opentype.js';
import { validateInk, type Ink, type WriteInk, type MarkInk, type KanjiInk, type DrawInk } from '../ink/schema';
import { layoutText, type TextLayout } from '../ink/font';
import { prepareKanji, type PreparedKanji } from '../ink/kanji-node';
import { parseSvgDraw, type SvgDrawData } from '../ink/svg-draw';
import { safeZoneViolations, type PxBox } from '../ink/safe-zone';
import { toPixelRect } from '../ink/marks';

export const FORMATS = {
  landscape: { width: 1920, height: 1080 },
  shorts: { width: 1080, height: 1920 },
} as const;

export interface SceneFile {
  format: keyof typeof FORMATS;
  fps?: number;
  seconds: number;
  inks: unknown[];
}

export type PreparedItem =
  | { kind: 'write'; ink: WriteInk; layout: TextLayout }
  | { kind: 'mark'; ink: MarkInk }
  | { kind: 'kanji'; ink: KanjiInk; prep: PreparedKanji }
  | { kind: 'draw'; ink: DrawInk; svg: SvgDrawData };

export interface PreparedScene {
  width: number;
  height: number;
  fps: number;
  durationInFrames: number;
  items: PreparedItem[];
  warnings: string[];
}

export type PrepareResult = { ok: true; scene: PreparedScene } | { ok: false; errors: string[]; warnings: string[] };

export interface PrepareOptions {
  fonts: Font[];
  /** Thư mục để tính đường dẫn SVG tương đối. */
  baseDir: string;
}

/** Hộp px ước lượng của một ink, để kiểm vùng UI. */
function pxBox(item: PreparedItem, W: number, H: number): PxBox {
  switch (item.kind) {
    case 'write': {
      const l = item.layout;
      const size = (item.ink.size ?? 0.1) * H;
      return { x: l.glyphs[0]?.x ?? item.ink.x * W, y: item.ink.y * H - size * 0.8, w: l.width, h: size };
    }
    case 'mark': {
      const r = toPixelRect(item.ink.target, W, H);
      return { x: r.x - 20, y: r.y - 20, w: r.w + 40, h: r.h + 40 };
    }
    case 'kanji': {
      const b = item.prep.box;
      return { x: b.x, y: b.y - (item.prep.furigana ? b.size * 0.35 : 0), w: b.size, h: b.size * 1.35 };
    }
    case 'draw': {
      const w = (item.ink.size ?? 0.3) * W;
      const h = (w * item.svg.viewBox[3]) / item.svg.viewBox[2];
      return { x: item.ink.x * W, y: item.ink.y * H, w, h };
    }
  }
}

export function prepareScene(input: unknown, opts: PrepareOptions): PrepareResult {
  const errors: string[] = [];
  const warnings: string[] = [];
  const scene = input as Partial<SceneFile>;
  if (typeof scene !== 'object' || scene === null) return { ok: false, errors: ['scene: phải là object'], warnings };
  if (!(scene.format && scene.format in FORMATS)) errors.push(`format: phải là landscape hoặc shorts`);
  if (!(typeof scene.seconds === 'number' && scene.seconds > 0)) errors.push('seconds: phải là số giây > 0');
  if (!Array.isArray(scene.inks)) errors.push('inks: phải là mảng');
  if (errors.length > 0 || !scene.format) return { ok: false, errors, warnings };

  const { width: W, height: H } = FORMATS[scene.format];
  const fps = scene.fps ?? 30;
  const hasGlyph = (ch: string) => opts.fonts.some((f) => f.charToGlyphIndex(ch) !== 0);
  const items: PreparedItem[] = [];

  scene.inks!.forEach((raw, n) => {
    const at = `inks[${n}]`;
    const v = validateInk(raw, { hasGlyph });
    if (!v.ok) return void errors.push(...v.errors.map((e) => `${at}: ${e}`));
    const ink: Ink = v.ink;
    const fontPx = ((ink.type === 'write' || ink.type === 'kanji' ? ink.size : undefined) ?? 0.1) * H;
    if (ink.type === 'write') {
      const layout = layoutText(opts.fonts, ink.text, { x: ink.x * W, y: ink.y * H, fontSize: fontPx });
      items.push({ kind: 'write', ink, layout });
    } else if (ink.type === 'mark') {
      items.push({ kind: 'mark', ink });
    } else if (ink.type === 'kanji') {
      const prep = prepareKanji(ink.text, { x: ink.x, y: ink.y, size: ink.size ?? 0.1, furigana: ink.furigana, fonts: opts.fonts, width: W, height: H });
      warnings.push(...prep.warnings.map((w) => `${at}: ${w}`));
      items.push({ kind: 'kanji', ink, prep });
    } else {
      try {
        const svg = parseSvgDraw(readFileSync(resolve(opts.baseDir, ink.svg), 'utf8'));
        items.push({ kind: 'draw', ink, svg });
      } catch (e) {
        errors.push(`${at}: không đọc được SVG "${ink.svg}": ${(e as Error).message}`);
      }
    }
  });

  if (scene.format === 'shorts') {
    items.forEach((item, n) => {
      const issues = safeZoneViolations(pxBox(item, W, H), W, H);
      if (issues.length > 0) errors.push(`inks[${n}] (${item.kind}) vào vùng tránh UI Shorts: ${issues.join('; ')}`);
    });
  }

  if (errors.length > 0) return { ok: false, errors, warnings };
  return {
    ok: true,
    scene: { width: W, height: H, fps, durationInFrames: Math.round(scene.seconds! * fps), items, warnings },
  };
}
