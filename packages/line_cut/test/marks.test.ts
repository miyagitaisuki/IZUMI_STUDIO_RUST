import { describe, expect, it } from 'vitest';
import { arrowPath, circlePath, highlightRect, markShape, toPixelRect, underlinePath } from '../src/ink/marks';

const rect = { x: 400, y: 300, w: 200, h: 80 };

const numbers = (d: string) => (d.match(/-?\d+(\.\d+)?/g) ?? []).map(Number);

describe('mark geometry (R4)', () => {
  it('underline sits below the target', () => {
    const { d } = underlinePath(rect, 1, 1);
    const ys = numbers(d).filter((_, i) => i % 2 === 1);
    expect(Math.min(...ys)).toBeGreaterThan(rect.y + rect.h);
  });

  it('circle surrounds the target centre', () => {
    const { d } = circlePath(rect, 1, 1);
    const xs = numbers(d).filter((_, i) => i % 2 === 0);
    const ys = numbers(d).filter((_, i) => i % 2 === 1);
    expect(Math.min(...xs)).toBeLessThan(rect.x);
    expect(Math.max(...xs)).toBeGreaterThan(rect.x + rect.w);
    expect(Math.min(...ys)).toBeLessThan(rect.y);
    expect(Math.max(...ys)).toBeGreaterThan(rect.y + rect.h);
  });

  it('arrow from the left points at the left edge, from the right at the right edge', () => {
    const fromLeft = arrowPath(rect, 'left', 1, 0);
    const [tailX, , , , tipX] = numbers(fromLeft.d);
    expect(tipX).toBeLessThan(rect.x);
    expect(tailX).toBeLessThan(tipX);

    const fromRight = arrowPath(rect, 'right', 1, 0);
    const nums = numbers(fromRight.d);
    const tipRight = nums[nums.length - 2];
    expect(tipRight).toBeGreaterThan(rect.x + rect.w);
    expect(nums[0]).toBeGreaterThan(tipRight);
  });

  it('highlight covers the target horizontally', () => {
    const r = highlightRect(rect);
    expect(r.x).toBeLessThan(rect.x);
    expect(r.x + r.w).toBeGreaterThan(rect.x + rect.w);
  });

  it('markShape returns a rect for highlight and paths otherwise', () => {
    expect(markShape('highlight', rect, { seed: 1, jitter: 1 }).kind).toBe('rect');
    expect(markShape('circle', rect, { seed: 1, jitter: 1 }).kind).toBe('path');
  });

  it('converts normalized targets to pixels', () => {
    expect(toPixelRect({ x: 0.5, y: 0.25, w: 0.1, h: 0.2 }, 1920, 1080)).toEqual({ x: 960, y: 270, w: 192, h: 216 });
  });
});
