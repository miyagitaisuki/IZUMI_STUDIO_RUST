import { AbsoluteFill, Easing, interpolate, spring, useCurrentFrame, useVideoConfig } from "remotion";
import { useLayoutEffect, useRef, useState, createContext, useContext } from "react";
import type { CSSProperties, ReactNode } from "react";

import { fitText } from "./layout-utils";
import { SHORTS } from "./shorts";
import { DOCK_RIGHT } from "./video-bg";
import type { Tone } from "./types";

/** Bảng màu IMEJI (tokens.css của hệ thống thiết kế IMEJI). Xem DESIGN.md. */
export const C = {
  cream: "#f8fafc", // slate-50
  pinkSoft: "#eff6ff", // primary-50
  pink: "#bfdbfe", // primary-200
  rose: "#60a5fa", // primary-400
  navy: "#1e3a8a", // primary-900
  navySoft: "#1d4ed8", // primary-700
  mint: "#d0fae5", // success-100
  sun: "#fef3c6", // warning-100
  sky: "#dbeafe", // primary-100
  ink: "#0f172a", // slate-900
  muted: "#526177", // slate-500
  // Màu mang nghĩa (DESIGN.md 2.1): không dùng vào việc khác.
  red: "#dc2626", // mực chấm bài ("Đúng!", khoanh) và lỗi sai ×; không dùng cho điểm ngữ pháp
  check: "#1f8a4c", // dấu ✓ đúng
  chalk: "#2b3a33", // bảng phấn
  // Màu ngữ nghĩa EC-02..EC-08 (DESIGN.md 2.1). EC-01 (điểm ngữ pháp) dùng sky + navy + navySoft.
  indigoSoft: "#eef2ff", // EC-02: tách trợ từ, chia thể
  indigoText: "#3730a3",
  redSoft: "#fee2e2", // EC-03: lỗi sai, kèm ×
  redText: "#b91c1c",
  redBorder: "#fca5a5",
  checkText: "#115e59", // EC-04: đáp án đúng, nền mint, kèm ○
  sunText: "#92400e", // EC-05: bẫy đề, nền sun, kèm ▲
  sunBorder: "#fcd34d",
  frostedCream: "rgba(248, 250, 252, 0.90)", // EC-06: thẻ mờ dưới chữ đè ảnh
  nightAccent: "#38bdf8", // EC-07: cảnh tối
  nightWarning: "#fca5a5",
  chalkHighlight: "#fef08a", // EC-08: bảng phấn
};

/** Tiêu đề dùng serif (IMEJI: Playfair Display; tiếng Nhật dùng Noto Serif JP). */
export const SERIF = '"Noto Serif JP", "Noto Serif CJK JP", "Playfair Display", serif';

export const FONT = '"Be Vietnam Pro", "Noto Sans CJK JP", "Noto Sans JP", "Yu Gothic", "Meiryo", sans-serif';

export const TONES: Record<Tone, { bg: string; fg: string; line: string }> = {
  pink: { bg: C.pink, fg: C.ink, line: C.rose },
  navy: { bg: C.navy, fg: "#ffffff", line: C.navySoft },
  mint: { bg: C.mint, fg: C.ink, line: "#34d399" }, // success-400
  sun: { bg: C.sun, fg: C.ink, line: "#ffb900" }, // warning-400
  sky: { bg: C.sky, fg: C.ink, line: C.rose }, // primary-400
};

/**
 * The area content may use on 16:9: beside the character sprite (right ~500 px)
 * and above the unified bottom VN dialogue box (`bottom: 28`, height ~235 px -> top ~815).
 * Content that is taller or wider than this is scaled down to fit (see `Fit`).
 */
export const SAFE = { left: 60, top: 36, width: 1320, height: 740 };

/** Safe content zone for 1080x1920 YouTube Shorts (matches `shorts.ts`). */
export const SHORTS_SAFE = {
  left: SHORTS.margin,
  top: SHORTS.contentTop,
  width: SHORTS.width - SHORTS.margin - SHORTS.coveredRight,
  height: SHORTS.height - SHORTS.contentTop - SHORTS.coveredBottom,
};

