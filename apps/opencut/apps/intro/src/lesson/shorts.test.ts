import { describe, expect, test } from "bun:test";
import { SHORT_BOARD_RECT, SHORTS } from "./shorts";

describe("Shorts safe zone", () => {
  test("content starts below the top cover", () => {
    expect(SHORTS.contentTop).toBeGreaterThanOrEqual(SHORTS.coveredTop);
    expect(SHORTS.practiceTop).toBeGreaterThanOrEqual(SHORTS.coveredTop);
  });

  test("the footer sits above the bottom cover", () => {
    expect(SHORTS.height - SHORTS.footerBottom).toBeLessThanOrEqual(SHORTS.height - SHORTS.coveredBottom);
  });

  test("the frame is 9:16", () => {
    expect(SHORTS.width * 16).toBe(SHORTS.height * 9);
  });

  test("blackboard rect stays inside the Shorts safe zone", () => {
    expect(SHORT_BOARD_RECT.top).toBeGreaterThanOrEqual(SHORTS.coveredTop);
    expect(SHORT_BOARD_RECT.top + SHORT_BOARD_RECT.height).toBeLessThanOrEqual(SHORTS.height - SHORTS.coveredBottom);
    expect(SHORT_BOARD_RECT.left).toBeGreaterThanOrEqual(SHORTS.margin);
    expect(SHORT_BOARD_RECT.left + SHORT_BOARD_RECT.width).toBeLessThanOrEqual(SHORTS.width - SHORTS.coveredRight);
  });
});
