import type { CSSProperties } from "react";
import {
  AbsoluteFill,
  Audio,
  Img,
  Loop,
  OffthreadVideo,
  Sequence,
  interpolate,
  spring,
  staticFile,
  useCurrentFrame,
  useVideoConfig,
} from "remotion";

import { CameraDrift, EASE_OUT, FONT, Jp, SERIF, SHADOW } from "../lesson/theme";
import {
  type CharacterPvProps,
  type PvCharacterSpec,
  type PvCue,
  type PvLocale,
  activeCueAt,
  activePoseAt,
  pickText,
  stripRuby,
} from "./types";

const LABELS = {
  castIntro: { vi: "GIỚI THIỆU NHÂN VẬT • VISUAL NOVEL PV", en: "MEET THE CAST • VISUAL NOVEL PV" },
  role: { vi: "VAI TRÒ", en: "ROLE" },
  specialty: { vi: "MẢNG PHỤ TRÁCH", en: "SPECIALTY" },
  traits: { vi: "TÍNH CÁCH & SỞ THÍCH", en: "TRAITS & HOBBY" },
  quote: { vi: "CÂU CỬA MIỆNG", en: "SIGNATURE QUOTE" },
} as const;

function jpLineFontSize(jpText: string): number {
  const len = [...stripRuby(jpText)].length;
  if (len <= 28) return 42;
  if (len <= 38) return 38;
  if (len <= 48) return 34;
  return 31;
}

function subLineFontSize(subText: string): number {
  const len = [...subText].length;
  if (len <= 64) return 28;
  if (len <= 86) return 26;
  return 24;
}

/** Floating sakura / bokeh particles for Visual Novel OP atmosphere. */
const SakuraParticles: React.FC<{ color?: string; count?: number }> = ({
  color = "rgba(255, 228, 240, 0.72)",
  count = 14,
}) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const t = frame / fps;

  return (
    <AbsoluteFill style={{ pointerEvents: "none", overflow: "hidden" }}>
      {Array.from({ length: count }).map((_, i) => {
        const seed = (i * 137.5) % 100;
        const speedY = 28 + (i % 5) * 11;
        const speedX = -18 - (i % 4) * 9;
        const x = ((seed * 19.2 + t * speedX) % 2040 + 2040) % 2040 - 60;
        const y = ((i * 83 + t * speedY) % 1160) - 40;
        const size = 10 + (i % 4) * 5;
        const rot = t * (35 + (i % 3) * 22) + i * 40;
        return (
          <div
            key={i}
            style={{
              position: "absolute",
              left: x,
              top: y,
              width: size,
              height: size * 0.68,
              borderRadius: "80% 15% 80% 15%",
              background: color,
              boxShadow: `0 0 10px ${color}`,
              transform: `rotate(${rot}deg)`,
              opacity: 0.55 + (i % 3) * 0.14,
            }}
          />
        );
      })}
    </AbsoluteFill>
  );
};

