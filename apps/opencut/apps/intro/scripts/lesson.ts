// Runs on Node (not Bun): Remotion's headless browser hangs under Bun.
// Lesson visuals: pictures for the body of a lesson, timed by its subtitle cues.
//
//   bun run lesson preview <x.visuals.json> <x.project.json>   stills of every scene, to look at
//   bun run lesson render  <x.visuals.json> <x.project.json>   the background video (1920x1080, silent)
//   bun run lesson apply   <x.project.json> <bg.mp4>           makes it the project's picture
//   bun run lesson build   <x.visuals.json> <x.project.json>   render + apply
//
// The project is what `opencut import-textts` wrote: its subtitles are the
// cues the scenes point at, and its audio tells where the body starts.
//   bun run lesson prompt  <x.project.json>                    the instructions + cues, for a model to write scenes
//   bun run lesson check   <x.visuals.json> <x.project.json>   is the scenes file valid?
//   (prompt and check also take the script, `x.script.vi.txt`, in place of the project:
//    one cue per spoken line, so scenes can be written before the voice exists)
//   bun run lesson thumbnail <thumb.json> [-o x.png]          1280x720 thumbnail: title, badge, chibi pose
//   bun run lesson short   <x.visuals.json> <x.project.json> --grammar <cue> [-o x.mp4]
//                                                              a vertical Short (< 60 s): that grammar scene + its examples
//   bun run lesson whisper-setup                               fetches Whisper (once, ~150 MB)
//   bun run lesson words   <x.project.json>                    when each token of the voice is said
// --captions draws the subtitles into the picture, lit word by word.
// Options: -o <path> (video, or folder for stills). Set REMOTION_BROWSER to
// a Chrome/Chromium binary to use it instead of Remotion's own.

import { bundleApp } from "./bundle.ts";
import { openAuditBrowser, resolveBrowserExecutable, resolveChromeMode, runDomAudit, type SharedBrowser } from "./dom-audit.ts";
import { concatClipsLossless, writeCacheMeta } from "./scene-cache.ts";
import { loadScenePlan } from "./scene-plan.ts";
import { layoutText } from "line_cut/core";
import type { Ink, KanjiInk, MarkInk, WriteInk } from "line_cut/core";
import { loadFonts, prepareKanji } from "line_cut/node";
import type { InkLayerProps } from "../src/lesson/InkBlackboard.tsx";
import { SHORTS } from "../src/lesson/shorts.ts";

/** The Lesson composition's frame, in pixels (see src/Root.tsx). */
const INK_W = 1920;
const INK_H = 1080;

function prepareInkLayers(own: Ink | Ink[] | undefined, width: number, height: number): InkLayerProps {
  const list = own === undefined ? [] : Array.isArray(own) ? own : [own];
  if (!list.length) return {};
  const out: InkLayerProps = {};
  const marks = list.filter((i): i is MarkInk => i.type === "mark");
  if (marks.length) out.marks = marks;
  const kanjis = list.filter((i): i is KanjiInk => i.type === "kanji");
  const writes = list.filter((i): i is WriteInk => i.type === "write");
  if (!kanjis.length && !writes.length) return out;
  const fonts = loadFonts();
  if (kanjis.length) {
    out.kanjis = kanjis.map((ink) => {
      const prep = prepareKanji(ink.text, { x: ink.x, y: ink.y, size: ink.size ?? 0.1, furigana: ink.furigana, fonts, width, height });
      for (const w of prep.warnings) console.warn(`lesson: ${w}`);
      return { ink, prep };
    });
  }
  if (writes.length) {
    out.inks = writes.map((ink) => ({
      ink,
      layout: layoutText(fonts, ink.text, { x: ink.x * width, y: ink.y * height, fontSize: (ink.size ?? 0.1) * height }),
    }));
  }
  return out;
}
import { renderMedia, renderStill, selectComposition } from "@remotion/renderer";
import { spawnSync } from "node:child_process";
import { appendFileSync, copyFileSync, existsSync, mkdirSync, readdirSync, readFileSync, renameSync, rmSync, statSync, writeFileSync } from "node:fs";
import { createHash } from "node:crypto";
import { cpus, freemem, totalmem } from "node:os";
import { basename, dirname, join, resolve } from "node:path";

import { align, karaoke, type Heard } from "../src/lesson/karaoke.ts";
import { planScenes } from "../src/lesson/plan.ts";
import { practiceTiming, questionEndOf } from "../src/lesson/practice.ts";
import {
  DEFAULT_MAX_PREVIEW_FRAMES,
  DEFAULT_PREVIEW_JPEG_QUALITY,
  previewRenderScale,
  selectAdaptivePreviewSamples,
} from "../src/lesson/preview-sampling.ts";
import { buildPrompt } from "../src/lesson/prompt.ts";
import { parseScript } from "../src/lesson/script.ts";
import { validate } from "../src/lesson/validate.ts";
import { runScenePool, sceneLimit } from "../src/lesson/scene-pool.ts";
import { encoderOptions, PREVIEW_SCALE, sceneProgress } from "../src/lesson/render-options.ts";
import { bodyRange, roundMs, totalFramesOf } from "../src/lesson/timeline.ts";
export { bodyRange };
import type { Cue, LessonProps, VisualsFile } from "../src/lesson/types.ts";

const root = resolve(import.meta.dirname, "..");
const FPS = 30;
// ANGLE, as scripts/render.ts: the headless browser here does not start with the default GL.
const chromiumOptions = { gl: "angle" as const };
const timeoutInMilliseconds = 180_000;
const concurrency = Number(process.env.REMOTION_CONCURRENCY) || Math.min(6, Math.max(2, Math.floor(cpus().length * 0.4)));

type Project = {
  subtitles?: { start: number; end: number; text: string; translation?: string }[];
  audio?: { path: string; start?: number; duration?: number }[];
  visuals: { kind?: string; path?: string; color?: string; start: number; end: number; source_start?: number; fit?: string }[];
  [key: string]: unknown;
};

function option(name: string): string | undefined {
  const i = process.argv.indexOf(name);
  return i === -1 ? undefined : process.argv[i + 1];
}

function hasFlag(name: string): boolean {
  return process.argv.includes(name);
}

/** `--scene-concurrency N` (mục 5.4): số cảnh song song cố định, bỏ qua kiểm RAM. Không có thì undefined. */
function parseSceneOverride(): number | undefined {
  const raw = option("--scene-concurrency");
  if (raw === undefined) return undefined;
  const value = Number(raw);
  sceneLimit({ override: value, totalBytes: 0, freeBytes: 0 }); // ném lỗi sớm nếu không hợp lệ
  return value;
}

