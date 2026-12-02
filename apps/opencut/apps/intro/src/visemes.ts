// Mouth shapes from the timing AivisSpeech gives for each
// mora of what it reads. Japanese mouths follow the vowel, so five shapes
// あいうえお plus a closed one (ん, っ, pauses) are enough to look right.

export type Mouth = "a" | "i" | "u" | "e" | "o" | "n";

export type Viseme = {
  /** Seconds from the start of the voice audio. */
  start: number;
  end: number;
  mouth: Mouth;
};

/** The parts of an AivisSpeech `audio_query` this needs. */
export type Mora = {
  text?: string;
  consonant?: string | null;
  consonant_length?: number | null;
  vowel: string;
  vowel_length: number;
};

export type AudioQuery = {
  accent_phrases: { moras: Mora[]; pause_mora?: Mora | null }[];
  speedScale?: number;
  prePhonemeLength?: number;
  postPhonemeLength?: number;
};

const VOWELS: Record<string, Mouth> = { a: "a", i: "i", u: "u", e: "e", o: "o" };

/** A vowel as the engine names it (`a`, `I` for devoiced i, `N`, `cl`, `pau`). */
export function mouthFor(vowel: string): Mouth {
  return VOWELS[vowel.toLowerCase()] ?? "n";
}

/**
 * The mouth over time for an audio query, in the audio's own seconds.
 * The consonant keeps the previous mouth (lips move to the vowel during
 * it), so each shape spans from its consonant's end to the next one's.
 */
export function visemes(query: AudioQuery): Viseme[] {
  const scale = 1 / (query.speedScale && query.speedScale > 0 ? query.speedScale : 1);
  let time = (query.prePhonemeLength ?? 0.1) * scale;
  const out: Viseme[] = [];
  const push = (mouth: Mouth, start: number, end: number) => {
    if (end <= start) return;
    const last = out[out.length - 1];
    if (last && last.mouth === mouth && Math.abs(last.end - start) < 1e-6) {
      last.end = end;
    } else {
      out.push({ start, end, mouth });
    }
  };
  const mora = (m: Mora) => {
    const consonant = (m.consonant_length ?? 0) * scale;
    const vowel = m.vowel_length * scale;
    // Lips close for the consonant of ま・ぱ・ば行 (bilabials), else hold.
    if (consonant > 0 && m.consonant && /^[mpb]/.test(m.consonant)) {
      push("n", time, time + consonant);
    } else if (consonant > 0 && out.length) {
      out[out.length - 1].end = time + consonant;
    }
    time += consonant;
    push(mouthFor(m.vowel), time, time + vowel);
    time += vowel;
  };
  for (const phrase of query.accent_phrases) {
    phrase.moras.forEach(mora);
    if (phrase.pause_mora) mora({ ...phrase.pause_mora, vowel: "pau" });
  }
  return out;
}

/** The mouth at `seconds`, closed outside any viseme. */
export function mouthAt(list: Viseme[], seconds: number): Mouth {
  // Lists are short (a few hundred entries): a scan is fine per frame.
  for (const v of list) {
    if (seconds < v.start) break;
    if (seconds < v.end) return v.mouth;
  }
  return "n";
}

/** How long the audio for a query lasts, pauses included. */
export function queryDuration(query: AudioQuery): number {
  const scale = 1 / (query.speedScale && query.speedScale > 0 ? query.speedScale : 1);
  let total = (query.prePhonemeLength ?? 0.1) + (query.postPhonemeLength ?? 0.1);
  for (const phrase of query.accent_phrases) {
    for (const m of [...phrase.moras, ...(phrase.pause_mora ? [phrase.pause_mora] : [])]) {
      total += (m.consonant_length ?? 0) + m.vowel_length;
    }
  }
  return total * scale;
}

/**
 * The mouth at `seconds` and how open it is (0..1): it eases in over the
 * first 40 ms of a vowel and out over the last 40 ms, so a 3D mouth does not
 * snap between shapes. Closed (blend 1) outside any viseme.
 */
export function mouthStateAt(list: Viseme[], seconds: number): { mouth: Mouth; blend: number } {
  const EASE = 0.04;
  for (const v of list) {
    if (seconds < v.start) break;
    if (seconds < v.end) {
      const ease = Math.min(EASE, (v.end - v.start) / 2);
      const blend = Math.min(1, (seconds - v.start) / ease, (v.end - seconds) / ease);
      return { mouth: v.mouth, blend: Math.max(0, blend) };
    }
  }
  return { mouth: "n", blend: 1 };
}

/** True when the engine reported no mora lengths at all (AivisSpeech does this). */
export function lacksTiming(query: AudioQuery): boolean {
  let total = 0;
  for (const phrase of query.accent_phrases) {
    for (const m of [...phrase.moras, ...(phrase.pause_mora ? [phrase.pause_mora] : [])]) {
      total += (m.consonant_length ?? 0) + m.vowel_length;
    }
  }
  return total < 1e-6;
}

/**
 * Spreads the moras over `speechSeconds` of real speech (from `onset` seconds
 * into the audio) when the engine gave no lengths: every mora gets an equal
 * share (a small stop ッ and a pause a little more or less), a consonant
 * taking its bit of it. Not as exact as the engine's own timing, but the
 * mouth then moves with the voice instead of staying shut.
 */
export function retime(query: AudioQuery, onset: number, speechSeconds: number): AudioQuery {
  const weight = (m: Mora, pause: boolean) => (pause ? 1.6 : m.vowel === "cl" ? 0.7 : 1);
  let sum = 0;
  for (const phrase of query.accent_phrases) {
    for (const m of phrase.moras) sum += weight(m, false);
    if (phrase.pause_mora) sum += weight(phrase.pause_mora, true);
  }
  const unit = sum > 0 ? speechSeconds / sum : 0;
  const timed = (m: Mora, pause: boolean): Mora => {
    const d = weight(m, pause) * unit;
    const hasConsonant = !!m.consonant;
    return { ...m, consonant_length: hasConsonant ? d * 0.3 : m.consonant_length, vowel_length: hasConsonant ? d * 0.7 : d };
  };
  return {
    ...query,
    speedScale: 1,
    prePhonemeLength: onset,
    postPhonemeLength: 0,
    accent_phrases: query.accent_phrases.map((phrase) => ({
      ...phrase,
      moras: phrase.moras.map((m) => timed(m, false)),
      pause_mora: phrase.pause_mora ? timed(phrase.pause_mora, true) : phrase.pause_mora,
    })),
  };
}
