import { expect, test } from "bun:test";
import { cardWindow, translationShown } from "./short-cards.ts";

const ats = [1, 7, 15, 22, 29];

test("never more than the card being read and the one before it", () => {
  expect(cardWindow(ats, 0)).toEqual([0, 1]);
  expect(cardWindow(ats, 8)).toEqual([0, 1]);
  expect(cardWindow(ats, 15)).toEqual([1, 2]);
  expect(cardWindow(ats, 99)).toEqual([3, 4]);
});

test("one or no example", () => {
  expect(cardWindow([3], 10)).toEqual([0]);
  expect(cardWindow([], 10)).toEqual([]);
});

test("the translation joins its sentence a moment later", () => {
  expect(translationShown(7, 8.9)).toBe(false);
  expect(translationShown(7, 9)).toBe(true);
});