let nvencProbe: boolean | undefined;
/** Mã hoá thử một khung bằng h264_nvenc; `OPENCUT_NVENC=0` để tắt. */
function nvencAvailable(): boolean {
  if (process.env.OPENCUT_NVENC === "0") return false;
  nvencProbe ??=
    spawnSync(process.env.OPENCUT_FFMPEG || "ffmpeg", ["-loglevel", "error", "-f", "lavfi", "-i", "color=s=256x256", "-frames:v", "1", "-c:v", "h264_nvenc", "-f", "null", "-"], { stdio: "ignore", timeout: 30_000 }).status === 0;
  return nvencProbe;
}

/** `renderMedia` bằng NVENC khi có; NVENC lỗi thì render lại bằng x264. */
async function renderEncoded(options: Parameters<typeof renderMedia>[0], preview = false): Promise<void> {
  const nvenc = nvencAvailable();
  process.stderr.write(`encoder: ${nvenc ? "h264_nvenc" : "libx264"}\n`);
  try {
    await renderMedia({ ...options, ...encoderOptions({ nvenc, preview }) });
  } catch (error) {
    if (!nvenc) throw error;
    console.warn(`lesson: NVENC lỗi, render lại bằng libx264: ${error instanceof Error ? error.message : error}`);
    nvencProbe = false;
    await renderMedia({ ...options, ...encoderOptions({ nvenc: false, preview }) });
  }
}

/** File đánh dấu `<name>.visuals.preview`: hình nền hiện tại là bản 720p, không được dựng bản cuối từ nó. */
const previewMarker = (video: string) => video.replace(/\.mp4$/i, ".preview");

function readJson<T>(path: string): T {
  // A BOM (PowerShell's Set-Content) would break JSON.parse.
  return JSON.parse(readFileSync(path, "utf8").replace(/^﻿/, "")) as T;
}

const wordsFile = (projectPath: string) => resolve(projectPath).replace(/\.project\.json$|\.json$/, "") + ".words.json";

// Whisper (whisper.cpp) lives outside git: `lesson whisper-setup` fetches it.
const whisperDir = resolve(process.env.WHISPER_DIR || join(root, "..", "..", ".cache", "whisper"));
const whisperModel = "ggml-base.bin";

async function whisperSetup(): Promise<void> {
  const { downloadWhisperModel, installWhisperCpp } = await import("@remotion/install-whisper-cpp");
  mkdirSync(whisperDir, { recursive: true });
  // The installer drops its zip in the working directory.
  process.chdir(whisperDir);
  await installWhisperCpp({ to: whisperDir, version: "1.5.5", printOutput: false });
  await downloadWhisperModel({ model: "base", folder: whisperDir, printOutput: false });
  console.log(`whisper ready in ${whisperDir}`);
}

function safeFileSize(path: string): number {
  try {
    return statSync(path).size;
  } catch {
    return 0;
  }
}

/** Ghi sự kiện telemetry có cấu trúc ra stderr (tuyệt đối không ghi stdout để tránh gãy parser). */
function emitTelemetry(event: Record<string, unknown>): void {
  const payload = {
    ts_ms: Date.now(),
    job_id: process.env.IZUMI_JOB_ID || "unknown",
    ...event,
  };
  process.stderr.write(`@@IZUMI_TELEMETRY ${JSON.stringify(payload)}\n`);
}

/**
 * Listens to the lesson's voice and writes when each token was said, next to the
 * project, so `--captions` can light the text at the real pace.
 */
function words(projectPath: string): string {
  const exe = join(whisperDir, process.platform === "win32" ? "main.exe" : "main");
  const model = join(whisperDir, whisperModel);
  if (!existsSync(exe) || !existsSync(model)) throw new Error(`whisper is not set up (${whisperDir}); run: bun run lesson whisper-setup`);
  const project = readJson<Project>(projectPath);
  const { start } = bodyRange(project);
  const out: Heard[] = [];
  for (const clip of (project.audio ?? []).filter((a) => a.duration)) {
    const wav = join(whisperDir, "voice.wav");
    const audioPath = projectMedia(projectPath, clip.path);
    const decT0 = Date.now();
    const dec = spawnSync(process.env.OPENCUT_FFMPEG || "ffmpeg", ["-y", "-loglevel", "error", "-i", audioPath, "-ar", "16000", "-ac", "1", wav], { stdio: "inherit" });
    if (dec.status !== 0) throw new Error(`ffmpeg could not read ${clip.path}`);
    emitTelemetry({ kind: "ffmpeg", stage: "whisper_decode", command: `ffmpeg -i ${basename(audioPath)} -ar 16000 -ac 1`, codec: "pcm_s16le", duration_ms: Math.max(0, Date.now() - decT0), output_bytes: safeFileSize(wav), output_frames: null });
    const base = join(whisperDir, "voice");
    const run = spawnSync(exe, ["-m", model, "-f", wav, "-l", "ja", "-ojf", "-of", base], { stdio: ["ignore", "ignore", "inherit"] });
    if (run.status !== 0) throw new Error("whisper failed");
    // Latin-1 keeps every byte: a token may hold half of a UTF-8 character.
    const json = JSON.parse(readFileSync(`${base}.json`).toString("latin1"));
    const shift = (clip.start ?? 0) - start;
    let held: number[] = [];
    let from = 0;
    for (const seg of json.transcription) {
      for (const t of seg.tokens) {
        const bytes = [...Buffer.from(t.text, "latin1")];
        if (bytes[0] === 0x5b && t.text.startsWith("[_")) continue; // [_BEG_], [_TT_..]
        if (!held.length) from = t.offsets.from;
        held = held.concat(bytes);
        let text: string;
        try {
          text = new TextDecoder("utf-8", { fatal: true }).decode(Uint8Array.from(held));
        } catch {
          continue; // half a character: wait for the rest
        }
        out.push({ text, start: from / 1000 + shift, end: t.offsets.to / 1000 + shift });
        held = [];
      }
    }
    rmSync(wav, { force: true });
    rmSync(`${base}.json`, { force: true });
  }
  const file = wordsFile(projectPath);
  writeFileSync(file, JSON.stringify(out, null, 1) + "\n", "utf8");
  return file;
}

/**
 * Remotion reads pictures from public/ only. A picture named in a scene (next to the
 * visuals file, or an absolute path) is copied to public/_lesson/ and the scene points there.
 */
