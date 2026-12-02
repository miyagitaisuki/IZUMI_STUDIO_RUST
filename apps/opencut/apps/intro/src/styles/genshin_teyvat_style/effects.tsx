import React from "react";
import { AbsoluteFill, interpolate, spring, useCurrentFrame, useVideoConfig } from "remotion";
import { TEYVAT_STYLE_FONTS, TEYVAT_STYLE_PALETTE, TEYVAT_STYLE_SPRINGS } from "./style";

export const CameraViewfinderOverlay: React.FC<{ label?: string }> = ({ label = "REC ● 60FPS" }) => {
  const cornerStyle: React.CSSProperties = {
    position: "absolute",
    width: 64,
    height: 64,
    borderColor: TEYVAT_STYLE_PALETTE.text,
    borderStyle: "solid",
    filter: "drop-shadow(0 0 8px rgba(56, 189, 248, 0.75))",
  };

  return (
    <AbsoluteFill style={{ pointerEvents: "none", zIndex: 35 }}>
      <div style={{ ...cornerStyle, top: 44, left: 48, borderWidth: "4px 0 0 4px" }} />
      <div style={{ ...cornerStyle, top: 44, right: 48, borderWidth: "4px 4px 0 0" }} />
      <div style={{ ...cornerStyle, bottom: 44, left: 48, borderWidth: "0 0 4px 4px" }} />
      <div style={{ ...cornerStyle, bottom: 44, right: 48, borderWidth: "0 4px 4px 0" }} />
      <div
        style={{
          position: "absolute",
          top: 56,
          right: 76,
          fontFamily: TEYVAT_STYLE_FONTS.heading,
          fontSize: 20,
          fontWeight: 700,
          letterSpacing: 2,
          color: TEYVAT_STYLE_PALETTE.text,
        }}
      >
        {label}
      </div>
    </AbsoluteFill>
  );
};

export const VerticalStripPortal: React.FC<{
  startFrame?: number;
  durationInFrames?: number;
  children: React.ReactNode;
}> = ({ startFrame = 0, durationInFrames = 18, children }) => {
  const frame = useCurrentFrame();
  const rel = Math.max(0, frame - startFrame);
  const openPct = interpolate(rel, [0, durationInFrames], [6, 100], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });
  const sideClip = Math.max(0, 50 - openPct / 2);

  return (
    <AbsoluteFill
      style={{
        clipPath: `inset(0% ${sideClip}% 0% ${sideClip}%)`,
      }}
    >
      {children}
    </AbsoluteFill>
  );
};

export const ShutterFlash: React.FC<{
  startFrame?: number;
  durationInFrames?: number;
}> = ({ startFrame = 0, durationInFrames = 10 }) => {
  const frame = useCurrentFrame();
  const rel = frame - startFrame;
  if (rel < 0 || rel > durationInFrames) return null;
  const opacity = interpolate(rel, [0, durationInFrames * 0.25, durationInFrames], [0, 0.95, 0], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });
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

export const PolaroidSnapshotCard: React.FC<{
  caption?: string | null;
  tiltDeg?: number;
  children: React.ReactNode;
}> = ({ caption, tiltDeg = -3.5, children }) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const scale = spring({
    frame,
    fps,
    from: 1.08,
    to: 1.0,
    config: TEYVAT_STYLE_SPRINGS.polaroidPop,
  });

  return (
    <AbsoluteFill
      style={{
        background: `radial-gradient(circle at 50% 40%, ${TEYVAT_STYLE_PALETTE.primary} 0%, ${TEYVAT_STYLE_PALETTE.background} 100%)`,
        alignItems: "center",
        justifyContent: "center",
      }}
    >
      <div
        style={{
          width: "66%",
          backgroundColor: TEYVAT_STYLE_PALETTE.polaroidFrame,
          padding: "22px 22px 72px 22px",
          boxShadow: "0 24px 60px rgba(15, 23, 42, 0.65)",
          transform: `rotate(${tiltDeg}deg) scale(${scale})`,
          position: "relative",
        }}
      >
        <div style={{ width: "100%", aspectRatio: "16 / 9", overflow: "hidden", position: "relative" }}>
          {children}
        </div>
        {caption ? (
          <div
            style={{
              position: "absolute",
              bottom: 16,
              left: 24,
              right: 24,
              textAlign: "center",
              fontFamily: TEYVAT_STYLE_FONTS.body,
              fontSize: 30,
              fontWeight: 700,
              color: TEYVAT_STYLE_PALETTE.inkDark,
            }}
          >
            {caption}
          </div>
        ) : null}
      </div>
    </AbsoluteFill>
  );
};

export const HalftoneTiltedCard: React.FC<{
  text: string;
  tiltDeg?: number;
}> = ({ text, tiltDeg = 2.5 }) => {
  return (
    <div
      style={{
        padding: "18px 26px",
        backgroundColor: TEYVAT_STYLE_PALETTE.highlight,
        backgroundImage: "radial-gradient(rgba(79,70,229,0.22) 2px, transparent 2px)",
        backgroundSize: "12px 12px",
        color: TEYVAT_STYLE_PALETTE.inkDark,
        border: `4px solid ${TEYVAT_STYLE_PALETTE.text}`,
        boxShadow: `8px 8px 0px ${TEYVAT_STYLE_PALETTE.primary}`,
        transform: `rotate(${tiltDeg}deg)`,
        fontFamily: TEYVAT_STYLE_FONTS.heading,
        fontSize: 32,
        fontWeight: 800,
      }}
    >
      {text}
    </div>
  );
};
