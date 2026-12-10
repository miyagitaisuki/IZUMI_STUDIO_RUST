import type { ReactNode } from "react";
import { AbsoluteFill, Img, interpolate, spring, staticFile, useCurrentFrame, useVideoConfig } from "remotion";
import { IzumiLayered, buildVnVisemes, parseIzumiSpec } from "../../IzumiLayered";
import { mouthAt } from "../../visemes";
import { Accent } from "../Accent";
import { fitText, fitTextOnNLines } from "../layout-utils";
import { SHORTS } from "../shorts";
import { C, FIRST, FONT, Jp, Pop, SAFE, SHADOW, SHORTS_SAFE, STAGGER, SceneFrame, TONES, useReveal, DIALOGUE_RT } from "../theme";
import { practiceTiming, questionEndOf } from "../practice";
import type { DocumentSpec, EmailFieldKey, EmailScene, EmailWindowSpec, ExamplesScene, PracticeScene, ChartScene, CompareScene, DialogueScene, GrammarScene, ImageScene, KeywordScene, TitleScene, Tone, VnScene } from "../types";
import { at, hasFuriLayout, scaleOf, type P } from "./shared";

export const Title: React.FC<P<TitleScene>> = ({ scene, duration }) => {
  const badge = useReveal(0.2);
  const { width, height } = useVideoConfig();
  const background = "background" in scene && typeof scene.background === "string" ? scene.background : "";
  // Nền video (shot Blender) đặt nhân vật lệch phải giữa khung: bảng dạt trái để không che mặt.
  const docked = width > height && /\.(mp4|webm|mov)$/i.test(background);
  const textWidth = docked ? (scene.badge ? 700 : 900) : scene.badge ? 900 : 1140;
  const titleFit = {
    text: scene.title,
    withinWidth: textWidth,
    fontFamily: FONT,
    fontWeight: 800,
    maxFontSize: 96,
    minFontSize: 52,
  };
  return (
    <SceneFrame duration={duration}>
      <div
        data-audit-role="board"
        data-audit-id="title-card-board"
        style={{
          display: "flex",
          alignItems: "center",
          gap: 44,
          background: "rgba(255, 255, 255, 0.95)",
          borderRadius: 42,
          border: `5px solid ${C.pink}`,
          boxShadow: SHADOW,
          padding: docked ? "48px 56px" : "56px 76px",
          minWidth: docked ? undefined : 1080,
          maxWidth: docked ? 1040 : undefined,
          alignSelf: docked ? "flex-start" : undefined,
          justifyContent: "center",
        }}
      >
        {scene.badge ? (
          <div
            style={{
              width: 170,
              height: 170,
              borderRadius: "50%",
              background: `linear-gradient(135deg, ${C.rose}, ${C.pink})`,
              color: "#fff",
              fontSize: 72,
              fontWeight: 800,
              display: "flex",
              alignItems: "center",
              justifyContent: "center",
              boxShadow: SHADOW,
              transform: `scale(${0.6 + 0.4 * badge}) rotate(${(1 - badge) * -25}deg)`,
              flexShrink: 0,
            }}
          >
            {scene.badge}
          </div>
        ) : null}
        <div style={{ display: "flex", flexDirection: "column", gap: 18, minWidth: 0 }}>
          <Pop at={0.15} from="left">
            <Jp
              text={scene.title}
              auditRole="text"
              auditId="title-card-title"
              style={{
                fontSize: (docked ? fitTextOnNLines({ ...titleFit, maxLines: 2 }) : fitText(titleFit)).fontSize,
                fontWeight: 800,
                color: C.navy,
                lineHeight: 1.25,
                whiteSpace: docked ? "normal" : "nowrap",
                textWrap: docked ? "balance" : undefined,
              }}
            />
          </Pop>
          {scene.subtitle ? (
            <Pop at={0.4} from="left">
              <Jp
                text={scene.subtitle}
                auditRole="text"
                auditId="title-card-subtitle"
                style={{
                  fontSize: fitText({
                    text: scene.subtitle,
                    withinWidth: textWidth,
                    fontFamily: FONT,
                    fontWeight: 600,
                    maxFontSize: 44,
                    minFontSize: 28,
                  }).fontSize,
                  fontWeight: 600,
                  color: C.muted,
                  lineHeight: 1.4,
                  textWrap: "balance",
                }}
              />
            </Pop>
          ) : null}
        </div>
      </div>
    </SceneFrame>
  );
};

