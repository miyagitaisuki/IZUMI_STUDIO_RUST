// Kiểm R3: frame cuối của InkWrite khớp ảnh chữ tĩnh cùng font, sai khác dưới ngưỡng.
// Cách chạy: PLAYWRIGHT_MODULE=/path/playwright/index.js npx tsx scripts/verify-r3.ts --chrome PATH [--threshold 0.9]
import { readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { createRequire } from 'node:module';
import { resolve, dirname } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { bundle } from '@remotion/bundler';
import { renderStill, selectComposition } from '@remotion/renderer';
import { loadFonts } from '../src/ink/font-node';
import { prepareScene } from '../src/render/prepare';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
// Playwright không nằm trong package.json; đặt PLAYWRIGHT_MODULE trỏ tới index.js của playwright nếu cần.
const { chromium } = createRequire(import.meta.url)(process.env.PLAYWRIGHT_MODULE ?? 'playwright') as typeof import('playwright');
const args = process.argv.slice(2);
const flag = (name: string, def: string) => {
  const i = args.indexOf(`--${name}`);
  return i >= 0 ? args[i + 1] : def;
};
const chrome = flag('chrome', process.env.LINE_CUT_CHROME ?? '');
const threshold = Number(flag('threshold', '0.9'));
const outDir = resolve(root, 'out/r3');
mkdirSync(outDir, { recursive: true });

// Các file font theo đúng thứ tự của loadFonts().
const FONT_FILES = [
  'node_modules/@fontsource/yomogi/files/yomogi-vietnamese-400-normal.woff',
  'node_modules/@fontsource/yomogi/files/yomogi-latin-ext-400-normal.woff',
  'node_modules/@fontsource/yomogi/files/yomogi-latin-400-normal.woff',
  'node_modules/@fontsource/kaisei-decol/files/kaisei-decol-japanese-400-normal.woff',
];

async function main() {
  const scenePath = resolve(root, 'examples/r3.scene.json');
  const input = JSON.parse(readFileSync(scenePath, 'utf8'));
  const fonts = loadFonts();
  const prep = prepareScene(input, { fonts, baseDir: dirname(scenePath) });
  if (!prep.ok) throw new Error(prep.errors.join('\n'));
  const item = prep.scene.items[0];
  if (item.kind !== 'write') throw new Error('scene R3 phải chứa đúng một ink write');

  // 1) Frame cuối của InkWrite qua Remotion.
  const serveUrl = await bundle({ entryPoint: resolve(root, 'src/render/index.tsx') });
  const inputProps = { scene: prep.scene };
  const found = await selectComposition({ serveUrl, id: 'Ink', inputProps, browserExecutable: chrome || undefined });
  const composition = { ...found, width: prep.scene.width, height: prep.scene.height, fps: prep.scene.fps, durationInFrames: prep.scene.durationInFrames };
  const renderPath = resolve(outDir, 'write-final.png');
  await renderStill({ composition, serveUrl, inputProps, frame: composition.durationInFrames - 1, output: renderPath, imageFormat: 'png', browserExecutable: chrome || undefined });

  // 2) Chữ tĩnh: mỗi ký tự là một <text> đặt đúng baseline và x của layout.
  const families = FONT_FILES.map((_, i) => `F${i}`);
  const fontFaces = FONT_FILES.map((f, i) => `@font-face{font-family:${families[i]};src:url(${pathToFileURL(resolve(root, f)).href}) format("woff");}`).join('\n');
  const texts = item.layout.glyphs
    .filter((g) => g.char.trim() !== '')
    .map((g) => {
      const idx = fonts.findIndex((f) => f.charToGlyphIndex(g.char) !== 0);
      return `<text x="${g.x}" y="${g.y}" font-family="${families[idx]}" font-size="${item.ink.size! * prep.scene.height}" fill="#fff">${g.char}</text>`;
    })
    .join('\n');
  const html = `<!doctype html><html><head><meta charset="utf-8"><style>${fontFaces} html,body{margin:0;background:transparent}</style></head>
<body><svg width="${prep.scene.width}" height="${prep.scene.height}" viewBox="0 0 ${prep.scene.width} ${prep.scene.height}">${texts}</svg></body></html>`;
  const htmlPath = resolve(outDir, 'static.html');
  writeFileSync(htmlPath, html, 'utf8');

  const browser = await chromium.launch({ executablePath: chrome || undefined, args: ['--no-sandbox'] });
  const page = await browser.newPage({ viewport: { width: prep.scene.width, height: prep.scene.height } });
  await page.goto(pathToFileURL(htmlPath).href);
  await page.evaluate(() => document.fonts.ready);
  const staticPath = resolve(outDir, 'static.png');
  await page.screenshot({ path: staticPath, omitBackground: true });

  // 3) So sánh mặt nạ alpha (alpha > 127) trong trình duyệt.
  const b64 = (p: string) => 'data:image/png;base64,' + readFileSync(p).toString('base64');
  // Đoạn so sánh chạy trong trình duyệt, viết dưới dạng chuỗi để tsx không chèn helper vào.
  const CMP = `async (a, b, w, h) => {
    const load = (src) => new Promise((res, rej) => { const img = new Image(); img.onload = () => res(img); img.onerror = rej; img.src = src; });
    const mask = async (src) => {
      const img = await load(src);
      const c = document.createElement('canvas'); c.width = w; c.height = h;
      const ctx = c.getContext('2d'); ctx.drawImage(img, 0, 0, w, h);
      const d = ctx.getImageData(0, 0, w, h).data;
      const m = new Uint8Array(w * h);
      for (let i = 0; i < m.length; i++) m[i] = d[i * 4 + 3] > 127 ? 1 : 0;
      return m;
    };
    const A = await mask(a), B = await mask(b);
    let inter = 0, union = 0, onlyA = 0, onlyB = 0, inkA = 0, inkB = 0;
    for (let i = 0; i < A.length; i++) {
      if (A[i]) inkA++;
      if (B[i]) inkB++;
      if (A[i] && B[i]) inter++;
      if (A[i] || B[i]) union++;
      if (A[i] && !B[i]) onlyA++;
      if (!A[i] && B[i]) onlyB++;
    }
    return { iou: inter / union, inkA, inkB, onlyA, onlyB };
  }`;
  const metrics = (await page.evaluate(
    `(${CMP})(${JSON.stringify(b64(renderPath))}, ${JSON.stringify(b64(staticPath))}, ${prep.scene.width}, ${prep.scene.height})`,
  )) as { iou: number; inkA: number; inkB: number; onlyA: number; onlyB: number };
  await browser.close();

  console.log(JSON.stringify({ ...metrics, threshold }, null, 2));
  if (metrics.iou < threshold) {
    console.error(`R3 KHÔNG ĐẠT: IoU ${metrics.iou.toFixed(4)} < ${threshold}`);
    process.exit(1);
  }
  console.log(`R3 ĐẠT: IoU ${metrics.iou.toFixed(4)} ≥ ${threshold}`);
}

main().catch((e) => {
  console.error(e);
  process.exit(1);
});