/** Optional visual Safe-Zone guide (inspired by `remotion-dev/template-tiktok`) for preview/debug. */
export const ShortsSafeZoneOverlay: React.FC = () => (
  <AbsoluteFill style={{ pointerEvents: "none", zIndex: 99 }}>
    <div style={{ position: "absolute", left: 0, right: 0, top: 0, height: SHORTS.coveredTop, background: "rgba(239, 68, 68, 0.14)", borderBottom: "2px dashed rgba(239, 68, 68, 0.7)" }} />
    <div style={{ position: "absolute", right: 0, top: SHORTS.coveredTop, bottom: SHORTS.coveredBottom, width: SHORTS.coveredRight, background: "rgba(239, 68, 68, 0.14)", borderLeft: "2px dashed rgba(239, 68, 68, 0.7)" }} />
    <div style={{ position: "absolute", left: 0, right: 0, bottom: 0, height: SHORTS.coveredBottom, background: "rgba(239, 68, 68, 0.14)", borderTop: "2px dashed rgba(239, 68, 68, 0.7)" }} />
  </AbsoluteFill>
);

export const SHADOW = "0 18px 40px rgba(15, 23, 42, 0.14), 0 2px 6px rgba(15, 23, 42, 0.08)";

const RUBY = /([一-鿿々]+)\{([^}]+)\}/g;
const HIGHLIGHT = /\[\[([^\]]+)\]\]/g;

function renderRuby(text: string, keyPrefix: string, rtScale: number): ReactNode[] {
  const parts: ReactNode[] = [];
  let last = 0;
  for (const m of text.matchAll(RUBY)) {
    const at = m.index ?? 0;
    if (at > last) parts.push(text.slice(last, at));
    const ruby = (
      <ruby key={`${keyPrefix}-${at}`} data-audit-role="ruby" data-audit-id={`${keyPrefix}-${at}`} style={{ rubyAlign: "center" }}>
        {m[1]}
        <rt style={{ fontSize: `${rtScale}em`, fontWeight: 500, letterSpacing: 0 }}>{m[2]}</rt>
      </ruby>
    );
    last = at + m[0].length;
    // Keep closing punctuation on the same line as the ruby before it (no orphan 。 at line start).
    const tail = /^[。、．，！？!?」』）)…ー]+/.exec(text.slice(last))?.[0] ?? "";
    if (tail) {
      parts.push(
        <span key={`${keyPrefix}-${at}-nb`} style={{ whiteSpace: "nowrap" }}>
          {ruby}
          {tail}
        </span>,
      );
      last += tail.length;
    } else {
      parts.push(ruby);
    }
  }
  if (last < text.length) {
    const tail = text.slice(last);
    const orphanMatch = /^(.*?)([一-鿿々ぁ-ん]{1,2}[ぁ-ん]{2,4}[。、．，！？!?」』）)…]*)$/.exec(tail);
    if (orphanMatch && tail.length > 6 && orphanMatch[1]) {
      parts.push(orphanMatch[1]);
      parts.push(
        <span key={`${keyPrefix}-tail-nb`} style={{ whiteSpace: "nowrap" }}>
          {orphanMatch[2]}
        </span>,
      );
    } else if (last > 0 && /^[ぁ-ん]{1,4}[。、．，！？!?」』）)…]*$/.test(tail)) {
      const prev = parts.pop();
      parts.push(
        <span key={`${keyPrefix}-tail-nb`} style={{ whiteSpace: "nowrap" }}>
          {prev}
          {tail}
        </span>,
      );
    } else {
      parts.push(tail);
    }
  }
  return parts;
}

/** Furigana size in dialogue boxes: bigger than on boards, to stay readable on a phone. */
export const DIALOGUE_RT = 0.42;

/** Japanese text with furigana (`食{た}べる`) and optional grammar highlights (`[[が欲{ほ}しい]]`, style EC-01). */
export const Jp: React.FC<{
  text: string;
  style?: CSSProperties;
  auditId?: string;
  auditRole?: string;
  /** Furigana size relative to the text; dialogue boxes use `DIALOGUE_RT`. */
  rtScale?: number;
  /** Dark background (e.g. navy chat bubble): the highlight inverts to a sky pill so it does not melt into it. */
  onDark?: boolean;
}> = ({ text, style, auditId, auditRole, rtScale = 0.42, onDark = false }) => {
  const hasFuri = RUBY.test(text);
  RUBY.lastIndex = 0;
  const nodes: ReactNode[] = [];
  let last = 0;
  // EC-01: a solid navy pill with a sky ring; on a navy background it inverts to a sky pill.
  const hlStyle: CSSProperties = {
    ...(onDark
      ? { color: C.navy, backgroundColor: C.sky, borderBottom: `3px solid ${C.navySoft}` }
      : { color: "#ffffff", backgroundColor: C.navy, boxShadow: `0 0 0 2px ${C.sky}` }),
    borderRadius: 6,
    padding: "0 6px",
    margin: "0 0.12em", // keeps a neighbouring word's overhanging furigana off the pill
    fontWeight: 800,
    boxDecorationBreak: "clone",
    WebkitBoxDecorationBreak: "clone",
  };
  for (const m of text.matchAll(HIGHLIGHT)) {
    const at = m.index ?? 0;
    if (at > last) nodes.push(...renderRuby(text.slice(last, at), `p${at}`, rtScale));
    nodes.push(
      // With furigana the pill must be an inline-block: an inline background stops halfway up the <rt>.
      <span key={`h${at}`} style={m[1].includes("{") ? { ...hlStyle, display: "inline-block" } : hlStyle}>
        {renderRuby(m[1], `h${at}`, rtScale)}
      </span>,
    );
    last = at + m[0].length;
  }
  if (last < text.length) nodes.push(...renderRuby(text.slice(last), `t${last}`, rtScale));
  const mergedStyle: CSSProperties = {
    fontFamily: FONT,
    lineBreak: "strict",
    ...(hasFuri ? { lineHeight: 1.62 } : {}),
    ...style,
  };
  return (
    <span
      style={mergedStyle}
      {...(auditRole ? { "data-audit-role": auditRole } : {})}
      {...(auditId ? { "data-audit-id": auditId } : {})}
    >
      {nodes}
    </span>
  );
};

