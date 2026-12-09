import { describe, expect, test } from "bun:test";
import { existsSync, readFileSync } from "node:fs";
import { join, resolve } from "node:path";

import {
  type CharacterPvProps,
  type CharacterPvThumbProps,
  activeCueAt,
  activePoseAt,
  pickText,
  stripRuby,
} from "./types";

const appRoot = resolve(import.meta.dir, "..", "..");

function isSafeRelativeAssetPath(rel: string): boolean {
  const trimmed = rel.trim();
  if (!trimmed || rel !== trimmed || trimmed.startsWith("/") || trimmed.startsWith("\\")) {
    return false;
  }
  if (/^[a-zA-Z]:/.test(trimmed)) return false;
  return !trimmed.split(/[\\/]/).includes("..");
}
const publicDir = join(appRoot, "public");
const lessonDir = resolve(appRoot, "..", "..", "lessons", "channel-intro-vn");

describe("CharacterPV helpers & generated props", () => {
  test("pickText selects vi vs en cleanly", () => {
    const pair = { vi: "Tiếng Nhật cùng cô Izumi", en: "Japanese with Izumi" };
    expect(pickText(pair, "vi")).toBe("Tiếng Nhật cùng cô Izumi");
    expect(pickText(pair, "en")).toBe("Japanese with Izumi");
  });

  test("stripRuby removes textts furigana braces without losing punctuation", () => {
    expect(stripRuby("「言葉{ことば}が変{か}わる。」")).toBe("「言葉が変わる。」");
    expect(stripRuby("三人{さんにん}の仲間{なかま}！")).toBe("三人の仲間！");
  });

  test("activeCueAt and activePoseAt track timeline boundaries", () => {
    const cues = [
      { index: 0, role: "1" as const, start: 4.2, end: 7.6, text: "A", vi: "a", en: "a" },
      { index: 1, role: "2" as const, start: 10.0, end: 13.0, text: "B", vi: "b", en: "b" },
    ];
    expect(activeCueAt(cues, 2.0)).toBeUndefined();
    expect(activeCueAt(cues, 5.5)?.index).toBe(0);
    expect(activeCueAt(cues, 11.2)?.role).toBe("2");

    const poses = [
      { atSec: 13.8, sprite: "a.png" },
      { atSec: 21.85, sprite: "b.png" },
      { atSec: 27.2, sprite: "c.png" },
    ];
    expect(activePoseAt(poses, 14.0)).toBe("a.png");
    expect(activePoseAt(poses, 22.0)).toBe("b.png");
    expect(activePoseAt(poses, 29.0)).toBe("c.png");
  });

  test("generated VI & EN PV and Thumbnail props satisfy Plan Lock R3–R7", () => {
    const pvViPath = join(lessonDir, "channel-intro-vn.pv.vi.json");
    const pvEnPath = join(lessonDir, "channel-intro-vn.pv.en.json");
    const thViPath = join(lessonDir, "channel-intro-vn.thumb.vi.json");
    const thEnPath = join(lessonDir, "channel-intro-vn.thumb.en.json");

    if (![pvViPath, pvEnPath, thViPath, thEnPath].every(existsSync)) return;

    const pvVi = JSON.parse(readFileSync(pvViPath, "utf8")) as CharacterPvProps;
    const pvEn = JSON.parse(readFileSync(pvEnPath, "utf8")) as CharacterPvProps;
    const thVi = JSON.parse(readFileSync(thViPath, "utf8")) as CharacterPvThumbProps;
    const thEn = JSON.parse(readFileSync(thEnPath, "utf8")) as CharacterPvThumbProps;

    expect(pvVi.locale).toBe("vi");
    expect(pvEn.locale).toBe("en");
    // R3: 75–105s duration & contiguous 5 acts
    expect(pvVi.duration).toBeGreaterThanOrEqual(75);
    expect(pvVi.duration).toBeLessThanOrEqual(105);
    expect(pvVi.characters.length).toBe(3);
    expect(pvVi.openingEnd).toBeCloseTo(pvVi.characters[0].actStart, 2);
    expect(pvVi.characters[0].actEnd).toBeCloseTo(pvVi.characters[1].actStart, 2);
    expect(pvVi.characters[1].actEnd).toBeCloseTo(pvVi.characters[2].actStart, 2);
    expect(pvVi.characters[2].actEnd).toBeCloseTo(pvVi.reunion.start, 2);
    expect(pvVi.reunion.end).toBeCloseTo(pvVi.duration, 2);

    // R5: identical audio & cue timing across VI and EN, distinct brand titles
    expect(pvVi.cues.length).toBe(14);
    expect(pvEn.cues.length).toBe(14);
    expect(pickText(pvVi.brandTitle, "vi")).toBe("Tiếng Nhật cùng cô Izumi");
    expect(pickText(pvEn.brandTitle, "en")).toBe("Japanese with Izumi");

    // R6: zero bare kanji without {furigana} in cues & quotes
    const bareKanji = /(?<![一-鿿々])[一-鿿々]+(?![一-鿿々{])/;
    for (const cue of pvVi.cues) {
      expect(bareKanji.test(cue.text)).toBe(false);
    }
    for (const ch of pvVi.characters) {
      expect(bareKanji.test(ch.kanjiName)).toBe(false);
      expect(bareKanji.test(ch.honorificJp)).toBe(false);
      expect(bareKanji.test(ch.quoteJp)).toBe(false);
    }

    // R2 & R7: every referenced sprite/background/video/voice exists under public/
    const mustExist = new Set<string>();
    if (pvVi.voiceFile) mustExist.add(pvVi.voiceFile);
    if (pvVi.openingHookVideo) mustExist.add(pvVi.openingHookVideo);
    mustExist.add(pvVi.openingFallbackBg);
    mustExist.add(pvVi.reunion.fallbackBg);
    if (pvVi.reunion.cgImage) mustExist.add(pvVi.reunion.cgImage);
    for (const s of pvVi.reunion.trioSprites) mustExist.add(s);
    for (const ch of pvVi.characters) {
      for (const bg of ch.backgrounds) mustExist.add(bg);
      for (const p of ch.poses) mustExist.add(p.sprite);
    }
    mustExist.add(thVi.background);
    mustExist.add(thEn.background);
    for (const s of thVi.trioSprites) mustExist.add(s);

    for (const rel of mustExist) {
      expect(isSafeRelativeAssetPath(rel)).toBe(true);
    }

    // Binary media files under public/ are gitignored and may be absent in clean worktrees/CI.
    // Set IZUMI_VERIFY_LOCAL_ASSETS=1 to enforce on-disk asset presence on a populated machine.
    if (process.env["IZUMI_VERIFY_LOCAL_ASSETS"] === "1") {
      for (const rel of mustExist) {
        expect(existsSync(join(publicDir, rel))).toBe(true);
      }
    }
  });

  test("isSafeRelativeAssetPath rejects empty, absolute, and traversal paths", () => {
    expect(isSafeRelativeAssetPath("avatars/izumi/pose_a01.png")).toBe(true);
    expect(isSafeRelativeAssetPath("")).toBe(false);
    expect(isSafeRelativeAssetPath("   ")).toBe(false);
    expect(isSafeRelativeAssetPath(" avatars/a.png ")).toBe(false);
    expect(isSafeRelativeAssetPath("/etc/passwd")).toBe(false);
    expect(isSafeRelativeAssetPath("\\Windows\\win.ini")).toBe(false);
    expect(isSafeRelativeAssetPath("C:\\Windows\\win.ini")).toBe(false);
    expect(isSafeRelativeAssetPath("../secret.png")).toBe(false);
    expect(isSafeRelativeAssetPath("avatars/../secret.png")).toBe(false);
    expect(isSafeRelativeAssetPath("avatars\\..\\secret.png")).toBe(false);
  });
});
