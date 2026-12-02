#!/usr/bin/env node
// CLI line-cut:
//   line-cut check  <scene.json>                  kiểm tra cảnh, không render
//   line-cut render <scene.json> [--out DIR] [--name BASE] [--formats webm,mov,png] [--chrome PATH]
// webm (VP9) và mov (ProRes 4444) có kênh alpha; png là khung hình cuối có alpha.
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { basename, dirname, extname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { bundle } from '@remotion/bundler';
import { renderMedia, renderStill, selectComposition } from '@remotion/renderer';
import { loadFonts } from './ink/font-node';
import { prepareScene } from './render/prepare';
import { soundEvents, type EventsFile } from './render/events';

const ENTRY = fileURLToPath(new URL('./render/index.tsx', import.meta.url));

function parseArgs(argv: string[]) {
  const [cmd, file, ...rest] = argv;
  const opts: Record<string, string> = {};
  for (let i = 0; i < rest.length; i += 2) {
    const key = rest[i];
    if (!key?.startsWith('--')) throw new Error(`tham số không hợp lệ: ${key}`);
    opts[key.slice(2)] = rest[i + 1];
  }
  return { cmd, file, opts };
}

function fail(msg: string[]): never {
  for (const line of msg) console.error(line);
  process.exit(1);
}

async function main() {
  const { cmd, file, opts } = parseArgs(process.argv.slice(2));
  if (!cmd || !file || !['check', 'render'].includes(cmd)) {
    fail(['cách dùng: line-cut check|render <scene.json> [--out DIR] [--name BASE] [--formats webm,mov,png] [--chrome PATH]']);
  }
  const path = resolve(file);
  if (!existsSync(path)) fail([`không tìm thấy file: ${path}`]);
  const input = JSON.parse(readFileSync(path, 'utf8'));
  const prep = prepareScene(input, { fonts: loadFonts(), baseDir: dirname(path) });
  if (!prep.ok) fail(prep.errors);
  for (const w of prep.scene.warnings) console.warn(`cảnh báo: ${w}`);
  if (cmd === 'check') {
    console.log(`hợp lệ: ${prep.scene.items.length} ink, ${prep.scene.durationInFrames} frame @ ${prep.scene.fps}fps`);
    return;
  }

  const outDir = resolve(opts.out ?? 'out');
  const base = opts.name ?? basename(path, extname(path));
  const formats = (opts.formats ?? 'webm,mov,png').split(',').map((s) => s.trim());
  const browserExecutable = opts.chrome ?? process.env.LINE_CUT_CHROME;
  mkdirSync(outDir, { recursive: true });

  const serveUrl = await bundle({ entryPoint: ENTRY });
  const inputProps = { scene: prep.scene };
  const found = await selectComposition({ serveUrl, id: 'Ink', inputProps, browserExecutable });
  const composition = {
    ...found,
    width: prep.scene.width,
    height: prep.scene.height,
    fps: prep.scene.fps,
    durationInFrames: prep.scene.durationInFrames,
  };
  const common = { composition, serveUrl, inputProps, browserExecutable, imageFormat: 'png' as const };

  // events.json luôn được ghi (có thể rỗng) để OpenCut đọc mốc tiếng viết.
  const events: EventsFile = {
    format: opts.format ?? (prep.scene.width < prep.scene.height ? 'shorts' : 'landscape'),
    fps: prep.scene.fps,
    width: prep.scene.width,
    height: prep.scene.height,
    events: soundEvents(prep.scene),
  };
  writeFileSync(join(outDir, `${base}.events.json`), JSON.stringify(events, null, 2) + '\n', 'utf8');
  console.log(`đã ghi ${join(outDir, `${base}.events.json`)} (${events.events.length} sự kiện âm thanh)`);

  for (const f of formats) {
    const out = join(outDir, `${base}.${f}`);
    if (f === 'webm') {
      await renderMedia({ ...common, codec: 'vp9', pixelFormat: 'yuva420p', outputLocation: out });
    } else if (f === 'mov') {
      await renderMedia({ ...common, codec: 'prores', proResProfile: '4444', pixelFormat: 'yuva444p10le', outputLocation: out });
    } else if (f === 'png') {
      await renderStill({ ...common, frame: composition.durationInFrames - 1, output: out });
    } else {
      fail([`định dạng không hỗ trợ: ${f}`]);
    }
    console.log(`đã ghi ${out}`);
  }
}

main().catch((e) => fail([String(e?.stack ?? e)]));
