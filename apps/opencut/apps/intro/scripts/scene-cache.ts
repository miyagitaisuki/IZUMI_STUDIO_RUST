/**
 * Scene-Level SHA256 Render Cache & Lossless FFmpeg Concat (`apps/intro/scripts/scene-cache.ts`).
 *
 * Byte-for-byte hash parity with `scripts/scene_cache.py`:
 *   SceneHash = SHA256(canonicalJson({
 *     aspect_ratio, audio_segment_hash, beats, bg_id, captions,
 *     component_props, duration_frames, fps, next_scene_fingerprint,
 *     outfit_id, pan_parity, renderer_version, transition_index
 *   }))
 */
import { createHash } from "node:crypto";
import { spawnSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, renameSync, rmSync, statSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";

import type { Cue, LessonProps, Segment } from "../src/lesson/types.ts";

export const RENDERER_VERSION = "v1";
export const TRANSITION_SEC = 0.5;
const IGNORED_SCENE_KEYS = new Set(["cue", "until_cue", "anchor", "anchor_end", "sfx"]);

/**
 * Deterministic UTF-8 JSON matching Python's
 * `json.dumps(val, sort_keys=True, separators=(",", ":"), ensure_ascii=False)`.
 */
/**
 * Số như `json.dumps` của Python sau `_normalize_for_json` (Mục 5.3, quyết định 4):
 * số nguyên đầy đủ chữ số (`int(x)`), số thực theo `repr(float)` (dạng mũ khi exp < -4 hoặc >= 16).
 */
export function pythonNumber(x: number): string {
  if (Number.isNaN(x)) return "NaN";
  if (!Number.isFinite(x)) return x > 0 ? "Infinity" : "-Infinity";
  if (x === 0) return "0";
  if (Number.isInteger(x)) return BigInt(x).toString();
  // toExponential() không đối số: chữ số ngắn nhất khứ hồi, như repr của Python.
  const [mantissa, expText] = x.toExponential().split("e");
  const exp = Number(expText);
  const sign = mantissa.startsWith("-") ? "-" : "";
  const digits = mantissa.replace(/[-.]/g, "");
  const decpt = exp + 1;
  if (exp >= -4 && exp < 16) {
    let body: string;
    if (decpt <= 0) body = "0." + "0".repeat(-decpt) + digits;
    else if (decpt >= digits.length) body = digits + "0".repeat(decpt - digits.length);
    else body = digits.slice(0, decpt) + "." + digits.slice(decpt);
    return sign + body;
  }
  const frac = digits.length > 1 ? "." + digits.slice(1) : "";
  const expSign = exp < 0 ? "-" : "+";
  return `${sign}${digits[0]}${frac}e${expSign}${String(Math.abs(exp)).padStart(2, "0")}`;
}

export function canonicalJson(value: unknown): string {
  if (typeof value === "number") {
    return pythonNumber(value);
  }
  if (value === null || typeof value !== "object") {
    return JSON.stringify(value);
  }
  if (Array.isArray(value)) {
    return "[" + value.map((item) => canonicalJson(item === undefined ? null : item)).join(",") + "]";
  }
  const obj = value as Record<string, unknown>;
  const keys = Object.keys(obj)
    .filter((k) => obj[k] !== undefined)
    .sort();
  return "{" + keys.map((k) => `${JSON.stringify(k)}:${canonicalJson(obj[k])}`).join(",") + "}";
}

/** `int(round(sec * 1000))` của Python: làm tròn half-even (JS `Math.round` làm tròn lên ở .5). */
function ms(sec: number): number {
  const x = Number(sec) * 1000;
  const floor = Math.floor(x);
  const diff = x - floor;
  if (diff < 0.5) return floor;
  if (diff > 0.5) return floor + 1;
  return floor % 2 === 0 ? floor : floor + 1;
}

export function extractOutfitId(scene: Record<string, unknown>): string {
  const sprite = scene.sprite;
  if (typeof sprite !== "string" || !sprite.trim()) return "";
  const s = sprite.trim();
  if (s.startsWith("izumi-layers:")) {
    const parts = s.split(":");
    return parts[1] ?? "";
  }
  const m = /izumi[-_/]([a-z0-9_-]+)/i.exec(s);
  return m ? m[1] : s;
}

export function extractBgId(scene: Record<string, unknown>): string {
  const bg = scene.background;
  return typeof bg === "string" ? bg.trim() : "";
}

export function sceneVisualPayload(scene: Record<string, unknown>): Record<string, unknown> {
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(scene)) {
    if (!IGNORED_SCENE_KEYS.has(k) && v !== null && v !== undefined) {
      out[k] = v;
    }
  }
  return out;
}