export const Grammar: React.FC<P<GrammarScene>> = ({ scene, duration }) => {
  const { width, height } = useVideoConfig();
  const isShort = width < height;
  const fs = scaleOf(scene);
  const furiLh = hasFuriLayout(scene) ? 1.62 : 1.38;
  const join = scene.join ?? "+";
  const n = scene.parts.length;
  const tones = ["pink", "sky", "mint", "sun", "navy"] as const;
  return (
    <SceneFrame duration={duration} title={scene.title}>
      <div style={{ display: "flex", flexDirection: "column", gap: isShort ? 20 : 26, alignItems: "center", width: "100%" }}>
        <div style={{ display: "flex", alignItems: "center", gap: isShort ? 14 : 26, flexWrap: "wrap", justifyContent: "center" }}>
          {scene.parts.map((p, i) => {
            const tone = TONES[p.tone ?? tones[i % tones.length]];
            return (
              <div key={i} style={{ display: "flex", alignItems: "center", gap: isShort ? 12 : 26 }}>
                <Pop at={at(i * 2)} from="scale">
                  <div style={{ display: "flex", flexDirection: "column", alignItems: "center", gap: isShort ? 8 : 12 }}>
                    <div
                      data-audit-role="text"
                      data-audit-id={`grammar-part-${i}`}
                      style={{
                        background: tone.bg,
                        color: tone.fg,
                        borderRadius: isShort ? 24 : 30,
                        padding: isShort ? "14px 26px" : "24px 44px",
                        boxShadow: SHADOW,
                        border: `4px solid ${tone.line}`,
                      }}
                    >
                      <Jp
                        text={p.text}
                        style={{
                          fontSize: fitText({
                            text: p.text,
                            withinWidth: isShort ? SHORTS_SAFE.width - 96 : 620,
                            fontFamily: FONT,
                            fontWeight: 800,
                            maxFontSize: Math.round((isShort ? 48 : 74) * fs),
                            minFontSize: isShort ? 26 : 38,
                          }).fontSize,
                          fontWeight: 800,
                          lineHeight: furiLh,
                        }}
                      />
                    </div>
                    {p.label ? <Jp text={p.label} auditRole="text" auditId={`grammar-label-${i}`} style={{ fontSize: Math.round((isShort ? 24 : 30) * fs), fontWeight: 600, color: C.muted }} /> : null}
                  </div>
                </Pop>
                {i < n - 1 ? (
                  <Pop at={at(i * 2 + 1)} from="scale">
                    <span style={{ fontSize: Math.round((isShort ? 42 : 64) * fs), fontWeight: 800, color: C.navySoft }}>{join}</span>
                  </Pop>
                ) : null}
              </div>
            );
          })}
        </div>
        {scene.result ? (
          <Pop at={at(n * 2)} from="up">
            <div style={{ display: "flex", flexDirection: isShort ? "column" : "row", alignItems: "center", gap: isShort ? 12 : 26, maxWidth: "100%" }}>
              <span style={{ fontSize: Math.round((isShort ? 44 : 64) * fs), fontWeight: 800, color: C.navySoft, flexShrink: 0 }}>＝</span>
              <div data-audit-role="text" data-audit-id="grammar-result" style={{ background: "#fff", borderRadius: isShort ? 24 : 30, padding: isShort ? "14px 30px" : "22px 44px", boxShadow: SHADOW, border: `4px solid ${C.rose}`, flexShrink: 0 }}>
                <Jp
                  text={scene.result.text}
                  style={{
                    fontSize: fitText({
                      text: scene.result.text,
                      withinWidth: isShort ? SHORTS_SAFE.width - 120 : (scene.result.label ? 760 : 1080),
                      fontFamily: FONT,
                      fontWeight: 800,
                      maxFontSize: Math.round((isShort ? 52 : 80) * fs),
                      minFontSize: isShort ? 28 : 42,
                    }).fontSize,
                    fontWeight: 800,
                    color: C.navy,
                    lineHeight: furiLh,
                    whiteSpace: "nowrap",
                  }}
                />
              </div>
              {scene.result.label ? (
                <Jp
                  text={scene.result.label}
                  auditRole="text"
                  auditId="grammar-result-label"
                  style={{
                    fontSize: fitText({
                      text: scene.result.label,
                      withinWidth: isShort ? SHORTS_SAFE.width - 116 : 380,
                      fontFamily: FONT,
                      fontWeight: 600,
                      maxFontSize: Math.round((isShort ? 26 : 32) * fs),
                      minFontSize: isShort ? 20 : 22,
                    }).fontSize,
                    color: C.ink,
                    fontWeight: 600,
                    background: "rgba(255, 255, 255, 0.86)",
                    padding: "8px 18px",
                    borderRadius: 14,
                    maxWidth: isShort ? SHORTS_SAFE.width - 80 : 420,
                    textWrap: "balance",
                  }}
                />
              ) : null}
            </div>
          </Pop>
        ) : null}
        {scene.note ? (
          <Pop at={at(n * 2 + 1)}>
            <div style={{ background: "rgba(255, 255, 255, 0.88)", padding: isShort ? "8px 20px" : "10px 28px", borderRadius: 18, boxShadow: "0 4px 14px rgba(15, 23, 42, 0.08)" }}>
              <Jp text={scene.note} auditRole="text" auditId="grammar-note" style={{ fontSize: Math.round((isShort ? 30 : 38) * fs), color: C.navySoft, fontWeight: 600, textAlign: "center", display: "block" }} />
            </div>
          </Pop>
        ) : null}
      </div>
    </SceneFrame>
  );
};

