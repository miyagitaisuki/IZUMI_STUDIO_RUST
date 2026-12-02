import React from "react";
import { AbsoluteFill, Img, Sequence, staticFile } from "remotion";
import {
  ChromaticPulse,
  CinemaLetterbox,
  EyeBlinkReveal,
  GodRaySpotlight,
  LuminousRibbon,
  WhiteFlashDissolve,
} from "./effects";
import { MatchZoomCutWrapper } from "./transitions";
import { VODYANITSA_FONTS, VODYANITSA_PALETTE } from "./style";

export type VodyanitsaMood = "ice_bloom" | "noir_rim" | "deep_teal";

export interface VodyanitsaSceneItem {
  id: string;
  role: "intro" | "noir" | "climax" | "outro";
  durationInFrames: number;
  imageSrc?: string | null;
  title?: string | null;
  subtitle?: string | null;
  jpText?: string | null;
  mood?: VodyanitsaMood;
  letterbox?: boolean;
  flashIn?: boolean;
  chromaticPulse?: boolean;
}

export interface GenshinVodyanitsaProps {
  scenes: VodyanitsaSceneItem[];
}

const getMoodFilter = (mood: VodyanitsaMood = "deep_teal"): string => {
  if (mood === "ice_bloom") return "brightness(1.08) contrast(1.06) saturate(0.85)";
  if (mood === "noir_rim") return "grayscale(0.92) contrast(1.38) brightness(0.9)";
  return "contrast(1.16) saturate(1.15)";
};

const SceneBackdrop: React.FC<{ imageSrc?: string | null; mood?: VodyanitsaMood }> = ({
  imageSrc,
  mood = "deep_teal",
}) => {
  const bgColor =
    mood === "ice_bloom"
      ? VODYANITSA_PALETTE.secondary
      : mood === "noir_rim"
        ? VODYANITSA_PALETTE.noirShadow
        : VODYANITSA_PALETTE.background;

  return (
    <AbsoluteFill style={{ backgroundColor: bgColor }}>
      {imageSrc ? (
        <Img
          src={imageSrc.startsWith("http") ? imageSrc : staticFile(imageSrc)}
          style={{
            width: "100%",
            height: "100%",
            objectFit: "cover",
            filter: getMoodFilter(mood),
          }}
        />
      ) : null}
    </AbsoluteFill>
  );
};

const SceneTypography: React.FC<{
  title?: string | null;
  jpText?: string | null;
  subtitle?: string | null;
}> = ({ title, jpText, subtitle }) => (
  <AbsoluteFill style={{ pointerEvents: "none", zIndex: 35 }}>
    {title ? (
      <div
        style={{
          position: "absolute",
          top: "38%",
          left: "10%",
          width: "80%",
          textAlign: "center",
          fontFamily: VODYANITSA_FONTS.heading,
          fontSize: 72,
          fontWeight: 700,
          letterSpacing: 3,
          color: VODYANITSA_PALETTE.text,
          textShadow: "0 4px 28px rgba(56, 189, 248, 0.45)",
        }}
      >
        {title}
        {jpText ? (
          <div
            style={{
              marginTop: 14,
              fontFamily: VODYANITSA_FONTS.accentJp,
              fontSize: 36,
              fontWeight: 500,
              color: VODYANITSA_PALETTE.highlight,
            }}
          >
            {jpText}
          </div>
        ) : null}
      </div>
    ) : null}
    {subtitle ? (
      <div
        style={{
          position: "absolute",
          bottom: "15%",
          left: "12%",
          width: "76%",
          textAlign: "center",
          fontFamily: VODYANITSA_FONTS.subtitle,
          fontSize: 34,
          fontWeight: 500,
          color: VODYANITSA_PALETTE.text,
          textShadow: "0 2px 12px rgba(0, 0, 0, 0.85)",
        }}
      >
        {subtitle}
      </div>
    ) : null}
  </AbsoluteFill>
);

export const CinematicIntroScene: React.FC<{ item: VodyanitsaSceneItem }> = ({ item }) => (
  <AbsoluteFill>
    <EyeBlinkReveal durationInFrames={27}>
      <SceneBackdrop imageSrc={item.imageSrc} mood={item.mood ?? "ice_bloom"} />
    </EyeBlinkReveal>
    <SceneTypography title={item.title} jpText={item.jpText} subtitle={item.subtitle} />
    {item.flashIn ? <WhiteFlashDissolve /> : null}
    {item.letterbox !== false ? <CinemaLetterbox animated /> : null}
  </AbsoluteFill>
);

export const NoirRimScene: React.FC<{ item: VodyanitsaSceneItem }> = ({ item }) => (
  <AbsoluteFill>
    <MatchZoomCutWrapper>
      <SceneBackdrop imageSrc={item.imageSrc} mood="noir_rim" />
    </MatchZoomCutWrapper>
    <GodRaySpotlight />
    <SceneTypography title={item.title} jpText={item.jpText} subtitle={item.subtitle} />
    {item.letterbox !== false ? <CinemaLetterbox /> : null}
  </AbsoluteFill>
);

export const TealClimaxScene: React.FC<{ item: VodyanitsaSceneItem }> = ({ item }) => {
  const inner = (
    <AbsoluteFill>
      <SceneBackdrop imageSrc={item.imageSrc} mood={item.mood ?? "deep_teal"} />
      <LuminousRibbon durationInFrames={item.durationInFrames} />
      <SceneTypography title={item.title} jpText={item.jpText} subtitle={item.subtitle} />
      {item.flashIn ? <WhiteFlashDissolve /> : null}
      {item.letterbox !== false ? <CinemaLetterbox /> : null}
    </AbsoluteFill>
  );

  return item.chromaticPulse ? <ChromaticPulse>{inner}</ChromaticPulse> : inner;
};

export const GenshinVodyanitsaComposition: React.FC<GenshinVodyanitsaProps> = ({ scenes }) => {
  let cursor = 0;
  return (
    <AbsoluteFill style={{ backgroundColor: VODYANITSA_PALETTE.background }}>
      {scenes.map((item) => {
        const from = cursor;
        cursor += item.durationInFrames;
        return (
          <Sequence key={item.id} from={from} durationInFrames={item.durationInFrames}>
            {item.role === "intro" ? (
              <CinematicIntroScene item={item} />
            ) : item.role === "noir" ? (
              <NoirRimScene item={item} />
            ) : (
              <TealClimaxScene item={item} />
            )}
          </Sequence>
        );
      })}
    </AbsoluteFill>
  );
};
