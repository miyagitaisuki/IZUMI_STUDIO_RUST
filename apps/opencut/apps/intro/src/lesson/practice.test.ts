import { expect, test } from "bun:test";

import { planScenes } from "./plan";
import { practiceTiming, questionEndOf } from "./practice";

test("counts down for `think` seconds after the choices are up", () => {
  const t = practiceTiming(20, 5, 3);
  expect(t.countFrom).toBeCloseTo(2.15);
  expect(t.reveal).toBeCloseTo(7.15);
});

test("a short scene still shows the answer before it ends", () => {
  const t = practiceTiming(6, 5, 3);
  expect(t.reveal).toBeCloseTo(4.5);
});

test("never reveals before the choices are up", () => {
  const t = practiceTiming(1, 5, 4);
  expect(t.reveal).toBe(t.countFrom);
});

test("anchors 5s countdown strictly after question audio ends (questionEndSec)", () => {
  const t = practiceTiming(16, 5, 4, 0, 6.2);
  expect(t.countFrom).toBeCloseTo(6.2);
  expect(t.reveal).toBeCloseTo(11.2);
});

test("countdown starts when the question cue ends and reveals as the answer is read", () => {
  // Quiz 1 of try-n2-1-8: question 0-6.12s, five quiet seconds, answer from 11.12s.
  const cues = [
    { start: 20, end: 26.12, text: "q" },
    { start: 31.12, end: 37.55, text: "a" },
  ];
  const [, seg] = planScenes(
    [{ start: 10, end: 12, text: "intro" }, ...cues],
    [{ template: "practice", cue: 1, until_cue: 2, question: "Q", options: ["a", "b", "c", "d"], answer: 1 }],
    10,
    40,
  );
  expect(seg.beatEnds).toEqual([6.12, 17.55]);
  const t = practiceTiming(seg.end - seg.start, 5, 4, 1, questionEndOf(seg.beatEnds));
  expect(t.countFrom).toBeCloseTo(6.12, 3);
  expect(t.reveal).toBeCloseTo(11.12, 3);
});

test("a segment without cue ends has no question end", () => {
  expect(questionEndOf(undefined)).toBeUndefined();
  expect(questionEndOf([])).toBeUndefined();
  expect(questionEndOf([0])).toBeUndefined();
});
