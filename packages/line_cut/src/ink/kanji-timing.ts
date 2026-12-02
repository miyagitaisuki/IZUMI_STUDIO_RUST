import type { InkWindow } from './timing';
import { windowFromSeconds } from './timing';
import type { KanjiInk } from './schema';

/** Mỗi nét mất khoảng 0.35 giây nếu không đặt duration. */
export const SECONDS_PER_STROKE = 0.35;

/** Cửa sổ vẽ của một ký tự, theo số nét thật từ KanjiVG. */
export function kanjiStrokeWindow(ink: KanjiInk, fps: number, strokeCount: number): InkWindow {
  const seconds = ink.duration ?? Math.max(0.6, SECONDS_PER_STROKE * strokeCount);
  return windowFromSeconds(ink.cue, seconds, fps);
}

/** Tiến độ của từng nét: nét i chạy trên đoạn [i/N, (i+1)/N] của tổng tiến độ. */
export function strokeProgress(p: number, index: number, count: number): number {
  if (count <= 0) return 0;
  return Math.min(1, Math.max(0, p * count - index));
}

/** Furigana hiện dần: bắt đầu khi nét cuối xong, kéo dài fadeFrames. */
export function furiganaOpacity(frame: number, window: InkWindow, fadeFrames: number): number {
  const end = window.startFrame + window.durationFrames;
  return Math.min(1, Math.max(0, (frame - end) / Math.max(1, fadeFrames)));
}
