import { cardWindow, translationShown } from "./short-cards.ts";
import type { CSSProperties } from "react";
import { AbsoluteFill, Img, Sequence, interpolate, staticFile, useCurrentFrame, useVideoConfig } from "remotion";

import { DomAuditProbe } from "./DomAudit";
import { InkBlackboard, type InkLayerProps } from "./InkBlackboard";
import { shortPracticeTiming } from "./practice";
import { Backdrop, C, EASE_OUT, FONT, Jp, Pop, SHADOW, TONES } from "./theme";
import { SHORT_BOARD_RECT, SHORTS } from "./shorts";
import type { Tone } from "./types";

/** Glass panel: a light translucent white with a soft blur and a thin rim, easy to read on any background. */
const GLASS: CSSProperties = {
  /* the frosted layer is the full-frame overlay (see Short), so each panel only carries a rim and a shadow */
  background: "transparent",
  border: "1px solid rgba(255, 255, 255, 0.6)",
  boxShadow: "0 6px 24px rgba(15, 23, 42, 0.12)",
};

export type ShortProps = {
  /** Length in seconds (under 60 for a Short). */
  duration: number;
  /** Background picture under `public/` for the grammar part (a school scene). Absent: the soft IMEJI backdrop. */
  background?: string;
  title: string;
  badge?: string;
  parts: { text: string; label?: string; tone?: Tone }[];
  join?: "+" | "→";
  note?: string;
  /** Examples; `at` is when its sentence starts being read, in seconds. */
  items: { text: string; translation?: string; picture?: string; at: number }[];
  footer?: string;
  /** A practice question after the examples: shown full screen from `at` for `length` seconds. */
  practice?: {
    question: string;
    options: string[];
    answer: number;
    explain?: string;
    think: number;
    at: number;
    length: number;
    /** When the question has been read, in seconds from `at`. */
    questionEndSec?: number;
  };
  /** Visual novel cards after the grammar part: each covers [start, end) on the clip's timeline. */
  vn?: ShortVn[];
  /** Start time (seconds) of the grammar part on the clip's timeline. */
  grammarAt?: number;
  /** line_cut ink layers drawn on a safe-zone blackboard during the grammar part. */
  ink?: InkLayerProps;
  /** When true, runs DomAuditProbe for `lesson.ts check --audit-mode`. */
  auditMode?: boolean;
};

export type ShortVn = {
  start: number;
  end: number;
  background?: string;
  sprite: string;
  lines: { who: string; text: string; vi?: string; sprite?: string; at: number }[];
};

/** A vertical 1080x1920 clip about one grammar point: the pattern, its examples as they are read,
 *  then (when given) one practice question with its countdown and answer. */