/** Classic frosted-glass Visual Novel dialogue box pinned near bottom of 1920x1080 canvas. */
const VnDialogueBox: React.FC<{
  cue: PvCue | undefined;
  locale: PvLocale;
  characters: [PvCharacterSpec, PvCharacterSpec, PvCharacterSpec];
}> = ({ cue, locale, characters }) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  if (!cue) return null;

  const speaker = characters.find((c) => c.roleId === cue.role) ?? characters[0];
  const localFrame = Math.max(0, frame - Math.round(cue.start * fps));
  const pop = spring({ frame: localFrame, fps, config: { damping: 18, stiffness: 160 } });
  const trans = locale === "en" ? cue.en : cue.vi;
  const jpSize = jpLineFontSize(cue.text);
  const subSize = subLineFontSize(trans);
  const blink = 0.45 + 0.55 * Math.abs(Math.sin((frame / fps) * 4.2));

  return (
    <div
      style={{
        position: "absolute",
        left: 72,
        right: 72,
        bottom: 26,
        zIndex: 30,
        transform: `translateY(${(1 - pop) * 26}px)`,
        opacity: Math.min(1, pop * 1.35),
      }}
    >
      {/* Speaker Nameplate */}
      <div
        style={{
          display: "inline-flex",
          alignItems: "center",
          gap: 14,
          padding: "8px 28px",
          marginLeft: 26,
          marginBottom: -14,
          position: "relative",
          zIndex: 2,
          borderRadius: "16px 16px 6px 6px",
          background: `linear-gradient(135deg, ${speaker.accentDark}, ${speaker.accentColor})`,
          color: "#ffffff",
          boxShadow: "0 8px 20px rgba(15, 23, 42, 0.35)",
          border: "2px solid rgba(255,255,255,0.65)",
        }}
      >
        <Jp text={speaker.honorificJp} style={{ fontSize: 26, fontWeight: 800, lineHeight: 1.35 }} />
        <span style={{ opacity: 0.75, fontSize: 20 }}>•</span>
        <span style={{ fontSize: 21, fontWeight: 700, letterSpacing: 0.5 }}>
          {pickText(speaker.speakerTag, locale)}
        </span>
      </div>

      {/* Frosted VN Message Frame */}
      <div
        style={{
          background: "linear-gradient(180deg, rgba(15, 23, 42, 0.90) 0%, rgba(15, 23, 42, 0.95) 100%)",
          border: `3px solid ${speaker.accentColor}`,
          borderRadius: 24,
          padding: "28px 42px 22px 42px",
          boxShadow: "0 20px 44px rgba(2, 6, 23, 0.52), inset 0 1px 0 rgba(255,255,255,0.18)",
          display: "flex",
          flexDirection: "column",
          gap: 10,
          position: "relative",
        }}
      >
        <div style={{ color: "#ffffff", lineHeight: 1.55, fontWeight: 700, textWrap: "balance" } as CSSProperties}>
          <Jp text={cue.text} style={{ fontSize: jpSize, color: "#ffffff" }} />
        </div>
        <div
          style={
            {
              fontSize: subSize,
              fontWeight: 600,
              color: "#bae6fd",
              lineHeight: 1.35,
              textWrap: "balance",
              paddingRight: 36,
            } as CSSProperties
          }
        >
          {trans}
        </div>
        {/* Pulsing VN advance indicator */}
        <div
          style={{
            position: "absolute",
            right: 26,
            bottom: 18,
            color: speaker.accentColor,
            fontSize: 22,
            opacity: blink,
            transform: `translateY(${Math.sin((frame / fps) * 5) * 3}px)`,
          }}
        >
          ▼
        </div>
      </div>
    </div>
  );
};

