import { describe, expect, test } from "bun:test";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

import { loadScenePlan, validateScenePlan, type ExpectedScenes } from "./scene-plan.ts";

const FP = "src-0123456789abcdef01234567";

function expected(): ExpectedScenes {
  return {
    segments: [
      { start: 0, end: 1.5, scene: { template: "title" } },
      { start: 1.5, end: 3, scene: { template: "bullets" } },
    ],
    totalFrames: 90,
    fps: 30,
    aspect: "16:9",
  };
}

function plan(overrides: Record<string, unknown> = {}, clipDir = "/nonexistent") {
  return {
    schema_version: 1,
    renderer_fingerprint: FP,
    aspect_ratio: "16:9",
    fps: 30,
    total_frames: 90,
    hits: 0,
    misses: 2,
    scenes: [
      { scene_index: 0, template: "title", start_frame: 0, end_frame: 44, duration_frames: 45, scene_hash: "aa", cached: false, clip_path: `${clipDir}/aa.mp4`, outfit_id: "", bg_id: "" },
      { scene_index: 1, template: "bullets", start_frame: 45, end_frame: 89, duration_frames: 45, scene_hash: "bb", cached: false, clip_path: `${clipDir}/bb.mp4`, outfit_id: "", bg_id: "" },
    ],
    ...overrides,
  };
}

describe("scene plan (Mục 5.3 PR 2)", () => {
  test("accepts a plan that matches the scenes built in TS", () => {
    const p = validateScenePlan(plan(), "x.json", expected());
    expect(p.scenes.length).toBe(2);
  });

  test("fails fast on wrong schema_version", () => {
    expect(() => validateScenePlan(plan({ schema_version: 2 }), "x.json", expected())).toThrow(/schema_version 2/);
  });

  test("fails fast on malformed renderer_fingerprint", () => {
    expect(() => validateScenePlan(plan({ renderer_fingerprint: "v1" }), "x.json", expected())).toThrow(/renderer_fingerprint/);
  });

  test("fails when frame ranges differ from the TS scenes", () => {
    const bad = plan();
    bad.scenes[1].start_frame = 46;
    bad.scenes[1].duration_frames = 44;
    expect(() => validateScenePlan(bad, "x.json", expected())).toThrow(/khác bài dựng/);
  });

  test("fails when total_frames or scene count differ", () => {
    expect(() => validateScenePlan(plan({ total_frames: 91 }), "x.json", expected())).toThrow(/total_frames/);
    const exp = expected();
    exp.segments.pop();
    expect(() => validateScenePlan(plan(), "x.json", exp)).toThrow(/cảnh trong plan/);
  });

  test("fails when a cached clip is missing on disk", () => {
    const p = plan({ hits: 1, misses: 1 });
    p.scenes[0].cached = true;
    expect(() => validateScenePlan(p, "x.json", expected())).toThrow(/thiếu/);
  });

  test("missing file and invalid JSON are reported by path", () => {
    const dir = mkdtempSync(join(tmpdir(), "scene-plan-test-"));
    try {
      expect(() => loadScenePlan(join(dir, "none.json"), expected())).toThrow(/izumi scene-plan/);
      const broken = join(dir, "broken.json");
      writeFileSync(broken, "{ not json");
      expect(() => loadScenePlan(broken, expected())).toThrow(/không phải JSON/);
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
  });
});
