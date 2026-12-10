import { describe, expect, test } from "bun:test";
import {
  clampSettledTimestamp,
  computeSettledSamplesForSegment,
  previewRenderScale,
  selectAdaptivePreviewSamples,
} from "./preview-sampling.ts";
import type { Segment } from "./types.ts";

function makeSegment(
  start: number,
  end: number,
  template: Segment["scene"]["template"],
  extra?: Partial<Segment>,
): Segment {
  const baseScene =
    template === "practice"
      ? { template: "practice" as const, cue: 0, question: "Q", options: ["A", "B", "C"], answer: 0, think: 5 }
      : template === "custom_scene"
        ? { template: "custom_scene" as const, cue: 0, custom_component: "DemoScene", custom_props: {} }
        : template === "title"
          ? { template: "title" as const, cue: 0, title: "Title" }
          : template === "grammar"
            ? { template: "grammar" as const, cue: 0, parts: [{ text: "〜わけにはいかない" }] }
            : { template: "vn" as const, cue: 0, lines: [{ who: "Izumi", text: "こんにちは" }] };

  return {
    start,
    end,
    cues: [0, 1],
    scene: baseScene,
    ...extra,
  };
}

describe("preview-sampling (Phase 3.5)", () => {
  test("clamps settled timestamp to [start + 0.3, end - 0.2] and uses 50% for < 1.5s", () => {
    expect(clampSettledTimestamp(10.0, 10, 20)).toBe(10.3);
    expect(clampSettledTimestamp(19.95, 10, 20)).toBe(19.8);
    expect(clampSettledTimestamp(16.0, 10, 20)).toBe(16.0);
    expect(clampSettledTimestamp(5.0, 5, 6.0)).toBe(5.5);
  });

  test("default scene picks 60% settled frame and short scene picks 50%", () => {
    const normal = computeSettledSamplesForSegment(makeSegment(10, 20, "vn"), 0);
    expect(normal).toHaveLength(1);
    expect(normal[0].role).toBe("settled_60pct");
    expect(normal[0].timestampSec).toBe(16);

    const shortSeg = computeSettledSamplesForSegment(makeSegment(0, 1.0, "vn"), 1);
    expect(shortSeg).toHaveLength(1);
    expect(shortSeg[0].role).toBe("settled_50pct_short");
    expect(shortSeg[0].timestampSec).toBe(0.5);
  });

  test("practice scene with beatEnds[0] picks questionEndSec + 0.5s and answer reveal + 0.5s", () => {
    const seg = makeSegment(10, 28, "practice", { beats: [0, 9.0], beatEnds: [4.0, 12.0] });
    const picks = computeSettledSamplesForSegment(seg, 2);
    expect(picks).toHaveLength(2);
    expect(picks[0].role).toBe("practice_question");
    expect(picks[0].timestampSec).toBe(14.5);
    expect(picks[1].role).toBe("practice_answer");
    // countFrom = max(0.35 + 0.45*4 = 2.15, 4.0) = 4.0 -> reveal = 9.0 -> +0.5 = 19.5
    expect(picks[1].timestampSec).toBe(19.5);
  });

  test("practice scene without beats falls back cleanly to 60% settled frame", () => {
    const seg = makeSegment(0, 10, "practice");
    const picks = computeSettledSamplesForSegment(seg, 0);
    expect(picks).toHaveLength(1);
    expect(picks[0].role).toBe("settled_60pct");
    expect(picks[0].timestampSec).toBe(6);
  });

  test("custom scene >= 6s picks 30% and 75%; custom < 6s picks single 60%", () => {
    const longCustom = computeSettledSamplesForSegment(makeSegment(0, 10, "custom_scene"), 0);
    expect(longCustom).toHaveLength(2);
    expect(longCustom[0].role).toBe("custom_early");
    expect(longCustom[0].timestampSec).toBe(3);
    expect(longCustom[1].role).toBe("custom_late");
    expect(longCustom[1].timestampSec).toBe(7.5);

    const shortCustom = computeSettledSamplesForSegment(makeSegment(0, 4, "custom_scene"), 1);
    expect(shortCustom).toHaveLength(1);
    expect(shortCustom[0].role).toBe("settled_60pct");
    expect(shortCustom[0].timestampSec).toBe(2.4);
  });

  test("selectAdaptivePreviewSamples keeps all for short/medium lessons and priority-filters long lessons", () => {
    expect(selectAdaptivePreviewSamples([])).toEqual([]);

    const medium = Array.from({ length: 10 }, (_, i) => makeSegment(i * 5, (i + 1) * 5, "vn"));
    expect(selectAdaptivePreviewSamples(medium)).toHaveLength(10);

    const long: Segment[] = Array.from({ length: 30 }, (_, i) => {
      if (i === 0) return makeSegment(0, 5, "title");
      if (i === 5) return makeSegment(25, 35, "custom_scene");
      if (i === 15) return makeSegment(75, 93, "practice", { beats: [0, 9.0], beatEnds: [4.0, 12.0] });
      return makeSegment(i * 5, (i + 1) * 5, "vn");
    });
    const picked = selectAdaptivePreviewSamples(long, { maxFrames: 10 });
    expect(picked).toHaveLength(10);
    // Must stay strictly chronological
    for (let i = 1; i < picked.length; i++) {
      expect(picked[i].timestampSec).toBeGreaterThanOrEqual(picked[i - 1].timestampSec);
    }
    // Must prioritize custom & practice scenes
    expect(picked.some((p) => p.role === "custom_early")).toBe(true);
    expect(picked.some((p) => p.role === "practice_question")).toBe(true);
  });

  test("previewRenderScale maps 1920x1080 -> 1280x720 and never upscales", () => {
    expect(Math.round(1920 * previewRenderScale(1920, 1080))).toBe(1280);
    expect(Math.round(1080 * previewRenderScale(1920, 1080))).toBe(720);
    expect(previewRenderScale(800, 600)).toBe(1);
  });
});
