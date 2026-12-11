import type { ReactNode } from "react";
import { AbsoluteFill, Img, OffthreadVideo, interpolate, spring, staticFile, useCurrentFrame, useVideoConfig } from "remotion";
import { IzumiLayered, buildVnVisemes, parseIzumiSpec } from "../../IzumiLayered";
import { mouthAt } from "../../visemes";
import { Accent } from "../Accent";
import { fitText, fitTextOnNLines } from "../layout-utils";
import { SHORTS } from "../shorts";
import { C, FIRST, FONT, Jp, Pop, SAFE, SHADOW, SHORTS_SAFE, STAGGER, SceneFrame, TONES, useReveal, DIALOGUE_RT } from "../theme";
import { practiceTiming } from "../practice";
import type { DocumentSpec, EmailFieldKey, EmailScene, EmailWindowSpec, ExamplesScene, PracticeScene, ChartScene, CompareScene, DialogueScene, GrammarScene, ImageScene, KeywordScene, TitleScene, Tone, VnScene } from "../types";
import { at, hasFuriLayout, scaleOf, type P } from "./shared";
import { AnalogyArt, CHALK_FONT, SpeakerAvatar } from "./BasicScenes";
import { EmailWindow } from "./EmailScene";

const CIRCLED = "①②③④⑤⑥⑦⑧⑨⑩⑪⑫";
const MARK_BG = "rgba(253, 224, 71, 0.55)";

/**
 * A paper document on the VN board (`board.document`): A4-like sheet with stamp boxes and lines.
 * Each mark lights its target (yellow marker + circled number) when its line starts; the callouts
 * of the marks reached so far are listed beside the paper, the newest one popped.
 */
const DocumentBoard: React.FC<{ spec: DocumentSpec; idx: number; frame: number; fps: number; lineStart: (i: number) => number }> = ({ spec, idx, frame, fps, lineStart }) => {
  const reached = spec.marks.map((m, i) => ({ ...m, n: i })).filter((m) => idx >= m.atLine);
  const latest = reached.length ? reached[reached.length - 1] : undefined;
  const markOf = (id?: string) => (id ? reached.filter((m) => m.target === id) : []);
  const pop = (atLine: number) => spring({ frame: frame - Math.round(lineStart(atLine) * fps), fps, config: { damping: 14, stiffness: 160 } });
  const enter = spring({ frame, fps, config: { damping: 18, stiffness: 110 } });
  const Badge: React.FC<{ n: number; atLine: number }> = ({ n, atLine }) => {
    const p = pop(atLine);
    return (
      <span style={{ position: "absolute", left: -46, top: "50%", transform: `translateY(-50%) scale(${0.4 + 0.6 * p})`, width: 38, height: 38, borderRadius: "50%", background: "#f59e0b", color: "#fff", fontSize: 26, fontWeight: 800, display: "flex", alignItems: "center", justifyContent: "center", boxShadow: "0 4px 10px rgba(0,0,0,0.2)" }}>{n + 1}</span>
    );
  };
  const hl = (id?: string): React.CSSProperties => {
    const ms = markOf(id);
    if (!ms.length) return {};
    const isLatest = latest && ms.some((m) => m.n === latest.n);
    return isLatest
      ? { background: MARK_BG, outline: "3px solid #f59e0b", borderRadius: 8 }
      : { background: "rgba(253, 224, 71, 0.22)", borderRadius: 8 };
  };
  const boxRow = (row: { id?: string; labels: string[] }, wide: number) => (
    <div style={{ position: "relative", display: "flex", ...hl(row.id), padding: 4 }}>
      {markOf(row.id).slice(-1).map((m) => <Badge key={m.n} n={m.n} atLine={m.atLine} />)}
      {row.labels.map((l, i) => (
        <div key={i} style={{ width: Math.max(wide, [...l.replace(/\{[^}]*\}/g, "")].length * 19 + 14), border: "2px solid #334155", marginLeft: i ? -2 : 0 }}>
          <div style={{ borderBottom: "2px solid #334155", textAlign: "center", fontSize: 18, fontWeight: 700, padding: "2px 0", background: C.cream }}>
            <Jp text={l} />
          </div>
          <div style={{ height: 46 }} />
        </div>
      ))}
    </div>
  );
  const size = { title: 30, normal: 23, small: 20 } as const;
  // Shrink the whole sheet when its content would run past the paper (estimated heights in px).
  const est = 64 + (spec.decision ? 96 : 0) + (spec.stamps ? 96 : 0) + spec.lines.reduce((h, l) => h + (l.size === "title" ? 62 : l.size === "small" ? 44 : 50), 0);
  const zoom = Math.min(1, 660 / est);
  return (
    <div style={{ position: "absolute", left: 60, top: 108, width: 1310, height: 700, display: "flex", gap: 26, opacity: Math.min(1, enter * 1.4), transform: `translateY(${(1 - enter) * 30}px)` }}>
      <div style={{ position: "relative", width: 800, height: 770, background: "#fffdf7", borderRadius: 6, boxShadow: "0 22px 44px rgba(15,23,42,0.28)", padding: "34px 40px 30px 62px", display: "flex", flexDirection: "column", gap: 7, fontFamily: FONT, color: C.ink }}>
        {spec.kind ? (
          <div style={{ position: "absolute", top: -20, left: 30, background: C.navy, color: "#fff", fontSize: 24, fontWeight: 800, padding: "4px 18px", borderRadius: 8 }}>
            <Jp text={spec.kind} />
          </div>
        ) : null}
        <div style={{ zoom, display: "flex", flexDirection: "column", gap: 7 }}>
        {spec.decision || spec.stamps ? (
          <div style={{ display: "flex", flexDirection: "column", alignItems: "flex-end", gap: 8, margin: "4px 0 8px" }}>
            {spec.decision ? boxRow(spec.decision, 64) : null}
            {spec.stamps ? boxRow(spec.stamps, 64) : null}
          </div>
        ) : null}
        {spec.lines.map((ln, i) => (
          <div key={i} style={{ position: "relative", textAlign: ln.align ?? (ln.size === "title" ? "center" : "left"), paddingLeft: ln.indent ? `${ln.indent}em` : 0, fontSize: size[ln.size ?? "normal"], fontWeight: ln.size === "title" ? 800 : 500, lineHeight: 1.5, padding: "1px 6px", ...hl(ln.id) }}>
            {markOf(ln.id).slice(-1).map((m) => <Badge key={m.n} n={m.n} atLine={m.atLine} />)}
            {ln.size === "title" ? <span style={{ borderBottom: "2px solid #334155", paddingBottom: 2 }}><Jp text={ln.text} /></span> : <Jp text={ln.text} />}
          </div>
        ))}
        </div>
      </div>
      <div style={{ flex: 1, display: "flex", flexDirection: "column", gap: 12, paddingTop: 8 }}>
        {reached.slice(-6).map((m) => {
          const p = pop(m.atLine);
          const isLatest = latest?.n === m.n;
          return (
            <div key={m.n} style={{ display: "flex", gap: 12, alignItems: "flex-start", background: isLatest ? "#fef3c7" : "rgba(255,255,255,0.92)", border: `3px solid ${isLatest ? "#f59e0b" : "rgba(148,163,184,0.4)"}`, borderRadius: 18, padding: "12px 16px", boxShadow: isLatest ? SHADOW : "none", opacity: Math.min(1, p * 1.3), transform: `translateX(${(1 - Math.min(1, p)) * 40}px) scale(${isLatest ? 1.03 : 1})` }}>
              <span style={{ fontSize: 34, fontWeight: 800, color: "#f59e0b", lineHeight: 1 }}>{CIRCLED[m.n] ?? m.n + 1}</span>
              <Jp text={m.label} style={{ fontSize: isLatest ? 32 : 27, fontWeight: 800, color: C.navy, lineHeight: 1.3 }} />
            </div>
          );
        })}
      </div>
    </div>
  );
};