/** Act 1: Opening Worldview & 3 Character Silhouettes -> Brand Title Flash. */
const OpeningAct: React.FC<{
  props: CharacterPvProps;
  activeCue: PvCue | undefined;
}> = ({ props, activeCue }) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const sec = frame / fps;
  const durFrames = Math.max(1, Math.round(props.openingEnd * fps));

  const titleEnter = spring({ frame: frame - Math.round(0.45 * fps), fps, config: { damping: 15, stiffness: 120 } });
  const fadeOut = interpolate(frame, [durFrames - 10, durFrames], [1, 0], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });

  // Silhouettes brighten subtly once Izumi starts speaking at ~4.2s
  const silLift = interpolate(sec, [3.6, 5.0], [0.08, 0.22], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });

  const trioOrder: [PvCharacterSpec, PvCharacterSpec, PvCharacterSpec] = [
    props.characters[1], // Fumi left
    props.characters[0], // Izumi center
    props.characters[2], // Hana right
  ];
  const xPositions = [210, 690, 1170];

  return (
    <AbsoluteFill style={{ opacity: fadeOut, overflow: "hidden", fontFamily: FONT }}>
      {props.openingHookVideo ? (
        <Loop durationInFrames={Math.round(fps * 5)}>
          <OffthreadVideo
            src={staticFile(props.openingHookVideo)}
            muted
            style={{ width: "100%", height: "100%", objectFit: "cover" }}
          />
        </Loop>
      ) : (
        <Img
          src={staticFile(props.openingFallbackBg)}
          style={{ width: "100%", height: "100%", objectFit: "cover" }}
        />
      )}

      {/* Rich VN Opening dark gradient scrim */}
      <AbsoluteFill
        style={{
          background:
            "radial-gradient(circle at 50% 34%, rgba(30, 58, 138, 0.46) 0%, rgba(15, 23, 42, 0.84) 78%)",
        }}
      />

      {/* Angled OP decorative light beams */}
      <div
        style={{
          position: "absolute",
          inset: "-10% -10%",
          background:
            "repeating-linear-gradient(115deg, rgba(255,255,255,0.03) 0px, rgba(255,255,255,0.03) 48px, transparent 48px, transparent 140px)",
          pointerEvents: "none",
        }}
      />

      {/* Three mysterious backlit character silhouettes */}
      {trioOrder.map((ch, i) => {
        const s = spring({
          frame: frame - Math.round((0.18 + i * 0.18) * fps),
          fps,
          config: { damping: 16, stiffness: 120 },
        });
        const isCenter = i === 1;
        return (
          <div
            key={ch.id}
            style={{
              position: "absolute",
              left: xPositions[i],
              bottom: isCenter ? -30 : -55,
              width: 540,
              height: isCenter ? 830 : 770,
              display: "flex",
              justifyContent: "center",
              alignItems: "flex-end",
              transform: `translateY(${(1 - s) * 180}px) scale(${0.92 + 0.08 * s})`,
              opacity: Math.min(1, s * 1.3),
              zIndex: isCenter ? 6 : 4,
            }}
          >
            <Img
              src={staticFile(ch.poses[0].sprite)}
              style={{
                maxHeight: "100%",
                width: "auto",
                filter: `brightness(${silLift}) contrast(1.25) drop-shadow(0 0 26px ${ch.accentColor})`,
              }}
            />
          </div>
        );
      })}

      <SakuraParticles />

      {/* Center-top Visual Novel Opening Title Banner */}
      <div
        style={{
          position: "absolute",
          top: 52,
          left: 120,
          right: 120,
          display: "flex",
          flexDirection: "column",
          alignItems: "center",
          textAlign: "center",
          zIndex: 15,
          transform: `translateY(${(1 - titleEnter) * -36}px) scale(${0.94 + 0.06 * titleEnter})`,
          opacity: Math.min(1, titleEnter * 1.4),
        }}
      >
        <div
          style={{
            padding: "8px 28px",
            borderRadius: 999,
            background: "rgba(255, 255, 255, 0.16)",
            border: "1.5px solid rgba(255, 255, 255, 0.55)",
            color: "#fde68a",
            fontSize: 22,
            fontWeight: 800,
            letterSpacing: 3,
            backdropFilter: "blur(8px)",
            marginBottom: 16,
          }}
        >
          {pickText(LABELS.castIntro, props.locale)}
        </div>
        <div
          style={{
            fontFamily: SERIF,
            fontSize: 76,
            fontWeight: 900,
            color: "#ffffff",
            letterSpacing: 1.5,
            lineHeight: 1.12,
            textShadow: "0 8px 28px rgba(15, 23, 42, 0.78), 0 2px 0 rgba(236, 72, 153, 0.65)",
          }}
        >
          {pickText(props.brandTitle, props.locale)}
        </div>
        <div
          style={{
            marginTop: 12,
            fontSize: 30,
            fontWeight: 600,
            color: "#e0f2fe",
            textShadow: "0 4px 14px rgba(15, 23, 42, 0.8)",
          }}
        >
          {pickText(props.openingTagline, props.locale)}
        </div>
      </div>

      <VnDialogueBox cue={activeCue} locale={props.locale} characters={props.characters} />
    </AbsoluteFill>
  );
};

