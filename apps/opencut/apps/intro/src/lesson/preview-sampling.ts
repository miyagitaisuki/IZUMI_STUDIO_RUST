import { practiceTiming } from "./practice.ts";
import type { Segment } from "./types.ts";

/** Default upper bound on preview frames for long lessons (~2.4 MB at 1280x720 JPEG q80). */
export const DEFAULT_MAX_PREVIEW_FRAMES = 24;

/** Target maximum pixel dimension for preview stills (1920x1080 -> 1280x720). */
export const DEFAULT_PREVIEW_MAX_DIM = 1280;

/** Default JPEG quality for preview stills (~80–150 KB/frame at 1280x720). */
export const DEFAULT_PREVIEW_JPEG_QUALITY = 80;

export type PreviewSampleRole =
  | "settled_60pct"
  | "settled_50pct_short"
  | "practice_question"
  | "practice_answer"
  | "custom_early"
  | "custom_late"
  | "override";

export type PreviewSampleSpec = {
  segmentIndex: number;
  segment: Segment;
  sceneId: string;
  role: PreviewSampleRole;
  timestampSec: number;
  /** File basename without extension (e.g. `01-vn-cue0` or `05-practice-cue12-q`). */
  fileStem: string;
};

function roundSec(value: number): number {
  return Math.round(value * 1000) / 1000;
}

/**
 * Clamps a candidate timestamp to the settled window `[start + 0.3, end - 0.2]`.
 * For short scenes (`duration < 1.5s`), returns the exact midpoint (`start + 50%`).
 */
export function clampSettledTimestamp(sec: number, start: number, end: number): number {
  const duration = end - start;
  if (!Number.isFinite(duration) || duration <= 0) {
    return roundSec(Number.isFinite(start) ? start : 0);
  }
  if (duration < 1.5) {
    return roundSec(start + duration * 0.5);
  }
  const minSec = start + 0.3;
  const maxSec = end - 0.2;
  const target = Number.isFinite(sec) ? sec : start + duration * 0.6;
  return roundSec(Math.max(minSec, Math.min(maxSec, target)));
}

/**
 * Computes settled preview timestamps for a single timeline segment.
 *
 * Rules (Phase 3.5 Adaptive & Settled-Frame Critic Sampling):
 * - Short scenes (`< 1.5s`): single frame at `50%`.
 * - `practice` with `beats[1]` (`questionEndSec`): 2 frames at `questionEndSec + 0.5s`
 *   and `reveal + 0.5s` (falls back to `60%` when `questionEndSec` is absent).
 * - `custom` with `duration >= 6s`: 2 frames at `30%` and `75%`.
 * - Default: single frame at `60%`, clamped to `[start + 0.3, end - 0.2]`.
 */
export function computeSettledSamplesForSegment(
  segment: Segment,
  segmentIndex: number,
  atOverride?: number,
): PreviewSampleSpec[] {
  const start = segment.start;
  const end = segment.end;
  const duration = Math.max(0, end - start);
  const idxPad = String(segmentIndex + 1).padStart(2, "0");
  const template = segment.scene.template;
  const cue0 = segment.cues[0];
  const explicitId = segment.scene.template === "custom_scene" ? segment.scene.id?.trim() : undefined;
  const sceneId = explicitId || `scene-${idxPad}-${template}-cue${cue0}`;
  const baseStem = `${idxPad}-${template}-cue${cue0}`;

  if (atOverride !== undefined && Number.isFinite(atOverride)) {
    const ratio = Math.max(0, Math.min(1, atOverride));
    const ts = clampSettledTimestamp(start + duration * ratio, start, end);
    return [{ segmentIndex, segment, sceneId, role: "override", timestampSec: ts, fileStem: baseStem }];
  }

  if (duration < 1.5) {
    const ts = clampSettledTimestamp(start + duration * 0.5, start, end);
    return [{ segmentIndex, segment, sceneId, role: "settled_50pct_short", timestampSec: ts, fileStem: baseStem }];
  }

  if (segment.scene.template === "practice") {
    const beats = segment.beats;
    const questionEndSec =
      Array.isArray(beats) && beats.length >= 2 && Number.isFinite(beats[1]) && beats[1] > 0
        ? beats[1]
        : undefined;
    if (questionEndSec !== undefined) {
      const qSec = clampSettledTimestamp(start + questionEndSec + 0.5, start, end);
      const { reveal } = practiceTiming(
        duration,
        segment.scene.think ?? 5,
        segment.scene.options.length,
        segment.scene.delay ?? 0,
        questionEndSec,
      );
      const aSec = clampSettledTimestamp(start + reveal + 0.5, start, end);
      const picks: PreviewSampleSpec[] = [
        {
          segmentIndex,
          segment,
          sceneId,
          role: "practice_question",
          timestampSec: qSec,
          fileStem: `${baseStem}-q`,
        },
      ];
      if (Math.abs(aSec - qSec) >= 0.4) {
        picks.push({
          segmentIndex,
          segment,
          sceneId,
          role: "practice_answer",
          timestampSec: aSec,
          fileStem: `${baseStem}-a`,
        });
      }
      return picks;
    }
  }

  if (segment.scene.template === "custom_scene" && duration >= 6.0) {
    const earlySec = clampSettledTimestamp(start + duration * 0.3, start, end);
    const lateSec = clampSettledTimestamp(start + duration * 0.75, start, end);
    const picks: PreviewSampleSpec[] = [
      {
        segmentIndex,
        segment,
        sceneId,
        role: "custom_early",
        timestampSec: earlySec,
        fileStem: `${baseStem}-early`,
      },
    ];
    if (Math.abs(lateSec - earlySec) >= 0.4) {
      picks.push({
        segmentIndex,
        segment,
        sceneId,
        role: "custom_late",
        timestampSec: lateSec,
        fileStem: `${baseStem}-late`,
      });
    }
    return picks;
  }

  const ts = clampSettledTimestamp(start + duration * 0.6, start, end);
  return [{ segmentIndex, segment, sceneId, role: "settled_60pct", timestampSec: ts, fileStem: baseStem }];
}

