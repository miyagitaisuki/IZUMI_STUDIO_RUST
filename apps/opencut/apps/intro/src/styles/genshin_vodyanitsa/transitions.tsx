import React from "react";
import { AbsoluteFill, interpolate, useCurrentFrame } from "remotion";

export const FlashDissolveWrapper: React.FC<{
  durationInFrames?: number;
  children: React.ReactNode;
}> = ({ durationInFrames = 12, children }) => {
  const frame = useCurrentFrame();
  const opacity = interpolate(frame, [0, durationInFrames], [0, 1], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });
  return <AbsoluteFill style={{ opacity }}>{children}</AbsoluteFill>;
};

export const MatchZoomCutWrapper: React.FC<{
  durationInFrames?: number;
  fromScale?: number;
  toScale?: number;
  children: React.ReactNode;
}> = ({ durationInFrames = 18, fromScale = 1.08, toScale = 1.0, children }) => {
  const frame = useCurrentFrame();
  const scale = interpolate(frame, [0, durationInFrames], [fromScale, toScale], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });
  return (
    <AbsoluteFill style={{ transform: `scale(${scale})` }}>
      {children}
    </AbsoluteFill>
  );
};
