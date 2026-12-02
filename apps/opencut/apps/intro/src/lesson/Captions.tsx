import { AbsoluteFill, interpolate, interpolateColors, useCurrentFrame, useVideoConfig } from "remotion";

import { SHORTS } from "./shorts";
import { C, DIALOGUE_RT, FONT, Jp, SHADOW, SHORTS_SAFE } from "./theme";
import type { KaraokeCue, Unit } from "./types";

const SUNG = C.navySoft; // primary-700: 6.7:1 trên khung trắng
const TEXT = C.ink;
/** Unified VN-style dialogue box across the bottom (matches `vn-dialogue-box` in `scenes.tsx`). */
const AREA = { left: 60, right: 60, bottom: 28 };

// A colour fade, not a clipped gradient: background-clip:text paints solid blocks on ruby.
const Lit: React.FC<{ text: string; progress: number; size: number; weight: number }> = ({ text, progress, size, weight }) => (
  <span style={{ fontSize: size, fontWeight: weight, color: interpolateColors(progress, [0, 1], [TEXT, SUNG]) }}>{text}</span>
);

const UnitView: React.FC<{ u: Unit; t: number; size: number }> = ({ u, t, size }) => {
  const progress = Math.max(0, Math.min(1, (t - u.start) / Math.max(0.01, u.end - u.start)));
  const rtSize = Math.round(size * DIALOGUE_RT);
  if (u.reading) {
    return (
      <ruby data-audit-role="ruby" style={{ rubyAlign: "center" }}>
        <Lit text={u.base} progress={progress} size={size} weight={700} />
        <rt style={{ fontSize: rtSize, fontWeight: 600, letterSpacing: 0 }}>
          <Lit text={u.reading} progress={progress} size={rtSize} weight={600} />
        </rt>
      </ruby>
    );
  }
  return <Lit text={u.base} progress={progress} size={size} weight={700} />;
};

const ROLE_WHO: Record<string, string> = {
  "1": "いずみ先生",
  "2": "ふみ",
  "3": "はな",
};

/** The subtitle being spoken now, styled identically to the VN dialogue box across all scenes. */
export const Captions: React.FC<{ cues: KaraokeCue[] }> = ({ cues }) => {
  const frame = useCurrentFrame();
  const { fps, width, height } = useVideoConfig();
  const isShort = width < height;
  const t = frame / fps;
  const cue = cues.find((c) => t >= c.start - 0.05 && t < c.end + 0.15);
  if (!cue) return null;
  const alpha = interpolate(t, [cue.start - 0.05, cue.start + 0.08, cue.end, cue.end + 0.15], [0, 1, 1, 0], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });
  const talkProgress = Math.max(0, Math.min(1, (t - cue.start) / Math.max(0.3, cue.end - cue.start)));
  const who = cue.who ?? (cue.role ? ROLE_WHO[cue.role] : undefined) ?? "いずみ先生";
  const vi = cue.translation?.trim() ?? "";
  const viSize = isShort ? (vi.length > 60 ? 24 : 28) : (vi.length > 74 ? 40 : vi.length > 62 ? 43 : 48);
  const jpPlainLen = cue.units.reduce((acc, u) => acc + u.base.length, 0);
  const jpSize = isShort ? (vi ? 24 : 32) : (vi ? (jpPlainLen > 44 ? 34 : 38) : 50);
  return (
    <AbsoluteFill style={{ fontFamily: FONT, opacity: alpha, pointerEvents: "none" }}>
      <div
        data-audit-role="dialogue-box"
        data-audit-id="caption-dialogue-box"
        style={{
          position: "absolute",
          left: isShort ? SHORTS_SAFE.left : AREA.left,
          right: isShort ? SHORTS.coveredRight : AREA.right,
          bottom: isShort ? SHORTS.coveredBottom + 10 : AREA.bottom,
          minHeight: isShort ? 185 : 205,
          zIndex: 4,
          background: "rgba(255, 255, 255, 0.97)",
          borderRadius: isShort ? 24 : 28,
          border: `4px solid ${C.pink}`,
          boxShadow: SHADOW,
          padding: isShort ? "34px 26px 20px" : "42px 48px 24px",
          textAlign: "center",
        }}
      >
        <div
          style={{
            position: "absolute",
            top: isShort ? -22 : -26,
            ...(who.includes("いずみ") ? { right: isShort ? 22 : 36 } : { left: isShort ? 22 : 36 }),
            background: C.navy,
            color: "#fff",
            borderRadius: 20,
            padding: isShort ? "4px 20px" : "6px 28px",
            boxShadow: SHADOW,
          }}
        >
          <Jp text={who} style={{ fontSize: isShort ? 26 : 34, fontWeight: 800 }} />
        </div>
        {vi ? (
          <div
            data-audit-role="text"
            data-audit-id="caption-vi"
            style={{
              fontSize: viSize,
              fontWeight: 700,
              color: C.ink,
              lineHeight: 1.32,
              textWrap: "balance",
            }}
          >
            {vi}
          </div>
        ) : null}
        <div
          data-audit-role="text"
          data-audit-id="caption-jp"
          style={{
            marginTop: vi ? 8 : 0,
            display: "flex",
            flexWrap: "wrap",
            justifyContent: "center",
            alignItems: "flex-end",
            lineHeight: 1.55,
          }}
        >
          {cue.units.map((u, i) => (
            <UnitView key={i} u={u} t={t} size={jpSize} />
          ))}
        </div>
        <div style={{ position: "absolute", left: 28, right: 28, bottom: 10, height: 5, borderRadius: 3, background: C.pinkSoft, overflow: "hidden" }}>
          <div style={{ width: `${talkProgress * 100}%`, height: "100%", background: C.rose, borderRadius: 3 }} />
        </div>
      </div>
    </AbsoluteFill>
  );
};
