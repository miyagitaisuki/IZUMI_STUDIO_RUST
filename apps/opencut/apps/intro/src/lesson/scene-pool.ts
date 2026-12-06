/**
 * Đồng thời có kiểm soát khi render cảnh Remotion (Mục 5.4).
 *
 * Quy tắc đã chốt:
 * - Tối đa 2 cảnh render song song (`SCENE_CONCURRENCY_MAX`).
 * - RAM ĐANG DÙNG (tổng - trống) từ 12 GB trở lên (`RAM_USED_BACKPRESSURE_BYTES`): hạ về 1 cảnh (backpressure).
 *   Trên máy 16 GB, tức là còn dưới 4 GB trống. Kiểm lại trước mỗi cảnh mới, RAM giải phóng thì cảnh sau song song lại.
 *   (Ngưỡng theo RAM đang dùng, không theo RAM trống: Windows gần như lúc nào cũng còn dưới 12 GB trống.)
 * - Cờ CLI `--scene-concurrency N` ghi đè: số cảnh cố định N (1..4), bỏ qua kiểm RAM.
 *
 * Module thuần: không đọc RAM trực tiếp (người gọi truyền `totalBytes` và `freeBytes`), để test được.
 * GPU: lease GPU của hub (`GpuLeaseGuard`) đã chỉ cho một người giữ; cảnh Remotion không xin lease GPU.
 */

export const SCENE_CONCURRENCY_MAX = 2;
export const RAM_USED_BACKPRESSURE_BYTES = 12 * 1024 ** 3;
export const SCENE_CONCURRENCY_OVERRIDE_MAX = 4;

export type SceneLimit = { limit: number; reason: "override" | "default" | "ram-backpressure" };

/** Số cảnh được phép render song song ngay lúc này. Ném lỗi nếu `override` không hợp lệ. */
export function sceneLimit(opts: {
  override?: number;
  totalBytes: number;
  freeBytes: number;
  usedThresholdBytes?: number;
}): SceneLimit {
  if (opts.override !== undefined) {
    if (!Number.isInteger(opts.override) || opts.override < 1 || opts.override > SCENE_CONCURRENCY_OVERRIDE_MAX) {
      throw new Error(`--scene-concurrency phải là số nguyên 1..${SCENE_CONCURRENCY_OVERRIDE_MAX}, nhận ${opts.override}`);
    }
    return { limit: opts.override, reason: "override" };
  }
  const threshold = opts.usedThresholdBytes ?? RAM_USED_BACKPRESSURE_BYTES;
  const usedBytes = opts.totalBytes - opts.freeBytes;
  if (usedBytes >= threshold) return { limit: 1, reason: "ram-backpressure" };
  return { limit: SCENE_CONCURRENCY_MAX, reason: "default" };
}

/**
 * Chạy `worker` cho từng việc theo thứ tự, với số việc đang chạy không vượt `limit()`.
 * `limit()` được gọi trước mỗi việc mới, nên giới hạn có thể thay đổi giữa chừng.
 * Một việc lỗi: không khởi động việc mới, chờ các việc đang chạy xong rồi ném lỗi đầu tiên.
 */
export async function runScenePool<T>(
  items: readonly T[],
  limit: () => number,
  worker: (item: T, index: number) => Promise<void>,
): Promise<void> {
  const running = new Set<Promise<void>>();
  let failure: unknown = undefined;
  let failed = false;
  const track = (p: Promise<void>): Promise<void> => {
    const wrapped = p.then(
      () => {
        running.delete(wrapped);
      },
      (error: unknown) => {
        running.delete(wrapped);
        if (!failed) {
          failed = true;
          failure = error;
        }
      },
    );
    running.add(wrapped);
    return wrapped;
  };

  for (let i = 0; i < items.length && !failed; i++) {
    while (running.size >= Math.max(1, limit())) {
      await Promise.race(running);
      if (failed) break;
    }
    if (failed) break;
    void track(worker(items[i], i));
  }
  while (running.size > 0) await Promise.race(running);
  if (failed) throw failure;
}