export const Short: React.FC<ShortProps> = ({ duration, background, title, badge, parts, join = "+", note, items, footer, practice, vn, grammarAt = 0, ink, auditMode }) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const sec = frame / fps;
  const bgScale = interpolate(sec, [0, Math.max(1, duration)], [1, 1.06], { extrapolateRight: "clamp", easing: EASE_OUT });
  const current = items.reduce((cur, it, i) => (sec >= it.at ? i : cur), -1);
  const tones = ["pink", "sky", "mint", "sun", "navy"] as const;
  const inPractice = practice !== undefined && sec >= practice.at;
  const vnScene = vn?.find((v) => sec >= v.start && sec < v.end);
  const hasInk = Boolean(ink?.inks?.length || ink?.marks?.length || ink?.kanjis?.length);
  return (
    <AbsoluteFill data-audit-root="true" style={{ fontFamily: FONT }}>
      {/* the Backdrop's wash would sit over a visual novel scene: only behind the grammar part.
          A background picture (a school scene) is the glass's backdrop when given. */}
      {vnScene ? null : background ? (
        <>
          <Img src={staticFile(background)} style={{ position: "absolute", left: 0, top: 0, width: "100%", height: "100%", objectFit: "cover", transform: `scale(${bgScale})` }} />
          {/* one frosted white layer over the whole frame, so the text sits on a clean surface */}
          <AbsoluteFill style={{ background: "rgba(255, 255, 255, 0.6)", backdropFilter: "blur(30px)", WebkitBackdropFilter: "blur(30px)" }} />
        </>
      ) : (
        <Backdrop />
      )}
      {/* the top and bottom covers of the Shorts interface: see shorts.ts */}
      {vnScene ? (
        <VnCard scene={vnScene} sec={sec} />
      ) : inPractice && practice ? (
        <PracticeCard practice={practice} t={sec - practice.at} />
      ) : hasInk && ink ? (
        <Sequence from={Math.round(grammarAt * fps)}>
          <InkBlackboard inks={ink.inks} marks={ink.marks} kanjis={ink.kanjis} width={SHORTS.width} height={SHORTS.height} board={SHORT_BOARD_RECT} />
        </Sequence>
      ) : (
        <div
          data-audit-role="board"
          data-audit-id="short-grammar-column"
          style={{
            position: "absolute",
            left: SHORTS.margin,
            right: SHORTS.coveredRight,
            top: SHORTS.contentTop,
            bottom: 360,
            display: "flex",
            flexDirection: "column",
            justifyContent: "space-between",
            gap: 24,
          }}
        >
          <Pop at={0.1} from="left">
            <div style={{ ...GLASS, background: "rgba(255, 255, 255, 0.9)", borderRadius: 40, padding: "22px 28px", display: "flex", alignItems: "center", gap: 24 }}>
              {badge ? (
                <div style={{ width: 112, height: 112, borderRadius: "50%", background: `linear-gradient(135deg, ${C.rose}, ${C.pink})`, color: "#fff", fontSize: 48, fontWeight: 800, display: "flex", alignItems: "center", justifyContent: "center", boxShadow: SHADOW, flexShrink: 0 }}>
                  {badge}
                </div>
              ) : null}
              <Jp text={title} auditRole="text" auditId="short-title" style={{ fontSize: 68, fontWeight: 800, color: C.navy, lineHeight: 1.25 }} />
            </div>
          </Pop>
          <div style={{ display: "flex", alignItems: "center", gap: 18, flexWrap: "wrap", justifyContent: "center" }}>
            {parts.map((p, i) => {
              const tone = TONES[p.tone ?? tones[i % tones.length]];
              return (
                <div key={i} style={{ display: "flex", alignItems: "center", gap: 18 }}>
                  <Pop at={0.5 + i * 0.35} from="scale">
                    <div style={{ display: "flex", flexDirection: "column", alignItems: "center", gap: 8 }}>
                      <div data-audit-role="text" data-audit-id={`short-part-${i}`} style={{ ...GLASS, background: tone.bg, color: tone.fg, borderRadius: 32, padding: "18px 34px", border: `3px solid ${tone.line}` }}>
                        <Jp text={p.text} style={{ fontSize: 60, fontWeight: 800 }} />
                      </div>
                      {p.label ? <Jp text={p.label} style={{ fontSize: 30, fontWeight: 700, color: C.navySoft }} /> : null}
                    </div>
                  </Pop>
                  {i < parts.length - 1 ? <span style={{ fontSize: 54, fontWeight: 800, color: C.navySoft }}>{join}</span> : null}
                </div>
              );
            })}
          </div>
          {note ? (
            <Pop at={0.8 + parts.length * 0.35}>
              <div data-audit-role="text" data-audit-id="short-note" style={{ ...GLASS, background: "rgba(255, 255, 255, 0.9)", borderRadius: 30, padding: "16px 28px", textAlign: "center", fontSize: 38, fontWeight: 700, color: C.navySoft, lineHeight: 1.55 }}>
                <Jp text={note} />
              </div>
            </Pop>
          ) : null}
          <div style={{ display: "flex", flexDirection: "column", gap: 28, marginTop: "auto" }}>
            {cardWindow(items.map((it) => it.at), sec).map((i) => {
              const it = items[i];
              return (
              <div key={i} style={{ visibility: sec >= it.at - 0.05 ? "visible" : "hidden" }}>
                <Pop at={it.at} from="right">
                  <div
                    data-audit-role="text"
                    data-audit-id={`short-item-${i}`}
                    style={{
                      ...GLASS,
                      background: i === current ? "rgba(255, 255, 255, 0.97)" : "rgba(255, 255, 255, 0.9)",
                      display: "flex",
                      borderRadius: 36,
                      overflow: "hidden",
                      border: `4px solid ${i === current ? C.rose : C.pink}`,
                      minHeight: 300,
                    }}
                  >
                    {it.picture ? <Img src={staticFile(it.picture)} style={{ width: 320, minHeight: 300, objectFit: "cover", flexShrink: 0 }} /> : null}
                    <div style={{ padding: "24px 30px", display: "flex", flexDirection: "column", justifyContent: "center", gap: 12, minWidth: 0 }}>
                      <Jp text={it.text} style={{ fontSize: 50, fontWeight: 800, color: C.navy, lineHeight: 1.55 }} />
                      {it.translation ? <span style={{ fontSize: 38, fontWeight: 700, color: C.navySoft, visibility: translationShown(it.at, sec) ? "visible" : "hidden" }}>{it.translation}</span> : null}
                    </div>
                  </div>
                </Pop>
              </div>
              );
            })}
          </div>
        </div>
      )}
      {footer && !inPractice && !vnScene ?<div data-audit-role="text" data-audit-id="short-footer" style={{ position: "absolute", left: 0, right: 0, bottom: SHORTS.footerBottom, textAlign: "center", fontSize: 32, fontWeight: 700, color: C.navySoft }}>{footer}</div> : null}
      {auditMode ? <DomAuditProbe aspect="9:16" template={vnScene ? "vn" : inPractice ? "practice" : "grammar"} /> : null}
    </AbsoluteFill>
  );
};