/** Smooth Ease-Out curve (Power3/Expo feel) for camera & motion graphics. */
export const EASE_OUT = Easing.bezier(0.16, 1, 0.3, 1);

/** 0 -> 1 with a soft spring, `at` seconds into the scene. */
export function useReveal(at: number): number {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  return spring({ frame: frame - Math.round(at * fps), fps, config: { damping: 16, stiffness: 130 } });
}

/** Gentle Virtual Camera drift (zoom-in/pan) so static scenes feel alive without distracting from text. */
export const CameraDrift: React.FC<{ length?: number; zoom?: number; panX?: number; children: ReactNode }> = ({
  length = 6,
  zoom = 1.03,
  panX = 0,
  children,
}) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const totalFrames = Math.max(1, Math.round(length * fps));
  const progress = interpolate(frame, [0, totalFrames], [0, 1], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
    easing: EASE_OUT,
  });
  const scale = interpolate(progress, [0, 1], [1, zoom]);
  const tx = interpolate(progress, [0, 1], [0, panX]);
  return (
    <AbsoluteFill style={{ transform: `translateX(${tx}px) scale(${scale})`, transformOrigin: "center center" }}>
      {children}
    </AbsoluteFill>
  );
};

/** Items appear one after another, as the voice goes on. */
export const STAGGER = 0.45;
export const FIRST = 0.35;

/** Pops up and slides in: wrap each item with it. */
export const Pop: React.FC<{ at: number; from?: "up" | "left" | "right" | "scale"; style?: CSSProperties; children: ReactNode }> = ({
  at,
  from = "up",
  style,
  children,
}) => {
  const t = useReveal(at);
  const d = (1 - t) * 48;
  const transform =
    from === "left" ? `translateX(${-d}px)` : from === "right" ? `translateX(${d}px)` : from === "scale" ? `scale(${0.7 + 0.3 * t})` : `translateY(${d}px)`;
  return <div style={{ opacity: Math.min(1, t * 1.4), transform, ...style }}>{children}</div>;
};

/** Scales its content down (never up) to fit `width` x `height`, and centres it. */
export const Fit: React.FC<{ width: number; height: number; children: ReactNode }> = ({ width, height, children }) => {
  const ref = useRef<HTMLDivElement>(null);
  const [fit, setFit] = useState({ scale: 1, top: 0 });
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const w = el.scrollWidth;
    const h = el.scrollHeight;
    const scale = Math.min(1, height / h, width / w);
    setFit({ scale, top: Math.max(0, (height - h * scale) / 2) });
  }, [width, height]);
  return (
    <div style={{ position: "relative", width, height }}>
      <div
        ref={ref}
        style={{ position: "absolute", left: 0, top: fit.top, width, transform: `scale(${fit.scale})`, transformOrigin: "top center" }}
      >
        {children}
      </div>
    </div>
  );
};

/** The scene's frame: slides in, fades out before the next one. Adapts to 16:9 (`SAFE`) and 9:16 (`SHORTS_SAFE`). */
/** True khi nền cảnh là shot Blender có nhân vật: `SceneFrame` thu về nửa trái. */
export const DockContext = createContext(false);

