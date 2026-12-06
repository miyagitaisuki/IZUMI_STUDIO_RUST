/**
 * Sinh golden cho `izumi scene-plan` (Mục 5.3 PR 2) từ CHÍNH logic dựng bài của TypeScript:
 * `bodyRange` + `planScenes` (cảnh mặc định, làm tròn) + `buildSceneCachePlan` (băm, khoảng frame).
 * Rust phải khớp từng trường; golden do TS sinh, không sửa tay (quy tắc 13).
 *
 *   bun run apps/opencut/apps/intro/scripts/gen-scene-plan-golden.ts
 */

import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";

import { planScenes } from "../src/lesson/plan.ts";
import { bodyRange, roundMs, totalFramesOf, type TimelineProject } from "../src/lesson/timeline.ts";
import type { Cue, LessonProps, VisualsFile } from "../src/lesson/types.ts";
import { buildSceneCachePlan } from "./scene-cache.ts";

const FPS = 30;
const repo = resolve(import.meta.dirname, "../../../../..");
const fixtures = join(repo, "tests/golden_lessons/fixtures/scene_plan");
const out = join(repo, "crates/izumi-pipeline/tests/scene_plan_parity/golden.json");

/** Ca: (tên, thư mục chứa visuals, tên file project). */
const CASES: { name: string; dir: string; project: string }[] = [
  { name: "biz-mail-ch4-2", dir: "biz-mail-ch4-2", project: "biz-mail-ch4-2.project.json" },
  { name: "biz-mail-ch4-2-noaudio", dir: "biz-mail-ch4-2", project: "biz-mail-ch4-2-noaudio.project.json" },
  { name: "try-n2-48-52", dir: "try-n2-48-52", project: "try-n2-48-52.project.json" },
];

const readJson = <T>(path: string): T => JSON.parse(readFileSync(path, "utf8")) as T;

const cases = CASES.map(({ name, dir, project: projectFile }) => {
  const project = readJson<TimelineProject & { subtitles?: Cue[] }>(join(fixtures, dir, projectFile));
  const visuals = readJson<VisualsFile>(join(fixtures, dir, `${dir}.visuals.json`));
  const cues = (project.subtitles ?? []) as Cue[];
  const range = bodyRange(project);
  const duration = roundMs(range.end - range.start);
  const aspect: "16:9" | "9:16" = visuals.aspect === "9:16" ? "9:16" : "16:9";
  const segments = planScenes(cues, visuals.scenes ?? [], range.start, duration);
  const totalFrames = totalFramesOf(duration, FPS);
  const props: LessonProps = { duration, aspect, segments };
  const cacheDir = mkdtempSync(join(tmpdir(), "scene-plan-golden-"));
  let plan;
  try {
    plan = buildSceneCachePlan(props, cues, totalFrames, cacheDir, FPS);
  } finally {
    rmSync(cacheDir, { recursive: true, force: true });
  }
  return {
    name,
    visuals: `${dir}/${dir}.visuals.json`,
    project: `${dir}/${projectFile}`,
    body_start: range.start,
    duration,
    fps: FPS,
    total_frames: totalFrames,
    segments: segments.map((s) => ({
      start: s.start,
      end: s.end,
      cues: s.cues,
      beats: s.beats ?? [],
      scene: s.scene,
    })),
    scenes: plan.scenes.map((s) => ({
      scene_index: s.sceneIndex,
      template: s.template,
      start_frame: s.startFrame,
      end_frame: s.endFrame,
      duration_frames: s.durationFrames,
      scene_hash: s.sceneHash,
      outfit_id: s.outfitId,
      bg_id: s.bgId,
    })),
  };
});

mkdirSync(dirname(out), { recursive: true });
writeFileSync(out, JSON.stringify({ renderer_version: "v1", cases }, null, 1) + "\n", "utf8");
console.log(`wrote ${out} (${cases.length} cases)`);
