import { describe, expect, it } from 'vitest';
import { resolve } from 'node:path';
import { parseSvgDraw } from '../src/ink/svg-draw';
import { safeZoneViolations, SHORTS_UI_MARGIN } from '../src/ink/safe-zone';
import { prepareScene } from '../src/render/prepare';
import { yomogi } from './helpers';

const baseDir = resolve(__dirname, '../examples');

describe('draw (R10)', () => {
  it('reads every path in order and the viewBox', () => {
    const svg = '<svg viewBox="0 0 100 60"><path d="M0 0 L1 1"/><path fill="red" d="M2 2"/></svg>';
    expect(parseSvgDraw(svg)).toEqual({ paths: ['M0 0 L1 1', 'M2 2'], viewBox: [0, 0, 100, 60] });
  });

  it('rejects SVG without paths or with a bad viewBox', () => {
    expect(() => parseSvgDraw('<svg viewBox="0 0 1 1"></svg>')).toThrow(/không có path/);
    expect(() => parseSvgDraw('<svg viewBox="0 0 0 1"><path d="M0 0"/></svg>')).toThrow(/viewBox/);
  });
});

describe('Shorts safe zone (R12)', () => {
  const W = 1080;
  const H = 1920;

  it('flags boxes in the top 200px, bottom 640px, or right 200px', () => {
    expect(safeZoneViolations({ x: 100, y: 50, w: 200, h: 80 }, W, H).length).toBe(1);
    expect(safeZoneViolations({ x: 100, y: 1500, w: 200, h: 200 }, W, H).length).toBe(1);
    expect(safeZoneViolations({ x: 800, y: 800, w: 200, h: 200 }, W, H).length).toBe(1);
  });

  it('accepts a box inside the margins', () => {
    expect(safeZoneViolations({ x: 100, y: 400, w: 600, h: 300 }, W, H)).toEqual([]);
    expect(SHORTS_UI_MARGIN).toEqual({ top: 200, bottom: 640, right: 200, left: 0 });
  });
});

describe('prepareScene', () => {
  it('prepares the shorts example without errors', () => {
    const input = { format: 'shorts', seconds: 4, inks: [{ type: 'write', text: 'Bài học', cue: 0.2, x: 0.1, y: 0.4, size: 0.06 }] };
    const r = prepareScene(input, { fonts: yomogi, baseDir });
    expect(r.ok).toBe(true);
    if (r.ok) {
      expect(r.scene.width).toBe(1080);
      expect(r.scene.durationInFrames).toBe(120);
    }
  });

  it('reports ink that enters the Shorts UI zone', () => {
    const input = { format: 'shorts', seconds: 4, inks: [{ type: 'write', text: 'Cao', cue: 0, x: 0.1, y: 0.05, size: 0.05 }] };
    const r = prepareScene(input, { fonts: yomogi, baseDir });
    expect(r.ok).toBe(false);
    if (!r.ok) expect(r.errors.join('\n')).toContain('vùng tránh UI');
  });

  it('reads draw files relative to the scene folder and reports a missing one', () => {
    const ok = prepareScene({ format: 'landscape', seconds: 2, inks: [{ type: 'draw', svg: 'arrow.svg', cue: 0, x: 0.5, y: 0.5 }] }, { fonts: yomogi, baseDir });
    expect(ok.ok).toBe(true);
    const bad = prepareScene({ format: 'landscape', seconds: 2, inks: [{ type: 'draw', svg: 'missing.svg', cue: 0, x: 0.5, y: 0.5 }] }, { fonts: yomogi, baseDir });
    expect(bad.ok).toBe(false);
  });

  it('rejects an invalid scene with the ink index in the message', () => {
    const r = prepareScene({ format: 'landscape', seconds: 2, inks: [{ type: 'mark', kind: 'zigzag' }] }, { fonts: yomogi, baseDir });
    expect(r.ok).toBe(false);
    if (!r.ok) expect(r.errors[0]).toContain('inks[0]');
  });

  it('rejects an unknown format and missing seconds', () => {
    expect(prepareScene({ format: 'square', seconds: 1, inks: [] }, { fonts: yomogi, baseDir }).ok).toBe(false);
    expect(prepareScene({ format: 'landscape', inks: [] }, { fonts: yomogi, baseDir }).ok).toBe(false);
  });
});