/** Acts 2, 3, 4: Individual Visual Novel Character Profile Showcase with Silhouette Reveal. */
const CharacterShowcaseAct: React.FC<{
  char: PvCharacterSpec;
  locale: PvLocale;
  characters: [PvCharacterSpec, PvCharacterSpec, PvCharacterSpec];
  cues: PvCue[];
}> = ({ char, locale, characters, cues }) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const localSec = frame / fps;
  const absSec = char.actStart + localSec;
  const actDuration = Math.max(1, char.actEnd - char.actStart);
  const totalFrames = Math.round(actDuration * fps);

  const activeCue = activeCueAt(cues, absSec);
  const currentSprite = activePoseAt(char.poses, absSec);
  const isSpeaking = activeCue?.role === char.roleId;

  // Silhouette -> Bright Flash -> Full Color Reveal in first 1.15s
  const brightness = interpolate(localSec, [0, 0.55, 0.78, 1.15], [0.05, 0.08, 1.65, 1.0], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });
  const charEnter = spring({ frame, fps, config: { damping: 15, stiffness: 120 } });
  const cardEnter = spring({ frame: frame - Math.round(0.42 * fps), fps, config: { damping: 16, stiffness: 125 } });
  const exitOpacity = interpolate(frame, [totalFrames - 9, totalFrames], [1, 0], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });

  // Crossfade between character's 1st and 2nd background halfway through the act
  const bg0 = char.backgrounds[0];
  const bg1 = char.backgrounds[1] ?? bg0;
  const bgCross = interpolate(localSec, [actDuration * 0.48, actDuration * 0.58], [0, 1], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });

  // Highlight quote box on character's 3rd cue (last 38% of act)
  const quoteGlow = interpolate(localSec, [actDuration * 0.62, actDuration * 0.70], [0, 1], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });

  // Diagonal shutter wipe at act opening
  const shutterX = interpolate(localSec, [0, 0.65], [0, 2400], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
    easing: EASE_OUT,
  });

  const breatheY = Math.sin(localSec * 2.5) * 3.5;
  const talkBounceY = isSpeaking ? -Math.abs(Math.sin(localSec * 10.5)) * 5.5 : 0;

  const infoRows = [
    { icon: "✦", label: pickText(LABELS.role, locale), value: pickText(char.roleLabel, locale), delay: 0.55 },
    { icon: "📘", label: pickText(LABELS.specialty, locale), value: pickText(char.specialtyLabel, locale), delay: 0.72 },
    {
      icon: "🌸",
      label: pickText(LABELS.traits, locale),
      value: pickText(char.personalityHobbyLabel, locale),
      delay: 0.89,
    },
  ];

  return (
    <AbsoluteFill style={{ opacity: exitOpacity, overflow: "hidden", fontFamily: FONT }}>
      {/* Multi-setting background with subtle CameraDrift */}
      <CameraDrift length={actDuration} zoom={1.045} panX={-14}>
        <Img src={staticFile(bg0)} style={{ width: "100%", height: "100%", objectFit: "cover" }} />
        {bg1 !== bg0 ? (
          <Img
            src={staticFile(bg1)}
            style={{
              position: "absolute",
              inset: 0,
              width: "100%",
              height: "100%",
              objectFit: "cover",
              opacity: bgCross,
            }}
          />
        ) : null}
      </CameraDrift>

      {/* Soft VN split color overlay keeping background clear on left and readable under Profile Card on right */}
      <AbsoluteFill
        style={{
          background: `linear-gradient(105deg, rgba(15, 23, 42, 0.18) 0%, rgba(15, 23, 42, 0.34) 42%, rgba(15, 23, 42, 0.66) 100%)`,
        }}
      />

      {/* Giant kinetic watermark Romaji scrolling subtly behind character */}
      <div
        style={{
          position: "absolute",
          left: -30 - localSec * 8,
          top: 68,
          fontSize: 210,
          fontWeight: 900,
          letterSpacing: 12,
          color: "rgba(255, 255, 255, 0.11)",
          whiteSpace: "nowrap",
          userSelect: "none",
          pointerEvents: "none",
        }}
      >
        {char.romaji}
      </div>

      {/* Diagonal accent slash behind character */}
      <div
        style={{
          position: "absolute",
          left: 110,
          top: -80,
          width: 430,
          height: 1260,
          background: `linear-gradient(180deg, ${char.accentColor}55 0%, ${char.accentDark}88 100%)`,
          transform: "skewX(-13deg)",
          borderLeft: "5px solid rgba(255,255,255,0.6)",
          borderRight: "5px solid rgba(255,255,255,0.35)",
          boxShadow: SHADOW,
        }}
      />

      {/* Left: Full-body Character Sprite with Silhouette Reveal & Expression Switching */}
      <div
        style={{
          position: "absolute",
          left: 48,
          bottom: -24,
          width: 640,
          height: 980,
          display: "flex",
          alignItems: "flex-end",
          justifyContent: "center",
          transform: `translateX(${(1 - charEnter) * -140}px) translateY(${breatheY + talkBounceY}px) scale(${1.06 - 0.06 * charEnter})`,
          zIndex: 12,
        }}
      >
        <Img
          src={staticFile(currentSprite)}
          style={{
            maxHeight: 960,
            maxWidth: 630,
            width: "auto",
            height: "auto",
            filter: `brightness(${brightness}) drop-shadow(0 18px 34px rgba(15, 23, 42, 0.48)) drop-shadow(0 0 ${Math.round((1 - Math.min(1, localSec)) * 28)}px ${char.accentColor})`,
          }}
        />
      </div>

      {/* Right: Angled Visual Novel Character Profile Card */}
      <div
        style={{
          position: "absolute",
          left: 696,
          top: 44,
          width: 1148,
          zIndex: 15,
          transform: `translateX(${(1 - cardEnter) * 120}px)`,
          opacity: Math.min(1, cardEnter * 1.35),
        }}
      >
        <div
          style={{
            background: "rgba(255, 255, 255, 0.95)",
            borderRadius: 28,
            overflow: "hidden",
            boxShadow: "0 24px 54px rgba(15, 23, 42, 0.36)",
            border: `3px solid ${char.accentColor}`,
          }}
        >
          {/* Profile Header Banner */}
          <div
            style={{
              background: `linear-gradient(135deg, ${char.accentDark} 0%, ${char.accentColor} 100%)`,
              padding: "20px 36px 18px 36px",
              display: "flex",
              alignItems: "center",
              justifyContent: "space-between",
              color: "#ffffff",
            }}
          >
            <div style={{ display: "flex", alignItems: "baseline", gap: 22, flexWrap: "wrap" }}>
              <span
                style={{
                  background: "rgba(255,255,255,0.22)",
                  border: "1.5px solid rgba(255,255,255,0.65)",
                  borderRadius: 12,
                  padding: "4px 16px",
                  fontSize: 22,
                  fontWeight: 800,
                  letterSpacing: 2,
                }}
              >
                CHAR {char.numberLabel}
              </span>
              <Jp text={char.kanjiName} style={{ fontSize: 60, fontWeight: 900, lineHeight: 1.25 }} />
              <span style={{ fontSize: 28, fontWeight: 700, opacity: 0.94 }}>
                (<Jp text={char.honorificJp} />)
              </span>
            </div>
            <div
              style={{
                background: "rgba(15, 23, 42, 0.34)",
                padding: "8px 22px",
                borderRadius: 999,
                fontSize: 22,
                fontWeight: 800,
                letterSpacing: 2,
              }}
            >
              {char.romaji}
            </div>
          </div>

          {/* Profile Info Rows */}
          <div style={{ padding: "22px 34px 24px 34px", display: "flex", flexDirection: "column", gap: 14 }}>
            {infoRows.map((row, idx) => {
              const rPop = spring({
                frame: frame - Math.round(row.delay * fps),
                fps,
                config: { damping: 17, stiffness: 140 },
              });
              return (
                <div
                  key={idx}
                  style={{
                    display: "flex",
                    alignItems: "center",
                    gap: 18,
                    padding: "13px 22px",
                    borderRadius: 18,
                    background: char.accentSoft,
                    borderLeft: `6px solid ${char.accentColor}`,
                    transform: `translateX(${(1 - rPop) * 44}px)`,
                    opacity: Math.min(1, rPop * 1.4),
                  }}
                >
                  <span style={{ fontSize: 28, flexShrink: 0 }}>{row.icon}</span>
                  <div style={{ display: "flex", flexDirection: "column", gap: 2 }}>
                    <span
                      style={{
                        fontSize: 16,
                        fontWeight: 800,
                        letterSpacing: 1.5,
                        color: char.accentDark,
                      }}
                    >
                      {row.label}
                    </span>
                    <span
                      style={
                        {
                          fontSize: 26,
                          fontWeight: 700,
                          color: "#0f172a",
                          lineHeight: 1.28,
                          textWrap: "balance",
                        } as CSSProperties
                      }
                    >
                      {row.value}
                    </span>
                  </div>
                </div>
              );
            })}

            {/* Signature Quote Box */}
            {(() => {
              const qPop = spring({
                frame: frame - Math.round(1.06 * fps),
                fps,
                config: { damping: 17, stiffness: 135 },
              });
              return (
                <div
                  style={{
                    marginTop: 4,
                    padding: "16px 24px",
                    borderRadius: 20,
                    background:
                      quoteGlow > 0.1
                        ? `linear-gradient(135deg, #fffbeb 0%, ${char.accentSoft} 100%)`
                        : "#f8fafc",
                    border: `2.5px solid ${quoteGlow > 0.1 ? "#f59e0b" : char.accentColor}`,
                    boxShadow:
                      quoteGlow > 0.1 ? `0 8px 26px rgba(245, 158, 11, ${0.28 * quoteGlow})` : "none",
                    transform: `translateY(${(1 - qPop) * 24}px) scale(${1 + 0.012 * quoteGlow})`,
                    opacity: Math.min(1, qPop * 1.4),
                    display: "flex",
                    flexDirection: "column",
                    gap: 6,
                  }}
                >
                  <span
                    style={{
                      fontSize: 16,
                      fontWeight: 800,
                      letterSpacing: 1.5,
                      color: quoteGlow > 0.1 ? "#b45309" : char.accentDark,
                    }}
                  >
                    💬 {pickText(LABELS.quote, locale)}
                  </span>
                  <Jp
                    text={char.quoteJp}
                    style={{ fontSize: 30, fontWeight: 800, color: "#0f172a", lineHeight: 1.45 }}
                  />
                  <span style={{ fontSize: 23, fontWeight: 600, color: "#334155" }}>
                    {pickText(char.quoteTranslation, locale)}
                  </span>
                </div>
              );
            })()}
          </div>
        </div>
      </div>

      {/* Opening Diagonal Shutter Wipe */}
      {localSec < 0.7 ? (
        <div
          style={{
            position: "absolute",
            top: -100,
            left: -500 + shutterX,
            width: 900,
            height: 1300,
            background: `linear-gradient(90deg, ${char.accentColor}, #ffffff, transparent)`,
            transform: "skewX(-16deg)",
            opacity: 0.75,
            zIndex: 40,
            pointerEvents: "none",
          }}
        />
      ) : null}

      <VnDialogueBox cue={activeCue} locale={locale} characters={characters} />
    </AbsoluteFill>
  );
};

