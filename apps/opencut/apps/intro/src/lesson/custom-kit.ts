/**
 * Shared Channel DNA tokens and <RubyText /> helper for `lessons/<ten>/custom_scenes/*.tsx`.
 * Pure TypeScript + React.createElement so `.ts` compiles cleanly without JSX-extension issues.
 */
import React from "react";
import type { CSSProperties, ReactNode } from "react";
import { Easing, interpolate } from "remotion";
import { C, FONT, SAFE, SERIF, SHORTS_SAFE, TONES } from "./theme";

export { C, FONT, SAFE, SERIF, SHORTS_SAFE, TONES };

export const CHANNEL_DNA = {
  colors: C,
  tones: TONES,
  fonts: {
    sans: FONT,
    serif: SERIF,
  },
  safeZones: {
    landscape16x9: SAFE,
    shorts9x16: SHORTS_SAFE,
    shortsCoveredTopRatio: 0.12,
    shortsCoveredBottomRatio: 0.15,
    shortsCoveredRightRatio: 0.15,
  },
  minFontSizePx: 28,
} as const;

const RUBY_PATTERN = /\{([^{}|]+)\|([^{}|]+)\}|([一-鿿々〆ヶ]+)\{([^}]+)\}/g;

export type RubyTextProps = {
  text: string;
  rtScale?: number;
  className?: string;
  style?: CSSProperties;
};

/**
 * Converts `漢字{かな}` or `{漢字|かな}` into HTML `<ruby>` elements with channel typography.
 * Never leaks raw `{...}` braces into the DOM.
 */
export function RubyText({ text, rtScale = 0.48, className, style }: RubyTextProps): React.ReactElement {
  const parts: ReactNode[] = [];
  let last = 0;
  let idx = 0;
  for (const match of text.matchAll(RUBY_PATTERN)) {
    const at = match.index ?? 0;
    if (at > last) {
      parts.push(text.slice(last, at));
    }
    const base = match[1] ?? match[3] ?? "";
    const rt = match[2] ?? match[4] ?? "";
    parts.push(
      React.createElement(
        "ruby",
        { key: `rb-${idx++}`, "data-audit-role": "ruby", style: { rubyAlign: "center" } },
        base,
        React.createElement(
          "rt",
          { style: { fontSize: `${rtScale}em`, fontWeight: 500, letterSpacing: 0 } },
          rt,
        ),
      ),
    );
    last = at + match[0].length;
  }
  if (last < text.length) {
    parts.push(text.slice(last));
  }
  return React.createElement(
    "span",
    {
      className,
      "data-audit-role": "text",
      style: { fontFamily: FONT, ...style },
    },
    ...parts,
  );
}

export const IZUMI_MOTION = {
  easeStandard: Easing.bezier(0.2, 0, 0, 1),             // Thẻ ngữ pháp, bảng, chữ
  easeEmphasized: Easing.bezier(0.05, 0.7, 0.1, 1),      // Mở tiêu đề, focus chính
  easeExit: Easing.bezier(0.3, 0, 1, 1),                 // Thoát cảnh nhanh gọn
  easePlayful: Easing.bezier(0.175, 0.885, 0.32, 1.275), // Badge, icon, chibi pop
  easeAmbient: Easing.inOut(Easing.sin),                 // Nhịp nền nhẹ (chỉ dùng cho intro/bg)

  dur: {
    micro: 4,   // ~130ms: badge, dấu nhấn
    card: 9,    // ~300ms: thẻ nội dung, ví dụ
    exit: 6,    // ~200ms: ẩn thẻ
    scene: 15,  // ~500ms: chuyển cảnh / tiêu đề lớn
    draw: 18,   // ~600ms: nét vẽ tay tự chạy
  },

  staggerStep: 3, // 100ms mỗi mục (tổng < 15 frames = 500ms)
} as const;

/** Hàm thuần tính style vào cảnh (gọi được trong .map(), đã clamp & chặn duration <= 1) */
export function getCardEnterStyle(
  frame: number,
  startFrame: number,
  opts: { distanceY?: number; duration?: number; playful?: boolean } = {}
): { opacity: number; transform: string } {
  const { distanceY = 20, duration = IZUMI_MOTION.dur.card, playful = false } = opts;
  const safeDur = Math.max(2, duration);
  const fadeDur = Math.max(1, Math.ceil(safeDur * 0.7));

  const progress = interpolate(frame, [startFrame, startFrame + safeDur], [0, 1], {
    easing: playful ? IZUMI_MOTION.easePlayful : IZUMI_MOTION.easeStandard,
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });

  return {
    opacity: interpolate(frame, [startFrame, startFrame + fadeDur], [0, 1], {
      extrapolateLeft: "clamp",
      extrapolateRight: "clamp",
    }),
    transform: `translateY(${((1 - progress) * distanceY).toFixed(2)}px) scale(${(
      0.96 +
      0.04 * progress
    ).toFixed(4)})`,
  };
}

/** Hàm thuần tạo nhịp thở nền nhẹ (chỉ áp dụng cho ảnh nền/intro, không áp dụng lên khối chữ đọc) */
export function getAmbientBreath(frame: number, periodFrames = 120, ampPx = 3) {
  const safePeriod = Math.max(1, periodFrames);
  const phase = (frame % safePeriod) / safePeriod;
  const wave = Math.sin(phase * Math.PI * 2);
  return {
    translateY: Number((wave * ampPx).toFixed(2)),
    scale: Number((1 + wave * 0.006).toFixed(4)),
  };
}

/** PRNG cố định theo seed (Mulberry32) — đảm bảo 100% deterministic trên mọi worker Remotion */
export function seededRandom(seed: number): () => number {
  let t = seed >>> 0;
  return () => {
    t += 0x6d2b79f5;
    let r = Math.imul(t ^ (t >>> 15), 1 | t);
    r ^= r + Math.imul(r ^ (r >>> 7), 61 | r);
    return ((r ^ (r >>> 14)) >>> 0) / 4294967296;
  };
}

/** Sinh path vẽ tay hơi rung nhẹ và tính chính xác tổng độ dài đường gấp khúc */
export function buildSketchLinePath(
  x1: number,
  y1: number,
  x2: number,
  y2: number,
  seed: number,
  roughness = 2.2,
  segments = 6
): { d: string; length: number } {
  const baseLen = Math.hypot(x2 - x1, y2 - y1);
  if (baseLen < 0.5 || segments < 1) {
    return { d: "", length: 0 };
  }

  const rand = seededRandom(seed);
  const nx = -(y2 - y1) / baseLen;
  const ny = (x2 - x1) / baseLen;

  const pts: Array<[number, number]> = [[x1, y1]];
  for (let i = 1; i < segments; i++) {
    const t = i / segments;
    const jitter = (rand() - 0.5) * 2 * roughness;
    pts.push([x1 + (x2 - x1) * t + nx * jitter, y1 + (y2 - y1) * t + ny * jitter]);
  }
  pts.push([x2, y2]);

  let d = `M ${pts[0][0].toFixed(1)} ${pts[0][1].toFixed(1)}`;
  let exactLength = 0;
  for (let i = 1; i < pts.length; i++) {
    d += ` L ${pts[i][0].toFixed(1)} ${pts[i][1].toFixed(1)}`;
    exactLength += Math.hypot(pts[i][0] - pts[i - 1][0], pts[i][1] - pts[i - 1][1]);
  }
  return { d, length: Number(exactLength.toFixed(2)) };
}
