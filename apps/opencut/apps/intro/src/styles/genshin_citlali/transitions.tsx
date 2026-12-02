import React from "react";
import { AbsoluteFill, interpolate, useCurrentFrame } from "remotion";

export const PopFlashTransition: React.FC<{
  durationInFrames?: number;
  children: React.ReactNode;
}> = ({ durationInFrames = 9, children }) => {
  const frame = useCurrentFrame();
  const opacity = interpolate(frame, [0, durationInFrames], [0, 1], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });
  return <AbsoluteFill style={{ opacity }}>{children}</AbsoluteFill>;
};
