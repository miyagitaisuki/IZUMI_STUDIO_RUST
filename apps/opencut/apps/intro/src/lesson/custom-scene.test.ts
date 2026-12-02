import { describe, expect, test } from "bun:test";
import React from "react";
// @ts-expect-error react-dom/server lacks bundled .d.ts in this workspace
import { renderToStaticMarkup } from "react-dom/server";

import { RubyText } from "./custom-kit";
import { analyzeDomSnapshot } from "./dom-audit-core";

describe("Phase 3 custom_scene & DomAudit", () => {
  test("6. CustomScene crash marker triggers CUSTOM_SCENE_CRASH error in DomAudit", () => {
    const snap = analyzeDomSnapshot({
      frame: 10,
      aspect: "16:9",
      width: 1920,
      height: 1080,
      template: "custom_scene",
      elements: [
        {
          id: "broken-scene",
          role: "text",
          customCrash: true,
          rect: { x: 100, y: 100, w: 600, h: 120 },
        },
      ],
    });
    expect(snap.ok).toBe(false);
    expect(snap.violations.some((v) => v.code === "CUSTOM_SCENE_CRASH" && v.severity === "error")).toBe(true);
  });

  test("7. TreeWalker text elements overflowing 16:9 and 9:16 fail without data-audit-role", () => {
    const snap16 = analyzeDomSnapshot({
      frame: 15,
      aspect: "16:9",
      width: 1920,
      height: 1080,
      template: "custom_scene",
      elements: [
        {
          id: "tw-text-0",
          role: "text",
          rect: { x: 1850, y: 200, w: 200, h: 40 },
          fontSizePx: 30,
        },
      ],
    });
    expect(snap16.ok).toBe(false);
    expect(snap16.violations.some((v) => v.code === "OUT_OF_VIEWPORT")).toBe(true);

    const snap9 = analyzeDomSnapshot({
      frame: 15,
      aspect: "9:16",
      width: 1080,
      height: 1920,
      template: "custom_scene",
      elements: [
        {
          id: "tw-text-1",
          role: "text",
          rect: { x: 80, y: 1750, w: 400, h: 60 },
          fontSizePx: 30,
        },
      ],
    });
    expect(snap9.ok).toBe(false);
    expect(snap9.violations.some((v) => v.code === "SHORTS_SAFE_ZONE_VIOLATION")).toBe(true);
  });

  test("RubyText converts Kanji{kana} into <ruby> without leaking raw braces", () => {
    const html = renderToStaticMarkup(React.createElement(RubyText, { text: "日本語{にほんご}の勉強{べんきょう}" }));
    expect(html).toContain("<ruby");
    expect(html).toContain("<rt");
    expect(html).not.toContain("{");
    expect(html).not.toContain("}");
  });
});
