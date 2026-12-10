import { expect, test } from "bun:test";

import { characterRegions } from "../../scripts/dom-audit.ts";
import { characterOverlapViolations } from "./dom-audit-core";
import { isCharacterShot } from "./video-bg";

test("only Blender shot videos dock the content", () => {
  expect(isCharacterShot("blender-shots/demo/shot_01.mp4")).toBe(true);
  expect(isCharacterShot("scenes/intro/desk.mp4")).toBe(false);
  expect(isCharacterShot("imeji-images/a.png")).toBe(false);
});

test("a board covering the character inside the video is an error", () => {
  const regions = characterRegions("/nowhere", "blender-shots/demo/shot_01.mp4");
  const board = (x: number, w: number) => ({ id: "card", role: "board" as const, rect: { x, y: 200, w, h: 300 } });
  expect(characterOverlapViolations([board(60, 1320)], regions, 1920, 1080).map((v) => v.code)).toEqual(["OVERLAP_COLLISION"]);
  expect(characterOverlapViolations([board(60, 1000)], regions, 1920, 1080)).toEqual([]);
});
