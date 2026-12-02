// Bố cục chữ thành các path SVG bằng opentype.js. Không phụ thuộc Node, dùng được trong test.
import type { Font, PathCommand } from 'opentype.js';

export interface GlyphLayout {
  char: string;
  /** Path SVG của ký tự (rỗng với khoảng trắng). */
  d: string;
  /** Vị trí x, y của đường gốc (baseline) của ký tự, theo px. */
  x: number;
  y: number;
  advance: number;
}

export interface TextLayout {
  glyphs: GlyphLayout[];
  /** Chiều rộng tổng của dòng, px. */
  width: number;
  /** Các ký tự không có glyph trong bất kỳ font nào được cung cấp. */
  missing: string[];
}

export interface LayoutOptions {
  /** Góc trái của đường gốc, px. */
  x: number;
  /** Đường gốc (baseline), px. */
  y: number;
  /** Cỡ chữ, px. */
  fontSize: number;
}

/** Tìm font đầu tiên có glyph cho ký tự. Trả về undefined nếu không ai có. */
export function findFontFor(fonts: Font[], char: string): Font | undefined {
  return fonts.find((f) => f.charToGlyphIndex(char) !== 0);
}

const fmt = (n: number) => n.toFixed(2);

/** Chuyển danh sách PathCommand thành chuỗi SVG `d` (tránh bug sinh NaN trong toPathData(2) của opentype.js 2.0.0). */
function commandsToPathData(commands: PathCommand[]): string {
  const out: string[] = [];
  for (const c of commands) {
    switch (c.type) {
      case 'M':
      case 'L':
        out.push(`${c.type}${fmt(c.x!)} ${fmt(c.y!)}`);
        break;
      case 'Q':
        out.push(`Q${fmt(c.x1!)} ${fmt(c.y1!)} ${fmt(c.x!)} ${fmt(c.y!)}`);
        break;
      case 'C':
        out.push(`C${fmt(c.x1!)} ${fmt(c.y1!)} ${fmt(c.x2!)} ${fmt(c.y2!)} ${fmt(c.x!)} ${fmt(c.y!)}`);
        break;
      case 'Z':
        out.push('Z');
        break;
    }
  }
  return out.join('');
}

/** Bố cục một dòng chữ. Mỗi ký tự dùng font đầu tiên có glyph cho nó. */
export function layoutText(fonts: Font[], text: string, opts: LayoutOptions): TextLayout {
  const glyphs: GlyphLayout[] = [];
  const missing: string[] = [];
  let cursor = opts.x;
  for (const char of text) {
    const font = findFontFor(fonts, char);
    if (!font) {
      missing.push(char);
      continue;
    }
    const glyph = font.charToGlyph(char);
    const scale = opts.fontSize / font.unitsPerEm;
    const advance = glyph.advanceWidth * scale;
    const d = glyph.path.commands.length === 0 ? '' : commandsToPathData(font.getPath(char, cursor, opts.y, opts.fontSize).commands);
    glyphs.push({ char, d, x: cursor, y: opts.y, advance });
    cursor += advance;
  }
  return { glyphs, width: cursor - opts.x, missing };
}