/** Avatars of the Fumi and Hana characters, by the name on the line. */
const AVATARS: [string, string][] = [["ふみ", "avatars/chars/fumi.png"], ["はな", "avatars/chars/hana.png"]];

/** A visual novel card: a school background, Izumi standing on the right, the lines in a text box positioned lower to avoid an empty bottom floor. */
const VnCard: React.FC<{ scene: ShortVn; sec: number }> = ({ scene, sec }) => {
  const idx = scene.lines.reduce((cur, ln, i) => (sec >= ln.at ? i : cur), 0);
  const line = scene.lines[idx];
  const activeSprite = line.sprite ?? scene.sprite;
  const avatar = AVATARS.find(([name]) => line.who.includes(name))?.[1];
  return (
    <AbsoluteFill>
      {scene.background ? <Img src={staticFile(scene.background)} style={{ position: "absolute", left: 0, top: 0, width: "100%", height: "100%", objectFit: "cover" }} /> : null}
      {/* the Pop wrapper gets a transform, which would make it the box's containing block: fill the frame instead */}
      <Pop key={idx} at={line.at} from="scale" style={{ position: "absolute", left: 0, right: 0, top: 0, bottom: 0 }}>
        <div style={{ position: "absolute", left: 48, right: SHORTS.coveredRight - 36, bottom: 260, display: "flex", flexDirection: "column", alignItems: "center" }}>
          <Img
            src={staticFile(activeSprite)}
            style={{
              width: "auto",
              maxWidth: 960,
              maxHeight: 920,
              objectFit: "contain",
              marginBottom: activeSprite.includes("Izumi_beach") ? -160 : -50,
              zIndex: 1,
              pointerEvents: "none",
            }}
          />
          <div style={{ width: "100%", zIndex: 2, background: "rgba(255, 255, 255, 0.97)", borderRadius: 36, border: `4px solid ${C.pink}`, boxShadow: SHADOW, padding: "34px 40px", display: "flex", flexDirection: "column", gap: 18 }}>
            <div style={{ display: "flex", alignItems: "center", gap: 18 }}>
              {avatar ? <Img src={staticFile(avatar)} style={{ width: 92, height: 92, borderRadius: "50%", border: `4px solid ${C.pink}`, objectFit: "cover" }} /> : null}
              <Jp text={line.who} style={{ fontSize: 46, fontWeight: 800, color: C.navySoft }} />
            </div>
            <Jp text={line.text} style={{ fontSize: 56, fontWeight: 800, color: C.navy, lineHeight: 1.55 }} />
            {line.vi ? <div style={{ fontSize: 40, fontWeight: 700, color: C.navySoft, lineHeight: 1.4 }}>{line.vi}</div> : null}
          </div>
        </div>
      </Pop>
    </AbsoluteFill>
  );
};

