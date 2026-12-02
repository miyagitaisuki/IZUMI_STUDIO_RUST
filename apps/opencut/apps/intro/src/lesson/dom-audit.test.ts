import { expect, test } from "bun:test";

import { analyzeDomSnapshot, getSafeZoneSpec } from "./DomAudit";
import { fitText, fitTextOnNLines, measureText } from "./layout-utils";
import { validate } from "./validate";

test("9:16 safe zone uses SHORTS forbidden margins", () => {
  const z = getSafeZoneSpec("9:16", 1080, 1920);
  expect(z.left).toBe(60);
  expect(z.top).toBe(200);
  expect(z.right).toBe(880);
  expect(z.bottom).toBe(1280);
  expect(z.forbidden_regions.length).toBe(3);
});

test("analyzeDomSnapshot passes when all 9:16 elements stay inside safe zone without overlap", () => {
  const res = analyzeDomSnapshot({
    frame: 45,
    aspect: "9:16",
    width: 1080,
    height: 1920,
    template: "vn",
    scene_index: 0,
    cue: 0,
    elements: [
      { id: "vn-chalkboard", role: "board", rect: { x: 60, y: 230, w: 820, h: 420 } },
      { id: "vn-board-formula", role: "text", rect: { x: 84, y: 310, w: 740, h: 90 } },
      { id: "vn-sprite-short", role: "sprite", rect: { x: 700, y: 860, w: 170, h: 170 } },
      { id: "vn-dialogue-box", role: "dialogue-box", rect: { x: 60, y: 1045, w: 820, h: 225 } },
    ],
  });
  expect(res.ok).toBe(true);
  expect(res.violations).toEqual([]);
});

test("analyzeDomSnapshot detects Shorts forbidden zone intrusion, clipping, and text/sprite collision", () => {
  const res = analyzeDomSnapshot({
    frame: 60,
    aspect: "9:16",
    width: 1080,
    height: 1920,
    template: "compare",
    scene_index: 1,
    cue: 2,
    elements: [
      { id: "compare-right-item-1", role: "text", rect: { x: 80, y: 1240, w: 860, h: 80 } },
      { id: "vn-sprite-short", role: "sprite", rect: { x: 500, y: 1220, w: 200, h: 200 } },
      { id: "ruby-clipped", role: "ruby", rect: { x: 100, y: 260, w: 120, h: 40 }, rubyClippedTopPx: 8 },
    ],
  });
  expect(res.ok).toBe(false);
  const codes = res.violations.map((v) => v.code);
  expect(codes).toContain("SHORTS_SAFE_ZONE_VIOLATION");
  expect(codes).toContain("OVERLAP_COLLISION");
  expect(codes).toContain("FURIGANA_CLIPPED");
});

test("validate accepts v2 optional fields (aspect, anchor, layout, overlay, sfx) while staying backward-compatible", () => {
  const r = validate(
    {
      schema_version: 2,
      aspect: "9:16",
      scenes: [
        {
          template: "compare",
          cue: 0,
          until_cue: 1,
          title: "敬語{けいご}",
          left: { title: "NG", items: ["行{い}く"] },
          right: { title: "OK", items: ["伺{うかが}う"] },
          anchor: { start_utterance: "u01", end_utterance: "u02", start_s: 0.2, end_s: 6.4 },
          layout: { aspect: "9:16", strategy: "vertical_stack", font_scale: 0.88, has_furigana: true },
          overlay: { kind: "progress_pill", total: 2 },
          sfx: [
            { kind: "whoosh", at_s: 0 },
            { kind: "pop", at_s: 0.35 },
          ],
        },
      ],
    },
    2,
    () => true,
  );
  expect(r.errors).toEqual([]);
});

test("layout-utils measureText & fitText shrink long Japanese text with furigana to stay inside withinWidth", () => {
  const shortM = measureText({ text: "食{た}べる", fontFamily: "sans-serif", fontSize: 40 });
  const longM = measureText({ text: "食{た}べる前{まえ}に必{かなら}ず手{て}を洗{あら}いましょう", fontFamily: "sans-serif", fontSize: 40 });
  expect(longM.width).toBeGreaterThan(shortM.width);
  expect(shortM.height).toBeGreaterThan(40 * 1.5);

  const fitted = fitText({
    text: "ビジネスメールの基本書式を一つずつ丁寧に確認しましょう",
    withinWidth: 600,
    fontFamily: "sans-serif",
    maxFontSize: 60,
    minFontSize: 14,
  });
  expect(fitted.fontSize).toBeLessThan(60);
  expect(fitted.width).toBeLessThanOrEqual(600);

  const clamped = fitText({
    text: "ビジネスメールの基本書式を一つずつ丁寧に確認しましょう",
    withinWidth: 200,
    fontFamily: "sans-serif",
    maxFontSize: 60,
    minFontSize: 18,
  });
  expect(clamped.fontSize).toBe(18);

  const multi = fitTextOnNLines({
    text: "ビジネスメールの基本書式を一つずつ丁寧に確認しましょう",
    withinWidth: 600,
    maxLines: 2,
    fontFamily: "sans-serif",
    maxFontSize: 60,
    minFontSize: 14,
  });
  expect(multi.fontSize).toBeGreaterThan(fitted.fontSize);
});

test("Pitfall 2: layout-utils measures ruby cluster as Math.max(width(base), width(rt) * 0.55) for long furigana", () => {
  const baseOnly = measureText({ text: "承", fontFamily: "sans-serif", fontSize: 40 });
  const texttsRuby = measureText({ text: "承{うけたまわ}", fontFamily: "sans-serif", fontSize: 40 });
  const pipeRuby = measureText({ text: "{承|うけたまわ}", fontFamily: "sans-serif", fontSize: 40 });

  // 承 = 1 char (40px), うけたまわ = 5 chars * 40 * 0.55 = 110px -> max(40, 110) = 110px
  expect(texttsRuby.width).toBeCloseTo(pipeRuby.width, 4);
  expect(texttsRuby.width).toBeGreaterThan(baseOnly.width * 2.5);

  const fitPlain = fitText({
    text: "承りました",
    withinWidth: 260,
    fontFamily: "sans-serif",
    maxFontSize: 60,
    minFontSize: 14,
  });
  const fitLongRuby = fitText({
    text: "承{うけたまわ}りました",
    withinWidth: 260,
    fontFamily: "sans-serif",
    maxFontSize: 60,
    minFontSize: 14,
  });
  expect(fitLongRuby.fontSize).toBeLessThan(fitPlain.fontSize);
  expect(fitLongRuby.width).toBeLessThanOrEqual(260);
});
