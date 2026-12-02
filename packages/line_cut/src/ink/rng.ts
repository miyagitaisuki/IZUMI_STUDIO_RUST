// Bộ sinh số giả ngẫu nhiên có seed: cùng seed + cùng frame luôn cho cùng kết quả (R5).

/** Hash số nguyên 32-bit từ nhiều giá trị nguyên. */
export function hash32(...values: number[]): number {
  let h = 0x811c9dc5;
  for (const v of values) {
    h ^= v | 0;
    h = Math.imul(h, 0x01000193);
    h ^= h >>> 15;
  }
  return h >>> 0;
}

/** PRNG mulberry32: trả về hàm sinh số trong [0, 1). */
export function mulberry32(seed: number): () => number {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

/** Số ngẫu nhiên trong [0, 1) gắn với (seed, index), không phụ thuộc thứ tự gọi. */
export function unitAt(seed: number, index: number): number {
  return hash32(seed, index) / 4294967296;
}

/** Độ lệch rung tay (jitter) cho một frame. Đổi giá trị mỗi 2 frame cho tự nhiên. */
export function jitterAt(seed: number, frame: number, amplitude: number): { dx: number; dy: number } {
  if (amplitude <= 0) return { dx: 0, dy: 0 };
  const step = Math.floor(frame / 2);
  const dx = (unitAt(seed, step * 2) * 2 - 1) * amplitude;
  const dy = (unitAt(seed, step * 2 + 1) * 2 - 1) * amplitude;
  return { dx, dy };
}
