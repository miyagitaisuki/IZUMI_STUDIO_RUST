// Đọc dữ liệu KanjiVG (CC BY-SA 3.0): mỗi nét là một <path id="kvg:HEX-sN" d="...">.
// Hàm thuần, dùng được trong test. Phần đọc file nằm ở kanji-node.ts.

/** Kích thước viewBox của KanjiVG. */
export const KANJIVG_VIEWBOX = 109;

/** Tên file KanjiVG của một ký tự, ví dụ 日 → "065e5.svg". */
export function kanjivgFileName(char: string): string {
  const cp = char.codePointAt(0);
  if (cp === undefined) throw new Error('kanjivgFileName: chuỗi rỗng');
  return `${cp.toString(16).padStart(5, '0')}.svg`;
}

/** Lấy danh sách nét (path `d`) theo đúng thứ tự viết (số sN tăng dần). */
export function parseStrokes(svg: string): string[] {
  const found: { order: number; d: string }[] = [];
  const re = /<path\s+id="kvg:[0-9a-fA-F]+-s(\d+)"\s+d="([^"]+)"/g;
  let m: RegExpExecArray | null;
  while ((m = re.exec(svg)) !== null) {
    found.push({ order: Number(m[1]), d: m[2] });
  }
  found.sort((a, b) => a.order - b.order);
  return found.map((f) => f.d);
}
