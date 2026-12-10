import { expect, test } from "bun:test";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

import { lessonBadge, projectMedia } from "./lesson.ts";

test("a clip path is resolved from the folder of project.json", () => {
  const project = join("lessons", "a", "a.project.json");
  expect(projectMedia(project, join("textts", "a.mp3"))).toBe(resolve("lessons", "a", "textts", "a.mp3"));
  const absolute = resolve("elsewhere", "v.mp3");
  expect(projectMedia(project, absolute)).toBe(absolute);
});

test("the Short badge is the level in project.yaml", () => {
  const dir = mkdtempSync(join(tmpdir(), "badge-"));
  expect(lessonBadge(join(dir, "a.visuals.json"))).toBe("N5");
  writeFileSync(join(dir, "project.yaml"), "title: x\nlevel: N2\n");
  expect(lessonBadge(join(dir, "a.visuals.json"))).toBe("N2");
  expect(lessonBadge(join(dir, "biz-a.visuals.json"))).toBe("BIZ");
  rmSync(dir, { recursive: true, force: true });
});
