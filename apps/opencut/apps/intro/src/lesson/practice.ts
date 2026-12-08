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
