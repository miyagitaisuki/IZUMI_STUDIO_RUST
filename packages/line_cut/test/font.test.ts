import { describe, expect, it } from 'vitest';
import { layoutText } from '../src/ink/font';
import { yomogi, vietnameseDiacriticChars } from './helpers';

const hasGlyph = (ch: string) => yomogi.some((f) => f.charToGlyphIndex(ch) !== 0);

describe('Yomogi glyph coverage (R2)', () => {
  it('has all 134 Vietnamese diacritic characters', () => {
    const chars = vietnameseDiacriticChars();
    expect(chars).toHaveLength(134);
    expect(chars.filter((c) => !hasGlyph(c))).toEqual([]);
  });

  it('takes Vietnamese from Yomogi and Japanese from Kaisei Decol', () => {
    const viet = layoutText(yomogi, 'ệ', { x: 0, y: 0, fontSize: 50 });
    const jp = layoutText(yomogi, '漢字かな', { x: 0, y: 0, fontSize: 50 });
    expect(viet.missing).toEqual([]);
    expect(jp.missing).toEqual([]);
    expect(yomogi[0].charToGlyphIndex('か')).toBe(0); // Yomogi vietnamese không có kana
    expect(yomogi[3].charToGlyphIndex('か')).not.toBe(0);
  });

  it('covers standard hiragana and katakana via Kaisei Decol (archaic ゕ ゖ excluded)', () => {
    const kana: string[] = [];
    for (let c = 0x3041; c <= 0x3094; c++) kana.push(String.fromCodePoint(c));
    for (let c = 0x30a1; c <= 0x30f6; c++) kana.push(String.fromCodePoint(c));
    expect(kana.filter((c) => !hasGlyph(c))).toEqual([]);
  });
});

describe('layoutText', () => {
  it('lays out glyphs left to right with paths', () => {
    const layout = layoutText(yomogi, 'Chữ Việt', { x: 100, y: 200, fontSize: 80 });
    expect(layout.missing).toEqual([]);
    const drawn = layout.glyphs.filter((g) => g.d !== '');
    expect(drawn.length).toBe(7); // 'Chữ Việt' trừ khoảng trắng
    for (let i = 1; i < layout.glyphs.length; i++) {
      expect(layout.glyphs[i].x).toBeGreaterThan(layout.glyphs[i - 1].x);
    }
    expect(layout.width).toBeGreaterThan(0);
  });

  it('reports characters that no font provides', () => {
    const layout = layoutText(yomogi, 'a\u{1F600}', { x: 0, y: 0, fontSize: 50 });
    expect(layout.missing).toEqual(['\u{1F600}']);
  });

  it('never emits NaN in SVG path data (regression for opentype.js toPathData bug on る/べ)', () => {
    for (const [text, x, y] of [
      ['食べる', 192, 378],
      ['あある', 192, 378],
      ['食べる', 230.4, 702],
    ] as const) {
      const layout = layoutText(yomogi, text, { x, y, fontSize: 151.2 });
      for (const g of layout.glyphs) {
        expect(g.d).not.toContain('NaN');
      }
    }
  });
});
