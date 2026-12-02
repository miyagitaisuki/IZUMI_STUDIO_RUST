export type PvLocale = "vi" | "en";

export type LocalizedText = {
  vi: string;
  en: string;
};

export type PvCue = {
  index: number;
  role: "1" | "2" | "3";
  start: number;
  end: number;
  /** Japanese text with textts furigana syntax, e.g. `言葉{ことば}`. */
  text: string;
  vi: string;
  en: string;
};

export type PvPoseChange = {
  /** Absolute video time (seconds) when this pose activates. */
  atSec: number;
  /** Path relative to `apps/intro/public/`. */
  sprite: string;
};

export type PvCharacterSpec = {
  id: "izumi" | "fumi" | "hana";
  roleId: "1" | "2" | "3";
  numberLabel: string;
  /** Kanji name with furigana, e.g. `泉{いずみ}`. */
  kanjiName: string;
  /** Spoken honorific with furigana, e.g. `いずみ先生{せんせい}`. */
  honorificJp: string;
  romaji: string;
  speakerTag: LocalizedText;
  accentColor: string;
  accentDark: string;
  accentSoft: string;
  actStart: number;
  actEnd: number;
  /** Background images (relative to `public/`) crossfaded across the character's act. */
  backgrounds: string[];
  poses: PvPoseChange[];
  roleLabel: LocalizedText;
  specialtyLabel: LocalizedText;
  personalityHobbyLabel: LocalizedText;
  quoteJp: string;
  quoteTranslation: LocalizedText;
};

export type PvReunionSpec = {
  start: number;
  splitEnd: number;
  ctaStart: number;
  end: number;
  /** Optional full-bleed 16:9 Key Visual CG relative to `public/`. */
  cgImage?: string;
  /** Fallback cafe background relative to `public/` if `cgImage` is absent. */
  fallbackBg: string;
  /** Sprites `[fumi, izumi, hana]` used in the triple split-screen & fallback cafe scene. */
  trioSprites: [string, string, string];
  splitBanner: LocalizedText;
  ctaBadge: LocalizedText;
  ctaTitle: LocalizedText;
  ctaSub: LocalizedText;
  subscribeButton: LocalizedText;
};

export type CharacterPvProps = {
  locale: PvLocale;
  duration: number;
  /** Voice audio relative to `public/`, e.g. `voices/channel-intro-vn.voice.mp3`. */
  voiceFile?: string;
  brandTitle: LocalizedText;
  brandSubtitle: LocalizedText;
  openingTagline: LocalizedText;
  openingHookVideo?: string;
  openingFallbackBg: string;
  openingEnd: number;
  characters: [PvCharacterSpec, PvCharacterSpec, PvCharacterSpec];
  reunion: PvReunionSpec;
  cues: PvCue[];
};

export type CharacterPvThumbProps = {
  locale: PvLocale;
  brandTitle: LocalizedText;
  headlineTop: LocalizedText;
  headlineMain: LocalizedText;
  ribbonText: LocalizedText;
  background: string;
  /** Sprites `[fumi, izumi, hana]` relative to `public/`. */
  trioSprites: [string, string, string];
  characterBadges: [
    { nameJp: string; tag: LocalizedText; color: string },
    { nameJp: string; tag: LocalizedText; color: string },
    { nameJp: string; tag: LocalizedText; color: string },
  ];
};

export function pickText(text: LocalizedText, locale: PvLocale): string {
  return locale === "en" ? text.en : text.vi;
}

export function stripRuby(text: string): string {
  return text.replace(/\{[^}]*\}/g, "");
}

export function activeCueAt(cues: PvCue[], sec: number): PvCue | undefined {
  return cues.find((c) => sec >= c.start - 0.08 && sec <= c.end + 0.35);
}

export function activePoseAt(poses: PvPoseChange[], sec: number): string {
  let chosen = poses[0]?.sprite ?? "";
  for (const p of poses) {
    if (sec >= p.atSec - 0.05) {
      chosen = p.sprite;
    }
  }
  return chosen;
}
