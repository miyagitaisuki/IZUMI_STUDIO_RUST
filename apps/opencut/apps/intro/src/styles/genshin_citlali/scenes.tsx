import React from "react";
import { AbsoluteFill, Img, Sequence, staticFile } from "remotion";
import {
  ImpactFlash,
  PopWindowPullback,
  SpeedlinesOverlay,
  StripedIrisWipe,
  SynthwaveGridBackdrop,
} from "./effects";
import { CITLALI_FONTS, CITLALI_PALETTE } from "./style";

export interface CitlaliSceneItem {
  id: string;
  role: "pop_intro" | "retro_window" | "synth_climax";
  durationInFrames: number;
  imageSrc?: string | null;
  title?: string | null;
  subtitle?: string | null;
  noteText?: string | null;
  stickyNotes?: string[];
  irisIn?: boolean;
  impactFlash?: boolean;
  speedlines?: boolean;
}

export interface GenshinCitlaliProps {
  scenes: CitlaliSceneItem[];
}

const MediaLayer: React.FC<{ imageSrc?: string | null }> = ({ imageSrc }) => (
  <AbsoluteFill style={{ backgroundColor: CITLALI_PALETTE.background }}>
    {imageSrc ? (
      <Img
        src={imageSrc.startsWith("http") ? imageSrc : staticFile(imageSrc)}
        style={{ width: "100%", height: "100%", objectFit: "cover" }}
      />
    ) : null}
  </AbsoluteFill>
);

const PopCaption: React.FC<{ title?: string | null; subtitle?: string | null }> = ({
  title,
  subtitle,
}) => (
  <AbsoluteFill style={{ pointerEvents: "none", zIndex: 40 }}>
    {title ? (
      <div
        style={{
          position: "absolute",
          top: "36%",
          left: "10%",
          width: "80%",
          textAlign: "center",
          fontFamily: CITLALI_FONTS.heading,
          fontSize: 70,
          fontWeight: 800,
          color: CITLALI_PALETTE.text,
          WebkitTextStroke: `3px ${CITLALI_PALETTE.inkDark}`,
          textShadow: `5px 5px 0px ${CITLALI_PALETTE.secondary}`,
        }}
      >
        {title}
      </div>
    ) : null}
    {subtitle ? (
      <div
        style={{
          position: "absolute",
          bottom: "8%",
          left: "10%",
          width: "80%",
          textAlign: "center",
          fontFamily: CITLALI_FONTS.subtitle,
          fontSize: 36,
          fontWeight: 700,
          color: CITLALI_PALETTE.text,
          textShadow: `0 3px 10px ${CITLALI_PALETTE.inkDark}`,
        }}
      >
        {subtitle}
      </div>
    ) : null}
  </AbsoluteFill>
);

export const CitlaliPopIntroScene: React.FC<{ item: CitlaliSceneItem }> = ({ item }) => {
  const core = (
    <AbsoluteFill>
      <MediaLayer imageSrc={item.imageSrc} />
      <PopCaption title={item.title} subtitle={item.subtitle} />
      {item.speedlines ? <SpeedlinesOverlay /> : null}
      {item.impactFlash ? <ImpactFlash color={CITLALI_PALETTE.secondary} /> : null}
    </AbsoluteFill>
  );
  return item.irisIn ? <StripedIrisWipe>{core}</StripedIrisWipe> : core;
};

export const RetroWindowLessonScene: React.FC<{ item: CitlaliSceneItem }> = ({ item }) => (
  <AbsoluteFill>
    <PopWindowPullback
      title={item.noteText ?? "LESSON_WINDOW.EXE"}
      stickyNotes={item.stickyNotes ?? []}
    >
      <MediaLayer imageSrc={item.imageSrc} />
    </PopWindowPullback>
    <PopCaption subtitle={item.subtitle} />
    {item.impactFlash ? <ImpactFlash /> : null}
  </AbsoluteFill>
);

export const SynthwaveClimaxScene: React.FC<{ item: CitlaliSceneItem }> = ({ item }) => (
  <AbsoluteFill>
    <SynthwaveGridBackdrop neonGrid />
    {item.imageSrc ? (
      <AbsoluteFill style={{ opacity: 0.85 }}>
        <MediaLayer imageSrc={item.imageSrc} />
      </AbsoluteFill>
    ) : null}
    <PopCaption title={item.title} subtitle={item.subtitle} />
    {item.speedlines ? <SpeedlinesOverlay /> : null}
    {item.impactFlash ? <ImpactFlash /> : null}
  </AbsoluteFill>
);

export const GenshinCitlaliComposition: React.FC<GenshinCitlaliProps> = ({ scenes }) => {
  let cursor = 0;
  return (
    <AbsoluteFill style={{ backgroundColor: CITLALI_PALETTE.background }}>
      {scenes.map((item) => {
        const from = cursor;
        cursor += item.durationInFrames;
        return (
          <Sequence key={item.id} from={from} durationInFrames={item.durationInFrames}>
            {item.role === "pop_intro" ? (
              <CitlaliPopIntroScene item={item} />
            ) : item.role === "retro_window" ? (
              <RetroWindowLessonScene item={item} />
            ) : (
              <SynthwaveClimaxScene item={item} />
            )}
          </Sequence>
        );
      })}
    </AbsoluteFill>
  );
};