const Column: React.FC<{ side: CompareScene["left"]; index: number; from: "left" | "right"; compact?: boolean; fontScale?: number; hasFuri?: boolean }> = ({
  side,
  index,
  from,
  compact = false,
  fontScale = 1,
  hasFuri = false,
}) => {
  const tone = TONES[side.tone ?? (from === "left" ? "pink" : "sky")];
  const lh = hasFuri ? 1.62 : 1.38;
  return (
    <Pop at={at(index * 3)} from={from} style={{ flex: 1, minWidth: 0, alignSelf: "stretch" }}>
      <div
        data-audit-role="board"
        data-audit-id={`compare-${from}`}
        style={{ height: "100%", background: "#fff", borderRadius: compact ? 26 : 36, boxShadow: SHADOW, overflow: "hidden", border: `4px solid ${tone.line}` }}
      >
        <div style={{ background: tone.bg, padding: compact ? "14px 24px" : "22px 36px" }}>
          <Jp
            text={side.title}
            auditRole="text"
            auditId={`compare-${from}-title`}
            style={{
              fontSize: fitText({
                text: side.title,
                withinWidth: compact ? SHORTS_SAFE.width - 100 : 520,
                fontFamily: FONT,
                fontWeight: 800,
                maxFontSize: Math.round((compact ? 40 : 62) * fontScale),
                minFontSize: compact ? 24 : 30,
              }).fontSize,
              fontWeight: 800,
              color: tone.fg,
              lineHeight: lh,
              whiteSpace: "nowrap",
            }}
          />
        </div>
        <div style={{ padding: compact ? "16px 24px" : "26px 36px", display: "flex", flexDirection: "column", gap: compact ? 12 : 18 }}>
          {side.style ? side.items.map((it, i) => (
            <Pop key={i} at={at(index * 3 + 1 + i)} from="up">
              {side.style === "sequence" && i > 0 ? (
                <div style={{ textAlign: "center", fontSize: compact ? 34 : 56, fontWeight: 800, color: tone.line, lineHeight: 1, marginBottom: 8 }}>↓</div>
              ) : null}
              <div
                data-audit-role="text"
                data-audit-id={`compare-${from}-item-${i}`}
                style={{
                  display: "flex", alignItems: "center", gap: 16, padding: compact ? "10px 16px" : "14px 24px",
                  border: `4px solid ${tone.line}`, borderRadius: 20, background: "#fff", boxSizing: "border-box",
                  width: side.style === "scatter" ? "82%" : "100%",
                  marginLeft: side.style === "scatter" && i % 2 ? "16%" : 0,
                  marginBottom: side.style === "scatter" ? 24 : 0,
                  transform: side.style === "scatter" ? `rotate(${i % 2 ? 4 : -4}deg)` : undefined,
                }}
              >
                {side.style === "sequence" ? (
                  <span style={{ flex: "none", width: 58, height: 58, borderRadius: "50%", background: tone.line, color: "#fff", fontSize: 34, fontWeight: 800, display: "flex", alignItems: "center", justifyContent: "center" }}>{i + 1}</span>
                ) : null}
                <Jp text={it} style={{ fontSize: Math.round((compact ? 32 : 44) * fontScale), fontWeight: 700, color: C.ink, lineHeight: lh }} />
              </div>
            </Pop>
          )) : side.items.map((it, i) => (
            <Pop key={i} at={at(index * 3 + 1 + i)} from="up">
              <div data-audit-role="text" data-audit-id={`compare-${from}-item-${i}`} style={{ display: "flex", gap: compact ? 12 : 16, alignItems: "baseline" }}>
                {/^[✅❌⭕]/u.test(it) ? (
                  <span style={{ fontSize: Math.round((compact ? 34 : 48) * fontScale) }}>{[...it][0]}</span>
                ) : (
                  <span style={{ color: tone.line, fontSize: Math.round((compact ? 32 : 48) * fontScale), fontWeight: 800 }}>●</span>
                )}
                <Jp
                  text={/^[✅❌⭕]/u.test(it) ? [...it].slice(1).join("").trimStart() : it}
                  style={{
                    fontSize: fitTextOnNLines({
                      text: /^[✅❌⭕]/u.test(it) ? [...it].slice(1).join("").trimStart() : it,
                      withinWidth: compact ? SHORTS_SAFE.width - 130 : 540,
                      maxLines: 2,
                      fontFamily: FONT,
                      fontWeight: 700,
                      maxFontSize: Math.round((compact ? 36 : 48) * fontScale),
                      minFontSize: compact ? 22 : 34,
                    }).fontSize,
                    fontWeight: 700,
                    color: C.ink,
                    lineHeight: lh,
                    textWrap: "balance", // a wrapped item splits evenly instead of leaving one kana alone
                  }}
                />
              </div>
            </Pop>
          ))}
        </div>
      </div>
    </Pop>
  );
};

