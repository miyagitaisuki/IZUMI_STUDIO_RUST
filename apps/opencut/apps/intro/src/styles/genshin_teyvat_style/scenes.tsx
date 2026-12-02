import React from "react";
import { AbsoluteFill, Img, Sequence, staticFile } from "remotion";
import {
  CameraViewfinderOverlay,
  HalftoneTiltedCard,
  PolaroidSnapshotCard,
  ShutterFlash,
  VerticalStripPortal,
} from "./effects";
import { MagazineSlideWrapper } from "./transitions";
import { TEYVAT_STYLE_FONTS, TEYVAT_STYLE_PALETTE } from "./style";

export interface TeyvatStyleSceneItem {
  id: string;
  role: "viewfinder" | "magazine" | "polaroid";
  durationInFrames: number;
  imageSrc?: string | null;
  secondaryImageSrc?: string | null;
  title?: string | null;
  subtitle?: string | null;
  caption?: string | null;
  viewfinder?: boolean;
  shutterFlash?: boolean;
  tiltDeg?: number;
}

export interface GenshinTeyvatStyleProps {
  scenes: TeyvatStyleSceneItem[];
}

const MediaImage: React.FC<{ src?: string | null }> = ({ src }) => (
  <AbsoluteFill style={{ backgroundColor: TEYVAT_STYLE_PALETTE.primary }}>
    {src ? (
      <Img
        src={src.startsWith("http") ? src : staticFile(src)}
        style={{ width: "100%", height: "100%", objectFit: "cover" }}
      />
    ) : null}
  </AbsoluteFill>
);

export const ViewfinderIntroScene: React.FC<{ item: TeyvatStyleSceneItem }> = ({ item }) => (
  <AbsoluteFill>
    <MediaImage src={item.imageSrc} />
    {item.viewfinder !== false ? <CameraViewfinderOverlay /> : null}
    {item.title ? (
      <div
        style={{
          position: "absolute",
          bottom: "12%",
          left: "10%",
          zIndex: 38,
        }}
      >
        <HalftoneTiltedCard text={item.title} tiltDeg={-2} />
      </div>
    ) : null}
    {item.shutterFlash ? <ShutterFlash /> : null}
  </AbsoluteFill>
);

export const MagazineSplitScene: React.FC<{ item: TeyvatStyleSceneItem }> = ({ item }) => (
  <AbsoluteFill style={{ backgroundColor: TEYVAT_STYLE_PALETTE.primary }}>
    <VerticalStripPortal>
      <div style={{ display: "flex", width: "100%", height: "100%", padding: 48, gap: 28 }}>
        <div
          style={{
            flex: 1.35,
            position: "relative",
            border: `4px solid ${TEYVAT_STYLE_PALETTE.text}`,
            overflow: "hidden",
          }}
        >
          <MediaImage src={item.imageSrc} />
        </div>
        <div style={{ flex: 1, display: "flex", flexDirection: "column", gap: 24 }}>
          <div
            style={{
              flex: 1,
              position: "relative",
              border: `4px solid ${TEYVAT_STYLE_PALETTE.text}`,
              overflow: "hidden",
            }}
          >
            <MagazineSlideWrapper>
              <MediaImage src={item.secondaryImageSrc ?? item.imageSrc} />
            </MagazineSlideWrapper>
          </div>
          {item.title ? (
            <div
              style={{
                padding: "18px 24px",
                backgroundColor: TEYVAT_STYLE_PALETTE.background,
                border: `3px solid ${TEYVAT_STYLE_PALETTE.accent}`,
                fontFamily: TEYVAT_STYLE_FONTS.heading,
                fontSize: 34,
                fontWeight: 700,
                color: TEYVAT_STYLE_PALETTE.text,
              }}
            >
              {item.title}
            </div>
          ) : null}
        </div>
      </div>
    </VerticalStripPortal>
  </AbsoluteFill>
);

export const PolaroidOutroScene: React.FC<{ item: TeyvatStyleSceneItem }> = ({ item }) => (
  <AbsoluteFill>
    <PolaroidSnapshotCard caption={item.caption ?? item.subtitle} tiltDeg={item.tiltDeg ?? -3.5}>
      <MediaImage src={item.imageSrc} />
    </PolaroidSnapshotCard>
    {item.shutterFlash !== false ? <ShutterFlash /> : null}
  </AbsoluteFill>
);

export const GenshinTeyvatStyleComposition: React.FC<GenshinTeyvatStyleProps> = ({ scenes }) => {
  let cursor = 0;
  return (
    <AbsoluteFill style={{ backgroundColor: TEYVAT_STYLE_PALETTE.background }}>
      {scenes.map((item) => {
        const from = cursor;
        cursor += item.durationInFrames;
        return (
          <Sequence key={item.id} from={from} durationInFrames={item.durationInFrames}>
            {item.role === "viewfinder" ? (
              <ViewfinderIntroScene item={item} />
            ) : item.role === "polaroid" ? (
              <PolaroidOutroScene item={item} />
            ) : (
              <MagazineSplitScene item={item} />
            )}
          </Sequence>
        );
      })}
    </AbsoluteFill>
  );
};
