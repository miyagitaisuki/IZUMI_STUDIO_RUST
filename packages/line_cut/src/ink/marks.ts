// Sinh path SVG cho các nét đánh dấu. Toạ độ tính theo px của khung hình.
import { mulberry32 } from './rng';
import type { ArrowFrom, MarkKind, Target } from './schema';

const ARROW_DIRS: Record<ArrowFrom, [number, number]> = {
  left: [-1, 0],
  right: [1, 0],
  top: [0, -1],
  bottom: [0, 1],
};

export interface PixelRect {
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface MarkGeometry {
  /** Path nét chính (dùng pathLength để vẽ dần). */
  d: string;
  /** Đầu mũi tên (chỉ arrow). */
  head?: string;
}

export function toPixelRect(target: Target, width: number, height: number): PixelRect {
  return { x: target.x * width, y: target.y * height, w: target.w * width, h: target.h * height };
}

const fmt = (n: number) => n.toFixed(1);

/** Gạch chân: đường hơi cong, nằm dưới vùng target. */
export function underlinePath(r: PixelRect, seed: number, jitter: number): MarkGeometry {
  const rnd = mulberry32(seed);
  const gap = Math.max(6, r.h * 0.12);
  const y = r.y + r.h + gap;
  const x0 = r.x - r.w * 0.03;
  const x1 = r.x + r.w * 1.03;
  const bow = (rnd() * 2 - 1) * jitter + 2;
  return { d: `M ${fmt(x0)} ${fmt(y)} Q ${fmt((x0 + x1) / 2)} ${fmt(y + bow)} ${fmt(x1)} ${fmt(y - bow * 0.3)}` };
}

/** Khoanh tròn: vòng ellipse không khép kín, quay hơn một vòng, bán kính có rung. */
export function circlePath(r: PixelRect, seed: number, jitter: number): MarkGeometry {
  const rnd = mulberry32(seed);
  const cx = r.x + r.w / 2;
  const cy = r.y + r.h / 2;
  const pad = Math.max(8, r.h * 0.25);
  const rx = r.w / 2 + pad;
  const ry = r.h / 2 + pad;
  const phase = rnd() * Math.PI * 2;
  const start = -Math.PI / 2 - 0.25;
  const sweep = Math.PI * 2 * 1.08;
  const steps = 120;
  const pts: string[] = [];
  for (let i = 0; i <= steps; i++) {
    const t = start + (sweep * i) / steps;
    // Nhiễu biến thiên chậm theo góc (không ngẫu nhiên từng điểm) để vòng không gồ ghề.
    const k = 1 + Math.sin(i * 0.35 + phase) * 0.012 * (jitter / 1.2) + (i / steps) * 0.03;
    const x = cx + Math.cos(t) * rx * k;
    const y = cy + Math.sin(t) * ry * k;
    pts.push(`${i === 0 ? 'M' : 'L'} ${fmt(x)} ${fmt(y)}`);
  }
  return { d: pts.join(' ') };
}

/** Mũi tên từ phía `from` chỉ vào mép target. */
export function arrowPath(r: PixelRect, from: ArrowFrom, seed: number, jitter: number): MarkGeometry {
  const rnd = mulberry32(seed);
  const len = Math.max(60, Math.min(r.w, r.h) * 0.6);
  const [dx, dy] = ARROW_DIRS[from]; // hướng từ target ra phía nguồn mũi tên
  // Đầu mũi tên nằm sát mép target phía `from`; đuôi lùi ra xa theo hướng đó một đoạn `len`.
  const tip = { x: r.x + r.w / 2 + dx * (r.w / 2 + 6), y: r.y + r.h / 2 + dy * (r.h / 2 + 6) };
  const tail = { x: tip.x + dx * len, y: tip.y + dy * len };
  const wob = (rnd() * 2 - 1) * jitter;
  const mid = { x: (tail.x + tip.x) / 2 + (dy !== 0 ? wob : 0), y: (tail.y + tip.y) / 2 + (dx !== 0 ? wob : 0) };
  const back = Math.atan2(tail.y - tip.y, tail.x - tip.x);
  const hl = 16;
  const l = back - 0.5;
  const rr = back + 0.5;
  const head =
    `M ${fmt(tip.x + Math.cos(l) * hl)} ${fmt(tip.y + Math.sin(l) * hl)} ` +
    `L ${fmt(tip.x)} ${fmt(tip.y)} ` +
    `L ${fmt(tip.x + Math.cos(rr) * hl)} ${fmt(tip.y + Math.sin(rr) * hl)}`;
  return { d: `M ${fmt(tail.x)} ${fmt(tail.y)} Q ${fmt(mid.x)} ${fmt(mid.y)} ${fmt(tip.x)} ${fmt(tip.y)}`, head };
}

/** Highlight: hình chữ nhật phủ quanh target (vẽ bằng cách mở rộng theo chiều ngang). */
export function highlightRect(r: PixelRect): PixelRect {
  const pad = Math.max(4, r.h * 0.1);
  return { x: r.x - pad, y: r.y + r.h * 0.15, w: r.w + pad * 2, h: r.h * 0.7 };
}

/** Hình học của một nét: path cho underline/circle/arrow, hình chữ nhật cho highlight. */
export type MarkShape = { kind: 'path'; geometry: MarkGeometry } | { kind: 'rect'; rect: PixelRect };

export function markShape(kind: MarkKind, r: PixelRect, opts: { seed: number; jitter: number; from?: ArrowFrom }): MarkShape {
  switch (kind) {
    case 'underline':
      return { kind: 'path', geometry: underlinePath(r, opts.seed, opts.jitter) };
    case 'circle':
      return { kind: 'path', geometry: circlePath(r, opts.seed, opts.jitter) };
    case 'arrow':
      return { kind: 'path', geometry: arrowPath(r, opts.from ?? 'left', opts.seed, opts.jitter) };
    case 'highlight':
      return { kind: 'rect', rect: highlightRect(r) };
  }
}