/** Card tones: blue, a real pink (TONES.pink is brand blue), mint, sun. */
/** Font size so a furigana line of `text` fits on one line of `width` px (clamped to [min, max]). */
const fitSize = (text: string, width: number, max: number, min: number) => {
  const len = [...text.replace(/\{[^}]*\}/g, "")].length || 1;
  return Math.max(min, Math.min(max, Math.floor(width / len)));
};

const CARD_TONES = [TONES.sky, { bg: "#fce7f3", fg: C.ink, line: "#f472b6" }, TONES.mint, TONES.sun];

/**
 * Big listed cards for a VN board (`board.style: "cards"`): numbered, rotating tones, optional icon.
 * Rows with `atLine` pop in when that line starts and the newest one is highlighted.
 */
const CardsBoard: React.FC<{
  title?: string;
  rows: { jp: string; vi?: string; icon?: string; atLine?: number }[];
  idx: number;
  frame: number;
  fps: number;
  lineStart: (i: number) => number;
  isShort?: boolean;
  fontScale?: number;
  tilt?: boolean;
}> = ({ title, rows, idx, frame, fps, lineStart, isShort = false, fontScale = 1, tilt = false }) => {
  const paced = rows.some((r) => r.atLine !== undefined);
  const n = rows.length;
  const jpSize = Math.round((isShort ? (n <= 3 ? 34 : 30) : n <= 4 ? 54 : n === 5 ? 50 : 46) * fontScale);
  const viSize = Math.round((isShort ? 22 : n <= 4 ? 36 : 34) * fontScale);
  let active = -1;
  rows.forEach((r, i) => {
    if (paced && r.atLine !== undefined && idx >= r.atLine) active = i;
  });
  return (
    <div
      data-audit-role="board"
      data-audit-id="vn-cards-board"
      style={{
        position: "absolute",
        left: isShort ? SHORTS_SAFE.left : 60,
        top: isShort ? SHORTS_SAFE.top : 96,
        width: isShort ? SHORTS_SAFE.width : 1310,
        maxHeight: isShort ? 600 : 710,
        background: "rgba(255, 255, 255, 0.9)",
        borderRadius: isShort ? 24 : 32,
        boxShadow: SHADOW,
        padding: isShort ? "16px 20px 18px" : "22px 30px 26px",
        display: "flex",
        flexDirection: "column",
        gap: isShort ? 10 : 14,
      }}
    >
      {title ? (
        <div style={{ display: "flex", flexDirection: "column", gap: 6, marginBottom: 2 }}>
          <div style={{ display: "flex", alignItems: "center", gap: 12 }}>
            <div style={{ width: isShort ? 10 : 12, height: isShort ? 36 : 46, borderRadius: 6, background: C.rose }} />
            <Jp text={title} auditRole="text" auditId="cards-title" style={{ fontSize: Math.round((isShort ? 36 : 52) * fontScale), fontWeight: 800, color: C.navy }} />
          </div>
          <div style={{ display: "flex", height: 6, borderRadius: 3, overflow: "hidden" }}>
            {CARD_TONES.map((tn) => (
              <div key={tn.line} style={{ flex: 1, background: tn.line }} />
            ))}
          </div>
        </div>
      ) : null}
      {rows.map((r, i) => {
        const tone = CARD_TONES[i % CARD_TONES.length];
        const reached = !paced || r.atLine === undefined || idx >= r.atLine;
        const pop = paced && r.atLine !== undefined
          ? spring({ frame: frame - Math.round(lineStart(r.atLine) * fps), fps, config: { damping: 15, stiffness: 150 } })
          : 1;
        const isActive = i === active;
        return (
          <div
            key={i}
            data-audit-role="text"
            data-audit-id={`cards-row-${i}`}
            style={{
              display: "flex",
              alignItems: "center",
              gap: isShort ? 14 : 20,
              background: isActive ? tone.bg : "#ffffff",
              borderRadius: isShort ? 16 : 20,
              border: `3px solid ${isActive ? tone.line : "rgba(148, 163, 184, 0.35)"}`,
              borderLeft: `${isShort ? 10 : 14}px solid ${tone.line}`,
              padding: isShort ? "8px 14px" : "10px 24px 10px 18px",
              opacity: reached ? Math.min(1, pop * 1.3) : 0,
              transform: `translateX(${(1 - Math.min(1, pop)) * -40}px) scale(${isActive ? 1.015 : 1}) rotate(${tilt ? (i % 2 ? 1.2 : -1.2) : 0}deg)`,
              boxShadow: isActive ? "0 10px 24px rgba(15, 23, 42, 0.16)" : "none",
            }}
          >
            <div
              style={{
                flex: "none",
                width: isShort ? 42 : 60,
                height: isShort ? 42 : 60,
                borderRadius: "50%",
                background: tone.line,
                color: "#ffffff",
                fontSize: isShort ? 24 : 34,
                fontWeight: 800,
                display: "flex",
                alignItems: "center",
                justifyContent: "center",
              }}
            >
              {i + 1}
            </div>
            {r.icon ? <div style={{ flex: "none", fontSize: isShort ? 30 : 44 }}>{r.icon}</div> : null}
            {isShort ? (
              <div style={{ flex: 1, minWidth: 0, display: "flex", flexDirection: "column", gap: 2 }}>
                <Jp text={r.jp} style={{ fontSize: fitSize(r.jp, 620, jpSize, 24), fontWeight: 800, color: C.ink, lineHeight: 1.45 }} />
                {r.vi ? <div style={{ fontSize: viSize, fontWeight: 700, color: C.navySoft, lineHeight: 1.25 }}>{r.vi}</div> : null}
              </div>
            ) : (
              <>
                <Jp text={r.jp} style={{ flex: "none", maxWidth: r.vi ? "64%" : "100%", fontSize: fitSize(r.jp, r.vi ? 740 : 1060, jpSize, 32), fontWeight: 800, color: C.ink, lineHeight: 1.3 }} />
                {r.vi ? (
                  <div style={{ flex: 1, textAlign: "right", fontSize: r.vi.length > 22 ? Math.max(26, viSize - 6) : viSize, fontWeight: 700, color: C.navySoft, lineHeight: 1.2 }}>{r.vi}</div>
                ) : null}
              </>
            )}
          </div>
        );
      })}
    </div>
  );
};

