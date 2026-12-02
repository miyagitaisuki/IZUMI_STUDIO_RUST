import { describe, expect, test } from "bun:test";
import { validate } from "./validate";

const cues = 5;
const noPicture = () => false;
const allGlyphs = () => true;

const scene = (ink: unknown) => ({ scenes: [{ template: "title", cue: 0, title: "T", ink }] });

describe("ink field in visuals.json", () => {
  test("valid write ink passes", () => {
    const r = validate(scene({ type: "write", text: "こんにちは", cue: 1, x: 0.1, y: 0.2 }), cues, noPicture, allGlyphs);
    expect(r.errors).toEqual([]);
  });

  test("a list of inks is accepted", () => {
    const r = validate(
      scene([
        { type: "write", text: "あ", cue: 1, x: 0.1, y: 0.2 },
        { type: "mark", kind: "underline", target: { x: 0.1, y: 0.2, w: 0.3, h: 0.1 }, cue: 2 },
      ]),
      cues,
      noPicture,
      allGlyphs,
    );
    expect(r.errors).toEqual([]);
  });

  test("invalid ink reports the scene and ink index", () => {
    const r = validate(scene([{ type: "write", text: "あ", cue: 1, x: 2, y: 0.2 }]), cues, noPicture, allGlyphs);
    expect(r.errors.some((e) => e.includes("ink[0]"))).toBe(true);
  });

  test("missing glyph is an error", () => {
    const r = validate(scene({ type: "write", text: "ẹ", cue: 1, x: 0.1, y: 0.2 }), cues, noPicture, () => false);
    expect(r.errors.some((e) => e.includes("ink[0]") && e.includes("ẹ"))).toBe(true);
  });
});