export function computeAudioSegmentHash(cuesSlice: Cue[]): string {
  const baseStart = cuesSlice.length ? Number(cuesSlice[0].start ?? 0) : 0;
  const payload = cuesSlice.map((c) => ({
    rel_start_ms: ms(Number(c.start ?? 0) - baseStart),
    rel_end_ms: ms(Number(c.end ?? 0) - baseStart),
    text: String(c.text ?? ""),
    translation: String(c.translation ?? ""),
  }));
  return createHash("sha256").update(canonicalJson(payload), "utf8").digest("hex").slice(0, 16);
}

export function computeSceneFingerprint(scene: Record<string, unknown>): string {
  return createHash("sha256")
    .update(canonicalJson(sceneVisualPayload(scene)), "utf8")
    .digest("hex")
    .slice(0, 16);
}

export type SceneHashParams = {
  scene: Record<string, unknown>;
  aspectRatio: "16:9" | "9:16";
  durationFrames: number;
  audioSegmentHash?: string;
  beats?: number[];
  captionsSlice?: Record<string, unknown>[];
  nextSceneFingerprint?: string;
  transitionIndex?: number;
  panParity?: number;
  fps?: number;
  rendererVersion?: string;
};

export function computeSceneHash(params: SceneHashParams): string {
  const payload = {
    aspect_ratio: params.aspectRatio,
    audio_segment_hash: params.audioSegmentHash ?? "",
    beats_ms: (params.beats ?? []).map((b) => ms(b)),
    bg_id: extractBgId(params.scene),
    captions: params.captionsSlice ?? [],
    component_props: sceneVisualPayload(params.scene),
    duration_frames: Math.trunc(params.durationFrames),
    fps: Math.trunc(params.fps ?? 30),
    next_scene_fingerprint: params.nextSceneFingerprint ?? "",
    outfit_id: extractOutfitId(params.scene),
    pan_parity: Math.trunc(params.panParity ?? 0),
    renderer_version: params.rendererVersion ?? RENDERER_VERSION,
    transition_index: Math.trunc(params.transitionIndex ?? -1),
  };
  return createHash("sha256").update(canonicalJson(payload), "utf8").digest("hex");
}

/**
 * Partition `[0, totalFrames - 1]` into contiguous inclusive `[startFrame, endFrame]` ranges
 * covering every frame of the composition with zero overlaps or gaps.
 */
export function partitionFrames(
  segments: Pick<Segment, "start" | "end">[],
  totalFrames: number,
  fps: number = 30,
): [number, number][] {
  if (!segments.length || totalFrames <= 0) return [];
  const starts = segments.map((s) => Math.max(0, Math.min(totalFrames - 1, Math.round(s.start * fps))));
  starts[0] = 0;
  const ranges: [number, number][] = [];
  for (let i = 0; i < segments.length; i++) {
    const prevEnd = i === 0 ? -1 : ranges[i - 1][1];
    let sf = i === 0 ? starts[0] : Math.max(prevEnd + 1, starts[i]);
    if (sf >= totalFrames) sf = totalFrames - 1;
    const ef =
      i + 1 < segments.length
        ? Math.max(sf, Math.min(totalFrames - 1, starts[i + 1] - 1))
        : totalFrames - 1;
    ranges.push([sf, ef]);
  }
  return ranges;
}

export type PlannedSegmentRender = {
  sceneIndex: number;
  template: string;
  startFrame: number;
  endFrame: number;
  durationFrames: number;
  sceneHash: string;
  clipPath: string;
  cached: boolean;
  outfitId: string;
  bgId: string;
};

export type SceneCachePlan = {
  aspectRatio: "16:9" | "9:16";
  fps: number;
  totalFrames: number;
  cacheDir: string;
  hits: number;
  misses: number;
  hitRate: number;
  savedFrames: number;
  scenes: PlannedSegmentRender[];
};

