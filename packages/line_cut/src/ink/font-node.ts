// Nạp font cho nét viết. Phía Node.
// - Yomogi (SIL OFL 1.1): chữ Việt và Latin.
// - Kaisei Decol (SIL OFL 1.1): chữ Nhật (kana, kanji), dễ đọc.
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import opentype, { type Font } from 'opentype.js';

// Thứ tự ưu tiên: Yomogi trước, Kaisei Decol cuối (chỉ font này có kana/kanji trong bộ này).
const SOURCES: { pkg: string; subset: string }[] = [
  { pkg: '@fontsource/yomogi', subset: 'vietnamese' },
  { pkg: '@fontsource/yomogi', subset: 'latin-ext' },
  { pkg: '@fontsource/yomogi', subset: 'latin' },
  { pkg: '@fontsource/kaisei-decol', subset: 'japanese' },
];

/** Nạp các subset theo thứ tự ưu tiên. Dùng với layoutText(). */
export function loadFonts(): Font[] {
  const require = createRequire(import.meta.url);
  return SOURCES.map(({ pkg, subset }) => {
    const dir = require.resolve(`${pkg}/package.json`).replace(/package\.json$/, '');
    const family = pkg.split('/')[1];
    const buf = readFileSync(`${dir}files/${family}-${subset}-400-normal.woff`);
    return opentype.parse(buf.buffer.slice(buf.byteOffset, buf.byteOffset + buf.byteLength));
  });
}
