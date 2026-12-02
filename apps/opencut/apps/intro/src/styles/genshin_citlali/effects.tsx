import React from "react";
import { AbsoluteFill, interpolate, spring, useCurrentFrame, useVideoConfig } from "remotion";
import { CITLALI_FONTS, CITLALI_PALETTE, CITLALI_SPRINGS } from "./style";

export const SynthwaveGridBackdrop: React.FC<{ neonGrid?: boolean }> = ({ neonGrid = true }) => {
  return (
    <AbsoluteFill
      style={{
        background: `linear-gradient(180deg, ${CITLALI_PALETTE.deepGrid} 0%, ${CITLALI_PALETTE.background} 65%, #3B0764 100%)`,
        overflow: "hidden",
      }}
    >
      <div
        style={{
          position: "absolute",
          inset: 0,
          backgroundImage: neonGrid
            ? `linear-gradient(to right, rgba(34,211,238,0.22) 1px, transparent 1px), linear-gradient(to bottom, rgba(244,114,182,0.22) 1px, transparent 1px)`
            : `linear-gradient(to right, rgba(255,255,255,0.12) 1px, transparent 1px), linear-gradient(to bottom, rgba(255,255,255,0.12) 1px, transparent 1px)`,
          backgroundSize: "56px 56px",
        }}
      />
    </AbsoluteFill>
  );
};

export const ImpactFlash: React.FC<{
  startFrame?: number;
  durationInFrames?: number;
  color?: string;
}> = ({ startFrame = 0, durationInFrames = 6, color = CITLALI_PALETTE.highlight }) => {
  const frame = useCurrentFrame();
  const rel = frame - startFrame;
  if (rel < 0 || rel > durationInFrames) return null;
  const opacity = interpolate(rel, [0, durationInFrames], [0.92, 0], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });
  return (
    <AbsoluteFill
      style={{
        backgroundColor: color,
        opacity,
        pointerEvents: "none",
        zIndex: 45,
      }}
    />
  );
};

export const SpeedlinesOverlay: React.FC<{
  startFrame?: number;
  durationInFrames?: number;
}> = ({ startFrame = 0, durationInFrames = 24 }) => {
  const frame = useCurrentFrame();
  const rel = frame - startFrame;
  if (rel < 0 || rel > durationInFrames) return null;
  const shift = interpolate(rel, [0, durationInFrames], [-30, 30], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });
  const opacity = interpolate(rel, [0, durationInFrames * 0.25, durationInFrames], [0, 0.85, 0], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });

  return (
    <AbsoluteFill
      style={{
        pointerEvents: "none",
        opacity,
        transform: `rotate(-18deg) scale(1.35) translateX(${shift}%)`,
        backgroundImage: `repeating-linear-gradient(90deg, transparent 0px, transparent 24px, rgba(244,114,182,0.55) 24px, rgba(255,255,255,0.85) 36px, transparent 48px)`,
        zIndex: 30,
      }}
    />
  );
};

export const StripedIrisWipe: React.FC<{
  startFrame?: number;
  durationInFrames?: number;
  children: React.ReactNode;
}> = ({ startFrame = 0, durationInFrames = 18, children }) => {
  const frame = useCurrentFrame();
  const rel = Math.max(0, frame - startFrame);
  const radiusPct = interpolate(rel, [0, durationInFrames], [0, 120], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });

  return (
    <AbsoluteFill
      style={{
        clipPath: radiusPct < 119.5 ? `circle(${radiusPct}% at 50% 50%)` : undefined,
      }}
    >
      {children}
    </AbsoluteFill>
  );
};

export const PopWindowPullback: React.FC<{
  title?: string | null;
  stickyNotes?: string[];
  children: React.ReactNode;
}> = ({ title = "CITLALI_OS.EXE", stickyNotes = [], children }) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const scale = spring({
    frame,
    fps,
    from: 1.0,
    to: 0.68,
    config: CITLALI_SPRINGS.popWindow,
  });

  const noteColors = [CITLALI_PALETTE.highlight, CITLALI_PALETTE.accent, CITLALI_PALETTE.secondary];

  return (
    <AbsoluteFill>
      <SynthwaveGridBackdrop />
      <div
        style={{
          position: "absolute",
          left: "6%",
          top: "10%",
          width: "62%",
          height: "74%",
          transform: `scale(${scale / 0.68})`,
          transformOrigin: "center center",
          borderRadius: 14,
          border: `4px solid ${CITLALI_PALETTE.windowChrome}`,
          boxShadow: `10px 10px 0px ${CITLALI_PALETTE.secondary}`,
          overflow: "hidden",
          backgroundColor: CITLALI_PALETTE.inkDark,
          zIndex: 20,
        }}
      >
        <div
          style={{
            height: 38,
            backgroundColor: CITLALI_PALETTE.primary,
            display: "flex",
            alignItems: "center",
            justifyContent: "space-between",
            padding: "0 14px",
            fontFamily: CITLALI_FONTS.heading,
            fontSize: 16,
            fontWeight: 700,
            color: CITLALI_PALETTE.text,
          }}
        >
          <span>{title}</span>
          <span>[ _ ] [ □ ] [ × ]</span>
        </div>
        <div style={{ position: "relative", width: "100%", height: "calc(100% - 38px)" }}>
          {children}
        </div>
      </div>

      {stickyNotes.slice(0, 3).map((note, idx) => {
        const pop = spring({
          frame: Math.max(0, frame - (8 + idx * 5)),
          fps,
          config: CITLALI_SPRINGS.stickyPop,
        });
        const bg = noteColors[idx % noteColors.length];
        return (
          <div
            key={idx}
            style={{
              position: "absolute",
              right: "5%",
              top: `${16 + idx * 23}%`,
              width: "24%",
              padding: "16px 20px",
              backgroundColor: bg,
              color: CITLALI_PALETTE.inkDark,
              border: `3px solid ${CITLALI_PALETTE.inkDark}`,
              boxShadow: `6px 6px 0px ${CITLALI_PALETTE.inkDark}`,
              fontFamily: CITLALI_FONTS.body,
              fontSize: 26,
              fontWeight: 700,
              transform: `scale(${pop})`,
              zIndex: 25,
            }}
          >
            {note}
          </div>
        );
      })}
    </AbsoluteFill>
  );
};