export function buildSceneCachePlan(
  props: LessonProps,
  cues: Cue[],
  totalFrames: number,
  cacheDir: string,
  fps: number = 30,
): SceneCachePlan {
  const resolvedCache = resolve(cacheDir);
  mkdirSync(resolvedCache, { recursive: true });
  const aspectRatio: "16:9" | "9:16" = props.aspect === "9:16" ? "9:16" : "16:9";
  const segments = props.segments ?? [];
  const ranges = partitionFrames(segments, totalFrames, fps);
  const fingerprints = segments.map((s) => computeSceneFingerprint(s.scene as unknown as Record<string, unknown>));
  const transFrames = Math.round(TRANSITION_SEC * fps);

  const scenes: PlannedSegmentRender[] = segments.map((seg, i) => {
    const [startFrame, endFrame] = ranges[i];
    const durationFrames = Math.max(1, endFrame - startFrame + 1);
    const nextFrames = i + 1 < segments.length ? ranges[i + 1][1] - ranges[i + 1][0] + 1 : 0;
    const hasOverlap = i + 1 < segments.length && Math.min(transFrames, durationFrames, nextFrames) > 0;
    const c0 = Math.max(0, seg.cues[0]);
    const c1 = Math.min(cues.length - 1, seg.cues[1]);
    const cueSlice = cues.length && c0 <= c1 ? cues.slice(c0, c1 + 1) : [];
    const audioSegmentHash = computeAudioSegmentHash(cueSlice);

    const segStartSec = startFrame / fps;
    const segEndSec = (endFrame + 1) / fps;
    const captionsSlice = (props.captions ?? [])
      .filter((k) => k.end > segStartSec && k.start < segEndSec)
      .map((k) => ({
        start_ms: ms(k.start - segStartSec),
        end_ms: ms(k.end - segStartSec),
        units: k.units.map((u) => ({
          base: u.base,
          reading: u.reading ?? "",
          start_ms: ms(u.start - segStartSec),
          end_ms: ms(u.end - segStartSec),
        })),
        translation: k.translation ?? "",
      }));

    const sceneRecord = seg.scene as unknown as Record<string, unknown>;
    const sceneHash = computeSceneHash({
      scene: sceneRecord,
      aspectRatio,
      durationFrames,
      audioSegmentHash,
      beats: seg.beats,
      captionsSlice,
      nextSceneFingerprint: hasOverlap ? fingerprints[i + 1] : "",
      transitionIndex: hasOverlap ? i % 6 : -1,
      panParity: aspectRatio === "9:16" ? 0 : i % 2,
      fps,
    });

    const clipPath = join(resolvedCache, `${sceneHash}.mp4`);
    const cached = existsSync(clipPath) && statSync(clipPath).size > 0;

    return {
      sceneIndex: i,
      template: seg.scene.template,
      startFrame,
      endFrame,
      durationFrames,
      sceneHash,
      clipPath,
      cached,
      outfitId: extractOutfitId(sceneRecord),
      bgId: extractBgId(sceneRecord),
    };
  });

  const hits = scenes.filter((s) => s.cached).length;
  const misses = scenes.length - hits;
  const savedFrames = scenes.filter((s) => s.cached).reduce((acc, s) => acc + s.durationFrames, 0);

  return {
    aspectRatio,
    fps,
    totalFrames,
    cacheDir: resolvedCache,
    hits,
    misses,
    hitRate: scenes.length ? Math.round((hits / scenes.length) * 10000) / 10000 : 0,
    savedFrames,
    scenes,
  };
}

export function concatClipsLossless(clipPaths: string[], outputPath: string): string {
  if (!clipPaths.length) throw new Error("concatClipsLossless: no clips provided");
  const out = resolve(outputPath);
  mkdirSync(dirname(out), { recursive: true });
  if (clipPaths.length === 1) {
    copyFileSync(resolve(clipPaths[0]), out);
    return out;
  }

  const listPath = join(dirname(out), `.concat-${process.pid}-${Date.now()}.txt`);
  const lines = clipPaths.map((p) => {
    const posix = resolve(p).replace(/\\/g, "/").replace(/'/g, "'\\''");
    return `file '${posix}'`;
  });
  writeFileSync(listPath, lines.join("\n") + "\n", "utf8");
  try {
    const ffmpeg = process.env.OPENCUT_FFMPEG || "ffmpeg";
    const run = spawnSync(
      ffmpeg,
      ["-y", "-loglevel", "error", "-f", "concat", "-safe", "0", "-i", listPath, "-c", "copy", "-movflags", "+faststart", out],
      { stdio: "pipe", encoding: "utf8" },
    );
    if (run.status !== 0) {
      throw new Error(`ffmpeg concat failed: ${(run.stderr || "").trim()}`);
    }
  } finally {
    rmSync(listPath, { force: true });
  }
  return out;
}

export function writeCacheMeta(clipPath: string, meta: Record<string, unknown>): void {
  const metaPath = clipPath.replace(/\.mp4$/i, ".json");
  const tmpPath = `${metaPath}.${process.pid}.tmp`;
  writeFileSync(tmpPath, JSON.stringify({ ...meta, updated_at: new Date().toISOString() }, null, 2) + "\n", "utf8");
  renameSync(tmpPath, metaPath);
}
