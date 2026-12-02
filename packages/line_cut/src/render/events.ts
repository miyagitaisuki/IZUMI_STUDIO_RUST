// Mốc thời gian nét cho OpenCut trộn âm thanh (chỉ thời gian, không tạo âm thanh).
import type { PreparedScene } from './prepare';
import { inkWindow } from '../ink/timing';
import { kanjiStrokeWindow } from '../ink/kanji-timing';

export interface SoundEvent {
  /** Vị trí của ink trong mảng "inks" của cảnh (0-based). */
  index: number;
  type: 'write' | 'mark' | 'kanji' | 'draw';
  /** Dụng cụ (chalk, marker, pen). OpenCut dùng để chọn âm thanh. */
  tool: string;
  /** Thời điểm bắt đầu nét, giây tính từ đầu cảnh. */
  startSec: number;
  /** Thời lượng nét, giây. */
  durationSec: number;
}

export interface EventsFile {
  format: string;
  fps: number;
  width: number;
  height: number;
  events: SoundEvent[];
}

/** Các ink có `sound: true`, kèm thời điểm và thời lượng. */
export function soundEvents(scene: PreparedScene): SoundEvent[] {
  const out: SoundEvent[] = [];
  scene.items.forEach((item, index) => {
    if (!item.ink.sound) return;
    const window =
      item.kind === 'kanji'
        ? kanjiStrokeWindow(item.ink, scene.fps, item.prep.strokes?.length ?? 0)
        : inkWindow(item.ink, scene.fps);
    out.push({
      index,
      type: item.ink.type,
      tool: item.ink.style?.tool ?? 'chalk',
      startSec: window.startFrame / scene.fps,
      durationSec: window.durationFrames / scene.fps,
    });
  });
  return out;
}