function pickEvenly<T>(items: T[], count: number): T[] {
  if (count <= 0 || items.length === 0) return [];
  if (items.length <= count) return [...items];
  if (count === 1) return [items[0]];
  const last = items.length - 1;
  const denom = count - 1;
  const seen = new Set<number>();
  const out: T[] = [];
  for (let i = 0; i < count; i++) {
    const idx = Math.round((i * last) / denom);
    if (!seen.has(idx)) {
      seen.add(idx);
      out.push(items[idx]);
    }
  }
  return out;
}

function samplePriorityTier(sample: PreviewSampleSpec, index: number, total: number): number {
  if (index === 0 || index === total - 1) return 0;
  const tpl = sample.segment.scene.template;
  if (tpl === "custom_scene" || tpl === "practice") return 1;
  if (tpl === "title" || tpl === "grammar") return 2;
  return 3;
}

/**
 * Selects settled preview samples across all segments.
 * - Short/medium lessons (`totalSamples <= maxFrames`): returns every settled sample.
 * - Long lessons (`totalSamples > maxFrames`): priority-filters by template importance
 *   (opening/closing -> custom & practice -> title & grammar -> evenly spaced remaining)
 *   while preserving chronological order.
 */
export function selectAdaptivePreviewSamples(
  segments: Segment[],
  opts?: { maxFrames?: number; atOverride?: number },
): PreviewSampleSpec[] {
  const maxFrames = opts?.maxFrames ?? DEFAULT_MAX_PREVIEW_FRAMES;
  if (segments.length === 0 || maxFrames <= 0) return [];

  const all: PreviewSampleSpec[] = [];
  for (let i = 0; i < segments.length; i++) {
    all.push(...computeSettledSamplesForSegment(segments[i], i, opts?.atOverride));
  }
  if (all.length <= maxFrames) {
    return all;
  }

  const buckets: number[][] = [[], [], [], []];
  for (let i = 0; i < all.length; i++) {
    buckets[samplePriorityTier(all[i], i, all.length)].push(i);
  }

  const chosen = new Set<number>();
  for (const bucket of buckets) {
    const remaining = maxFrames - chosen.size;
    if (remaining <= 0) break;
    for (const idx of pickEvenly(bucket, remaining)) {
      chosen.add(idx);
    }
  }

  return [...chosen].sort((a, b) => a - b).map((idx) => all[idx]);
}

/**
 * Computes Remotion `renderStill` scale factor so the largest dimension is at most `maxDim`
 * (e.g. `1920x1080` -> `1280x720`, `1080x1920` -> `720x1280`).
 */
export function previewRenderScale(
  width: number,
  height: number,
  maxDim = DEFAULT_PREVIEW_MAX_DIM,
): number {
  const largest = Math.max(1, width, height);
  if (!Number.isFinite(largest) || !Number.isFinite(maxDim) || maxDim <= 0) {
    return 1;
  }
  return Math.min(1, maxDim / largest);
}
