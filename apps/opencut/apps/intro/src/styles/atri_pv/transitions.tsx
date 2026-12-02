import React from "react";
import {
  AbsoluteFill,
  interpolate,
  spring,
  useCurrentFrame,
  useVideoConfig,
} from "remotion";
import { ATRI_PV_PALETTE, ATRI_PV_SPRINGS } from "./style";

export interface FlashFadeProps {
  durationInFrames?: number;
  flashColor?: string;
}

/** Chuyển cảnh chớp sáng trắng (hoặc màu tùy chọn) rồi hòa tan nhanh. */
export const FlashFade: React.FC<FlashFadeProps> = ({
  durationInFrames = 8,
  flashColor = ATRI_PV_PALETTE.paperWhite,
}) => {
  const frame = useCurrentFrame();
  const opacity = interpolate(
    frame,
    [0, Math.max(1, Math.floor(durationInFrames / 2)), durationInFrames],
    [0, 1, 0],
    { extrapolateLeft: "clamp", extrapolateRight: "clamp" },
  );

  return (
    <AbsoluteFill
      style={{
        backgroundColor: flashColor,
        opacity,
        pointerEvents: "none",
      }}
    />
  );
};

export interface WatercolorRevealProps {
  durationInFrames?: number;
  blobs?: readonly { xPct: number; yPct: number; color: string; maxRadiusPct: number }[];
  children: React.ReactNode;
}

const DEFAULT_BLOBS = [
  { xPct: 18, yPct: 24, color: "rgba(244, 143, 177, 0.35)", maxRadiusPct: 45 },
  { xPct: 82, yPct: 30, color: "rgba(100, 255, 218, 0.30)", maxRadiusPct: 48 },
  { xPct: 25, yPct: 78, color: "rgba(0, 168, 232, 0.28)", maxRadiusPct: 50 },
  { xPct: 76, yPct: 74, color: "rgba(255, 183, 77, 0.30)", maxRadiusPct: 44 },
] as const;

/** Hiệu ứng loang màu nước pastel trên nền sáng quanh nội dung trung tâm. */
export const WatercolorReveal: React.FC<WatercolorRevealProps> = ({
  durationInFrames = 30,
  blobs = DEFAULT_BLOBS,
  children,
}) => {
  const frame = useCurrentFrame();
  const progress = interpolate(frame, [0, durationInFrames], [0, 1], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });

  return (
    <AbsoluteFill style={{ backgroundColor: ATRI_PV_PALETTE.paperWhite }}>
      {blobs.map((b, idx) => {
        const radius = b.maxRadiusPct * (0.2 + 0.8 * progress);
        return (
          <div
            key={idx}
            style={{
              position: "absolute",
              inset: 0,
              background: `radial-gradient(circle at ${b.xPct}% ${b.yPct}%, ${b.color} 0%, transparent ${radius}%)`,
              opacity: Math.min(1, progress * 1.4),
            }}
          />
        );
      })}
      <AbsoluteFill>{children}</AbsoluteFill>
    </AbsoluteFill>
  );
};

export interface WhipPanProps {
  direction?: "left" | "right";
  durationInFrames?: number;
  children: React.ReactNode;
}

/** Chuyển cảnh whip-pan nhanh dùng cấu hình spring đầm tay. */
export const WhipPan: React.FC<WhipPanProps> = ({
  direction = "left",
  durationInFrames = 6,
  children,
}) => {
  const frame = useCurrentFrame();
  const { fps, width } = useVideoConfig();
  const prog = spring({
    frame,
    fps,
    durationInFrames,
    config: ATRI_PV_SPRINGS.whipPan,
  });
  const sign = direction === "left" ? 1 : -1;
  const translateX = interpolate(prog, [0, 1], [sign * width, 0]);

  return (
    <AbsoluteFill style={{ transform: `translateX(${translateX}px)` }}>
      {children}
    </AbsoluteFill>
  );
};
