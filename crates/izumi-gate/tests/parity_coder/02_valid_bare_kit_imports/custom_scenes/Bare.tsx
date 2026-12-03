import React from "react";
import { RubyText } from "custom-kit";
import { SketchBox } from "sketch-kit";
import { CustomSceneShell } from "CustomSceneShell";

export const Bare: React.FC = () => (
  <CustomSceneShell>
    <SketchBox>
      <RubyText text="漢字{かんじ}" />
    </SketchBox>
  </CustomSceneShell>
);
