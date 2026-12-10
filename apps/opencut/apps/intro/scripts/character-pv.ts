// Runs on Node (not Bun): Remotion's headless browser hangs under Bun.
// Renders CharacterPV (1920x1080 video + sample stills) and CharacterPVThumb (1280x720 PNG)
// reusing a single Webpack bundle across VI & EN runs.
//
//   node scripts/character-pv.ts stills <pv.json> -o <dir>
//   node scripts/character-pv.ts thumb  <thumb.json> -o <out.png>
//   node scripts/character-pv.ts render <pv.json> -o <out.mp4>
//   node scripts/character-pv.ts batch  <dir>   # renders thumb.vi/en.png + raw.vi/en.mp4 in one bundle!

import { renderMedia, renderStill, selectComposition } from "@remotion/renderer";
import { mkdirSync, readFileSync, rmSync } from "node:fs";
import { cpus } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

import { bundleApp } from "./bundle.ts";
import { resolveBrowserExecutable, resolveChromeMode } from "./dom-audit.ts";
import type { CharacterPvProps, CharacterPvThumbProps } from "../src/pv/types.ts";

const scriptDir = dirname(fileURLToPath(import.meta.url));
const root = resolve(scriptDir, "..");

function option(name: string): string | undefined {
  const i = process.argv.indexOf(name);
  return i === -1 ? undefined : process.argv[i + 1];
}

const browserExecutable = resolveBrowserExecutable() ?? undefined;
const chromeMode = resolveChromeMode(browserExecutable);
const concurrency =
  Number(process.env.REMOTION_CONCURRENCY) || Math.min(6, Math.max(2, Math.floor(cpus().length * 0.4)));

async function renderPvVideo(serveUrl: string, propsPath: string, outMp4: string): Promise<void> {
  const inputProps = JSON.parse(readFileSync(propsPath, "utf8")) as CharacterPvProps;
  mkdirSync(dirname(outMp4), { recursive: true });
  const composition = await selectComposition({
    serveUrl,
    id: "CharacterPV",
    inputProps,
    browserExecutable,
    chromeMode,
  });
  await renderMedia({
    composition,
    serveUrl,
    codec: "h264",
    outputLocation: outMp4,
    inputProps,
    concurrency,
    browserExecutable,
    chromeMode,
    chromiumOptions: { gl: "angle" },
  });
  console.log(`rendered video: ${outMp4}`);
}

async function renderPvThumb(serveUrl: string, propsPath: string, outPng: string): Promise<void> {
  const inputProps = JSON.parse(readFileSync(propsPath, "utf8")) as CharacterPvThumbProps;
  mkdirSync(dirname(outPng), { recursive: true });
  const composition = await selectComposition({
    serveUrl,
    id: "CharacterPVThumb",
    inputProps,
    browserExecutable,
    chromeMode,
  });
  await renderStill({
    composition,
    serveUrl,
    output: outPng,
    inputProps,
    imageFormat: "png",
    browserExecutable,
    chromeMode,
    chromiumOptions: { gl: "angle" },
  });
  console.log(`rendered thumb: ${outPng}`);
}

async function renderPvStills(serveUrl: string, propsPath: string, outDir: string): Promise<void> {
  const inputProps = JSON.parse(readFileSync(propsPath, "utf8")) as CharacterPvProps;
  mkdirSync(outDir, { recursive: true });
  const composition = await selectComposition({
    serveUrl,
    id: "CharacterPV",
    inputProps,
    browserExecutable,
    chromeMode,
  });
  const sampleSeconds = [
    { name: "01_opening", sec: 5.5 },
    { name: "02_izumi_profile", sec: 28.5 },
    { name: "03_fumi_profile", sec: 46.0 },
    { name: "04_hana_profile", sec: 64.5 },
    { name: "05_trio_split", sec: 71.5 },
    { name: "06_cafe_reunion", sec: 80.5 },
    { name: "07_subscribe_cta", sec: 85.8 },
  ];
  for (const s of sampleSeconds) {
    const frame = Math.min(composition.durationInFrames - 1, Math.max(0, Math.round(s.sec * composition.fps)));
    const outPng = join(outDir, `${s.name}.${inputProps.locale}.png`);
    await renderStill({
      composition,
      serveUrl,
      frame,
      output: outPng,
      inputProps,
      imageFormat: "png",
      browserExecutable,
      chromeMode,
      chromiumOptions: { gl: "angle" },
    });
    console.log(`rendered still: ${outPng}`);
  }
}

async function main(): Promise<void> {
  const cmd = process.argv[2];
  const target = process.argv[3];
  if (!cmd || !target) {
    console.error("usage: node scripts/character-pv.ts <stills|thumb|render|batch> <path> [-o <out>]");
    process.exit(2);
  }

  const serveUrl = await bundleApp(root);
  try {
    if (cmd === "stills") {
      const out = resolve(option("-o") ?? join(dirname(resolve(target)), "stills"));
      await renderPvStills(serveUrl, resolve(target), out);
    } else if (cmd === "thumb") {
      const out = resolve(option("-o") ?? resolve(target).replace(/\.json$/, ".png"));
      await renderPvThumb(serveUrl, resolve(target), out);
    } else if (cmd === "render") {
      const out = resolve(option("-o") ?? resolve(target).replace(/\.json$/, ".mp4"));
      await renderPvVideo(serveUrl, resolve(target), out);
    } else if (cmd === "batch") {
      const dir = resolve(target);
      await renderPvThumb(serveUrl, join(dir, "channel-intro-vn.thumb.vi.json"), join(dir, "thumb.vi.png"));
      await renderPvThumb(serveUrl, join(dir, "channel-intro-vn.thumb.en.json"), join(dir, "thumb.en.png"));
      await renderPvVideo(serveUrl, join(dir, "channel-intro-vn.pv.vi.json"), join(dir, "_raw.vi.mp4"));
      await renderPvVideo(serveUrl, join(dir, "channel-intro-vn.pv.en.json"), join(dir, "_raw.en.mp4"));
    } else {
      throw new Error(`unknown command: ${cmd}`);
    }
  } finally {
    rmSync(serveUrl, { recursive: true, force: true });
  }
}

main().catch((err) => {
  console.error(err instanceof Error ? err.stack || err.message : err);
  process.exit(1);
});
