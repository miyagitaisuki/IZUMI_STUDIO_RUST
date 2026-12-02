import React from "react";
import { AbsoluteFill, interpolate, spring, useCurrentFrame, useVideoConfig } from "remotion";
import { VODYANITSA_PALETTE, VODYANITSA_SPRINGS } from "./style";

export const CinemaLetterbox: React.FC<{ barPct?: number; animated?: boolean }> = ({
  barPct = 0.12,
  animated = false,
}) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const progress = animated
    ? spring({ frame, fps, config: VODYANITSA_SPRINGS.ribbonSweep })
    : 1;
  const heightPct = `${barPct * 100 * progress}%`;

  return (
    <AbsoluteFill style={{ pointerEvents: "none", zIndex: 50 }}>
      <div
        style={{
          position: "absolute",
          top: 0,
          left: 0,
          right: 0,
          height: heightPct,
          backgroundColor: "#000000",
        }}
      />
      <div
        style={{
          position: "absolute",
          bottom: 0,
          left: 0,
          right: 0,
          height: heightPct,
          backgroundColor: "#000000",
        }}
      />
    </AbsoluteFill>
  );
};

export const EyeBlinkReveal: React.FC<{
  startFrame?: number;
  durationInFrames?: number;
  children: React.ReactNode;
}> = ({ startFrame = 0, durationInFrames = 27, children }) => {
  const frame = useCurrentFrame();
  const rel = Math.max(0, frame - startFrame);
  const openPct = interpolate(rel, [0, durationInFrames], [2, 100], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });
  const blurPx = interpolate(rel, [0, durationInFrames], [14, 0], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });

  const topClip = Math.max(0, 50 - openPct / 2);
  const bottomClip = Math.max(0, 50 - openPct / 2);

  return (
    <AbsoluteFill
      style={{
        clipPath: openPct < 99.5 ? `inset(${topClip}% 0% ${bottomClip}% 0% round 40% / 12%)` : undefined,
        filter: blurPx > 0.2 ? `blur(${blurPx.toFixed(1)}px)` : undefined,
      }}
    >
      {children}
    </AbsoluteFill>
  );
};

export const WhiteFlashDissolve: React.FC<{
  startFrame?: number;
  durationInFrames?: number;
}> = ({ startFrame = 0, durationInFrames = 12 }) => {
  const frame = useCurrentFrame();
  const rel = frame - startFrame;
  if (rel < 0 || rel > durationInFrames) return null;

  const opacity = interpolate(
    rel,
    [0, durationInFrames * 0.3, durationInFrames],
    [0, 0.92, 0],
    { extrapolateLeft: "clamp", extrapolateRight: "clamp" },
  );

  return (
    <AbsoluteFill
      style={{
        backgroundColor: "#FFFFFF",
        opacity,
        pointerEvents: "none",
        zIndex: 45,
      }}
    />
  );
};

export const GodRaySpotlight: React.FC<{
  angleDeg?: number;
  intensity?: number;
}> = ({ angleDeg = 32, intensity = 0.28 }) => {
  return (
    <AbsoluteFill
      style={{
        pointerEvents: "none",
        background: `linear-gradient(${angleDeg}deg, rgba(255,255,255,${intensity}) 0%, rgba(255,255,255,0.06) 35%, rgba(0,0,0,0) 68%)`,
        mixBlendMode: "screen",
        zIndex: 15,
      }}
    />
  );
};

export const LuminousRibbon: React.FC<{
  startFrame?: number;
  durationInFrames?: number;
}> = ({ startFrame = 0, durationInFrames = 90 }) => {
  const frame = useCurrentFrame();
  const rel = Math.max(0, frame - startFrame);
  const shiftX = interpolate(rel, [0, durationInFrames], [-25, 25], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });

  return (
    <AbsoluteFill style={{ pointerEvents: "none", overflow: "hidden", zIndex: 18 }}>
      <svg
        viewBox="0 0 1920 1080"
        style={{
          width: "120%",
          height: "100%",
          transform: `translateX(${shiftX}%)`,
          opacity: 0.78,
        }}
      >
        <defs>
          <linearGradient id="vodyanitsaRibbon" x1="0%" y1="0%" x2="100%" y2="0%">
            <stop offset="0%" stopColor={VODYANITSA_PALETTE.primary} stopOpacity="0" />
            <stop offset="35%" stopColor={VODYANITSA_PALETTE.accent} stopOpacity="0.85" />
            <stop offset="65%" stopColor={VODYANITSA_PALETTE.highlight} stopOpacity="0.65" />
            <stop offset="100%" stopColor={VODYANITSA_PALETTE.accent} stopOpacity="0" />
          </linearGradient>
        </defs>
        <path
          d="M -100 760 C 380 620, 820 880, 1280 710 C 1540 615, 1780 680, 2040 590"
          fill="none"
          stroke="url(#vodyanitsaRibbon)"
          strokeWidth="14"
          strokeLinecap="round"
        />
        <path
          d="M -100 795 C 420 675, 860 910, 1340 740 C 1600 650, 1820 715, 2040 630"
          fill="none"
          stroke={VODYANITSA_PALETTE.iceGlow}
          strokeOpacity="0.45"
          strokeWidth="4"
          strokeLinecap="round"
        />
      </svg>
    </AbsoluteFill>
  );
};

export const ChromaticPulse: React.FC<{
  startFrame?: number;
  durationInFrames?: number;
  children: React.ReactNode;
}> = ({ startFrame = 0, durationInFrames = 14, children }) => {
  const frame = useCurrentFrame();
  const rel = frame - startFrame;
  const active = rel >= 0 && rel <= durationInFrames;
  const amp = active
    ? interpolate(rel, [0, durationInFrames * 0.3, durationInFrames], [0, 3.5, 0], {
        extrapolateLeft: "clamp",
        extrapolateRight: "clamp",
      })
    : 0;

  return (
    <AbsoluteFill
      style={{
        transform: amp > 0 ? `scale(${1 + amp * 0.004}) translateX(${amp * 0.6}px)` : undefined,
        filter: amp > 0.2 ? `drop-shadow(${amp}px 0 0 rgba(56,189,248,0.45)) drop-shadow(-${amp}px 0 0 rgba(253,230,138,0.35))` : undefined,
      }}
    >
      {children}
    </AbsoluteFill>
  );
};
