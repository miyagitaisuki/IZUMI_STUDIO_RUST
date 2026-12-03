import React from "react";
import { AbsoluteFill } from "remotion";
import { RubyText } from "./custom-kit";

export const DemoScene: React.FC = () => (
  <AbsoluteFill>
    <RubyText text="日本語{にほんご}" />
  </AbsoluteFill>
);