export const Compare: React.FC<P<CompareScene>> = ({ scene, duration }) => {
  const { width, height } = useVideoConfig();
  const isShort = width < height || scene.layout?.strategy === "vertical_stack" || scene.layout?.render_mode === "vertical_stack";
  const fs = scaleOf(scene);
  const furi = hasFuriLayout(scene);
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  // The wrong sentence stands alone first, is struck through, then the two columns come in.
  const clamp = { extrapolateLeft: "clamp", extrapolateRight: "clamp" } as const;
  const strike = scene.wrong ? interpolate(frame, [fps * 1.5, fps * 2.1], [0, 100], clamp) : 0;
  const columnsIn = scene.wrong ? interpolate(frame, [fps * 2.4, fps * 2.9], [0, 1], clamp) : 1;
  return (
    <SceneFrame duration={duration} title={scene.title}>
      {scene.wrong ? (
        <Pop at={0} from="up">
          <div data-audit-role="text" data-audit-id="compare-wrong" style={{ display: "flex", alignItems: "center", gap: 18, background: "#fff", border: `5px solid ${C.red}`, borderRadius: 24, padding: isShort ? "8px 18px" : "10px 32px", marginBottom: 18, boxShadow: SHADOW }}>
            <span style={{ color: C.red, fontSize: isShort ? 44 : 64, fontWeight: 900, lineHeight: 1 }}>×</span>
            <div style={{ position: "relative" }}>
              <Jp text={scene.wrong} style={{ fontSize: Math.round((isShort ? 32 : 50) * fs), fontWeight: 800, color: C.ink, lineHeight: 1.6 }} />
              <div style={{ position: "absolute", left: 0, top: "66%", height: 8, width: `${strike}%`, background: C.red, borderRadius: 4 }} />
            </div>
          </div>
        </Pop>
      ) : null}
      <div style={{ opacity: columnsIn, display: "flex", flexDirection: isShort ? "column" : "row", alignItems: "stretch", gap: isShort ? 14 : 26, alignSelf: "stretch", width: "100%" }}>
        <Column side={scene.left} index={0} from="left" compact={isShort} fontScale={fs} hasFuri={furi} />
        <Pop at={at(1)} from="scale" style={{ alignSelf: "center" }}>
          <div
            style={{
              width: isShort ? 64 : 96,
              height: isShort ? 64 : 96,
              borderRadius: "50%",
              background: C.navy,
              color: "#fff",
              fontSize: isShort ? 26 : 38,
              fontWeight: 800,
              display: "flex",
              alignItems: "center",
              justifyContent: "center",
              boxShadow: SHADOW,
            }}
          >
            VS
          </div>
        </Pop>
        <Column side={scene.right} index={1} from="right" compact={isShort} fontScale={fs} hasFuri={furi} />
      </div>
    </SceneFrame>
  );
};

const IMAGE_W = [0, 860, 580, 410];
const IMAGE_H = [0, 360, 320, 270];

/** Pictures on cards that drift in slowly (Ken Burns), each with its caption. */
export const Picture: React.FC<P<ImageScene>> = ({ scene, duration }) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const n = Math.min(3, Math.max(1, scene.images.length));
  const tone = TONES[scene.tone ?? "pink"];
  const w = IMAGE_W[n];
  const h = IMAGE_H[n];
  // Slow push in; capped so a long scene does not zoom on and on.
  const zoom = 1 + Math.min(0.08, (frame / fps) * 0.012);
  return (
    <SceneFrame duration={duration} title={scene.title}>
      <div style={{ display: "flex", flexDirection: "column", alignItems: "center", gap: 16 }}>
        <div style={{ display: "flex", gap: 24 }}>
          {scene.images.slice(0, 3).map((im, i) => (
            <Pop key={i} at={at(i)} from={i % 2 ? "right" : "left"}>
              <div
                data-audit-role="board"
                data-audit-id={`image-card-${i}`}
                style={{ width: w, background: "#fff", borderRadius: 30, border: `4px solid ${tone.line}`, boxShadow: SHADOW, overflow: "hidden", boxSizing: "border-box" }}
              >
                <div style={{ width: "100%", height: h, overflow: "hidden", background: tone.bg }}>
                  <Img src={im.src.startsWith("http") ? im.src : staticFile(im.src)} style={{ width: "100%", height: "100%", objectFit: "cover", transform: `scale(${zoom})` }} />
                </div>
                {im.caption ? (
                  <div data-audit-role="text" data-audit-id={`image-caption-${i}`} style={{ padding: "12px 20px 16px", textAlign: "center" }}>
                    <Jp text={im.caption} style={{ fontSize: 36, fontWeight: 700, color: C.navy }} />
                  </div>
                ) : null}
              </div>
            </Pop>
          ))}
        </div>
        {scene.note ? <Jp text={scene.note} auditRole="text" auditId="image-note" style={{ fontSize: 34, fontWeight: 600, color: C.navySoft }} /> : null}
      </div>
    </SceneFrame>
  );
};

const PALETTE = [C.pink, C.sky, C.mint, C.sun, "#e3d0ff"];

