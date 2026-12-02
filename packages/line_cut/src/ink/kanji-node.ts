// Chuẩn bị dữ liệu vẽ chữ Hán/kana (phía Node): đọc KanjiVG từ data/kanjivg.
// Ký tự không có dữ liệu thì dùng glyph Yomogi/Kaisei Decol (mask) và ghi cảnh báo.
import { existsSync, readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import type { Font } from 'opentype.js';
import { kanjivgFileName, parseStrokes } from './kanjivg';
import { layoutText, type TextLayout } from './font';

const DATA_DIR = existsSync(fileURLToPath(new URL('../data/kanjivg/', import.meta.url)))
  ? fileURLToPath(new URL('../data/kanjivg/', import.meta.url))
  : fileURLToPath(new URL('../../data/kanjivg/', import.meta.url));

/** Đọc danh sách nét KanjiVG của một ký tự. Trả về null nếu không có dữ liệu. */
export function loadStrokes(char: string): string[] | null {
  const path = DATA_DIR + kanjivgFileName(char);
  if (!existsSync(path)) return null;
  const strokes = parseStrokes(readFileSync(path, 'utf8'));
  return strokes.length > 0 ? strokes : null;
}

export interface PreparedKanji {
  /** Danh sách nét theo thứ tự viết (null nếu dùng mask). */
  strokes: string[] | null;
  /** Bố cục glyph dự phòng khi không có KanjiVG (null nếu có nét). */
  fallback: TextLayout | null;
  /** Ô vuông chứa ký tự, px. */
  box: { x: number; y: number; size: number };
  /** Bố cục furigana (null nếu không có). */
  furigana: TextLayout | null;
  warnings: string[];
}

/** Chuẩn bị các hình học cần vẽ cho một ký tự kanji/kana. */
export function prepareKanji(
  char: string,
  opts: { x: number; y: number; size: number; furigana?: string; fonts: Font[]; width: number; height: number },
): PreparedKanji {
  const warnings: string[] = [];
  const size = opts.size * opts.height;
  const box = { x: opts.x * opts.width, y: opts.y * opts.height, size };
  const strokes = loadStrokes(char);
  let fallback: TextLayout | null = null;
  if (!strokes) {
    warnings.push(`KanjiVG không có dữ liệu cho "${char}": dùng mask glyph`);
    fallback = layoutText(opts.fonts, char, { x: box.x, y: box.y + size * 0.8, fontSize: size });
  }
  let furigana: TextLayout | null = null;
  if (opts.furigana) {
    const fSize = size * 0.35;
    const fLayout = layoutText(opts.fonts, opts.furigana, { x: 0, y: 0, fontSize: fSize });
    const fx = box.x + size / 2 - fLayout.width / 2;
    furigana = layoutText(opts.fonts, opts.furigana, { x: fx, y: box.y - fSize * 0.3, fontSize: fSize });
    if (furigana.missing.length > 0) warnings.push(`furigana thiếu glyph: ${furigana.missing.join(' ')}`);
  }
  return { strokes, fallback, box, furigana, warnings };
}
