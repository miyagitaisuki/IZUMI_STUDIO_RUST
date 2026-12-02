/** Kẹp giá trị về [0, 1]. */
export const clamp01 = (v: number) => Math.min(1, Math.max(0, v));

/**
 * Tiến độ của ký tự thứ `index` trong `count` ký tự, khi tổng tiến độ là `p` (0..1).
 * Mỗi ký tự được viết liên tiếp trong khoảng 1/count của tổng thời lượng.
 */
export function glyphProgress(p: number, index: number, count: number): number {
  if (count <= 0) return 0;
  return clamp01(p * count - index);
}