export const Chart: React.FC<P<ChartScene>> = ({ scene, duration }) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const grow = useReveal(FIRST);
  const max = Math.max(...scene.items.map((i) => i.value), 1);
  const total = scene.items.reduce((n, i) => n + i.value, 0) || 1;
  const unit = scene.unit ?? "";
  const pulse = 1 + 0.025 * Math.sin((frame / fps) * 4);

  if (scene.kind === "donut") {
    const R = 220;
    const r = 130;
    const circumference = 2 * Math.PI * ((R + r) / 2);
    let acc = 0;
    return (
      <SceneFrame duration={duration} title={scene.title}>
        <div style={{ display: "flex", alignItems: "center", gap: 70, justifyContent: "center" }}>
          <svg width={R * 2 + 20} height={R * 2 + 20} viewBox={`${-R - 10} ${-R - 10} ${R * 2 + 20} ${R * 2 + 20}`}>
            {scene.items.map((it, i) => {
              const frac = (it.value / total) * grow;
              const len = frac * circumference;
              const offset = -acc * circumference;
              acc += it.value / total;
              const hot = scene.highlight === i;
              return (
                <circle
                  key={i}
                  r={(R + r) / 2}
                  fill="none"
                  stroke={PALETTE[i % PALETTE.length]}
                  strokeWidth={(R - r) * (hot ? pulse : 1)}
                  strokeDasharray={`${Math.max(len - 3, 0)} ${circumference}`}
                  strokeDashoffset={offset}
                  transform="rotate(-90)"
                />
              );
            })}
            <text textAnchor="middle" y={16} fontSize={64} fontWeight={800} fill={C.navy} fontFamily="sans-serif">
              {Math.round(total)}
              {unit}
            </text>
          </svg>
          <div style={{ display: "flex", flexDirection: "column", gap: 20 }}>
            {scene.items.map((it, i) => (
              <Pop key={i} at={at(i)} from="right">
                <div style={{ display: "flex", alignItems: "center", gap: 18 }}>
                  <div style={{ width: 34, height: 34, borderRadius: 10, background: PALETTE[i % PALETTE.length] }} />
                  <Jp
                    text={`${it.label}　${it.value}${unit}`}
                    style={{ fontSize: 44, fontWeight: scene.highlight === i ? 800 : 500, color: C.ink }}
                  />
                </div>
              </Pop>
            ))}
          </div>
        </div>
      </SceneFrame>
    );
  }

  return (
    <SceneFrame duration={duration} title={scene.title}>
      <div style={{ display: "flex", flexDirection: "column", gap: 26, width: "100%", paddingRight: 120 }}>
        {scene.items.map((it, i) => {
          const t = useReveal(at(i));
          const w = interpolate(it.value / max, [0, 1], [0, 100]) * t;
          const hot = scene.highlight === i;
          return (
            <div key={i} style={{ display: "flex", alignItems: "center", gap: 24, opacity: Math.min(1, t * 1.5) }}>
              <Jp text={it.label} style={{ width: 260, fontSize: 42, fontWeight: hot ? 800 : 500, color: C.ink, textAlign: "right" }} />
              <div style={{ flex: 1, background: "#fff", borderRadius: 22, height: 62, boxShadow: SHADOW, overflow: "hidden" }}>
                <div
                  style={{
                    width: `${w}%`,
                    height: "100%",
                    borderRadius: 22,
                    background: hot ? `linear-gradient(90deg, ${C.rose}, ${C.pink})` : `linear-gradient(90deg, ${C.sky}, ${C.mint})`,
                  }}
                />
              </div>
              <span style={{ width: 150, fontSize: 44, fontWeight: 800, color: C.navy, fontFamily: FONT }}>
                {Math.round(it.value * t)}
                {unit}
              </span>
            </div>
          );
        })}
      </div>
    </SceneFrame>
  );
};

export const CHALK_FONT = FONT;

export const SpeakerAvatar: React.FC<{
  who?: string;
  right: boolean;
  size?: number;
  sticker?: boolean;
  emotion?: "neutral_smile" | "happy_cheer" | "surprised" | "thinking";
}> = ({ who, right, size = 84, sticker = false, emotion = "neutral_smile" }) => {
  const plain = (who ?? "").replace(/\{[^}]+\}/g, "");
  const charKey = plain.includes("ふみ") ? "fumi" : plain.includes("はな") ? "hana" : null;
  const img = charKey
    ? sticker
      ? `avatars/chibi-dialogue/${charKey}_chibi_${emotion}__${emotion}__1_1.png`
      : `avatars/chars/${charKey}.png`
    : null;
  if (img) {
    if (sticker) {
      return (
        <Img
          src={staticFile(img)}
          style={{
            width: size,
            height: size,
            objectFit: "contain",
            transform: `rotate(${right ? -6 : 6}deg)`,
            filter: "drop-shadow(0 6px 12px rgba(27, 45, 79, 0.22))",
            marginLeft: right ? -14 : 0,
            marginRight: right ? 0 : -14,
            zIndex: 2,
            flexShrink: 0,
          }}
        />
      );
    }
    return (
      <Img
        src={staticFile(img)}
        style={{
          width: size,
          height: size,
          borderRadius: "50%",
          objectFit: "cover",
          border: `3px solid ${right ? C.sky : C.pink}`,
          boxShadow: SHADOW,
          flexShrink: 0,
        }}
      />
    );
  }
  return (
    <div
      style={{
        minWidth: size,
        height: size,
        borderRadius: "50%",
        background: right ? C.sky : C.pink,
        color: C.ink,
        fontSize: Math.round(size * 0.35),
        fontWeight: 800,
        display: "flex",
        alignItems: "center",
        justifyContent: "center",
        padding: "0 10px",
        boxShadow: SHADOW,
        flexShrink: 0,
      }}
    >
      <Jp text={who ?? ""} />
    </div>
  );
};

