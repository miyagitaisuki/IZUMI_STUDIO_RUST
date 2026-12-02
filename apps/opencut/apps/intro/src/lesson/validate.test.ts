import { expect, test } from "bun:test";

import { buildPrompt } from "./prompt";
import { validate } from "./validate";

const ok = () => true;

test("a good file has no errors", () => {
  const r = validate(
    {
      scenes: [
        { template: "title", cue: 0, title: "T" },
        { template: "chart", cue: 1, kind: "bar", items: [{ label: "a", value: 1 }, { label: "b", value: 2 }], highlight: 1, accent: "star" },
        {
          template: "email",
          cue: 2,
          to: "yamamoto-s@aaaa.co.jp",
          cc: "tanaka-y@aaaa.co.jp",
          subject: "販促イベント第2回打ち合わせのご案内",
          body: [{ tag: "A", text: "山本様（CC 田中様）", tone: "sky" }, "いつも大変お世話になっております。"],
          signature: ["東海電気株式会社 小泉陽子"],
          focus: "subject",
        },
      ],
    },
    3,
    ok,
  );
  expect(r.errors).toEqual([]);
});

test("reports what is wrong, scene by scene", () => {
  const r = validate(
    {
      scenes: [
        { template: "nope", cue: 0 },
        { template: "title", cue: 9, title: "" },
        { template: "chart", cue: 1, kind: "line", items: [{ label: "a", value: "3" }] },
        { template: "grammar", cue: 2, parts: [{ text: "a" }] },
        { template: "image", cue: 2, images: [{ src: "missing.png" }] },
      ],
    },
    3,
    () => false,
  );
  const all = r.errors.join("\n");
  expect(all).toMatch(/scenes\[0\].*template must be/);
  expect(all).toMatch(/scenes\[1\].*cue must be an integer 0\.\.2/);
  expect(all).toMatch(/scenes\[1\].*title is required/);
  expect(all).toMatch(/kind must be/);
  expect(all).toMatch(/items needs at least 2/);
  expect(all).toMatch(/parts needs at least 2/);
  expect(all).toMatch(/picture not found: missing.png/);
});

test("not a scenes file", () => {
  expect(validate([], 3).errors[0]).toMatch(/scenes/);
});

test("the prompt numbers every cue and carries the translation", () => {
  const p = buildPrompt([{ start: 1, end: 2.5, text: "会社{かいしゃ}で", translation: "Ở công ty" }, { start: 3, end: 4, text: "はい" }], "Bài 1");
  expect(p).toContain("0 [1.0-2.5s] 会社{かいしゃ}で  | Ở công ty");
  expect(p).toContain("1 [3.0-4.0s] はい");
  expect(p).toContain("Lesson: Bài 1");
});

test("cards board: too many or too long cards warn, bad atLine errors", () => {
  const lines = [{ who: "いずみ", text: "a" }, { who: "いずみ", text: "b" }];
  const rows = Array.from({ length: 7 }, (_, i) => ({ jp: i === 0 ? "とても長い長い長い長い長い長い長い長い長い長い言葉です" : "短い", vi: "x", atLine: 1 }));
  rows.push({ jp: "x", vi: "y", atLine: 5 });
  const r = validate({ scenes: [{ template: "vn", cue: 0, sprite: "s.png", lines, board: { style: "cards", rows } }] }, 1, ok);
  expect(r.errors.some((e) => e.includes("atLine"))).toBe(true);
  expect(r.warnings.some((w) => w.includes("at most 6"))).toBe(true);
  expect(r.warnings.some((w) => w.includes("wraps"))).toBe(true);
});

test("document board: marks must point at an id", () => {
  const lines = [{ who: "いずみ", text: "a" }];
  const document = { lines: [{ id: "to", text: "社長殿" }], marks: [{ target: "to", label: "読む人", atLine: 0 }, { target: "nope", label: "x", atLine: 0 }] };
  const r = validate({ scenes: [{ template: "vn", cue: 0, sprite: "s.png", lines, board: { document } }] }, 1, ok);
  expect(r.errors.filter((e) => e.includes("target")).length).toBe(1);
});

test("accepts extended Lottie accents and texture/lighting overlays", () => {
  const newAccents = [
    "badge_aha", "confetti_burst", "timer_ring",
    "arrow_handdrawn_blue", "underline_draw_blue", "circle_highlight_blue",
    "badge_thinking", "badge_heart", "badge_shy", "badge_sigh", "speech_typing",
    "stamp_ok", "stamp_ng", "swap_arrows", "countdown_5s", "mic_speak",
    "crown_perfect", "swipe_up", "water_ripple_loop", "sparkle_ambient_loop", "subscribe_cta_vi",
  ];
  const r = validate(
    {
      scenes: [
        { template: "title", cue: 0, title: "T", accent: "badge_aha", overlay: { kind: "washi_paper", opacity: 0.4 } },
        { template: "title", cue: 1, title: "T2", accent: "confetti_burst", overlay: { kind: "magical_transition" } },
        { template: "title", cue: 2, title: "T3", accent: "timer_ring", overlay: { kind: "grid_notebook" } },
        ...newAccents.slice(3).map((accent, i) => ({ template: "title", cue: i + 3, title: `A${i}`, accent })),
      ],
    },
    newAccents.length,
    ok,
  );
  expect(r.errors).toEqual([]);
});

test("supports hide_sprite on vn and standalone scenes", () => {
  const r = validate(
    {
      scenes: [
        { template: "vn", cue: 0, hide_sprite: true, lines: [{ who: "いずみ先生", text: "こんにちは" }] },
        { template: "image", cue: 1, hide_sprite: true, images: [{ src: "a.png" }] },
      ],
    },
    2,
    ok,
  );
  expect(r.errors).toEqual([]);

  const bad = validate(
    {
      scenes: [
        { template: "vn", cue: 0, hide_sprite: "yes", lines: [{ who: "いずみ先生", text: "こんにちは" }] },
      ],
    },
    1,
    ok,
  );
  expect(bad.errors.some((e) => e.includes("hide_sprite must be a boolean"))).toBe(true);
});

test("screen explanations must be Vietnamese, Japanese terms inside quotes", () => {
  const warns = (explain: string) =>
    validate({ scenes: [{ template: "practice", cue: 0, question: "富士山に（　）", options: ["登った", "登る"], answer: 0, explain }] }, 1, ok)
      .warnings.filter((w) => w.includes("should be Vietnamese"));
  expect(warns("「ことがあります」の前はた形です。").length).toBe(1);
  expect(warns("Trước 「ことがあります」 dùng thể 「た」.")).toEqual([]);
  const title = { template: "title", cue: 0, title: "Kể về điều mình đã từng trải qua" };
  expect(validate({ scenes: [title] }, 1, ok).warnings).toEqual([]);
});
