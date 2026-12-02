import React from "react";
import { AbsoluteFill, interpolate, useCurrentFrame } from "remotion";

export const MagazineSlideWrapper: React.FC<{
  durationInFrames?: number;
  children: React.ReactNode;
}> = ({ durationInFrames = 16, children }) => {
  const frame = useCurrentFrame();
  const tx = interpolate(frame, [0, durationInFrames], [60, 0], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });
  const opacity = interpolate(frame, [0, durationInFrames], [0, 1], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });
  return (
    <AbsoluteFill style={{ transform: `translateX(${tx}px)`, opacity }}>
      {children}
    </AbsoluteFill>
  );
};
