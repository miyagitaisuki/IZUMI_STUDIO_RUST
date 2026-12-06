/**
 * File kế hoạch cảnh do `izumi scene-plan` (Rust) ghi (Mục 5.3 PR 2). Đây là nguồn sự thật duy nhất:
 * TypeScript không băm cảnh nữa, chỉ kiểm file và render các cảnh `cached: false`.
 *
 * Mọi lệch lạc đều dừng ngay (fail-fast): thiếu file, sai `schema_version`, sai `renderer_fingerprint`,
 * khoảng frame không khớp các cảnh dựng ở TS, hoặc clip đánh dấu `cached` nhưng đã mất trên đĩa.
 */

import { existsSync, readFileSync } from "node:fs";

import { partitionFrames } from "./scene-cache.ts";

export const SCENE_PLAN_SCHEMA_VERSION = 1;

export type ScenePlanEntry = {
  scene_index: number;
  template: string;
  start_frame: number;
  end_frame: number;
  duration_frames: number;
  scene_hash: string;
  cached: boolean;
  clip_path: string;
  outfit_id: string;
  bg_id: string;
};

export type ScenePlanFile = {
  schema_version: number;
  renderer_fingerprint: string;
  aspect_ratio: string;
  fps: number;
  total_frames: number;
  hits: number;
  misses: number;
  scenes: ScenePlanEntry[];
};

/** Các cảnh dựng ở TS (`props.segments`) và tổng frame: plan phải khớp, nếu không thì dừng. */
export type ExpectedScenes = {
  segments: { start: number; end: number; scene: unknown }[];
  totalFrames: number;
  fps: number;
  aspect: "16:9" | "9:16";
};

const FINGERPRINT_PATTERN = /^src-[0-9a-f]{24}$/;

export function loadScenePlan(path: string, expected: ExpectedScenes): ScenePlanFile {
  if (!existsSync(path)) {
    throw new Error(`thiếu file kế hoạch cảnh ${path}: chạy \`izumi scene-plan\` trước`);
  }
  let raw: unknown;
  try {
    raw = JSON.parse(readFileSync(path, "utf8"));
  } catch (error) {
    throw new Error(`file kế hoạch cảnh ${path} không phải JSON: ${(error as Error).message}`);
  }
  const plan = validateScenePlan(raw, path, expected);
  return plan;
}

/** Kiểm cấu trúc và khớp với các cảnh TS dựng. Ném lỗi có tên trường khi sai. */
export function validateScenePlan(raw: unknown, path: string, expected: ExpectedScenes): ScenePlanFile {
  const fail = (message: string): never => {
    throw new Error(`plan ${path}: ${message}`);
  };
  if (!raw || typeof raw !== "object") fail("không phải đối tượng");
  const plan = raw as ScenePlanFile;

  if (plan.schema_version !== SCENE_PLAN_SCHEMA_VERSION) {
    fail(`schema_version ${String(plan.schema_version)}, cần ${SCENE_PLAN_SCHEMA_VERSION}`);
  }
  if (typeof plan.renderer_fingerprint !== "string" || !FINGERPRINT_PATTERN.test(plan.renderer_fingerprint)) {
    fail(`renderer_fingerprint sai định dạng: ${String(plan.renderer_fingerprint)}`);
  }
  if (plan.fps !== expected.fps) fail(`fps ${plan.fps}, bài dựng ở ${expected.fps}`);
  if (plan.aspect_ratio !== expected.aspect) fail(`aspect_ratio ${plan.aspect_ratio}, bài dựng ở ${expected.aspect}`);
  if (plan.total_frames !== expected.totalFrames) {
    fail(`total_frames ${plan.total_frames}, bài dựng ${expected.totalFrames} frame`);
  }
  if (!Array.isArray(plan.scenes)) fail("thiếu scenes");
  if (plan.scenes.length !== expected.segments.length) {
    fail(`${plan.scenes.length} cảnh trong plan, bài dựng ${expected.segments.length} cảnh`);
  }

  const ranges = partitionFrames(expected.segments, expected.totalFrames, expected.fps);
  let hits = 0;
  plan.scenes.forEach((entry, i) => {
    const at = `cảnh ${i}`;
    if (entry.scene_index !== i) fail(`${at}: scene_index ${entry.scene_index}`);
    const [start, end] = ranges[i];
    if (entry.start_frame !== start || entry.end_frame !== end) {
      fail(`${at}: khoảng [${entry.start_frame}, ${entry.end_frame}] khác bài dựng [${start}, ${end}]`);
    }
    if (entry.duration_frames !== end - start + 1) fail(`${at}: duration_frames sai`);
    const template = String((expected.segments[i].scene as { template?: unknown })?.template ?? "");
    if (entry.template !== template) fail(`${at}: template "${entry.template}", bài dựng "${template}"`);
    if (!entry.clip_path.endsWith(`${entry.scene_hash}.mp4`)) fail(`${at}: clip_path không khớp scene_hash`);
    if (entry.cached) {
      if (!existsSync(entry.clip_path)) fail(`${at}: đánh dấu cached nhưng thiếu ${entry.clip_path}; chạy lại \`izumi scene-plan\``);
      hits += 1;
    }
  });
  if (hits !== plan.hits || plan.scenes.length - hits !== plan.misses) fail("hits/misses không khớp số cảnh");
  return plan;
}
