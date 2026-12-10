import { expect, test } from "bun:test";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

import { shortPracticeTiming } from "../src/lesson/practice.ts";
import { shortProps } from "./lesson.ts";

test("a Short counts down only after its question has been read", () => {
  const dir = mkdtempSync(join(tmpdir(), "short-clock-"));
  const visuals = join(dir, "a.visuals.json");
  const project = join(dir, "a.project.json");
  writeFileSync(
    visuals,
    JSON.stringify({
      scenes: [
        { template: "grammar", cue: 0, title: "t", parts: [{ text: "x" }] },
        { template: "examples", cue: 1, items: [{ text: "a", cue: 1 }] },
        { template: "practice", cue: 2, question: "q", options: ["a", "b", "c", "d"], answer: 0, think: 3 },
      ],
    }),
  );
  // The question (cue 2) is read from 4 s to 10 s.
  const subtitles = [
    { start: 0, end: 2, text: "" },
    { start: 2, end: 4, text: "" },
    { start: 4, end: 10, text: "" },
    { start: 10, end: 14, text: "" },
  ];
  writeFileSync(project, JSON.stringify({ subtitles }));

  const card = shortProps(visuals, project, 0).props.practice as Parameters<typeof shortPracticeTiming>[0];
  rmSync(dir, { recursive: true, force: true });

  expect(card.questionEndSec).toBe(6);
  expect(shortPracticeTiming(card)).toEqual({ countFrom: 6, reveal: 9 });
});
