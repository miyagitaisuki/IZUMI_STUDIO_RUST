import { AbsoluteFill, Img, staticFile } from "remotion";

import { FONT, Jp, SERIF, SHADOW } from "../lesson/theme";
import { type CharacterPvThumbProps, pickText } from "./types";

/** 1280x720 YouTube Thumbnail for the Visual Novel 3-Character Channel Trailer (VI & EN). */
export const CharacterPVThumb: React.FC<CharacterPvThumbProps> = (props) => {
  const topText = pickText(props.headlineTop, props.locale);
  const mainText = pickText(props.headlineMain, props.locale);
  const brandText = pickText(props.brandTitle, props.locale);
  const ribbonText = pickText(props.ribbonText, props.locale);

  const spriteX = [500, 725, 965];

  return (
    <AbsoluteFill style={{ width: 1280, height: 720, overflow: "hidden", fontFamily: FONT, background: "#0f172a" }}>
      <Img
        src={staticFile(props.background)}
        style={{ width: 1280, height: 720, objectFit: "cover", filter: "brightness(0.85) saturate(1.12)" }}
      />

      {/* Dramatic Visual Novel diagonal split backdrop */}
      <AbsoluteFill
        style={{
          background:
            "linear-gradient(106deg, rgba(15, 23, 42, 0.94) 0%, rgba(30, 58, 138, 0.88) 43%, rgba(15, 23, 42, 0.18) 66%, rgba(236, 72, 153, 0.25) 100%)",
        }}
      />

      {/* Decorative angled gold/pink accent stripe */}
      <div
        style={{
          position: "absolute",
          left: 525,
          top: -80,
          width: 14,
          height: 900,
          background: "linear-gradient(180deg, #fde68a, #f472b6, #60a5fa)",
          transform: "skewX(-12deg)",
          boxShadow: "0 0 22px rgba(253, 230, 138, 0.65)",
        }}
      />

      {/* Right Half: Trio Sprites (Fumi left, Izumi center foreground, Hana right) */}
      {[0, 2, 1].map((idx) => {
        const isCenter = idx === 1;
        return (
          <div
            key={idx}
            style={{
              position: "absolute",
              left: spriteX[idx],
              bottom: isCenter ? -28 : -44,
              width: isCenter ? 360 : 320,
              height: isCenter ? 670 : 615,
              display: "flex",
              justifyContent: "center",
              alignItems: "flex-end",
              zIndex: isCenter ? 14 : 10,
            }}
          >
            <Img
              src={staticFile(props.trioSprites[idx])}
              style={{
                maxHeight: "100%",
                width: "auto",
                filter:
                  "drop-shadow(0 12px 24px rgba(0, 0, 0, 0.58)) drop-shadow(0 0 3px rgba(255, 255, 255, 0.85))",
              }}
            />
          </div>
        );
      })}

      {/* Character Name Pills at Bottom-Right */}
      <div
        style={{
          position: "absolute",
          right: 22,
          bottom: 18,
          display: "flex",
          gap: 12,
          zIndex: 20,
        }}
      >
        {props.characterBadges.map((b, i) => (
          <div
            key={i}
            style={{
              background: "rgba(15, 23, 42, 0.90)",
              border: `2.5px solid ${b.color}`,
              borderRadius: 999,
              padding: "6px 18px",
              color: "#ffffff",
              display: "flex",
              alignItems: "center",
              gap: 8,
              boxShadow: SHADOW,
            }}
          >
            <Jp text={b.nameJp} style={{ fontSize: 22, fontWeight: 800 }} />
            <span style={{ fontSize: 16, fontWeight: 700, color: "#fde68a" }}>
              {pickText(b.tag, props.locale)}
            </span>
          </div>
        ))}
      </div>

      {/* Left Half: High-Contrast YouTube Headline & Channel Branding */}
      <div
        style={{
          position: "absolute",
          left: 36,
          top: 38,
          width: 515,
          bottom: 36,
          display: "flex",
          flexDirection: "column",
          justifyContent: "space-between",
          zIndex: 20,
        }}
      >
        <div>
          <div
            style={{
              display: "inline-block",
              padding: "7px 20px",
              borderRadius: 999,
              background: "rgba(253, 230, 138, 0.2)",
              border: "2px solid #fde68a",
              color: "#fde68a",
              fontSize: 20,
              fontWeight: 800,
              letterSpacing: 1.5,
              marginBottom: 18,
            }}
          >
            ✨ {brandText}
          </div>

          <div
            style={{
              fontSize: 40,
              fontWeight: 900,
              color: "#f8fafc",
              lineHeight: 1.15,
              textShadow: "0 4px 12px rgba(0,0,0,0.65)",
            }}
          >
            {topText}
          </div>

          <div
            style={{
              marginTop: 8,
              fontFamily: SERIF,
              fontSize: props.locale === "en" ? 68 : 64,
              fontWeight: 900,
              lineHeight: 1.06,
              color: "#ffe44d",
              WebkitTextStroke: "6px #3b1d06",
              paintOrder: "stroke fill",
              filter: "drop-shadow(0 8px 16px rgba(0,0,0,0.65))",
            }}
          >
            {mainText}
          </div>
        </div>

        {/* Bottom Ribbon Badge */}
        <div
          style={{
            display: "inline-flex",
            alignItems: "center",
            alignSelf: "flex-start",
            padding: "14px 28px",
            borderRadius: 18,
            background: "linear-gradient(135deg, #e11d48 0%, #ec4899 100%)",
            border: "3px solid #ffffff",
            color: "#ffffff",
            fontSize: 25,
            fontWeight: 900,
            boxShadow: "0 12px 28px rgba(0, 0, 0, 0.5)",
          }}
        >
          🎬 {ribbonText}
        </div>
      </div>
    </AbsoluteFill>
  );
};