export const AnalogyArt: React.FC<{ kind: "basket" | "switch" | "bus" }> = ({ kind }) => {
  if (kind === "basket") {
    return (
      <svg width={180} height={150} viewBox="0 0 180 150" style={{ flexShrink: 0 }}>
        <rect x={24} y={62} width={132} height={70} rx={16} fill={C.rose} stroke={C.navy} strokeWidth={5} />
        <path d="M52 62 L72 26 M128 62 L108 26" stroke={C.navy} strokeWidth={6} strokeLinecap="round" />
        <rect x={42} y={38} width={44} height={36} rx={6} fill="#fde047" stroke={C.navy} strokeWidth={4} />
        <path d="M64 38 V74 M42 56 H86" stroke={C.red} strokeWidth={4} />
        <rect x={96} y={32} width={44} height={42} rx={6} fill="#ffffff" stroke={C.navy} strokeWidth={4} />
        <line x1={104} y1={46} x2={132} y2={46} stroke={C.rose} strokeWidth={4} strokeLinecap="round" />
        <line x1={104} y1={58} x2={126} y2={58} stroke={C.rose} strokeWidth={4} strokeLinecap="round" />
        <line x1={42} y1={90} x2={138} y2={90} stroke={C.pink} strokeWidth={4} strokeLinecap="round" />
        <line x1={48} y1={110} x2={132} y2={110} stroke={C.pink} strokeWidth={4} strokeLinecap="round" />
      </svg>
    );
  }
  if (kind === "switch") {
    return (
      <svg width={180} height={150} viewBox="0 0 180 150" style={{ flexShrink: 0 }}>
        <circle cx={90} cy={75} r={54} fill={C.sky} stroke={C.navy} strokeWidth={5} />
        <circle cx={90} cy={75} r={40} fill="#fde047" stroke={C.navy} strokeWidth={4} />
        <polygon points="78,55 114,75 78,95" fill={C.red} stroke={C.navy} strokeWidth={3} strokeLinejoin="round" />
        <path d="M24 40 L38 48 M156 40 L142 48 M90 8 V20" stroke="#f59e0b" strokeWidth={5} strokeLinecap="round" />
      </svg>
    );
  }
  return (
    <svg width={180} height={150} viewBox="0 0 180 150" style={{ flexShrink: 0 }}>
      <rect x={16} y={40} width={114} height={74} rx={16} fill={C.rose} stroke={C.navy} strokeWidth={5} />
      <rect x={28} y={52} width={38} height={26} rx={6} fill={C.pinkSoft} stroke={C.navy} strokeWidth={3} />
      <rect x={74} y={52} width={44} height={26} rx={6} fill={C.pinkSoft} stroke={C.navy} strokeWidth={3} />
      <circle cx={44} cy={116} r={14} fill={C.ink} stroke="#fff" strokeWidth={3} />
      <circle cx={102} cy={116} r={14} fill={C.ink} stroke="#fff" strokeWidth={3} />
      <rect x={136} y={32} width={34} height={82} rx={8} fill={C.sun} stroke={C.navy} strokeWidth={4} />
      <line x1={144} y1={52} x2={162} y2={52} stroke={C.red} strokeWidth={4} strokeLinecap="round" />
      <line x1={144} y1={68} x2={162} y2={68} stroke={C.navy} strokeWidth={3} strokeLinecap="round" />
      <line x1={144} y1={82} x2={162} y2={82} stroke={C.navy} strokeWidth={3} strokeLinecap="round" />
    </svg>
  );
};

export const Dialogue: React.FC<P<DialogueScene> & { length?: number; beats?: number[] }> = ({ scene, duration, length, beats }) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const t = frame / fps;
  const realDuration = length ?? duration;
  if (scene.layout === "timeline") {
    const n = scene.lines.length;
    return (
      <SceneFrame duration={duration} title={scene.title}>
        <div style={{ position: "relative", display: "flex", justifyContent: "space-between", gap: 24, paddingTop: 30, width: "100%" }}>
          <div style={{ position: "absolute", left: 60, right: 60, top: 78, height: 8, borderRadius: 4, background: C.pink }} />
          {scene.lines.map((l, i) => (
            <Pop key={i} at={at(i)} from="up" style={{ flex: 1, display: "flex", flexDirection: "column", alignItems: "center", gap: 22 }}>
              <div
                style={{
                  width: 96,
                  height: 96,
                  borderRadius: "50%",
                  background: i === n - 1 ? C.rose : C.navy,
                  color: "#fff",
                  fontSize: 52,
                  fontWeight: 800,
                  display: "flex",
                  alignItems: "center",
                  justifyContent: "center",
                  boxShadow: SHADOW,
                  zIndex: 1,
                }}
              >
                {i + 1}
              </div>
              <div style={{ background: "#fff", borderRadius: 26, padding: "20px 24px", boxShadow: SHADOW, textAlign: "center" }}>
                {l.who ? <Jp text={l.who} style={{ fontSize: 36, color: C.muted, fontWeight: 600 }} /> : null}
                <div>
                  <Jp text={l.text} style={{ fontSize: 52, fontWeight: 700, color: C.ink }} />
                </div>
              </div>
            </Pop>
          ))}
        </div>
      </SceneFrame>
    );
  }
  const pageSize = 2;
  const n = scene.lines.length;
  const pages = Math.max(1, Math.ceil(n / pageSize));
  const hasBeats = Array.isArray(beats) && beats.length >= n;
  let activeLine = 0;
  if (hasBeats) {
    for (let i = 0; i < n; i++) {
      if (t >= beats![i] - 0.05) activeLine = i;
    }
  }
  const page = hasBeats
    ? Math.min(pages - 1, Math.floor(activeLine / pageSize))
    : pages > 1 && Number.isFinite(realDuration)
      ? Math.min(pages - 1, Math.floor((t / Math.max(0.1, realDuration)) * pages))
      : 0;
  const visibleLines = scene.lines.slice(page * pageSize, (page + 1) * pageSize);
  const pageStart = hasBeats
    ? Math.max(0, (beats![page * pageSize] ?? 0) - 0.12)
    : pages > 1 && Number.isFinite(realDuration)
      ? (page * realDuration) / pages
      : 0;
  return (
    <SceneFrame duration={duration} title={scene.title}>
      <div style={{ display: "flex", flexDirection: "column", gap: 24, width: "100%", padding: "4px 20px" }}>
        {visibleLines.map((l, i) => {
          const globalIndex = page * pageSize + i;
          const right = (l.side ?? (globalIndex % 2 ? "right" : "left")) === "right";
          const appearAt = hasBeats ? Math.max(pageStart, (beats![globalIndex] ?? pageStart) - 0.12) : pageStart;
          return (
            <Pop key={`${page}-${i}`} at={appearAt} from={right ? "right" : "left"} style={{ alignSelf: right ? "flex-end" : "flex-start", maxWidth: "88%" }}>
              <div style={{ display: "flex", flexDirection: right ? "row-reverse" : "row", alignItems: "center", gap: 22 }}>
                {l.who ? <SpeakerAvatar who={l.who} right={right} size={108} /> : null}
                <div
                  style={{
                    background: right ? C.navy : "#fff",
                    color: right ? "#fff" : C.ink,
                    borderRadius: right ? "36px 36px 10px 36px" : "36px 36px 36px 10px",
                    padding: "22px 38px",
                    border: right ? "none" : `3px solid ${C.pink}`,
                    boxShadow: SHADOW,
                    textWrap: "balance",
                  }}
                >
                  <Jp text={l.text} onDark={right} style={{ fontSize: 48, fontWeight: 700, lineHeight: 1.45 }} />
                </div>
              </div>
            </Pop>
          );
        })}
      </div>
    </SceneFrame>
  );
};


