import React from "react";
import { AbsoluteFill, Img, Sequence } from "remotion";
import { KenBurns, LyricOverlay, PopIn } from "./effects";
import { ATRI_PV_FONTS, ATRI_PV_PALETTE } from "./style";
import { FlashFade, WatercolorReveal, WhipPan } from "./transitions";

export interface AtriPvSceneItem {
  id: string;
  role: "intro" | "reveal" | "verse" | "montage" | "outro";
  durationInFrames: number;
  imageSrc?: string;
  title?: string;
  subtitle?: string;
  lyric?: string;
  kanjiWatermark?: string;
  whipIn?: boolean;
}

export interface AtriPvCompositionProps {
  scenes: AtriPvSceneItem[];
}

export const IntroTitleScene: React.FC<{
  title: string;
  imageSrc?: string;
}> = ({ title, imageSrc }) => (
  <AbsoluteFill style={{ backgroundColor: ATRI_PV_PALETTE.paperWhite }}>
    {imageSrc ? (
      <KenBurns>
        <Img
          src={imageSrc}
          style={{ width: "100%", height: "100%", objectFit: "cover" }}
        />
      </KenBurns>
    ) : null}
    <AbsoluteFill
      style={{
        justifyContent: "center",
        alignItems: "center",
      }}
    >
      <PopIn>
        <div
          style={{
            fontFamily: ATRI_PV_FONTS.heading,
            fontSize: 28,
            letterSpacing: 18,
            color: ATRI_PV_PALETTE.inkDark,
            textTransform: "uppercase",
            textAlign: "center",
          }}
        >
          {title}
        </div>
      </PopIn>
    </AbsoluteFill>
  </AbsoluteFill>
);

export const RevealLogoScene: React.FC<{
  title: string;
  subtitle?: string;
  durationInFrames: number;
}> = ({ title, subtitle, durationInFrames }) => (
  <WatercolorReveal durationInFrames={Math.min(30, durationInFrames)}>
    <AbsoluteFill style={{ justifyContent: "center", alignItems: "center" }}>
      <PopIn>
        <div
          style={{
            fontFamily: ATRI_PV_FONTS.heading,
            fontSize: 64,
            letterSpacing: 10,
            color: ATRI_PV_PALETTE.inkDark,
            textAlign: "center",
          }}
        >
          {title}
        </div>
        {subtitle ? (
          <div
            style={{
              marginTop: 12,
              fontFamily: ATRI_PV_FONTS.body,
              fontSize: 20,
              letterSpacing: 6,
              color: ATRI_PV_PALETTE.primary,
              textAlign: "center",
            }}
          >
            {subtitle}
          </div>
        ) : null}
      </PopIn>
    </AbsoluteFill>
    <FlashFade durationInFrames={6} />
  </WatercolorReveal>
);

export const VerseScene: React.FC<{
  imageSrc?: string;
  lyric?: string;
  kanjiWatermark?: string;
  whipIn?: boolean;
}> = ({ imageSrc, lyric, kanjiWatermark, whipIn = false }) => {
  const body = (
    <AbsoluteFill style={{ backgroundColor: ATRI_PV_PALETTE.background }}>
      {imageSrc ? (
        <KenBurns scaleFrom={1.0} scaleTo={1.04} panYPx={-10}>
          <Img
            src={imageSrc}
            style={{ width: "100%", height: "100%", objectFit: "cover" }}
          />
        </KenBurns>
      ) : null}
      {lyric ? (
        <LyricOverlay text={lyric} kanjiWatermark={kanjiWatermark} />
      ) : null}
    </AbsoluteFill>
  );

  return whipIn ? <WhipPan>{body}</WhipPan> : body;
};

/** Composition tổng lắp ráp tuần tự các cảnh theo inputProps. */
export const AtriPvComposition: React.FC<AtriPvCompositionProps> = ({
  scenes,
}) => {
  let cursor = 0;
  return (
    <AbsoluteFill style={{ backgroundColor: ATRI_PV_PALETTE.background }}>
      {scenes.map((scene) => {
        const from = cursor;
        cursor += scene.durationInFrames;
        return (
          <Sequence
            key={scene.id}
            from={from}
            durationInFrames={scene.durationInFrames}
          >
            {scene.role === "intro" ? (
              <IntroTitleScene
                title={scene.title ?? ""}
                imageSrc={scene.imageSrc}
              />
            ) : scene.role === "reveal" ? (
              <RevealLogoScene
                title={scene.title ?? ""}
                subtitle={scene.subtitle}
                durationInFrames={scene.durationInFrames}
              />
            ) : (
              <VerseScene
                imageSrc={scene.imageSrc}
                lyric={scene.lyric}
                kanjiWatermark={scene.kanjiWatermark}
                whipIn={scene.whipIn}
              />
            )}
          </Sequence>
        );
      })}
    </AbsoluteFill>
  );
};
