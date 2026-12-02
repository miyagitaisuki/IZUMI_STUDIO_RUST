// Vẽ ảnh tĩnh hoặc video cho promo/build.py (đừng gọi tay). Chạy trong apps/intro bằng node như đường bài giảng:
//   node ../../promo/_kit/render.ts <props.json> <stills|draft|final> <đích>
import { bundle } from "@remotion/bundler";
import { openBrowser, renderMedia, renderStill, selectComposition } from "@remotion/renderer";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, symlinkSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const [propsPath, mode, target] = process.argv.slice(2);
if (!propsPath || !target || !["stills", "draft", "final"].includes(mode)) throw new Error("usage: render.ts <props.json> <stills|draft|final> <target>");
const props = JSON.parse(readFileSync(propsPath, "utf8"));

const here = import.meta.dirname;
const publicDir = resolve(here, "../../apps/intro/public");
const outDir = mkdtempSync(join(tmpdir(), "promo-bundle-"));
const empty = join(outDir, "_empty_public");
mkdirSync(empty, { recursive: true });
const serveUrl = await bundle({ entryPoint: join(here, "src", "index.tsx"), outDir, publicDir: empty });
// public/ holds directory junctions, which Remotion cannot copy on Windows: link it instead.
rmSync(join(outDir, "public"), { recursive: true, force: true });
symlinkSync(publicDir, join(outDir, "public"), process.platform === "win32" ? "junction" : "dir");

const chromiumOptions = { gl: "angle" as const };
// Use the browser the lesson app already has; otherwise Remotion downloads another copy.
const local = resolve(here, "../../apps/intro/node_modules/.remotion/chrome-headless-shell/win64/chrome-headless-shell-win64/chrome-headless-shell.exe");
const browserExecutable = process.env.REMOTION_BROWSER || (existsSync(local) ? local : null);
console.log("bundle xong, mở trình duyệt");
const puppeteerInstance = await openBrowser("chrome", { browserExecutable, chromiumOptions });
const common = { serveUrl, puppeteerInstance, browserExecutable, chromiumOptions, timeoutInMilliseconds: 180_000 };
const compositionFor = (inputProps: Record<string, unknown>) => selectComposition({ ...common, id: "Promo", inputProps });

if (mode === "stills") {
  rmSync(target, { recursive: true, force: true });
  mkdirSync(target, { recursive: true });
  const inputProps = { ...props, voices: {}, guides: true };
  const composition = await compositionFor(inputProps);
  let start = 0;
  for (const shot of props.spec.shots) {
    for (const [i, at] of (shot.review ?? [shot.seconds * 0.6]).entries()) {
      const output = join(target, `${shot.id}-${i + 1}.png`);
      await renderStill({ ...common, composition, output, frame: Math.round((start + at) * composition.fps), inputProps });
      console.log(output);
    }
    start += shot.seconds;
  }
} else {
  const inputProps = { ...props, guides: false };
  const started = Date.now();
  let shown = -1;
  // A stalled renderMedia never returns on its own: fail loudly instead of waiting forever.
  let moved = Date.now();
  let last = "";
  const watchdog = setInterval(() => {
    if (Date.now() - moved < 180_000) return;
    console.error(`render đứng quá 180 s (khung đã vẽ/đã mã hóa: ${last})`);
    process.exit(1);
  }, 10_000);
  await renderMedia({
    ...common,
    composition: await compositionFor(inputProps),
    inputProps,
    codec: "h264",
    outputLocation: target,
    scale: mode === "draft" ? 0.5 : 1,
    crf: mode === "draft" ? 23 : 18,
    concurrency: 4,
    enforceAudioTrack: true,
    onProgress: ({ progress, renderedFrames, encodedFrames }) => {
      const now = `${renderedFrames}/${encodedFrames}`;
      if (now !== last) [last, moved] = [now, Date.now()];
      const step = Math.floor(progress * 10);
      if (step > shown) {
        shown = step;
        console.log(`${step * 10}%  ${Math.round((Date.now() - started) / 1000)} s`);
      }
    },
  });
  clearInterval(watchdog);
  console.log(target);
}

await puppeteerInstance.close({ silent: true });
rmSync(outDir, { recursive: true, force: true });
