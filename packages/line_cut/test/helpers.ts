import { loadFonts } from '../src/ink/font-node';

export const yomogi = loadFonts();

/** 134 ký tự tiếng Việt có dấu: mọi chữ cái Việt (12 nguyên âm/phụ âm gốc × 6 dấu thanh × hoa/thường) trừ 12 chữ ASCII trần, cộng đ và Đ. */
export function vietnameseDiacriticChars(): string[] {
  const bases = ['a', 'ă', 'â', 'e', 'ê', 'i', 'o', 'ô', 'ơ', 'u', 'ư', 'y'];
  const marks = ['', '̀', '́', '̃', '̉', '̣'];
  const set = new Set<string>();
  for (const b of bases) {
    for (const m of marks) {
      for (const c of [b, b.toUpperCase()]) set.add((c + m).normalize('NFC'));
    }
  }
  for (const plain of ['a', 'e', 'i', 'o', 'u', 'y', 'A', 'E', 'I', 'O', 'U', 'Y']) set.delete(plain);
  set.add('đ');
  set.add('Đ');
  return [...set];
}
