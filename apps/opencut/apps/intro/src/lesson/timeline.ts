/**
 * Mốc thời gian của bài: phần thân (body) và làm tròn frame. Module thuần (không đọc file, không tác dụng phụ)
 * để `lesson.ts`, bộ sinh golden và `izumi scene-plan` (Rust, Mục 5.3 PR 2) dùng chung một định nghĩa.
 */

export type TimelineProject = {
  subtitles?: { start: number; end: number; text: string; translation?: string }[];
  audio?: { path: string; start?: number; duration?: number }[];
  [key: string]: unknown;
};

/**
 * Phần thân của bài trên đồng hồ project: giọng đọc, từ đầu đến cuối.
 * Có clip audio thì lấy clip dài nhất (clip intro/outro nằm trước/sau nó); không có thì lấy khoảng phụ đề.
 * Hòa về độ dài: clip đứng trước thắng (so sánh `>` nghiêm ngặt, như `reduce` của TS và `Rust`).
 */
export function bodyRange(project: TimelineProject): { start: number; end: number } {
  const cues = project.subtitles ?? [];
  const clips = (project.audio ?? []).filter((a) => a.duration);
  if (clips.length) {
    const body = clips.reduce((best, c) => ((c.duration ?? 0) > (best.duration ?? 0) ? c : best));
    const start = body.start ?? 0;
    const end = start + (body.duration ?? 0);
    return { start, end };
  }
  if (!cues.length) throw new Error("the project has no subtitles and no audio: nothing to time the scenes by");
  return { start: Math.min(...cues.map((c) => c.start)), end: Math.max(...cues.map((c) => c.end)) };
}

/** `Math.round(n * 1000) / 1000`: làm tròn tới mili giây như `buildProps`. */
export function roundMs(n: number): number {
  return Math.round(n * 1000) / 1000;
}

/** Số frame của bài: `max(1, round(duration * fps))`. */
export function totalFramesOf(duration: number, fps: number): number {
  return Math.max(1, Math.round(duration * fps));
}
