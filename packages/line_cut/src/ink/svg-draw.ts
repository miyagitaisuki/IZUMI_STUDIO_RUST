// Đọc file SVG để vẽ dần (R10). Hàm thuần, dùng được trong test.

export interface SvgDrawData {
  /** Các path theo thứ tự xuất hiện trong file. */
  paths: string[];
  /** viewBox của SVG: [minX, minY, width, height]. */
  viewBox: [number, number, number, number];
}

/** Lấy các path `d` và viewBox của một file SVG. Ném lỗi nếu không có path. */
export function parseSvgDraw(svg: string): SvgDrawData {
  const paths: string[] = [];
  const re = /<path\b[^>]*?\sd="([^"]+)"/g;
  let m: RegExpExecArray | null;
  while ((m = re.exec(svg)) !== null) paths.push(m[1]);
  if (paths.length === 0) throw new Error('SVG không có path nào để vẽ');
  const vb = /viewBox="([^"]+)"/.exec(svg);
  const nums = vb ? vb[1].trim().split(/[\s,]+/).map(Number) : [0, 0, 100, 100];
  if (nums.length !== 4 || nums.some((n) => !Number.isFinite(n)) || nums[2] <= 0 || nums[3] <= 0)
    throw new Error(`viewBox không hợp lệ: ${vb?.[1] ?? '(thiếu)'}`);
  return { paths, viewBox: nums as [number, number, number, number] };
}