export const Keyword: React.FC<P<KeywordScene>> = ({ scene, duration }) => (
  <SceneFrame duration={duration}>
    <div style={{ display: "flex", flexDirection: "column", alignItems: "center", gap: 26 }}>
      <Pop at={0.1} from="scale">
        <div
          style={{
            background: "#fff",
            borderRadius: 48,
            padding: "30px 80px",
            boxShadow: SHADOW,
            border: `5px solid ${C.pink}`,
            maxWidth: SAFE.width,
          }}
        >
          <Jp text={scene.keyword} style={{ fontSize: Math.round(Math.max(72, Math.min(130, (130 * 11) / Math.max(1, [...scene.keyword.replace(/\{[^}]*\}/g, "")].length)))), fontWeight: 800, color: C.navy }} />
        </div>
      </Pop>
      {scene.caption ? (
        <Pop at={0.5}>
          <div style={{ fontSize: 36, color: C.muted, fontWeight: 500, textAlign: "center", maxWidth: 1100, lineHeight: 1.4 }}>
            {scene.caption}
          </div>
        </Pop>
      ) : null}
    </div>
  </SceneFrame>
);

/** When card i shows, in seconds from the scene start: when its sentence is read. */
export function exampleTimes(scene: ExamplesScene, beats: number[] | undefined): number[] {
  return scene.items.map((it, i) => {
    const k = (it.cue ?? scene.cue + i) - scene.cue;
    const b = beats?.length ? beats[Math.min(Math.max(0, k), beats.length - 1)] : undefined;
    return Math.max(FIRST, b ?? at(i));
  });
}

/** Example sentences as picture cards, each popping in when it is read. */
export const Examples: React.FC<P<ExamplesScene> & { beats?: number[] }> = ({ scene, duration, beats }) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const sec = frame / fps;
  const times = exampleTimes(scene, beats);
  const current = times.reduce((cur, t, i) => (sec >= t ? i : cur), -1);
  const n = scene.items.length;
  const w = n >= 4 ? 305 : n === 3 ? 415 : 580;
  const pic = Math.round(w * 0.42);
  return (
    <SceneFrame duration={duration} title={scene.title}>
      <div style={{ display: "flex", flexDirection: "column", alignItems: "center", gap: 18 }}>
        <div style={{ display: "flex", gap: 22, alignItems: "stretch" }}>
          {scene.items.map((it, i) => (
            <div key={i} style={{ visibility: sec >= times[i] - 0.05 ? "visible" : "hidden" }}>
              <Pop at={times[i]} from="up" style={{ height: "100%" }}>
                <div
                  data-audit-role="board"
                  data-audit-id={`example-card-${i}`}
                  style={{
                    width: w,
                    height: "100%",
                    background: "#fff",
                    borderRadius: 30,
                    border: `4px solid ${i === current ? C.rose : C.pink}`,
                    boxShadow: SHADOW,
                    overflow: "hidden",
                    display: "flex",
                    flexDirection: "column",
                    alignItems: "center",
                    transform: `scale(${i === current ? 1.03 : 1})`,
                  }}
                >
                  {it.picture ? (
                    <div style={{ width: "100%", height: pic, background: C.pinkSoft, overflow: "hidden" }}>
                      <Img src={it.picture.startsWith("http") ? it.picture : staticFile(it.picture)} style={{ height: "100%", width: "100%", objectFit: "cover" }} />
                    </div>
                  ) : null}
                  <div style={{ padding: "14px 20px 18px", textAlign: "center", display: "flex", flexDirection: "column", gap: 8 }}>
                    <Jp
                      text={it.text}
                      auditRole="text"
                      auditId={`example-jp-${i}`}
                      style={{
                        fontSize: fitTextOnNLines({
                          text: it.text,
                          withinWidth: w - 40,
                          maxLines: 2,
                          fontFamily: FONT,
                          fontWeight: 800,
                          maxFontSize: 40,
                          minFontSize: 28,
                        }).fontSize,
                        fontWeight: 800,
                        color: C.navy,
                        lineHeight: 1.5,
                      }}
                    />
                    {it.translation ? <span data-audit-role="text" data-audit-id={`example-vi-${i}`} style={{ fontFamily: FONT, fontSize: 28, fontWeight: 500, color: C.muted }}>{it.translation}</span> : null}
                  </div>
                </div>
              </Pop>
            </div>
          ))}
        </div>
        {scene.note ? <Jp text={scene.note} auditRole="text" auditId="example-note" style={{ fontSize: 32, fontWeight: 600, color: C.navySoft }} /> : null}
      </div>
    </SceneFrame>
  );
};