/** Rewrite izumi-vn/<rest>.png -> izumi-vn/_scaled/<tier>/<rest>.png; pass through non-matching paths. */
const resolveScaledSprite = (spritePath: string, tier: 800 | 440 | 240): string => {
  const m = /^izumi-vn\/(.+)\.png$/.exec(spritePath);
  if (!m) return spritePath;
  return `izumi-vn/_scaled/${tier}/${m[1]}.png`;
};

export const VnAvatar: React.FC<{
  sprite: string;
  frame: number;
  fps: number;
  mouth: ReturnType<typeof mouthAt>;
  opacity: number;
  breath: number;
  /** "left" = the listener, mirrored, a little smaller and dimmed. */
  side?: "right" | "left";
  /** 0..1: how much the sprite bobs (talking). */
  bob?: number;
  isShort?: boolean;
  hasBoard?: boolean;
  wideBoard?: boolean;
}> = ({ sprite, frame, fps, mouth, opacity, breath, side = "right", bob = 0, isShort = false, hasBoard = false, wideBoard = false }) => {
  if (isShort) {
    const h = hasBoard ? 170 : 440;
    const lift = bob > 0 ? -Math.abs(Math.sin(frame / 5)) * 6 * bob : 0;
    const shortStyle: React.CSSProperties = {
      position: "absolute",
      right: SHORTS.coveredRight + 10,
      bottom: SHORTS.coveredBottom + 275,
      opacity,
      zIndex: 3,
      transformOrigin: "50% 100%",
      transform: `translateY(${lift}px) scaleY(${breath})`,
      filter: "drop-shadow(0 12px 20px rgba(15, 23, 42, 0.22))",
    };
    const layered = parseIzumiSpec(sprite);
    if (layered) {
      return (
        <div data-audit-role="sprite" data-audit-id="vn-sprite-short" style={{ ...shortStyle, width: Math.round(h * 0.72), height: h }}>
          <IzumiLayered spec={layered} frame={frame} fps={fps} mouth={mouth} height={h} />
        </div>
      );
    }
    return (
      <div
        style={{ position: "absolute", right: SHORTS.coveredRight + 10, bottom: SHORTS.coveredBottom + 275, opacity, zIndex: 3, filter: "drop-shadow(0 12px 20px rgba(15, 23, 42, 0.22))" }}
      >
        <Img
          data-audit-role="sprite"
          data-audit-id="vn-sprite-short"
          src={staticFile(resolveScaledSprite(sprite, h === 440 ? 440 : 240))}
          style={{ height: h, width: "auto", transformOrigin: "50% 100%", transform: `translateY(${lift}px) scaleY(${breath})` }}
        />
      </div>
    );
  }
  if (sprite.includes("chibi-dialogue")) {
    // Fumi/Hana: waist-up, legs hidden behind the dialogue box (box is drawn later, on top)
    return (
      <div
        style={{ position: "absolute", right: 70, top: 470, opacity, filter: "drop-shadow(0 18px 30px rgba(15, 23, 42, 0.22))" }}
      >
        <Img
          data-audit-role="sprite"
          data-audit-id="vn-sprite-chibi"
          src={staticFile(resolveScaledSprite(sprite, 800))}
          style={{ height: 640, width: "auto", transformOrigin: "50% 0%", transform: `scaleY(${breath})` }}
        />
      </div>
    );
  }
  const layered = parseIzumiSpec(sprite);
  const listener = side === "left";
  const lift = bob > 0 ? -Math.abs(Math.sin(frame / 5)) * 10 * bob : 0;
  // When a board occupies the left ~1370 px, place the slightly dimmed listener on the far right (beside the speaker, clear of the board).
  const posStyle: React.CSSProperties = listener
    ? hasBoard
      ? { right: wideBoard ? 170 : 280 }
      : { left: 40 }
    : hasBoard
      ? { right: -30 }
      : { right: -10 };
  const scaleTransform = listener
    ? hasBoard
      ? " scale(0.68)"
      : " scaleX(-1) scale(0.88)"
    : "";
  const commonStyle: React.CSSProperties = {
    position: "absolute",
    ...posStyle,
    bottom: sprite.includes("Izumi_beach") ? 80 : 185,
    zIndex: listener ? 1 : 2,
    opacity,
    transformOrigin: "50% 100%",
    transform: `translateY(${lift}px) scaleY(${breath})${scaleTransform}`,
    filter: listener
      ? "brightness(0.86) saturate(0.88) drop-shadow(0 14px 24px rgba(15, 23, 42, 0.18))"
      : "drop-shadow(0 18px 30px rgba(15, 23, 42, 0.22))",
  };
  if (layered) {
    return (
      <div data-audit-role="sprite" data-audit-id={listener ? "vn-sprite-left" : "vn-sprite-right"} style={commonStyle}>
        <IzumiLayered spec={layered} frame={frame} fps={fps} mouth={mouth} height={760} />
      </div>
    );
  }
  return (
    <div
      style={{ position: "absolute", ...posStyle, bottom: sprite.includes("Izumi_beach") ? 80 : 185, zIndex: listener ? 1 : 2, opacity, filter: listener ? "brightness(0.86) saturate(0.88) drop-shadow(0 14px 24px rgba(15, 23, 42, 0.18))" : "drop-shadow(0 18px 30px rgba(15, 23, 42, 0.22))" }}
    >
      <Img
        data-audit-role="sprite"
        data-audit-id={listener ? "vn-sprite-left" : "vn-sprite-right"}
        src={staticFile(resolveScaledSprite(sprite, 800))}
        style={{ height: 760, width: "auto", transformOrigin: "50% 100%", transform: `translateY(${lift}px) scaleY(${breath})${scaleTransform}` }}
      />
    </div>
  );
};

