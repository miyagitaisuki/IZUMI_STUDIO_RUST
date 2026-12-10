/** Chọn encoder cho Remotion và dòng tiến độ theo cảnh. Phần thuần, để test được. */

/** Bản xem trước: 2/3 của 1920x1080 = 1280x720. */
export const PREVIEW_SCALE = 2 / 3;
export const PREVIEW_BITRATE = "6M";
export const FINAL_BITRATE = "12M";

export type EncoderOptions = {
  hardwareAcceleration?: "if-possible";
  videoBitrate?: "6M" | "12M";
  x264Preset?: "veryfast";
};

/**
 * NVENC không nhận CRF nên phải đặt bitrate, nếu không ffmpeg dùng mức mặc định rất thấp.
 * Không có NVENC: x264 như cũ; riêng bản xem trước dùng preset nhanh.
 */
export function encoderOptions(opts: { nvenc: boolean; preview: boolean }): EncoderOptions {
  if (opts.nvenc) return { hardwareAcceleration: "if-possible", videoBitrate: opts.preview ? PREVIEW_BITRATE : FINAL_BITRATE };
  return opts.preview ? { x264Preset: "veryfast" } : {};
}

/** `[Scene 3/12 - 25%]`: cảnh đang chứa khung vừa render và phần trăm tổng số khung. */
export function sceneProgress(segments: readonly { start: number }[], renderedFrames: number, totalFrames: number, fps: number): { scene: number; label: string } {
  const at = renderedFrames / fps;
  let scene = 1;
  segments.forEach((s, i) => {
    if (s.start <= at) scene = i + 1;
  });
  const pct = totalFrames > 0 ? Math.min(100, Math.floor((renderedFrames / totalFrames) * 100)) : 0;
  return { scene, label: `[Scene ${scene}/${segments.length} - ${pct}%]` };
}