const LETTERS = ["1", "2", "3", "4"];

/** Question and choices, a ring counting down, then the right choice lights up. */
export const Practice: React.FC<P<PracticeScene> & { beatEnds?: number[] }> = ({ scene, duration, beatEnds }) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const sec = frame / fps;
  const questionEndSec = questionEndOf(beatEnds);
  const { countFrom, reveal } = practiceTiming(duration, scene.think ?? 5, scene.options.length, scene.delay ?? 0, questionEndSec);
  const shown = useReveal(reveal);
  const left = Math.max(0, Math.ceil(reveal - sec));
  const ring = interpolate(sec, [countFrom, reveal], [1, 0], { extrapolateLeft: "clamp", extrapolateRight: "clamp" });
  const R = 46;
  const L = 2 * Math.PI * R;
  const { fontSize: qFontSize } = fitText({
    text: scene.question,
    withinWidth: 1180,
    fontFamily: FONT,
    fontWeight: 800,
    maxFontSize: 58,
    minFontSize: 34,
  });
  return (
    <SceneFrame duration={duration} title={scene.title}>
      <div
        data-audit-role="board"
        data-audit-id="practice-board"
        style={{
          display: "flex",
          flexDirection: "column",
          gap: 24,
          alignItems: "center",
          width: "100%",
          background: "rgba(255, 255, 255, 0.92)",
          borderRadius: 34,
          border: `4px solid ${C.pink}`,
          boxShadow: SHADOW,
          padding: "28px 34px",
        }}
      >
        <Pop at={FIRST} from="up" style={{ textAlign: "center" }}>
          <Jp text={scene.question} auditRole="text" auditId="practice-question" style={{ fontSize: qFontSize, fontWeight: 800, color: C.navy }} />
        </Pop>
        <div style={{ display: "flex", gap: 24, alignItems: "center", justifyContent: "center", width: "100%" }}>
          <div
            style={
              scene.options.length === 4
                ? { display: "grid", gridTemplateColumns: "repeat(2, minmax(0, 1fr))", gap: 24, flex: 1 }
                : { display: "flex", gap: 24, alignItems: "center", flexWrap: "wrap", justifyContent: "center" }
            }
          >
            {scene.options.map((o, i) => {
              const right = i === scene.answer;
              const dim = shown > 0.5 && !right;
              return (
                <Pop key={i} at={at(i + 1)} from="scale">
                  <div
                    data-audit-role="text"
                    data-audit-id={`practice-option-${i}`}
                    style={{
                      display: "flex",
                      alignItems: "center",
                      gap: 16,
                      background: right && shown > 0.5 ? C.mint : "#fff",
                      border: `4px solid ${right && shown > 0.5 ? "#6fcaa5" : C.pink}`,
                      borderRadius: 28,
                      padding: "16px 32px",
                      boxShadow: SHADOW,
                      opacity: dim ? 0.45 : 1,
                      transform: `scale(${right ? 1 + 0.06 * shown : 1})`,
                    }}
                  >
                    <span style={{ fontSize: 48, fontWeight: 800, color: C.navySoft }}>{LETTERS[i] ?? String(i + 1)}</span>
                    <Jp text={o} style={{ fontSize: 52, fontWeight: 700, color: C.ink }} />
                  </div>
                </Pop>
              );
            })}
          </div>
          <svg
            width={150}
            height={150}
            viewBox="0 0 112 112"
            style={{ flexShrink: 0, visibility: sec >= countFrom && sec < reveal ? "visible" : "hidden" }}
          >
            <circle cx={56} cy={56} r={R} fill="#fff" stroke={C.pinkSoft} strokeWidth={10} />
            <circle cx={56} cy={56} r={R} fill="none" stroke={C.rose} strokeWidth={10} strokeLinecap="round" strokeDasharray={L} strokeDashoffset={L * (1 - ring)} transform="rotate(-90 56 56)" />
            <text x={56} y={72} textAnchor="middle" fontSize={46} fontWeight={800} fill={C.navy} fontFamily={FONT}>{left}</text>
          </svg>
        </div>
        {scene.explain && shown > 0.01 ? (
          <div
            data-audit-role="text"
            data-audit-id="practice-explain"
            style={{
              opacity: shown,
              display: "flex",
              alignItems: "center",
              gap: 20,
              background: "#fff",
              border: `3px solid #34d399`,
              borderRadius: 24,
              padding: "12px 26px",
              boxShadow: SHADOW,
            }}
          >
            <span style={{ fontSize: 42, fontWeight: 900, color: C.red, transform: `rotate(-8deg) scale(${0.6 + 0.4 * shown})`, border: `5px solid ${C.red}`, borderRadius: 14, padding: "0 12px", lineHeight: 1.2, fontFamily: FONT, flexShrink: 0 }}>Đúng!</span>
            <Jp text={scene.explain} style={{ fontSize: 40, color: C.navy, fontWeight: 700 }} />
          </div>
        ) : null}
      </div>
    </SceneFrame>
  );
};

