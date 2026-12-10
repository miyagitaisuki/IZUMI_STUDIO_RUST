/** Which example cards a Short shows, and when each one's translation joins its sentence. */

/** Seconds a card shows only its Japanese before the translation appears (also keeps the frame moving). */
export const TRANSLATION_DELAY = 2;

/** The card being read and the one before it; the first two (the second still hidden) until the second starts. */
export function cardWindow(ats: number[], sec: number): number[] {
  const current = ats.reduce((cur, at, i) => (sec >= at ? i : cur), -1);
  const first = Math.max(0, Math.min(current - 1, ats.length - 2));
  return ats.slice(first, first + 2).map((_, k) => first + k);
}

export function translationShown(at: number, sec: number): boolean {
  return sec >= at + TRANSLATION_DELAY;
}
