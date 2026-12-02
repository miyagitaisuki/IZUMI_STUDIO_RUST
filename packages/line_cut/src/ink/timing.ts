import type { Ink } from './schema';

export interface InkWindow {
  /** Frame bắt đầu nét (tính từ đầu cảnh). */
  startFrame: number;
  /** Số frame để nét chạy xong (tối thiểu 1). */
  durationFrames: number;
}

/** Mặc định: mỗi ký tự viết trong 0.12 giây; mark mặc định 0.6 giây. */
export function defaultDuration(ink: Ink): number {
  if (ink.type === 'write') return Math.max(0.5, 0.12 * [...ink.text].length);
  return 0.6;
}

/** Quy mốc cue (giây) và độ dài sang frame. Làm tròn tới frame gần nhất (sai số ≤ 0.5 frame). */
export function inkWindow(ink: Ink, fps: number): InkWindow {
  return windowFromSeconds(ink.cue, ink.duration ?? defaultDuration(ink), fps);
}

/** Cửa sổ frame từ mốc cue và thời lượng (giây). */
export function windowFromSeconds(cue: number, seconds: number, fps: number): InkWindow {
  return {
    startFrame: Math.round(cue * fps),
    durationFrames: Math.max(1, Math.round(seconds * fps)),
  };
}

/** Tiến độ [0, 1] của nét tại frame đã cho. */
export function progressAt(frame: number, window: InkWindow): number {
  const p = (frame - window.startFrame) / window.durationFrames;
  return Math.min(1, Math.max(0, p));
}