/** Act 5: Triple Split-Screen OP Cut-In -> Sunny Cafe Reunion Key Visual CG & Subscribe CTA. */
const ReunionAct: React.FC<{
  props: CharacterPvProps;
}> = ({ props }) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const localSec = frame / fps;
  const absSec = props.reunion.start + localSec;
  const actDuration = Math.max(1, props.reunion.end - props.reunion.start);
  const splitDur = props.reunion.splitEnd - props.reunion.start;
  const activeCue = activeCueAt(props.cues, absSec);

  const inSplit = absSec < props.reunion.splitEnd;
  const ctaActive = absSec >= props.reunion.ctaStart;
  const ctaPop = spring({
    frame: frame - Math.round((props.reunion.ctaStart - props.reunion.start) * fps),
    fps,
    config: { damping: 14, stiffness: 130 },
  });
  const fadeOut = interpolate(localSec, [actDuration - 0.45, actDuration], [1, 0], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });

  // Columns: Left = Fumi, Center = Izumi, Right = Hana
  const cols = [
    { char: props.characters[1], sprite: props.reunion.trioSprites[0] },
    { char: props.characters[0], sprite: props.reunion.trioSprites[1] },
    { char: props.characters[2], sprite: props.reunion.trioSprites[2] },
  ];

  return (
    <AbsoluteFill style={{ opacity: fadeOut, overflow: "hidden", fontFamily: FONT }}>
      {inSplit ? (
        /* Part 5A: Dynamic 3-Column Anime OP Split-Screen */
        <AbsoluteFill style={{ background: "#0f172a" }}>
          <div style={{ display: "flex", width: "100%", height: "100%", gap: 10, padding: "0 12px" }}>
            {cols.map((col, idx) => {
              const s = spring({
                frame: frame - idx * 5,
                fps,
                config: { damping: 15, stiffness: 130 },
              });
              return (
                <div
                  key={col.char.id}
                  style={{
                    flex: 1,
                    position: "relative",
                    overflow: "hidden",
                    borderRadius: 24,
                    margin: "18px 0 230px 0",
                    border: `4px solid ${col.char.accentColor}`,
                    boxShadow: SHADOW,
                    transform: `translateY(${(1 - s) * (idx === 1 ? -140 : 140)}px)`,
                    opacity: Math.min(1, s * 1.4),
                  }}
                >
                  <Img
                    src={staticFile(col.char.backgrounds[0])}
                    style={{ width: "100%", height: "100%", objectFit: "cover", filter: "brightness(0.88)" }}
                  />
                  <AbsoluteFill
                    style={{
                      background: `linear-gradient(180deg, transparent 30%, ${col.char.accentDark}cc 100%)`,
                    }}
                  />
                  <div
                    style={{
                      position: "absolute",
                      inset: 0,
                      display: "flex",
                      justifyContent: "center",
                      alignItems: "flex-end",
                      bottom: -24,
                    }}
                  >
                    <Img
                      src={staticFile(col.sprite)}
                      style={{
                        maxHeight: "94%",
                        width: "auto",
                        filter: "drop-shadow(0 12px 24px rgba(0,0,0,0.45))",
                      }}
                    />
                  </div>
                  <div
                    style={{
                      position: "absolute",
                      top: 18,
                      left: 18,
                      padding: "6px 18px",
                      borderRadius: 999,
                      background: col.char.accentDark,
                      color: "#fff",
                      fontSize: 22,
                      fontWeight: 800,
                      border: "2px solid rgba(255,255,255,0.7)",
                    }}
                  >
                    <Jp text={col.char.honorificJp} />
                  </div>
                </div>
              );
            })}
          </div>
          {/* Split-Screen Top Ribbon */}
          <div
            style={{
              position: "absolute",
              top: 32,
              left: "50%",
              transform: "translateX(-50%)",
              padding: "10px 36px",
              borderRadius: 999,
              background: "rgba(15, 23, 42, 0.88)",
              border: "2.5px solid #fde68a",
              color: "#fef08a",
              fontSize: 26,
              fontWeight: 800,
              letterSpacing: 1.5,
              boxShadow: SHADOW,
              zIndex: 20,
            }}
          >
            {pickText(props.reunion.splitBanner, props.locale)}
          </div>
        </AbsoluteFill>
      ) : (
        /* Part 5B & 5C: Cafe Reunion Key Visual CG (or Trio Cafe Fallback) + Subscribe End-Card */
        <AbsoluteFill>
          <CameraDrift length={Math.max(4, actDuration - splitDur)} zoom={1.05} panX={10}>
            {props.reunion.cgImage ? (
              <Img
                src={staticFile(props.reunion.cgImage)}
                style={{ width: "100%", height: "100%", objectFit: "cover" }}
              />
            ) : (
              <AbsoluteFill>
                <Img
                  src={staticFile(props.reunion.fallbackBg)}
                  style={{ width: "100%", height: "100%", objectFit: "cover" }}
                />
                <AbsoluteFill
                  style={{
                    background:
                      "radial-gradient(circle at 50% 45%, rgba(254, 243, 199, 0.18) 0%, rgba(15, 23, 42, 0.35) 100%)",
                  }}
                />
                {/* Trio sprites gathered warmly in cafe when full-bleed CG is not yet supplied */}
                {[210, 680, 1150].map((lx, idx) => (
                  <div
                    key={cols[idx].char.id}
                    style={{
                      position: "absolute",
                      left: lx,
                      bottom: idx === 1 ? -18 : -36,
                      width: 560,
                      height: idx === 1 ? 860 : 800,
                      display: "flex",
                      justifyContent: "center",
                      alignItems: "flex-end",
                      zIndex: idx === 1 ? 8 : 6,
                    }}
                  >
                    <Img
                      src={staticFile(cols[idx].sprite)}
                      style={{
                        maxHeight: "100%",
                        width: "auto",
                        filter: "drop-shadow(0 16px 28px rgba(15, 23, 42, 0.42))",
                      }}
                    />
                  </div>
                ))}
              </AbsoluteFill>
            )}
          </CameraDrift>

          <SakuraParticles color="rgba(254, 240, 138, 0.65)" count={12} />

          {/* End-Card Subscribe Call-To-Action Overlay (last ~4.5s after final cue) */}
          {ctaActive ? (
            <div
              style={{
                position: "absolute",
                left: 180,
                right: 180,
                bottom: 44,
                zIndex: 35,
                transform: `translateY(${(1 - ctaPop) * 48}px) scale(${0.92 + 0.08 * ctaPop})`,
                opacity: Math.min(1, ctaPop * 1.4),
              }}
            >
              <div
                style={{
                  background: "linear-gradient(135deg, rgba(15, 23, 42, 0.93) 0%, rgba(30, 58, 138, 0.92) 100%)",
                  borderRadius: 30,
                  padding: "28px 48px",
                  border: "3px solid #fde68a",
                  boxShadow: "0 24px 60px rgba(2, 6, 23, 0.6)",
                  display: "flex",
                  alignItems: "center",
                  justifyContent: "space-between",
                  gap: 32,
                }}
              >
                <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
                  <span
                    style={{
                      fontSize: 20,
                      fontWeight: 800,
                      color: "#fde68a",
                      letterSpacing: 2,
                    }}
                  >
                    {pickText(props.reunion.ctaBadge, props.locale)}
                  </span>
                  <span
                    style={{
                      fontFamily: SERIF,
                      fontSize: 48,
                      fontWeight: 900,
                      color: "#ffffff",
                      lineHeight: 1.15,
                    }}
                  >
                    {pickText(props.reunion.ctaTitle, props.locale)}
                  </span>
                  <span style={{ fontSize: 25, fontWeight: 600, color: "#bfdbfe" }}>
                    {pickText(props.reunion.ctaSub, props.locale)}
                  </span>
                </div>

                <div
                  style={{
                    padding: "20px 42px",
                    borderRadius: 999,
                    background: "linear-gradient(135deg, #e11d48 0%, #f43f5e 100%)",
                    color: "#ffffff",
                    fontSize: 30,
                    fontWeight: 900,
                    letterSpacing: 1,
                    boxShadow: "0 12px 28px rgba(225, 29, 72, 0.55)",
                    border: "3px solid #ffe4e6",
                    transform: `scale(${1 + 0.035 * Math.sin(localSec * 6)})`,
                    whiteSpace: "nowrap",
                    flexShrink: 0,
                  }}
                >
                  🔔 {pickText(props.reunion.subscribeButton, props.locale)}
                </div>
              </div>
            </div>
          ) : null}
        </AbsoluteFill>
      )}

      {!ctaActive ? (
        <VnDialogueBox cue={activeCue} locale={props.locale} characters={props.characters} />
      ) : null}
    </AbsoluteFill>
  );
};