/** The practice question, full screen: choices pop in, a countdown runs, then the right one turns green. */
const PracticeCard: React.FC<{ practice: NonNullable<ShortProps["practice"]>; t: number }> = ({ practice, t }) => {
  const { countFrom, reveal } = shortPracticeTiming(practice);
  const shown = t >= reveal;
  const remaining = Math.max(0, Math.ceil(reveal - t));
  // Pop times are on the clip's own timeline; t is measured from the start of this card.
  const base = practice.at;
  return (
    <div style={{ position: "absolute", left: SHORTS.practiceMargin, right: SHORTS.coveredRight, top: SHORTS.practiceTop, display: "flex", flexDirection: "column", gap: 40 }}>
      <Pop at={base} from="scale">
        <div style={{ alignSelf: "center", background: TONES.sky.bg, color: TONES.sky.fg, borderRadius: 30, padding: "12px 40px", border: `4px solid ${TONES.sky.line}`, boxShadow: SHADOW }}>
          <Jp text="Luyện tập" style={{ fontSize: 40, fontWeight: 800 }} />
        </div>
      </Pop>
      <Pop at={base + 0.2} from="scale">
        <div style={{ background: "#fff", borderRadius: 36, padding: "40px 46px", boxShadow: SHADOW, border: `4px solid ${C.pink}` }}>
          <Jp text={practice.question} style={{ fontSize: 52, fontWeight: 800, color: C.navy, lineHeight: 1.6 }} />
        </div>
      </Pop>
      <div style={{ display: "flex", flexDirection: "column", gap: 26 }}>
        {practice.options.map((opt, i) => {
          const right = shown && i === practice.answer;
          const at = 0.35 + 0.45 * (i + 1);
          const tone = right ? TONES.mint : TONES.pink;
          return (
            <div key={i} style={{ visibility: t >= at - 0.05 ? "visible" : "hidden" }}>
              <Pop at={base + at} from="right">
                <div style={{ display: "flex", alignItems: "center", gap: 26, background: tone.bg, color: tone.fg, borderRadius: 28, padding: "22px 34px", border: `4px solid ${tone.line}`, boxShadow: SHADOW }}>
                  <span style={{ fontSize: 46, fontWeight: 800, color: C.navySoft }}>{String.fromCharCode(65 + i)}</span>
                  <Jp text={opt} style={{ fontSize: 46, fontWeight: 700 }} />
                  {right ? <span style={{ marginLeft: "auto", fontSize: 60, fontWeight: 800, color: C.check }}>✓</span> : null}
                </div>
              </Pop>
            </div>
          );
        })}
      </div>
      <div style={{ textAlign: "center", fontSize: 120, fontWeight: 800, color: C.navySoft, minHeight: 130 }}>
        {t >= countFrom && !shown ? remaining : ""}
      </div>
      {shown && practice.explain ? (
        <Pop at={base + reveal} from="scale">
          <div style={{ textAlign: "center", fontSize: 38, fontWeight: 700, color: C.navySoft, lineHeight: 1.6 }}>
            <Jp text={practice.explain} style={{ fontSize: 38, fontWeight: 700, color: C.navySoft }} />
          </div>
        </Pop>
      ) : null}
    </div>
  );
};