export const SceneFrame: React.FC<{
  duration: number;
  title?: string;
  children: ReactNode;
  disableFit?: boolean;
  fullWidth?: boolean;
}> = ({
  duration,
  title,
  children,
  disableFit = false,
  fullWidth = false,
}) => {
  const frame = useCurrentFrame();
  const { fps, width, height } = useVideoConfig();
  const isShort = width < height;
  const baseZone = isShort ? SHORTS_SAFE : SAFE;
  const docked = useContext(DockContext) && !isShort;
  const wide = !isShort && fullWidth ? { ...baseZone, left: 90, width: 1740 } : baseZone;
  const zone = docked ? { ...wide, width: DOCK_RIGHT - wide.left } : wide;
  const seconds = frame / fps;
  const enter = spring({ frame, fps, config: { damping: 18, stiffness: 110 } });
  const out = interpolate(seconds, [duration - 0.3, duration], [1, 0], { extrapolateLeft: "clamp", extrapolateRight: "clamp" });
  const headingH = title ? (isShort ? 108 : 134) : 0;
  const body = (
    <div style={{ display: "flex", flexDirection: "column", justifyContent: isShort ? "flex-start" : "center", alignItems: "center", width: "100%", height: "100%" }}>
      {children}
    </div>
  );
  return (
    <AbsoluteFill style={{ opacity: Math.min(1, enter * 1.5) * out }}>
      <div
        data-audit-role="board"
        data-audit-id="scene-frame"
        style={{
          position: "absolute",
          left: zone.left,
          top: zone.top,
          width: zone.width,
          height: zone.height,
          transform: `translateY(${(1 - enter) * 36}px)`,
          display: "flex",
          flexDirection: "column",
          gap: isShort ? 16 : 20,
          fontFamily: FONT,
        }}
      >
        {title ? (
          <div style={{ paddingLeft: isShort ? 0 : 230 }}>
            <Heading text={title} compact={isShort} width={zone.width - (isShort ? 70 : 320)} />
          </div>
        ) : null}
        {disableFit ? (
          body
        ) : (
          <Fit width={zone.width} height={zone.height - headingH}>
            {body}
          </Fit>
        )}
      </div>
    </AbsoluteFill>
  );
};

const Heading: React.FC<{ text: string; width: number; compact?: boolean }> = ({ text, width, compact = false }) => {
  // Shrink to stay on one line: the board below assumes a one-line heading (Vietnamese runs long).
  const { fontSize } = fitText({
    text,
    withinWidth: width,
    fontFamily: SERIF,
    fontWeight: 700,
    maxFontSize: compact ? 42 : 52,
    minFontSize: compact ? 24 : 30,
  });
  return (
  <div
    data-audit-role="text"
    data-audit-id="scene-heading"
    style={{
      display: "inline-flex",
      alignItems: "center",
      gap: compact ? 14 : 18,
      background: "rgba(255, 255, 255, 0.92)",
      padding: compact ? "8px 18px" : "10px 24px",
      borderRadius: 18,
      border: "2px solid rgba(191, 219, 254, 0.9)",
      boxShadow: SHADOW,
      width: "fit-content",
      maxWidth: "100%",
    }}
  >
    <div style={{ width: compact ? 10 : 12, height: compact ? 42 : 52, borderRadius: 6, background: `linear-gradient(${C.rose}, ${C.pink})`, flexShrink: 0 }} />
    <Jp text={text} style={{ fontFamily: SERIF, fontSize, fontWeight: 700, color: C.navy, whiteSpace: "nowrap" }} />
  </div>
  );
};

/** Soft moving background shared by every scene. */
export const Backdrop: React.FC = () => {
  const frame = useCurrentFrame();
  const { fps, width, height } = useVideoConfig();
  const t = frame / fps;
  const blobs = [
    { x: 0.12, y: 0.18, r: 380, c: C.pink, s: 0.11 },
    { x: 0.82, y: 0.2, r: 320, c: C.sky, s: 0.09 },
    { x: 0.62, y: 0.8, r: 420, c: C.mint, s: 0.07 },
    { x: 0.25, y: 0.85, r: 300, c: C.sun, s: 0.1 },
  ];
  return (
    <AbsoluteFill style={{ background: `linear-gradient(150deg, ${C.cream} 0%, ${C.pinkSoft} 100%)`, overflow: "hidden" }}>
      {blobs.map((b, i) => (
        <div
          key={i}
          style={{
            position: "absolute",
            left: width * b.x + Math.sin(t * b.s * 6 + i) * 60 - b.r / 2,
            top: height * b.y + Math.cos(t * b.s * 5 + i * 2) * 50 - b.r / 2,
            width: b.r,
            height: b.r,
            borderRadius: "50%",
            background: b.c,
            opacity: 0.5,
            filter: "blur(70px)",
          }}
        />
      ))}
      <div
        style={{
          position: "absolute",
          inset: 0,
          backgroundImage: `radial-gradient(${C.navy}18 2px, transparent 2px)`,
          backgroundSize: "44px 44px",
          opacity: 0.5,
        }}
      />
    </AbsoluteFill>
  );
};
