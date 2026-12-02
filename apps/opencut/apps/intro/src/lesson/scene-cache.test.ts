import { describe, expect, test } from "bun:test";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

import {
  buildSceneCachePlan,
  canonicalJson,
  computeAudioSegmentHash,
  computeSceneHash,
  partitionFrames,
} from "../../scripts/scene-cache.ts";
import type { Cue, LessonProps } from "./types.ts";

describe("scene-cache (Phase 3)", () => {
  test("canonicalJson sorts nested object keys deterministically", () => {
    const a = canonicalJson({ b: 1, a: { z: "日本語", y: [3, 2, 1] } });
    const b = canonicalJson({ a: { y: [3, 2, 1], z: "日本語" }, b: 1 });
    expect(a).toBe(b);
    expect(a).toBe('{"a":{"y":[3,2,1],"z":"日本語"},"b":1}');
  });

  test("partitionFrames covers [0, totalFrames - 1] with zero gaps or overlaps", () => {
    const segs = [
      { start: 0, end: 3.0 },
      { start: 3.0, end: 7.5 },
      { start: 7.5, end: 12.0 },
    ];
    const ranges = partitionFrames(segs, 360, 30);
    expect(ranges).toEqual([
      [0, 89],
      [90, 224],
      [225, 359],
    ]);
    for (let i = 1; i < ranges.length; i++) {
      expect(ranges[i][0]).toBe(ranges[i - 1][1] + 1);
    }
    expect(ranges[0][0]).toBe(0);
    expect(ranges[ranges.length - 1][1]).toBe(359);
  });

  test("computeSceneHash ignores non-visual cue metadata and busts on outfit/bg/aspect changes", () => {
    const baseScene = {
      template: "vn",
      cue: 0,
      until_cue: 2,
      background: "backgrounds/School/classroom.jpg",
      sprite: "izumi-layers:office:smile",
      board: { title: "敬語{けいご}", rows: [{ label: "A", text: "承{うけたまわ}りました" }] },
    };
    const sameVisualsDifferentCue = { ...baseScene, cue: 10, until_cue: 12, anchor: "u_010" };
    const h1 = computeSceneHash({ scene: baseScene, aspectRatio: "16:9", durationFrames: 90 });
    const h2 = computeSceneHash({ scene: sameVisualsDifferentCue, aspectRatio: "16:9", durationFrames: 90 });
    expect(h1).toBe(h2);

    const diffOutfit = computeSceneHash({
      scene: { ...baseScene, sprite: "izumi-layers:casual:smile" },
      aspectRatio: "16:9",
      durationFrames: 90,
    });
    const diffAspect = computeSceneHash({
      scene: baseScene,
      aspectRatio: "9:16",
      durationFrames: 90,
    });
    expect(diffOutfit).not.toBe(h1);
    expect(diffAspect).not.toBe(h1);
  });

  test("editing 1 scene in a 4-scene lesson keeps unchanged scenes cached", () => {
    const dir = mkdtempSync(join(tmpdir(), "opencut-cache-test-"));
    try {
      const cues: Cue[] = [
        { start: 0, end: 3, text: "一" },
        { start: 3, end: 6, text: "二" },
        { start: 6, end: 9, text: "三" },
        { start: 9, end: 12, text: "四" },
      ];
      const makeProps = (scene3Title: string): LessonProps => ({
        duration: 12,
        aspect: "16:9",
        segments: [
          { start: 0, end: 3, cues: [0, 0], scene: { template: "title", cue: 0, title: "S0" } },
          { start: 3, end: 6, cues: [1, 1], scene: { template: "title", cue: 1, title: "S1" } },
          { start: 6, end: 9, cues: [2, 2], scene: { template: "title", cue: 2, title: "S2" } },
          { start: 9, end: 12, cues: [3, 3], scene: { template: "title", cue: 3, title: scene3Title } },
        ],
      });

      const plan1 = buildSceneCachePlan(makeProps("S3-orig"), cues, 360, dir, 30);
      expect(plan1.hits).toBe(0);
      expect(plan1.misses).toBe(4);
      // Simulate all 4 clips written to cache
      for (const s of plan1.scenes) {
        writeFileSync(s.clipPath, "fake-mp4-bytes");
      }

      // Re-plan unchanged -> 100% cache hit
      const planSame = buildSceneCachePlan(makeProps("S3-orig"), cues, 360, dir, 30);
      expect(planSame.hits).toBe(4);
      expect(planSame.misses).toBe(0);
      expect(planSame.hitRate).toBe(1);

      // Edit ONLY scene 3 -> scenes 0 and 1 stay cached (HITs); scene 2 (outgoing 0.5s transition) & scene 3 MISS
      const planEdited = buildSceneCachePlan(makeProps("S3-updated"), cues, 360, dir, 30);
      expect(planEdited.scenes[0].cached).toBe(true);
      expect(planEdited.scenes[1].cached).toBe(true);
      expect(planEdited.scenes[2].cached).toBe(false);
      expect(planEdited.scenes[3].cached).toBe(false);
      expect(planEdited.hits).toBe(2);
      expect(planEdited.misses).toBe(2);
      expect(computeAudioSegmentHash([cues[0]])).toHaveLength(16);
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
  });
});