export const CharacterPV: React.FC<CharacterPvProps> = (props) => {
  const { fps } = useVideoConfig();
  const frame = useCurrentFrame();
  const sec = frame / fps;
  const activeCue = activeCueAt(props.cues, sec);

  const openFrames = Math.max(1, Math.round(props.openingEnd * fps));

  return (
    <AbsoluteFill style={{ backgroundColor: "#0f172a" }}>
      {props.voiceFile ? <Audio src={staticFile(props.voiceFile)} /> : null}

      {/* Act 1: Opening Worldview */}
      <Sequence from={0} durationInFrames={openFrames}>
        <OpeningAct props={props} activeCue={activeCue} />
      </Sequence>

      {/* Acts 2–4: Izumi, Fumi, Hana Individual Showcases */}
      {props.characters.map((ch) => {
        const from = Math.round(ch.actStart * fps);
        const dur = Math.max(1, Math.round((ch.actEnd - ch.actStart) * fps));
        return (
          <Sequence key={ch.id} from={from} durationInFrames={dur}>
            <CharacterShowcaseAct
              char={ch}
              locale={props.locale}
              characters={props.characters}
              cues={props.cues}
            />
          </Sequence>
        );
      })}

      {/* Act 5: Trio Split-Screen & Cafe Reunion + Subscribe CTA */}
      <Sequence
        from={Math.round(props.reunion.start * fps)}
        durationInFrames={Math.max(1, Math.round((props.reunion.end - props.reunion.start) * fps))}
      >
        <ReunionAct props={props} />
      </Sequence>
    </AbsoluteFill>
  );
};
