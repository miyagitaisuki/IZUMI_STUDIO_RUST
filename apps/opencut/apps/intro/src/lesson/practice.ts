/**
 * When the question has been read: the end of a practice scene's first cue.
 * Not the start of the next cue, which is already the voice giving the answer.
 */
export function questionEndOf(beatEnds: number[] | undefined): number | undefined {
  const end = beatEnds?.[0];
  return end !== undefined && Number.isFinite(end) && end > 0 ? end : undefined;
}

/** The clock of a Short's practice card, in seconds from the card's start. */
export function shortPracticeTiming(card: {
  length: number;
  think: number;
  options: readonly unknown[];
  questionEndSec?: number;
}): { countFrom: number; reveal: number } {
  return practiceTiming(card.length, card.think, card.options.length, 0, card.questionEndSec);
}

/** When a practice scene counts down and shows its answer, in seconds from the scene start. */
export function practiceTiming(
  duration: number,
  think = 5,
  optionsCount = 3,
  delay = 0,
  questionEndSec?: number,
): { countFrom: number; reveal: number } {
  // Phase (a): question and choices appear at questionStart (0s).
  // Phase (b): countdown starts ONLY AFTER question audio finishes (`questionEndSec`) and choices are up.
  const fallback = Math.max(0.35 + 0.45 * (optionsCount + 1), delay);
  const countFrom =
    questionEndSec !== undefined && Number.isFinite(questionEndSec) && questionEndSec > 0
      ? Math.max(fallback, questionEndSec)
      : fallback;
  // Phase (c): answer + explain stay hidden until countdown ends, keeping >= 1.5s before scene ends.
  const latest = Math.max(countFrom, duration - 1.5);
  const reveal = Math.min(countFrom + Math.max(0, think), latest);
  return { countFrom, reveal };
}