/**
 * Visual novel prototype: the sprite stands on the left, the text box sits at the bottom.
 * Lines take the first 65% of the scene when there is a choice, else all of it.
 */
export const Vn: React.FC<P<VnScene> & { beats?: number[]; hideBoard?: boolean; bgOverlay?: ReactNode }> = ({ scene, duration, beats, hideBoard, bgOverlay }) => {
  const frame = useCurrentFrame();
  const { fps, width, height } = useVideoConfig();
  const isShort = width < height;
  const fs = scaleOf(scene);
  const furiLh = hasFuriLayout(scene) ? 1.62 : 1.38;
  const t = frame / fps;
  const n = scene.lines.length;
  const talkEnd = scene.choice ? duration * 0.65 : duration;
  const hasBeats = Array.isArray(beats) && beats.length >= n;
  let idx = 0;
  if (hasBeats) {
    for (let i = 0; i < n; i++) {
      if (t >= beats![i] - 0.05) idx = i;
    }
  } else {
    idx = Math.min(n - 1, Math.floor(t / (talkEnd / n)));
  }
  const hideSprite = Boolean(scene.hide_sprite);
  const spriteAt = (k: number) => {
    let s = scene.sprite ?? "";
    for (let i = 0; i <= k; i++) s = scene.lines[i].sprite ?? s;
    return s;
  };
  const sprite = hideSprite ? "" : spriteAt(idx);
  const prevSprite = hideSprite ? "" : idx > 0 ? spriteAt(idx - 1) : sprite;
  const who = (s: string) => (s.includes("cast/fumi") ? "fumi" : s.includes("cast/hana") ? "hana" : "izumi");
  const speakerIds = new Set(scene.lines.map((_, k) => who(spriteAt(k))).filter(Boolean));
  const hasMultipleSpeakers = speakerIds.size > 1;
  let listenerSprite: string | undefined;
  if (!hideSprite && sprite && hasMultipleSpeakers) {
    for (let k = idx - 1; k >= -1 && !listenerSprite; k--) {
      const cand = k >= 0 ? spriteAt(k) : (scene.sprite ?? "");
      if (cand && who(cand) !== who(sprite)) listenerSprite = cand;
    }
    if (!listenerSprite) {
      for (let k = idx + 1; k < n && !listenerSprite; k++) {
        const cand = spriteAt(k);
        if (cand && who(cand) !== who(sprite)) listenerSprite = cand;
      }
    }
    if (!listenerSprite && "listenerSprite" in scene && typeof scene.listenerSprite === "string" && scene.listenerSprite.trim()) {
      listenerSprite = scene.listenerSprite;
    }
  }
  const lineStartSec = hasBeats ? beats![idx] : idx * (talkEnd / n);
  const lineEndSec = hasBeats ? (beats![idx + 1] ?? talkEnd) : (idx + 1) * (talkEnd / n);
  const lineStartFrame = Math.round(lineStartSec * fps);
  const line = scene.lines[idx];
  const choiceOn = !!scene.choice && t >= talkEnd;
  const reveal = !!scene.choice && t >= duration - 1.5;
  const boxReveal = spring({ frame: frame - lineStartFrame, fps, config: { damping: 16, stiffness: 140 } });
  const spriteFade = prevSprite !== sprite
    ? interpolate(frame - lineStartFrame, [0, Math.max(4, Math.round(fps * 0.25))], [0, 1], { extrapolateLeft: "clamp", extrapolateRight: "clamp" })
    : 1;
  const choiceReveal = choiceOn
    ? spring({ frame: frame - Math.round(talkEnd * fps), fps, config: { damping: 15, stiffness: 120 } })
    : 0;
  const isChalk = scene.board?.style === "chalkboard" || !!scene.background?.includes("chalkboard");
  const talkProgress = Math.max(0, Math.min(1, (t - lineStartSec) / Math.max(0.4, lineEndSec - lineStartSec)));
  const breath = 1 + Math.sin(frame / 24) * 0.004;
  const vnVisemes = buildVnVisemes(scene.lines, beats, talkEnd);
  const mouth = choiceOn ? "n" : mouthAt(vnVisemes, t);
  const isVideoBg = !!scene.background && /\.(mp4|webm|mov)$/i.test(scene.background);
  const cam = scene.camera;
  const clampOpt = { extrapolateLeft: "clamp", extrapolateRight: "clamp" } as const;
  const camPan = cam ? interpolate(t, [0, Math.max(0.5, duration)], [cam.from, cam.to], clampOpt) : 0.5;
  const camScale = cam
    ? interpolate(t, [0, Math.max(0.5, duration)], [1, cam.scale], clampOpt)
    : isVideoBg
      ? interpolate(t, [0, Math.max(0.5, duration)], [1, 1.04], clampOpt)
      : 1;
  const ring = scene.ring;
  const ringAt = ring?.at ?? 1;
  const ringDraw = ring ? interpolate(t, [ringAt, ringAt + 1], [1, 0], clampOpt) : 0;

  return (
    <AbsoluteFill style={{ background: scene.background ? "#fff" : `linear-gradient(180deg, ${C.pinkSoft} 0%, ${C.sky} 100%)`, fontFamily: FONT }}>
      {scene.background ? (
        <AbsoluteFill style={{ transformOrigin: `${camPan * 100}% 50%`, transform: `scale(${camScale})` }}>
          {isVideoBg ? (
            <OffthreadVideo
              src={staticFile(scene.background)}
              muted
              style={{ width: "100%", height: "100%", objectFit: "cover" }}
            />
          ) : (
            <Img src={staticFile(scene.background)} style={{ width: "100%", height: "100%", objectFit: "cover" }} />
          )}
        </AbsoluteFill>
      ) : null}
      {bgOverlay ? <AbsoluteFill style={{ pointerEvents: "none", zIndex: 0 }}>{bgOverlay}</AbsoluteFill> : null}

      {scene.board?.document && !choiceOn && !hideBoard ? (
        <DocumentBoard spec={scene.board.document} idx={idx} frame={frame} fps={fps} lineStart={(i) => (hasBeats ? beats![i] : i * (talkEnd / n))} />
      ) : null}
      {scene.board?.style === "cards" && scene.board.rows?.length && !choiceOn && !hideBoard ? (
        <CardsBoard
          title={scene.board.title}
          tilt={scene.board.tilt}
          rows={scene.board.rows}
          idx={idx}
          frame={frame}
          fps={fps}
          lineStart={(i) => (hasBeats ? beats![i] : i * (talkEnd / n))}
          isShort={isShort}
          fontScale={fs}
        />
      ) : null}
      {/* Board on the upper-left: either handwritten chalk on chalkboard or frosted IMEJI card */}
      {scene.board && scene.board.style !== "cards" && !scene.board.document && !choiceOn && !hideBoard ? (
        <div
          data-audit-role="board"
          data-audit-id={isChalk ? "vn-chalkboard" : "vn-board"}
          style={
            isChalk
              ? {
                  position: "absolute",
                  left: isShort ? SHORTS_SAFE.left : 110,
                  top: isShort ? SHORTS_SAFE.top : (scene.background?.includes("chalkboard") ? 85 : 98),
                  width: isShort ? SHORTS_SAFE.width : 1080,
                  padding: isShort ? "18px 22px" : "20px 28px",
                  display: "flex",
                  flexDirection: "column",
                  gap: isShort ? 12 : 18,
                  background: scene.background?.includes("chalkboard") ? undefined : "rgba(15, 52, 42, 0.94)",
                  borderRadius: scene.background?.includes("chalkboard") ? undefined : 24,
                  border: scene.background?.includes("chalkboard") ? undefined : (isShort ? "4px solid #b45309" : "5px solid #b45309"),
                  boxShadow: scene.background?.includes("chalkboard") ? undefined : SHADOW,
                  color: C.cream,
                  textShadow: "0 2px 6px rgba(0, 0, 0, 0.45)",
                  fontFamily: CHALK_FONT,
                }
              : {
                  position: "absolute",
                  left: isShort ? SHORTS_SAFE.left : 70,
                  top: isShort ? SHORTS_SAFE.top : 98,
                  width: isShort ? SHORTS_SAFE.width : 1030,
                  background: "rgba(255, 255, 255, 0.94)",
                  borderRadius: isShort ? 24 : 30,
                  border: `4px solid ${C.pink}`,
                  boxShadow: SHADOW,
                  padding: isShort ? "18px 22px" : "28px 36px",
                  display: "flex",
                  flexDirection: "column",
                  gap: isShort ? 12 : 18,
                }
          }
        >
          {scene.board.title ? (
            <div style={{ display: "flex", alignItems: "center", gap: 14 }}>
              <div style={{ width: 10, height: isShort ? 32 : 38, borderRadius: 5, background: isChalk ? "#fde047" : C.rose }} />
              <Jp
                text={scene.board.title}
                auditRole="text"
                auditId="vn-board-title"
                style={{
                  fontSize: Math.round((isShort ? 34 : 42) * fs),
                  fontWeight: 800,
                  color: isChalk ? "#fde047" : C.navy,
                  fontFamily: isChalk ? CHALK_FONT : FONT,
                  lineHeight: furiLh,
                }}
              />
            </div>
          ) : null}
          <div style={{ display: "flex", alignItems: "center", gap: isShort ? 14 : 24 }}>
            <div style={{ flex: 1, display: "flex", flexDirection: "column", gap: isShort ? 10 : 16, minWidth: 0 }}>
              {scene.board.email ? (
                <EmailWindow spec={scene.board.email} compact activeLineIdx={idx} vertical={isShort} fontScale={fs} />
              ) : null}
              {scene.board.rows?.length ? (
                <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
                  {scene.board.rows.map((r, ri) => {
                    const rev = !!scene.board!.reveal;
                    const shown = !rev || idx >= (r.atLine ?? 0);
                    const newest = Math.max(-1, ...scene.board!.rows!.map((x) => ((x.atLine ?? 0) <= idx ? (x.atLine ?? 0) : -1)));
                    const lit = rev && shown && (r.atLine ?? 0) === newest;
                    return (
                    <div
                      key={ri}
                      data-audit-role="text"
                      data-audit-id={`vn-board-row-${ri}`}
                      style={{
                        background: isChalk ? "rgba(255,255,255,0.08)" : "#ffffff",
                        borderRadius: 16,
                        padding: isShort ? "10px 14px" : rev ? "4px 20px" : "12px 20px",
                        border: lit ? "3px solid #fde047" : isChalk ? "1px solid rgba(255,255,255,0.28)" : `2px solid ${C.pink}`,
                        opacity: shown ? 1 : 0,
                        display: "flex",
                        flexDirection: "column",
                        gap: 4,
                      }}
                    >
                      <Jp text={r.to ? `${r.jp}　→　${r.to}` : r.jp} style={{ fontSize: Math.round((isShort ? 28 : rev ? 38 : 34) * fs), fontWeight: 700, color: isChalk ? "#ffffff" : C.ink, lineHeight: furiLh }} />
                      {r.vi ? <div style={{ fontSize: Math.round((isShort ? 22 : 26) * fs), fontWeight: 600, color: isChalk ? "#cbd5e1" : C.muted }}>{r.vi}</div> : null}
                    </div>
                    );
                  })}
                </div>
              ) : null}
              {scene.board.formula ? (
                <div
                  data-audit-role="text"
                  data-audit-id="vn-board-formula"
                  style={
                    isChalk
                      ? {
                          padding: isShort ? "10px 16px" : "12px 20px",
                          border: "2px dashed rgba(255, 255, 255, 0.45)",
                          borderRadius: 16,
                        }
                      : {
                          background: C.pinkSoft,
                          borderRadius: 20,
                          padding: isShort ? "12px 18px" : "18px 28px",
                          border: `3px solid ${C.rose}`,
                        }
                  }
                >
                  <Jp
                    text={scene.board.formula}
                    style={{
                      fontSize: fitTextOnNLines({
                        text: scene.board.formula,
                        withinWidth: isShort ? SHORTS_SAFE.width - 90 : 940,
                        maxLines: Math.max(2, scene.board.formula.split("\n").length),
                        fontFamily: isChalk ? CHALK_FONT : FONT,
                        fontWeight: 800,
                        maxFontSize: Math.round((isShort ? 40 : 54) * fs),
                        minFontSize: isShort ? 24 : 32,
                      }).fontSize,
                      fontWeight: 800,
                      color: isChalk ? "#ffffff" : C.navy,
                      fontFamily: isChalk ? CHALK_FONT : FONT,
                      lineHeight: furiLh,
                      whiteSpace: "pre-line",
                    }}
                  />
                </div>
              ) : null}
              {scene.board.meaning ? (
                <div
                  data-audit-role="text"
                  data-audit-id="vn-board-meaning"
                  style={{
                    fontSize: Math.round((isShort ? 26 : 32) * fs),
                    fontWeight: 700,
                    color: isChalk ? "#e2e8f0" : C.ink,
                    padding: "4px 6px",
                    lineHeight: 1.4,
                  }}
                >
                  <Jp text={scene.board.meaning} />
                </div>
              ) : null}
              {scene.board.kaiwa?.length ? (() => {
                const allK = scene.board.kaiwa!;
                // When Kaiwa/monologue has > 2 lines (e.g. N2 5-6 line Kaiwa or 4-5 line speech),
                // show a 2-line sliding window tracking the active line so the board never overflows.
                let activeK = 0;
                if (allK.length > 2) {
                  const hasAt = allK.some((k) => k.atLine !== undefined);
                  if (hasAt) {
                    for (let i = 0; i < allK.length; i++) {
                      if (idx >= (allK[i].atLine ?? i + 1)) activeK = i;
                    }
                  } else {
                    // Default: lines[0] is Izumi's intro, lines[1..allK.length] are the Kaiwa/speech lines.
                    activeK = Math.max(0, Math.min(allK.length - 1, idx - 1));
                  }
                }
                const winStart = allK.length <= 2 ? 0 : Math.min(Math.max(0, activeK - 1), allK.length - 2);
                const visibleK = allK.slice(winStart, winStart + 2);
                return (
                <div style={{ display: "flex", flexDirection: "column", gap: isShort ? 10 : 14 }}>
                  {visibleK.map((k, vi) => {
                    const ki = winStart + vi;
                    const right = (k.side ?? (ki % 2 ? "right" : "left")) === "right";
                    const isActive = allK.length <= 2 || ki === activeK;
                    const hidden = !!scene.board!.reveal && idx < (k.atLine ?? ki + 1);
                    return (
                      <div
                        key={ki}
                        data-audit-role="text"
                        data-audit-id={`vn-kaiwa-${ki}`}
                        style={{
                          alignSelf: right ? "flex-end" : "flex-start",
                          maxWidth: isShort ? "96%" : "90%",
                          display: "flex",
                          flexDirection: right ? "row-reverse" : "row",
                          alignItems: "center",
                          gap: isShort ? 10 : 14,
                          opacity: hidden ? 0 : isActive ? 1 : 0.72,
                        }}
                      >
                        <SpeakerAvatar who={k.who} right={right} size={isShort ? 74 : 112} sticker emotion={k.emotion ?? "neutral_smile"} />
                        <div
                          style={{
                            background: right ? C.navy : "#ffffff",
                            color: right ? "#ffffff" : C.ink,
                            borderRadius: isShort ? 18 : 22,
                            padding: isShort ? "10px 16px" : "12px 22px",
                            border: right ? "none" : `2px solid ${C.pink}`,
                            boxShadow: SHADOW,
                            textShadow: "none",
                          }}
                        >
                          <Jp text={k.text} onDark={right} style={{ fontSize: Math.round((isShort ? 28 : 36) * fs), fontWeight: 600, lineHeight: furiLh }} />
                        </div>
                      </div>
                    );
                  })}
                </div>
                );
              })() : null}
              {scene.board.photos?.length ? (
                <div style={{ display: "flex", justifyContent: "center", gap: isShort ? 10 : 32 }}>
                  {scene.board.photos.map((p, pi) => (
                    <div
                      key={pi}
                      data-audit-role="text"
                      data-audit-id={`vn-photo-${pi}`}
                      style={{
                        background: "#fff", padding: "10px 10px 4px", borderRadius: 8, boxShadow: SHADOW, textAlign: "center",
                        opacity: idx >= (p.atLine ?? 0) ? 1 : 0, transform: `rotate(${pi % 2 ? 3 : -3}deg)`,
                      }}
                    >
                      <Img src={staticFile(p.src)} style={{ width: isShort ? 180 : 250, height: isShort ? 120 : 150, objectFit: "cover", display: "block" }} />
                      {p.caption ? <Jp text={p.caption} style={{ fontSize: isShort ? 22 : 30, fontWeight: 800, color: C.ink, lineHeight: 1.6 }} /> : null}
                    </div>
                  ))}
                </div>
              ) : null}
              {scene.board.drills?.length ? (
                <div style={{ display: "grid", gridTemplateColumns: isShort ? "1fr" : "1fr 1fr", gap: isShort ? 10 : 16 }}>
                  {scene.board.drills.map((d, di) => {
                    const wordText = d.word ?? d.prompt ?? "";
                    const tailText = d.tail ?? d.answer ?? "";
                    const atLine = d.atLine ?? 0;
                    const isQuiz = d.mode === "quiz";
                    const started = idx >= atLine;
                    const answered = isQuiz ? idx >= (d.answerLine ?? atLine + 1) : started;
                    const pop = started
                      ? spring({ frame: frame - Math.round((hasBeats ? beats![atLine] ?? 0 : 0) * fps), fps, config: { damping: 14, stiffness: 150 } })
                      : 1;
                    const qStartSec = hasBeats ? (beats![atLine] ?? lineStartSec) : lineStartSec;
                    const qEndSec = hasBeats && d.answerLine !== undefined ? (beats![d.answerLine] ?? qStartSec + 5) : qStartSec + 5;
                    const qLeft = Math.max(0, Math.ceil(qEndSec - t));
                    return (
                      <div
                        key={di}
                        data-audit-role="text"
                        data-audit-id={`vn-drill-${di}`}
                        style={{
                          background: isQuiz && answered ? C.mint : started ? "#ffffff" : "rgba(255,255,255,0.86)",
                          borderRadius: isShort ? 16 : 20,
                          padding: isShort ? "10px 16px" : "16px 22px",
                          border: `3px solid ${isQuiz && answered ? "#6fcaa5" : started ? C.rose : C.pink}`,
                          boxShadow: SHADOW,
                          transform: `scale(${started ? 0.96 + 0.04 * pop : 0.96})`,
                          opacity: started ? 1 : 0.72,
                          display: "flex",
                          alignItems: "center",
                          justifyContent: "space-between",
                          gap: 12,
                        }}
                      >
                        <Jp
                          text={
                            answered
                              ? `${wordText} [[${tailText}]]`
                              : isQuiz && started
                                ? `${wordText} （　　）`
                                : wordText
                          }
                          style={{ fontSize: Math.round((isShort ? 28 : 34) * fs), fontWeight: 700, color: C.ink, lineHeight: furiLh }}
                        />
                        {isQuiz && started && !answered ? (
                          <span
                            style={{
                              minWidth: isShort ? 38 : 44,
                              height: isShort ? 38 : 44,
                              borderRadius: "50%",
                              background: C.navy,
                              color: "#fff",
                              fontSize: isShort ? 20 : 24,
                              fontWeight: 800,
                              display: "flex",
                              alignItems: "center",
                              justifyContent: "center",
                              flexShrink: 0,
                            }}
                          >
                            {qLeft}
                          </span>
                        ) : null}
                      </div>
                    );
                  })}
                </div>
              ) : null}
              {scene.board.note ? (
                <div
                  data-audit-role="text"
                  data-audit-id="vn-board-note"
                  style={
                    isChalk
                      ? {
                          fontSize: Math.round((isShort ? 26 : 32) * fs),
                          fontWeight: 600,
                          color: "#fef08a",
                          fontFamily: CHALK_FONT,
                          padding: "6px 4px",
                        }
                      : {
                          fontSize: Math.round((isShort ? 24 : 30) * fs),
                          fontWeight: 600,
                          color: C.navySoft,
                          background: C.sun,
                          borderRadius: 16,
                          padding: isShort ? "8px 14px" : "12px 20px",
                        }
                  }
                >
                  <Jp text={scene.board.note} style={{ fontFamily: isChalk ? CHALK_FONT : FONT }} />
                </div>
              ) : null}
            </div>
            {scene.board.analogy ? (
              <div
                style={{
                  background: "rgba(255, 255, 255, 0.94)",
                  borderRadius: 24,
                  padding: 14,
                  boxShadow: SHADOW,
                }}
              >
                <AnalogyArt kind={scene.board.analogy} />
              </div>
            ) : scene.board.image ? (
              <Img src={staticFile(scene.board.image)} style={{ width: 220, height: 180, objectFit: "contain", borderRadius: 20, background: "#fff", padding: 8, boxShadow: SHADOW }} />
            ) : null}
          </div>
        </div>
      ) : null}

      {/* Manga-style speech bubble placed strictly on the upper-left, clear of Izumi on the right */}
      {line.bubble && !choiceOn ? (
        <div
          key={`b-${idx}`}
          style={{
            position: "absolute",
            left: 70,
            top: 102,
            width: 860,
            zIndex: 3,
            background: "#fff",
            borderRadius: 40,
            border: `6px solid ${C.navy}`,
            boxShadow: SHADOW,
            padding: "36px 48px",
            opacity: Math.min(1, boxReveal * 1.4),
            transform: `scale(${0.88 + 0.12 * boxReveal})`,
          }}
        >
          <div style={{ textAlign: "center" }}>
            <div>
              <Jp text={line.bubble.word} style={{ fontSize: 78, fontWeight: 800, color: C.navy }} />
            </div>
            {line.bubble.meaning ? (
              <div style={{ fontSize: 40, fontWeight: 700, color: C.muted, marginTop: 12 }}>{line.bubble.meaning}</div>
            ) : null}
          </div>
          <svg
            width={68}
            height={46}
            viewBox="0 0 68 46"
            style={{ position: "absolute", right: -48, bottom: 38 }}
          >
            <path d="M0 8 L62 28 L0 38 Z" fill="#fff" stroke={C.navy} strokeWidth={6} strokeLinejoin="round" />
            <rect x={-4} y={6} width={12} height={34} fill="#fff" />
          </svg>
        </div>
      ) : null}

      {/* Static vocab callout card: when a board is present, dock in the top-right header badge area so it never overlaps board content */}
      {!choiceOn
        ? scene.lines.flatMap((ln, li) => {
            if (!ln.danmaku?.length) return [];
            const lStart = hasBeats ? beats![li] : li * (talkEnd / n);
            const hasBoardNow = !hideBoard && Boolean(scene.board);
            return ln.danmaku.map((dm, di) => {
              const dur = dm.duration ?? 3.0;
              const start = lStart + di * 0.35;
              const elapsed = t - start;
              if (elapsed < 0 || elapsed > dur) return null;
              const lane = dm.lane ?? (di % 2);
              const cardsBoard = !hideBoard && (scene.board?.style === "cards" || !!scene.board?.document);
              // Speech bubbles own the upper left (70..940 px), so a vocab card docks top right like with a board.
              const dockRight = hasBoardNow || scene.lines.some((l) => l.bubble);
              const top = cardsBoard ? 30 + lane * 86 : dockRight ? 56 + lane * 86 : listenerSprite ? 70 + lane * 90 : 540 + lane * 90;
              const left = cardsBoard ? 1390 : dockRight ? 1130 : listenerSprite ? 520 : 70;
              const alpha =
                elapsed < 0.18
                  ? elapsed / 0.18
                  : elapsed > dur - 0.25
                    ? Math.max(0, (dur - elapsed) / 0.25)
                    : 1;
              const scale = elapsed < 0.18 ? interpolate(elapsed, [0, 0.18], [0.94, 1], { extrapolateLeft: "clamp", extrapolateRight: "clamp" }) : 1;
              return (
                <div
                  key={`dm-${li}-${di}`}
                  style={{
                    position: "absolute",
                    left,
                    top,
                    maxWidth: !hideBoard && (scene.board?.style === "cards" || !!scene.board?.document) ? 500 : dockRight ? 720 : 1030,
                    zIndex: 5,
                    opacity: alpha,
                    transform: `scale(${scale})`,
                    transformOrigin: "left center",
                    display: "inline-flex",
                    alignItems: "center",
                    gap: 14,
                    background: "#ffffff",
                    borderRadius: 20,
                    border: `3px solid ${lane % 2 === 0 ? C.rose : C.sky}`,
                    boxShadow: SHADOW,
                    padding: "12px 24px",
                    whiteSpace: "nowrap",
                  }}
                >
                  <span
                    style={{
                      width: 10,
                      height: 10,
                      borderRadius: "50%",
                      background: lane % 2 === 0 ? C.rose : C.navy,
                      flexShrink: 0,
                    }}
                  />
                  <Jp text={dm.word} style={{ fontSize: 34, fontWeight: 800, color: C.navy }} />
                  <span style={{ fontSize: 28, fontWeight: 700, color: C.muted }}>・</span>
                  <span style={{ fontSize: 28, fontWeight: 700, color: C.ink }}>{dm.meaning}</span>
                </div>
              );
            });
          })
        : null}

      {/* The listener: stands dimmed on the left when no board, or beside the speaker on the right when a board is shown */}
      {!hideSprite && listenerSprite && !isShort ? (
        <VnAvatar
          sprite={listenerSprite}
          frame={frame}
          fps={fps}
          mouth="n"
          opacity={1}
          breath={breath}
          side="left"
          hasBoard={Boolean((scene.board && !hideBoard) || choiceOn)}
          wideBoard={Boolean(scene.board && !hideBoard && (scene.board.style === "cards" || scene.board.document))}
        />
      ) : null}
      {/* Izumi VN sprite shifted right so the left/center stays clear, with full opacity (no ghosting) & lip-sync */}
      {!hideSprite && sprite ? (
        <VnAvatar
          sprite={sprite}
          frame={frame}
          fps={fps}
          mouth={mouth}
          opacity={1}
          breath={breath}
          bob={!choiceOn && talkProgress < 0.97 && !parseIzumiSpec(sprite) ? 1 : 0}
          isShort={isShort}
          hasBoard={Boolean(scene.board && !hideBoard)}
        />
      ) : null}

      {/* Full-width Visual Novel dialogue box across the bottom (stays above Shorts bottom cover in 9:16) */}
      <div
        key={idx}
        data-audit-role="dialogue-box"
        data-audit-id="vn-dialogue-box"
        style={{
          position: "absolute",
          left: isShort ? SHORTS_SAFE.left : 60,
          right: isShort ? SHORTS.coveredRight : 60,
          bottom: isShort ? SHORTS.coveredBottom + 10 : 28,
          minHeight: isShort ? 185 : 215,
          zIndex: 4,
          background: "rgba(255, 255, 255, 0.97)",
          borderRadius: isShort ? 24 : 28,
          border: `4px solid ${C.pink}`,
          boxShadow: SHADOW,
          padding: isShort ? "34px 26px 20px" : "46px 48px 26px",
          textAlign: "center",
          opacity: Math.min(1, boxReveal * 1.4),
          transform: `translateY(${(1 - boxReveal) * 18}px)`,
        }}
      >
        <div
          style={{
            position: "absolute",
            top: isShort ? -22 : -26,
            ...(line.who.includes("いずみ") ? { right: isShort ? 22 : 36 } : { left: isShort ? 22 : 36 }),
            background: C.navy,
            color: "#fff",
            borderRadius: 20,
            padding: isShort ? "4px 20px" : "6px 28px",
            boxShadow: SHADOW,
          }}
        >
          <Jp text={line.who} style={{ fontSize: isShort ? 26 : 34, fontWeight: 800 }} />
        </div>
        {line.vi ? (
          <div
            data-audit-role="text"
            data-audit-id="vn-dialogue-vi"
            style={{
              fontSize: isShort
                ? (line.vi.trim().length > 60 ? 24 : 28)
                : (line.vi.trim().length > 74 ? 40 : line.vi.trim().length > 62 ? 43 : 48),
              fontWeight: 700,
              color: C.ink,
              lineHeight: 1.32,
              textWrap: "balance",
            }}
          >
            {line.vi}
          </div>
        ) : null}
        <div style={{ marginTop: line.vi ? 8 : 0 }}>
          <Jp
            text={line.text}
            auditRole="text"
            auditId="vn-dialogue-jp"
            rtScale={DIALOGUE_RT}
            style={{
              fontSize: isShort
                ? (line.vi ? 24 : 32)
                : line.vi
                  ? (line.text.replace(/\{[^}]+\}|\[\[|\]\]/g, "").length > 44 ? 32 : 36)
                  : 50,
              fontWeight: line.vi ? 600 : 700,
              color: line.vi ? "#1e293b" : C.ink,
              lineHeight: 1.5,
            }}
          />
        </div>
        {/* Subtle reading progress bar at the bottom of the VN box */}
        <div style={{ position: "absolute", left: 28, right: 28, bottom: 10, height: 5, borderRadius: 3, background: C.pinkSoft, overflow: "hidden" }}>
          <div style={{ width: `${talkProgress * 100}%`, height: "100%", background: C.rose, borderRadius: 3 }} />
        </div>
      </div>

      {choiceOn && scene.choice ? (
        <div
          style={{
            position: "absolute",
            left: 70,
            top: 80,
            width: 920,
            background: "#fff",
            borderRadius: 30,
            boxShadow: SHADOW,
            padding: 36,
            opacity: Math.min(1, choiceReveal * 1.4),
            transform: `translateX(${(1 - choiceReveal) * -36}px)`,
          }}
        >
          <Jp text={scene.choice.question} style={{ fontSize: 42, fontWeight: 700, color: C.navy }} />
          {scene.choice.options.map((o, i) => {
            const right = reveal && i === scene.choice!.answer;
            return (
              <div
                key={i}
                style={{
                  marginTop: 16,
                  borderRadius: 20,
                  padding: "16px 24px",
                  fontSize: 40,
                  fontWeight: 700,
                  color: C.ink,
                  background: right ? C.mint : "#fff",
                  border: `3px solid ${right ? "#7fcfb0" : C.pink}`,
                  opacity: reveal && !right ? 0.45 : 1,
                }}
              >
                <Jp text={`${String.fromCharCode(65 + i)}. ${o}`} />
              </div>
            );
          })}
        </div>
      ) : null}
      {ring ? (
        <svg viewBox="0 0 1920 1080" style={{ position: "absolute", inset: 0, width: 1920, height: 1080, pointerEvents: "none" }}>
          <ellipse
            cx={(ring.x + ring.w / 2) * 1920}
            cy={(ring.y + ring.h / 2) * 1080}
            rx={(ring.w / 2) * 1920}
            ry={(ring.h / 2) * 1080}
            fill="none"
            stroke={C.red}
            strokeWidth={9}
            strokeLinecap="round"
            pathLength={1}
            strokeDasharray={1}
            strokeDashoffset={ringDraw}
          />
        </svg>
      ) : null}
    </AbsoluteFill>
  );
};