export function stageImages(visuals: VisualsFile, visualsPath: string): void {
  const publicDir = join(root, "public");
  for (const scene of visuals.scenes ?? []) {
    if (scene.template === "examples") {
      for (const it of scene.items) {
        if (!it.picture || existsSync(join(publicDir, it.picture))) continue;
        const file = resolve(dirname(resolve(visualsPath)), it.picture);
        if (!existsSync(file)) {
          console.error(`warning: scene at cue ${scene.cue}: picture not found, card shown without it: ${it.picture}`);
          it.picture = undefined;
          continue;
        }
        const name = `${createHash("sha1").update(file).digest("hex").slice(0, 8)}-${basename(file)}`;
        mkdirSync(join(publicDir, "_lesson"), { recursive: true });
        copyFileSync(file, join(publicDir, "_lesson", name));
        it.picture = `_lesson/${name}`;
      }
      continue;
    }
    if (scene.template !== "image") continue;
    for (const im of scene.images) {
      if (/^https?:\/\//.test(im.src) || existsSync(join(publicDir, im.src))) continue;
      const file = resolve(dirname(resolve(visualsPath)), im.src);
      if (!existsSync(file)) throw new Error(`scene at cue ${scene.cue}: picture not found: ${im.src} (looked for ${file})`);
      const name = `${createHash("sha1").update(file).digest("hex").slice(0, 8)}-${basename(file)}`;
      mkdirSync(join(publicDir, "_lesson"), { recursive: true });
      copyFileSync(file, join(publicDir, "_lesson", name));
      im.src = `_lesson/${name}`;
    }
  }
}

export function buildProps(visualsPath: string, projectPath: string, forceAspect?: "16:9" | "9:16"): LessonProps {
  const visuals = readJson<VisualsFile>(visualsPath);
  stageImages(visuals, visualsPath);
  const aspect: "16:9" | "9:16" = forceAspect ?? (hasFlag("--short") || visuals.aspect === "9:16" ? "9:16" : "16:9");
  const isScript = /\.txt$/i.test(projectPath);
  let cues: Cue[];
  let start = 0;
  let duration = 0;
  if (isScript) {
    const parsed = parseScript(readFileSync(resolve(projectPath), "utf8"));
    cues = parsed.lines.map((l, i) => ({ start: i * 3, end: (i + 1) * 3, text: l.text, translation: l.translation, role: String(l.role) }));
    duration = Math.max(3, cues.length * 3);
  } else {
    const project = readJson<Project>(projectPath);
    cues = project.subtitles ?? [];
    const range = bodyRange(project);
    start = range.start;
    duration = Math.round((range.end - range.start) * 1000) / 1000;
  }
  const props: LessonProps = { duration, aspect, segments: planScenes(cues, visuals.scenes ?? [], start, duration) };
  // `ink` (line_cut): lay out the write inks here, in Node, since the fonts are read from disk.
  const inkW = aspect === "9:16" ? SHORTS.width : INK_W;
  const inkH = aspect === "9:16" ? SHORTS.height : INK_H;
  for (const seg of props.segments) {
    // Keyword scenes (made by planScenes for the gaps) have no `ink`.
    const own = "ink" in seg.scene ? seg.scene.ink : undefined;
    Object.assign(seg, prepareInkLayers(own, inkW, inkH));
  }
  // Always populate unified VN-style captions for 16:9 non-VN scenes when subtitles exist (or when --captions is passed).
  if (!isScript && aspect === "16:9" && (process.argv.includes("--captions") || process.argv.includes("preview") || hasFlag("--audit") || hasFlag("--audit-mode"))) {
    const wordsPath = wordsFile(projectPath);
    const heard = existsSync(wordsPath) ? readJson<Heard[]>(wordsPath) : null;
    props.captions = cues.map((c) => (heard ? align(c, start, heard) : karaoke(c, start))).filter((k) => k.end > 0 && k.start < duration);
  }
  return props;
}

async function openComposition(props: LessonProps, puppeteerInstance?: SharedBrowser) {
  const serveUrl = await bundleApp(root);
  const browserExecutable = puppeteerInstance ? null : resolveBrowserExecutable();
  const chromeMode = puppeteerInstance ? undefined : resolveChromeMode(browserExecutable);
  const composition = await selectComposition({
    serveUrl,
    id: "Lesson",
    inputProps: props,
    ...(puppeteerInstance ? { puppeteerInstance } : { browserExecutable, chromeMode }),
    chromiumOptions,
    timeoutInMilliseconds,
  });
  return { serveUrl, composition, browserExecutable, chromeMode };
}


/** A composition by id, for the commands that are not the lesson body. */
async function openById(id: string, props: Record<string, unknown>) {
  const serveUrl = await bundleApp(root);
  const browserExecutable = resolveBrowserExecutable();
  const chromeMode = resolveChromeMode(browserExecutable);
  // `selectComposition` tự mở trình duyệt thì treo "setting up the headless browser"; đưa sẵn trình duyệt thì không.
  const browser = await openAuditBrowser();
  try {
    const composition = await selectComposition({ serveUrl, id, inputProps: props, puppeteerInstance: browser, chromiumOptions, timeoutInMilliseconds });
    return { serveUrl, composition, browserExecutable, chromeMode };
  } finally {
    await browser.close({ silent: true });
  }
}

/** Copies a picture next to a scene into public/_lesson/ and returns where Remotion finds it. */
function stagePicture(src: string, baseDir: string): string | undefined {
  if (/^https?:\/\//.test(src) || existsSync(join(root, "public", src))) return src;
  const file = resolve(baseDir, src);
  if (!existsSync(file)) return undefined;
  const name = `${createHash("sha1").update(file).digest("hex").slice(0, 8)}-${basename(file)}`;
  mkdirSync(join(root, "public", "_lesson"), { recursive: true });
  copyFileSync(file, join(root, "public", "_lesson", name));
  return `_lesson/${name}`;
}

/** A thumbnail PNG from a small JSON: {"title","subtitle","badge","tag","pose"}. */
async function thumbnail(jsonPath: string): Promise<string> {
  const props = readJson<Record<string, unknown>>(jsonPath);
  const out = resolve(option("-o") ?? jsonPath.replace(/\.json$/, "") + ".png");
  const compId = Boolean(props.short) || hasFlag("--short") ? "ShortThumbnail" : "Thumbnail";
  const { serveUrl, composition, browserExecutable, chromeMode } = await openById(compId, props);
  mkdirSync(dirname(out), { recursive: true });
  await renderStill({ composition, serveUrl, output: out, frame: 0, inputProps: props, browserExecutable, chromeMode, chromiumOptions, timeoutInMilliseconds });
  return out;
}

/**
 * A vertical Short about one grammar point: the `grammar` scene at cue `--grammar`, then the
 * `examples` scene that follows it, then the `practice` scene after that when there is one.
 * Picture only (silent); the voice is cut from the project for the same span.
 */
/** A visual novel card after the grammar part of a Short: its own voice span, in cue order (`vn` in the visuals file). */
type ShortVnEntry = { cue: number; until_cue?: number; position?: "start" | "end"; background?: string; sprite: string; lines: { cue: number; who: string; text: string; vi?: string; sprite?: string }[] };

export function shortProps(visualsPath: string, projectPath: string, grammarCue: number): { props: Record<string, unknown>; spans: [number, number][]; from: number; to: number } {
  const visuals = readJson<VisualsFile>(visualsPath);
  const project = readJson<Project>(projectPath);
  const cues: Cue[] = project.subtitles ?? [];
  const scenes = [...(visuals.scenes ?? [])].sort((a, b) => a.cue - b.cue);
  const gi = scenes.findIndex((s) => s.template === "grammar" && s.cue === grammarCue);
  if (gi < 0) throw new Error(`no grammar scene at cue ${grammarCue}`);
  const g = scenes[gi];
  const ex = scenes[gi + 1];
  if (g.template !== "grammar" || !ex || ex.template !== "examples") throw new Error(`the scene after the grammar one at cue ${grammarCue} must be "examples"`);
  // A practice scene right after the examples is part of the Short (one question, with its answer).
  const maybePr = scenes[gi + 2];
  const pr = maybePr?.template === "practice" ? maybePr : undefined;
  const endIdx = pr ? gi + 2 : gi + 1;
  const endScene = pr ?? ex;
  const last = Math.min(endScene.until_cue ?? ((scenes[endIdx + 1]?.cue ?? cues.length) - 1), cues.length - 1);
  const dir = dirname(resolve(visualsPath));
  // Visual novel cards: `position: "start"` ones open the Short (Izumi's intro, the first second), the rest follow the grammar part.
  // Each card is cut from its own cues; the voice spans are joined in this order.
  const allVn = (visuals as unknown as { vn?: ShortVnEntry[] }).vn ?? [];
  const opening = allVn.filter((e) => e.position === "start");
  const closing = allVn.filter((e) => e.position !== "start");
  const spans: [number, number][] = [];
  const vnParts: Record<string, unknown>[] = [];
  let total = 0;
  const addVn = (entry: ShortVnEntry) => {
    const start = cues[entry.cue].start;
    const end = cues[entry.until_cue ?? entry.cue].end + 0.8;
    const offset = total;
    vnParts.push({
      start: offset,
      end: offset + (end - start),
      background: entry.background,
      sprite: entry.sprite,
      lines: entry.lines.map((ln) => ({ who: ln.who, text: ln.text, vi: ln.vi, sprite: ln.sprite, at: offset + (cues[ln.cue].start - start) })),
    });
    spans.push([start, end]);
    total += end - start;
  };
  for (const entry of opening) addVn(entry);
  // The grammar part starts on the cue after the opening card's last cue (its voice must not repeat),
  // jumping directly to ex.cue if there is unrelated kaiwa between the opening card and the examples.
  const lastOpening = opening[opening.length - 1];
  const afterOpeningCue = lastOpening ? (lastOpening.until_cue ?? lastOpening.cue) + 1 : g.cue;
  const grammarStartCue = lastOpening && ex.cue > afterOpeningCue ? ex.cue : afterOpeningCue;
  const from = cues[grammarStartCue].start;
  const grammarOffset = total; // the grammar part's clock starts here, after the opening card
  const to = cues[last].end + 0.8;
  spans.push([from, to]);
  total += to - from;
  for (const entry of closing) addVn(entry);
  const defaultBadge = lessonBadge(visualsPath);
  const props = {
    duration: Math.round(total * 1000) / 1000,
    background: g.background ?? "backgrounds/School/classroom-window.jpg",
    title: g.title ?? "",
    badge: option("--badge") ?? defaultBadge,
    parts: g.parts,
    join: g.join,
    note: g.note,
    items: ex.items.map((it, i) => ({
      text: it.text,
      translation: it.translation,
      picture: it.picture ? stagePicture(it.picture, dir) : undefined,
      at: grammarOffset + Math.max(0.3, (cues[Math.min(it.cue ?? ex.cue + i, cues.length - 1)].start - from)),
    })),
    footer: option("--footer"),
    practice: pr
      ? {
          question: pr.question,
          options: pr.options,
          answer: pr.answer,
          explain: pr.explain,
          think: Math.min(pr.think ?? 5, 8),
          at: grammarOffset + cues[pr.cue].start - from,
          length: to - cues[pr.cue].start,
          questionEndSec: cues[pr.cue].end - cues[pr.cue].start,
        }
      : undefined,
  };
  const gInk = "ink" in g && g.ink ? (Array.isArray(g.ink) ? g.ink : [g.ink]) : [];
  const exInk = "ink" in ex && ex.ink ? (Array.isArray(ex.ink) ? ex.ink : [ex.ink]) : [];
  const shortInks = [...gInk, ...exInk];
  const preparedShortInk = prepareInkLayers(shortInks.length ? shortInks : undefined, SHORTS.width, SHORTS.height);
  return {
    props: {
      ...props,
      vn: vnParts,
      grammarAt: grammarOffset,
      ...(shortInks.length ? { ink: preparedShortInk } : {}),
    },
    spans,
    from,
    to,
  };
}

async function shortVideo(visualsPath: string, projectPath: string): Promise<string> {
  const grammarCue = Number(option("--grammar"));
  if (!Number.isInteger(grammarCue)) throw new Error("--grammar <cue of the grammar scene> is required");
  const { props, spans } = shortProps(visualsPath, projectPath, grammarCue);
  if ((props.duration as number) >= 60) throw new Error(`the clip is ${(props.duration as number).toFixed(1)} s: a Short must be under 60 s`);
  const out = resolve(option("-o") ?? join(dirname(resolve(projectPath)), `${basename(projectPath).replace(/\.project\.json$|\.json$/, "")}.short-${grammarCue}.mp4`));
  const silent = out.replace(/\.mp4$/, ".silent.mp4");
  const { serveUrl, composition, browserExecutable, chromeMode } = await openById("Short", props);
  mkdirSync(dirname(out), { recursive: true });
  const shortT0 = Date.now();
  await renderEncoded({ composition, serveUrl, codec: "h264", outputLocation: silent, inputProps: props, browserExecutable, chromeMode, chromiumOptions, concurrency, timeoutInMilliseconds, muted: true, logLevel: "error" });
  emitTelemetry({ kind: "ffmpeg", stage: "remotion_short_render", command: `remotion render Short -> ${basename(silent)}`, codec: "h264", duration_ms: Math.max(0, Date.now() - shortT0), output_bytes: safeFileSize(silent), output_frames: composition.durationInFrames });
  const project = readJson<Project>(projectPath);
  // The voice is the longest clip: a project with an intro/outro lists those first, and they are not the lesson's voice.
  const audio = [...(project.audio ?? [])].filter((a) => a.duration).sort((x, y) => (y.duration ?? 0) - (x.duration ?? 0))[0];
  if (!audio) throw new Error("the project has no voice to cut");
  // Cut each span of the voice and join them in order, so the sound follows the picture's parts.
  const voiceStart = audio.start ?? 0;
  const cuts = spans.map(([s, e], i) => `[1:a]atrim=start=${Math.max(0, s - voiceStart).toFixed(3)}:end=${(e - voiceStart).toFixed(3)},asetpts=PTS-STARTPTS[a${i}]`);
  const joined = `${spans.map((_, i) => `[a${i}]`).join("")}concat=n=${spans.length}:v=0:a=1[ajoin];[ajoin]loudnorm=I=-16:TP=-1.0:LRA=11[aout]`;
  const muxT0 = Date.now();
  const mux = spawnSync(
    process.env.OPENCUT_FFMPEG || "ffmpeg",
    ["-y", "-loglevel", "error", "-i", silent, "-i", projectMedia(projectPath, audio.path), "-filter_complex", [...cuts, joined].join(";"), "-map", "0:v", "-map", "[aout]", "-c:v", "copy", "-c:a", "aac", "-b:a", "160k", "-shortest", out],
    { stdio: "inherit" },
  );
  rmSync(silent, { force: true });
  if (mux.status !== 0) throw new Error("ffmpeg could not add the voice");
  emitTelemetry({ kind: "ffmpeg", stage: "short_audio_mux", command: `ffmpeg mux short -> ${basename(out)}`, codec: "copy+aac", duration_ms: Math.max(0, Date.now() - muxT0), output_bytes: safeFileSize(out), output_frames: null });
  writeInkEventsIfAny(visualsPath, projectPath, out, grammarCue);
  writeSfxEventsIfAny(visualsPath, projectPath, out, grammarCue);
  return out;
}

type TimelineInkEvent = { startSec: number; durationSec: number; tool: string };

function collectInkEvents(visualsPath: string, projectPath: string, grammarCue?: number): TimelineInkEvent[] {
  const pushFrom = (baseSec: number, inks: Ink | Ink[] | undefined, out: TimelineInkEvent[]) => {
    const list = inks === undefined ? [] : Array.isArray(inks) ? inks : [inks];
    for (const ink of list) {
      if (!ink.sound) continue;
      out.push({
        startSec: Math.round((baseSec + ink.cue) * 1000) / 1000,
        durationSec: Math.round((ink.duration ?? 1.0) * 1000) / 1000,
        tool: ink.style?.tool ?? "chalk",
      });
    }
  };
  const out: TimelineInkEvent[] = [];
  if (grammarCue !== undefined && Number.isInteger(grammarCue)) {
    const { props } = shortProps(visualsPath, projectPath, grammarCue);
    const grammarAt = typeof props.grammarAt === "number" ? props.grammarAt : 0;
    const inkObj = props.ink as InkLayerProps | undefined;
    const allInks: Ink[] = [
      ...(inkObj?.inks?.map((i) => i.ink) ?? []),
      ...(inkObj?.kanjis?.map((k) => k.ink) ?? []),
      ...(inkObj?.marks ?? []),
    ];
    pushFrom(grammarAt, allInks, out);
    return out.sort((x, y) => x.startSec - y.startSec);
  }
  const props = buildProps(visualsPath, projectPath);
  for (const seg of props.segments) {
    const own = "ink" in seg.scene ? seg.scene.ink : undefined;
    pushFrom(seg.start, own, out);
    // Also collect Auto-Enrichment `sfx` entries of kind "chalk"
    if ("sfx" in seg.scene && Array.isArray(seg.scene.sfx)) {
      for (const ev of seg.scene.sfx) {
        if (ev.kind === "chalk") {
          const startSec = Math.round((seg.start + (ev.at_s ?? 0)) * 1000) / 1000;
          if (!out.some((x) => Math.abs(x.startSec - startSec) < 0.25)) {
            out.push({ startSec, durationSec: Math.round((ev.duration_s ?? 1.4) * 1000) / 1000, tool: "chalk" });
          }
        }
      }
    }
  }
  return out.sort((x, y) => x.startSec - y.startSec);
}

function writeInkEventsIfAny(visualsPath: string, projectPath: string, videoPath: string, grammarCue?: number): void {
  const events = collectInkEvents(visualsPath, projectPath, grammarCue);
  if (!events.length) return;
  const out = videoPath.replace(/\.visuals\.mp4$|\.mp4$/i, "") + ".ink-events.json";
  writeFileSync(out, JSON.stringify({ events }, null, 2) + "\n", "utf8");
}

/** The Short's corner badge: BIZ for business lessons, else `level` from the lesson's `project.yaml` (N5 without one). */
export function lessonBadge(visualsPath: string): string {
  if (/biz-|business/i.test(basename(visualsPath))) return "BIZ";
  const yaml = join(dirname(resolve(visualsPath)), "project.yaml");
  const level = existsSync(yaml) ? /^level:\s*["']?(N[1-5])\b/m.exec(readFileSync(yaml, "utf8"))?.[1] : undefined;
  return level ?? "N5";
}

/** A clip path in `project.json` is relative to the folder holding that file, not to the working directory. */
export function projectMedia(projectPath: string, clipPath: string): string {
  return resolve(dirname(resolve(projectPath)), clipPath);
}

type TimelineSfxEvent = { startSec: number; kind: "pop" | "click" | "whoosh" | "ting" };

export function collectSfxEvents(visualsPath: string, projectPath: string, grammarCue?: number): TimelineSfxEvent[] {
  if (grammarCue !== undefined && Number.isInteger(grammarCue)) return [];
  const props = buildProps(visualsPath, projectPath);
  const raw: TimelineSfxEvent[] = [];
  for (let i = 0; i < props.segments.length; i++) {
    const seg = props.segments[i];
    if (i > 0 && seg.start > 0.2) {
      raw.push({ startSec: Math.round(seg.start * 1000) / 1000, kind: "whoosh" });
    }
    if ("accent" in seg.scene && seg.scene.accent) {
      const at = seg.start + (seg.scene.accent_at ?? 0.8);
      raw.push({ startSec: Math.round(at * 1000) / 1000, kind: "pop" });
    }
    const sc = seg.scene;
    if (sc.template === "practice") {
      // "ting" when the answer lights up
      const { reveal } = practiceTiming(seg.end - seg.start, sc.think ?? 5, sc.options.length, sc.delay ?? 0, questionEndOf(seg.beatEnds));
      raw.push({ startSec: Math.round((seg.start + reveal) * 1000) / 1000, kind: "ting" });
    }
    if (sc.template === "vn" && sc.board && seg.beats) {
      // "pop" when a card or a document mark appears
      const lines = [
        ...(sc.board.rows ?? []).map((r) => r.atLine),
        ...(sc.board.document?.marks ?? []).map((m) => m.atLine),
      ].filter((x): x is number => typeof x === "number" && x > 0);
      for (const l of new Set(lines)) {
        const b = seg.beats[l];
        if (b !== undefined) raw.push({ startSec: Math.round((seg.start + b + 0.05) * 1000) / 1000, kind: "pop" });
      }
    }
    // Merge Auto-Enrichment SFX cues authored on the scene
    if ("sfx" in sc && Array.isArray(sc.sfx)) {
      for (const ev of sc.sfx) {
        if (sc.template === "practice" && ev.at_reveal) continue;
        if (ev.kind === "pop" || ev.kind === "click" || ev.kind === "whoosh" || ev.kind === "ting") {
          const startSec = Math.round((seg.start + (ev.at_s ?? 0)) * 1000) / 1000;
          raw.push({ startSec, kind: ev.kind });
        }
      }
    }
  }
  raw.sort((a, b) => a.startSec - b.startSec);
  // Thin out events closer than 0.45s so audio stays clean.
  const out: TimelineSfxEvent[] = [];
  for (const ev of raw) {
    if (!out.length || ev.startSec - out[out.length - 1].startSec >= 0.45) out.push(ev);
  }
  return out;
}

function writeSfxEventsIfAny(visualsPath: string, projectPath: string, videoPath: string, grammarCue?: number): void {
  const events = collectSfxEvents(visualsPath, projectPath, grammarCue);
  if (!events.length) return;
  const out = videoPath.replace(/\.visuals\.mp4$|\.mp4$/i, "") + ".sfx-events.json";
  writeFileSync(out, JSON.stringify({ events }, null, 2) + "\n", "utf8");
}

async function preview(visualsPath: string, projectPath: string, puppeteerInstance?: SharedBrowser): Promise<string> {
  const props = buildProps(visualsPath, projectPath);
  const dir = resolve(option("-o") ?? join(root, "out", `${basename(visualsPath).replace(/\.visuals\.json$|\.json$/, "")}-preview`));
  mkdirSync(dir, { recursive: true });
  const { serveUrl, composition, browserExecutable, chromeMode } = await openComposition(props, puppeteerInstance);
  const sampleOnly = hasFlag("--sample");
  const atRaw = option("--at");
  let atOverride: number | undefined;
  if (atRaw !== undefined) {
    const parsedAt = Number(atRaw);
    if (atRaw.startsWith("-") || !Number.isFinite(parsedAt)) {
      throw new Error(`--at must be a finite number (got: ${atRaw})`);
    }
    atOverride = parsedAt;
  }
  const maxFramesRaw = option("--max-frames");
  let maxFrames = sampleOnly ? DEFAULT_MAX_PREVIEW_FRAMES : Number.MAX_SAFE_INTEGER;
  if (maxFramesRaw !== undefined) {
    const parsedMax = Number(maxFramesRaw);
    if (maxFramesRaw.startsWith("-") || !Number.isInteger(parsedMax) || parsedMax < 1) {
      throw new Error(`--max-frames must be a positive integer (got: ${maxFramesRaw})`);
    }
    maxFrames = parsedMax;
  }
  const formatOpt = (option("--format") ?? "jpeg").toLowerCase();
  if (formatOpt !== "jpeg" && formatOpt !== "jpg" && formatOpt !== "png") {
    throw new Error(`--format must be jpeg, jpg, or png (got: ${formatOpt})`);
  }
  const usePng = formatOpt === "png";
  const ext = usePng ? "png" : "jpg";
  const scale = usePng ? 1 : previewRenderScale(composition.width, composition.height);

  // Clean stale preview frames and manifest before rendering so old .png/.jpg never mix.
  for (const entry of readdirSync(dir)) {
    if (/^\d+-.*\.(png|jpe?g|webp)$/i.test(entry) || entry === "manifest.json") {
      rmSync(join(dir, entry), { force: true });
    }
  }

  const samples = selectAdaptivePreviewSamples(props.segments, { maxFrames, atOverride });
  const frames: {
    path: string;
    start: number;
    end: number;
    cues: [number, number];
    template: string;
    scene_id: string;
    role: string;
    timestamp_sec: number;
  }[] = [];

  for (const sample of samples) {
    const s = sample.segment;
    const frame = Math.max(0, Math.min(composition.durationInFrames - 1, Math.round(sample.timestampSec * FPS)));
    const file = join(dir, `${sample.fileStem}.${ext}`);
    await renderStill({
      composition,
      serveUrl,
      output: file,
      frame,
      inputProps: props,
      ...(puppeteerInstance ? { puppeteerInstance } : { browserExecutable, chromeMode }),
      chromiumOptions,
      timeoutInMilliseconds,
      imageFormat: usePng ? "png" : "jpeg",
      ...(usePng ? {} : { jpegQuality: DEFAULT_PREVIEW_JPEG_QUALITY }),
      scale,
    });
    console.log(
      `${file}  (${s.start.toFixed(2)}–${s.end.toFixed(2)} s @ ${sample.timestampSec.toFixed(2)}s [${sample.role}], cues ${s.cues[0]}–${s.cues[1]})`,
    );
    frames.push({
      path: file,
      start: s.start,
      end: s.end,
      cues: [s.cues[0], s.cues[1]],
      template: s.scene.template,
      scene_id: sample.sceneId,
      role: sample.role,
      timestamp_sec: sample.timestampSec,
    });
  }
  // Phase 3.5: always emit manifest.json (unless --no-manifest) so Rust critic receives settled metadata.
  if (!hasFlag("--no-manifest")) {
    const manifestPath = option("--manifest") ?? join(dir, "manifest.json");
    writeFileSync(resolve(manifestPath), JSON.stringify({ version: 1, frames }, null, 2) + "\n", "utf8");
  }
  return dir;
}

async function shortPreview(visualsPath: string, projectPath: string): Promise<string> {
  const grammarCue = Number(option("--grammar"));
  if (!Number.isInteger(grammarCue)) throw new Error("--grammar <cue of the grammar scene> is required");
  const { props } = shortProps(visualsPath, projectPath, grammarCue);
  const dir = resolve(option("-o") ?? join(root, "out", `${basename(visualsPath).replace(/\.visuals\.json$|\.json$/, "")}-preview`));
  mkdirSync(dir, { recursive: true });
  const { serveUrl, composition, browserExecutable, chromeMode } = await openById("Short", props);
  const vn = (props.vn as { start: number; end: number }[] | undefined) ?? [];
  const duration = props.duration as number;
  const picks: { name: string; sec: number }[] = [];
  if (vn[0]) picks.push({ name: "01-vn-start.png", sec: Math.min(vn[0].start + 1.5, vn[0].end - 0.2) });
  const gramStart = typeof props.grammarAt === "number" ? props.grammarAt : (vn[0] ? vn[0].end : 0);
  const gramEnd = vn[1] ? vn[1].start : duration;
  picks.push({ name: "02-grammar.png", sec: Math.min(gramStart + Math.max(0.8, (gramEnd - gramStart) * 0.7), duration - 0.2) });
  if (vn[1]) picks.push({ name: "03-vn-end.png", sec: Math.min(vn[1].start + 1.2, vn[1].end - 0.2) });
  for (const p of picks) {
    const frame = Math.max(0, Math.min(composition.durationInFrames - 1, Math.round(p.sec * FPS)));
    const file = join(dir, p.name);
    await renderStill({ composition, serveUrl, output: file, frame, inputProps: props, browserExecutable, chromeMode, chromiumOptions, timeoutInMilliseconds });
    console.log(`${file}  (${p.sec.toFixed(2)} s)`);
  }
  return dir;
}

/** Ghi tiến độ ra stderr và `_logs/render_progress.log` (đọc được trong lúc build đang chạy). */
function progressReporter(output: string): (label: string) => void {
  const log = join(dirname(output), "_logs", "render_progress.log");
  mkdirSync(dirname(log), { recursive: true });
  const t0 = Date.now();
  writeFileSync(log, "", "utf8");
  return (label) => {
    const line = `${label} ${((Date.now() - t0) / 1000).toFixed(0)}s`;
    process.stderr.write(`${line}\n`);
    appendFileSync(log, `${line}\n`, "utf8");
  };
}

async function render(visualsPath: string, projectPath: string): Promise<string> {
  const props = buildProps(visualsPath, projectPath);
  const name = basename(projectPath).replace(/\.project\.json$|\.json$/, "");
  const output = resolve(option("-o") ?? join(dirname(resolve(projectPath)), `${name}.visuals.mp4`));
  mkdirSync(dirname(output), { recursive: true });

  const useSceneCache = hasFlag("--scene-cache") || hasFlag("--cache") || process.env.OPENCUT_SCENE_CACHE === "1";
  if (useSceneCache && props.segments.length > 0) {
    // Mục 5.3 PR 2: plan do `izumi scene-plan` (Rust) là nguồn sự thật; không băm cảnh ở đây nữa.
    const planPath = option("--scene-plan");
    if (!planPath) {
      throw new Error("--scene-cache cần --scene-plan <file> (sinh bởi `izumi scene-plan`)");
    }
    const totalFrames = Math.max(1, Math.round(props.duration * FPS));
    const plan = loadScenePlan(resolve(planPath), {
      segments: props.segments,
      totalFrames,
      fps: FPS,
      aspect: props.aspect ?? "16:9",
    });
    const reportPath = output.replace(/\.visuals\.mp4$|\.mp4$/i, "") + ".render-cache.json";
    const pending = plan.scenes.filter((s) => !s.cached);

    if (pending.length > 0) {
      const { serveUrl, composition, browserExecutable, chromeMode } = await openComposition(props);
      // Mục 5.4: tối đa 2 cảnh song song; RAM đang dùng từ 12 GB (máy 16 GB: trống dưới 4 GB) thì về 1; `--scene-concurrency N` ghi đè.
      const sceneOverride = parseSceneOverride();
      let activeLimit = 1;
      let done = 0;
      const report = progressReporter(output);
      let lastReason = "";
      const currentLimit = (): number => {
        const next = sceneLimit({ override: sceneOverride, totalBytes: totalmem(), freeBytes: freemem() });
        if (next.reason !== lastReason) {
          lastReason = next.reason;
          process.stderr.write(`[scene-pool] song song ${next.limit} cảnh (${next.reason})\n`);
        }
        activeLimit = next.limit;
        return next.limit;
      };
      await runScenePool(pending, currentLimit, async (seg) => {
        const tmpOut = `${seg.clip_path}.${process.pid}.tmp.mp4`;
        const t0 = Date.now();
        process.stderr.write(
          `[scene-cache] rendering scene ${seg.scene_index + 1}/${plan.scenes.length} (${seg.template}, frames ${seg.start_frame}-${seg.end_frame}, hash ${seg.scene_hash.slice(0, 10)}, song song ${activeLimit})\n`,
        );
        await renderEncoded({
          composition,
          serveUrl,
          codec: "h264",
          pixelFormat: "yuv420p",
          frameRange: [seg.start_frame, seg.end_frame],
          outputLocation: tmpOut,
          inputProps: props,
          browserExecutable,
          chromeMode,
          chromiumOptions,
          concurrency: Math.max(1, Math.floor(concurrency / activeLimit)),
          timeoutInMilliseconds,
          muted: true,
          logLevel: "error",
        });
        renameSync(tmpOut, seg.clip_path);
        done += 1;
        report(`[Scene ${done}/${pending.length} - ${Math.round((done / pending.length) * 100)}%]`);
        const sceneRenderMs = Math.max(0, Date.now() - t0);
        emitTelemetry({
          kind: "ffmpeg",
          stage: "remotion_scene",
          command: `remotion scene ${seg.scene_index + 1}/${plan.scenes.length} (${seg.template})`,
          codec: "h264",
          duration_ms: sceneRenderMs,
          output_bytes: safeFileSize(seg.clip_path),
          output_frames: seg.duration_frames,
        });
        writeCacheMeta(seg.clip_path, {
          scene_hash: seg.scene_hash,
          scene_index: seg.scene_index,
          template: seg.template,
          aspect_ratio: plan.aspect_ratio,
          fps: FPS,
          start_frame: seg.start_frame,
          end_frame: seg.end_frame,
          duration_frames: seg.duration_frames,
          outfit_id: seg.outfit_id,
          bg_id: seg.bg_id,
          render_ms: Date.now() - t0,
        });
      });
    }

    concatClipsLossless(
      plan.scenes.map((s) => s.clip_path),
      output,
    );
    writeFileSync(reportPath, JSON.stringify(plan, null, 2) + "\n", "utf8");
    process.stderr.write(
      `[scene-cache] ${plan.hits}/${plan.scenes.length} hits (${plan.scenes.length ? Math.round((plan.hits / plan.scenes.length) * 100) : 0}% cached, ${plan.misses} rendered) -> ${output}\n`,
    );
    writeInkEventsIfAny(visualsPath, projectPath, output);
    writeSfxEventsIfAny(visualsPath, projectPath, output);
    return output;
  }

  const preview720 = hasFlag("--preview-quality") && (props.aspect ?? "16:9") === "16:9";
  rmSync(previewMarker(output), { force: true });
  if (preview720) writeFileSync(previewMarker(output), "1280x720\n", "utf8");
  const { serveUrl, composition, browserExecutable, chromeMode } = await openComposition(props);
  const report = progressReporter(output);
  let shown = "";
  const fullT0 = Date.now();
  await renderEncoded({
    composition,
    serveUrl,
    codec: "h264",
    pixelFormat: "yuv420p",
    outputLocation: output,
    inputProps: props,
    browserExecutable,
    chromeMode,
    chromiumOptions,
    concurrency,
    timeoutInMilliseconds,
    muted: true,
    logLevel: "error",
    ...(preview720 ? { scale: PREVIEW_SCALE } : {}),
    onProgress: ({ renderedFrames }) => {
      const { scene, label } = sceneProgress(props.segments, renderedFrames, composition.durationInFrames, FPS);
      const key = `${scene}:${Math.floor((renderedFrames / composition.durationInFrames) * 20)}`;
      if (key === shown) return;
      shown = key;
      report(label);
    },
  }, preview720);
  emitTelemetry({
    kind: "ffmpeg",
    stage: "remotion_render",
    command: `remotion render Lesson -> ${basename(output)}`,
    codec: "h264",
    duration_ms: Math.max(0, Date.now() - fullT0),
    output_bytes: safeFileSize(output),
    output_frames: composition.durationInFrames,
  });
  writeInkEventsIfAny(visualsPath, projectPath, output);
  writeSfxEventsIfAny(visualsPath, projectPath, output);
  return output;
}

/** Makes `video` the picture of the lesson body; the intro/outro visuals stay. */
export function apply(projectPath: string, video: string): void {
  const project = readJson<Project>(projectPath);
  const { start, end } = bodyRange(project);
  const path = resolve(video);
  if (!existsSync(path)) throw new Error(`no such video: ${path}`);
  const bg = { kind: "video", path, start, end, source_start: 0, fit: "cover" };
  const kept = project.visuals.filter((v) => v.end <= start + 1e-6 || v.start >= end - 1e-6);
  // Visuals under the body (slides, colour) give way; anything before/after (intro, outro) stays.
  project.visuals = [...kept.filter((v) => v.end <= start + 1e-6), bg, ...kept.filter((v) => v.start >= end - 1e-6)];
  writeFileSync(projectPath, JSON.stringify(project, null, 2) + "\n", "utf8");
}

/** The cues of a project, or of a script not voiced yet (one per spoken line). */
function cuesOf(path: string): { cues: Cue[]; title?: string; errors: string[]; warnings: string[] } {
  if (/\.txt$/i.test(path)) {
    const r = parseScript(readFileSync(resolve(path), "utf8"));
    const cues = r.lines.map((l, i) => ({ start: i, end: i + 1, text: l.text, translation: l.translation }));
    return { cues, errors: r.errors.map((e) => `script ${e}`), warnings: r.warnings.map((w) => `script ${w}`) };
  }
  const project = readJson<Project>(resolve(path));
  return { cues: project.subtitles ?? [], title: typeof project.title === "string" ? project.title : undefined, errors: [], warnings: [] };
}

/** Kiểm visuals với kịch bản; `audit` thì chạy thêm DOM audit. Trả `false` khi có lỗi. */
async function check(a: string, b: string, audit: boolean, reportOut?: string, browser?: SharedBrowser): Promise<boolean> {
  const { cues, errors: scriptErrors, warnings: scriptWarnings } = cuesOf(b);
  const dir = dirname(resolve(a));
  const found = (src: string) => {
    if (src.startsWith("izumi-layers:")) {
      const body = src.split(":")[1] || "default";
      return existsSync(join(root, "public", "izumi-layers", "body", `${body}.png`));
    }
    return existsSync(resolve(dir, src)) || existsSync(join(root, "public", src));
  };
  const visualsData = readJson<VisualsFile>(resolve(a));
  const report = validate(visualsData, cues.length, found);
  const errors = [...scriptErrors, ...report.errors];
  const warnings = [...scriptWarnings, ...report.warnings];
  for (const w of warnings) console.log(`warning: ${w}`);
  for (const e of errors) console.log(`error: ${e}`);
  if (errors.length) return false;

  if (audit) {
    const aspect: "16:9" | "9:16" = hasFlag("--short") || visualsData.aspect === "9:16" ? "9:16" : "16:9";
    const props = buildProps(a, b, aspect);
    const reportPath = reportOut ?? join(dir, "layout_report.json");
    const domReport = await runDomAudit({ root, visualsPath: a, aspect, props, reportPath, browser });
    for (const sc of domReport.scenes) {
      for (const v of sc.violations) {
        console.log(`audit ${v.severity} [scene ${sc.scene_index} ${sc.template} @f${sc.frame}]: ${v.code} — ${v.message}`);
      }
    }
    console.log(
      `${a}: audit ${domReport.summary.ok ? "ok" : "FAILED"} (${domReport.summary.passed_scenes}/${domReport.summary.total_scenes} scenes passed, ` +
        `${domReport.summary.error_count} errors, ${domReport.summary.warning_count} warnings, ${domReport.summary.duration_ms} ms) -> ${resolve(reportPath)}`,
    );
    if (!domReport.summary.ok) return false;
  } else {
    console.log(`${a}: ok (${warnings.length} warnings)`);
  }
  return true;
}

async function main() {
  const [cmd, a, b] = process.argv.slice(2);
  try {
    if (cmd === "prompt" && a) {
      // What to give a language model so it writes the visuals file (see opencut_scenes.py).
      const { cues, title } = cuesOf(a);
      console.log(buildPrompt(cues, title));
    } else if (cmd === "check" && a && b) {
      const audit = hasFlag("--audit-mode") || hasFlag("--audit");
      if (!(await check(a, b, audit, option("--out") ?? option("-o")))) process.exit(1);
    } else if (cmd === "audit-preview" && a && b) {
      // DOM audit rồi preview trên cùng một Chromium; audit lỗi thì không dựng preview.
      const browser = await openAuditBrowser();
      let ok = false;
      try {
        // `-o` ở đây là thư mục preview, nên báo cáo audit chỉ nhận `--out`.
        ok = await check(a, b, true, option("--out"), browser);
        if (ok) await preview(a, b, browser);
      } finally {
        await browser.close({ silent: true });
      }
      if (!ok) process.exit(1);
    } else if (cmd === "thumbnail" && a) {
      console.log(await thumbnail(resolve(a)));
    } else if (cmd === "short" && a && b) {
      console.log(await shortVideo(a, b));
    } else if (cmd === "ink-events" && a && b) {
      const grammarCue = option("--grammar");
      const events = collectInkEvents(a, b, grammarCue !== undefined ? Number(grammarCue) : undefined);
      const out = resolve(option("-o") ?? b.replace(/\.project\.json$|\.json$/, "") + ".ink-events.json");
      writeFileSync(out, JSON.stringify({ events }, null, 2) + "\n", "utf8");
      console.log(`${out} (${events.length} events)`);
    } else if (cmd === "short-preview" && a && b) {
      await shortPreview(a, b);
    } else if (cmd === "whisper-setup") {
      await whisperSetup();
    } else if (cmd === "words" && a) {
      console.log(words(resolve(a)));
    } else if (cmd === "apply" && a && b) {
      apply(resolve(a), b);
      console.log(`${a}: body picture is ${resolve(b)}`);
    } else if (cmd === "preview" && a && b) {
      await preview(a, b);
    } else if (cmd === "render" && a && b) {
      console.log(await render(a, b));
    } else if (cmd === "build" && a && b) {
      const video = await render(a, b);
      apply(resolve(b), video);
      console.log(video);
    } else {
      console.error("usage: bun run lesson <preview|render|build> <x.visuals.json> <x.project.json> [-o out]\n       bun run lesson apply <x.project.json> <bg.mp4>");
      process.exit(2);
    }
  } catch (error) {
    console.error(`lesson: ${error instanceof Error ? error.message : error}`);
    process.exit(1);
  }
}

if (process.argv[1] && resolve(process.argv[1]) === import.meta.filename) await main();
