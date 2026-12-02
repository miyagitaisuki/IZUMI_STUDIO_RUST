import React from "react";
import {
  AbsoluteFill,
  interpolate,
  spring,
  useCurrentFrame,
  useVideoConfig,
} from "remotion";
import {
  ATRI_PV_FONTS,
  ATRI_PV_LAYOUT,
  ATRI_PV_PALETTE,
  ATRI_PV_SPRINGS,
} from "./style";

export interface KenBurnsProps {
  scaleFrom?: number;
  scaleTo?: number;
  panYPx?: number;
  children: React.ReactNode;
}

/** Chuyển động camera trôi chậm (Ken Burns) cho ảnh nền hoặc cảnh tĩnh. */
export const KenBurns: React.FC<KenBurnsProps> = ({
  scaleFrom = 1.0,
  scaleTo = 1.06,
  panYPx = -18,
  children,
}) => {
  const frame = useCurrentFrame();
  const { durationInFrames } = useVideoConfig();
  const safeDur = Math.max(1, durationInFrames);
  const scale = interpolate(frame, [0, safeDur], [scaleFrom, scaleTo], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });
  const translateY = interpolate(frame, [0, safeDur], [0, panYPx], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });

  return (
    <AbsoluteFill
      style={{
        transform: `scale(${scale}) translateY(${translateY}px)`,
        transformOrigin: "center center",
      }}
    >
      {children}
    </AbsoluteFill>
  );
};

export interface PopInProps {
  startFrame?: number;
  children: React.ReactNode;
}

/** Hiệu ứng pop-in nhẹ cho chữ hoặc badge theo spring chuẩn. */
export const PopIn: React.FC<PopInProps> = ({ startFrame = 0, children }) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const rel = Math.max(0, frame - startFrame);
  const prog = spring({
    frame: rel,
    fps,
    config: ATRI_PV_SPRINGS.popIn,
  });

  return (
    <div
      style={{
        opacity: prog,
        transform: `translateY(${interpolate(prog, [0, 1], [10, 0])}px) scale(${interpolate(prog, [0, 1], [0.96, 1])})`,
      }}
    >
      {children}
    </div>
  );
};

export interface LyricOverlayProps {
  text: string;
  accentPrefixLen?: number;
  accentColor?: string;
  kanjiWatermark?: string;
}

/** Phụ đề/Lyric Serif ở đáy màn hình kèm chữ đầu nhấn màu + Kanji watermark chìm. */
export const LyricOverlay: React.FC<LyricOverlayProps> = ({
  text,
  accentPrefixLen = 1,
  accentColor = ATRI_PV_PALETTE.highlight,
  kanjiWatermark,
}) => {
  const frame = useCurrentFrame();
  const opacity = interpolate(frame, [0, 10], [0, 1], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });

  const head = text.slice(0, accentPrefixLen);
  const tail = text.slice(accentPrefixLen);

  return (
    <AbsoluteFill style={{ pointerEvents: "none" }}>
      {kanjiWatermark ? (
        <div
          style={{
            position: "absolute",
            left: `${ATRI_PV_LAYOUT.kanjiWatermark.x * 100}%`,
            top: `${ATRI_PV_LAYOUT.kanjiWatermark.y * 100}%`,
            fontFamily: ATRI_PV_FONTS.heading,
            fontSize: 96,
            fontWeight: 600,
            color: ATRI_PV_PALETTE.text,
            opacity: opacity * 0.28,
            letterSpacing: 4,
            userSelect: "none",
          }}
        >
          {kanjiWatermark}
        </div>
      ) : null}

      <div
        style={{
          position: "absolute",
          left: `${ATRI_PV_LAYOUT.lyricSubtitle.x * 100}%`,
          top: `${ATRI_PV_LAYOUT.lyricSubtitle.y * 100}%`,
          width: `${ATRI_PV_LAYOUT.lyricSubtitle.w * 100}%`,
          textAlign: "center",
          fontFamily: ATRI_PV_FONTS.subtitle,
          fontSize: 34,
          fontWeight: 500,
          letterSpacing: 2.5,
          color: ATRI_PV_PALETTE.text,
          textShadow: "0 2px 10px rgba(0,0,0,0.75)",
          opacity,
        }}
      >
        <span style={{ color: accentColor, textShadow: `0 0 14px ${accentColor}` }}>
          {head}
        </span>
        <span>{tail}</span>
      </div>
    </AbsoluteFill>
  );
};
