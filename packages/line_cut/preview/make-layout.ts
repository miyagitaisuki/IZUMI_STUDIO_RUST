// Sinh file JSON bố cục cho demo (chạy phía Node, vì font và KanjiVG được đọc bằng fs).
import { writeFileSync } from 'node:fs';
import { layoutText } from '../src/ink/font';
import { loadFonts } from '../src/ink/font-node';
import { prepareKanji } from '../src/ink/kanji-node';

const fonts = loadFonts();
const W = 1920;
const H = 1080;
const size = 0.14;
const fontPx = size * H;
const layout = layoutText(fonts, 'Chữ Việt và 日本語', { x: 0.1 * W, y: 0.36 * H, fontSize: fontPx });
writeFileSync(new URL('./demo-layout.json', import.meta.url), JSON.stringify({ layout, fontPx }, null, 2));

const kanji = prepareKanji('日', { x: 0.78, y: 0.55, size: 0.2, furigana: 'ひ', fonts, width: W, height: H });
writeFileSync(new URL('./demo-kanji.json', import.meta.url), JSON.stringify(kanji, null, 2));
console.log('glyphs', layout.glyphs.length, 'missing', layout.missing, 'kanji strokes', kanji.strokes?.length, 'warnings', kanji.warnings);
