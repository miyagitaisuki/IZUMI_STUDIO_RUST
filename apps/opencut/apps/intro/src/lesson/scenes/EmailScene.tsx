import type { ReactNode } from "react";
import { AbsoluteFill, Img, interpolate, spring, staticFile, useCurrentFrame, useVideoConfig } from "remotion";
import { IzumiLayered, buildVnVisemes, parseIzumiSpec } from "../../IzumiLayered";
import { mouthAt } from "../../visemes";
import { Accent } from "../Accent";
import { fitText, fitTextOnNLines } from "../layout-utils";
import { SHORTS } from "../shorts";
import { C, FIRST, FONT, Jp, Pop, SAFE, SHADOW, SHORTS_SAFE, STAGGER, SceneFrame, TONES, useReveal, DIALOGUE_RT } from "../theme";
import { practiceTiming } from "../practice";
import type { DocumentSpec, EmailFieldKey, EmailScene, EmailWindowSpec, ExamplesScene, PracticeScene, ChartScene, CompareScene, DialogueScene, GrammarScene, ImageScene, KeywordScene, TitleScene, Tone, VnScene } from "../types";
import { at, hasFuriLayout, scaleOf, type P } from "./shared";

export const EmailWindow: React.FC<{
  spec: EmailWindowSpec;
  compact?: boolean;
  activeLineIdx?: number;
  vertical?: boolean;
  fontScale?: number;
  cueOffset?: number;
}> = ({
  spec,
  compact = false,
  activeLineIdx,
  vertical = false,
  fontScale = 1,
  cueOffset = 0,
}) => {
  const focus = spec.focus?.toLowerCase();
  const headerFields: { key: EmailFieldKey; label: string; value?: string; tone: Tone; icon: string }[] = [
    { key: "to", label: "TO", value: spec.to, tone: "sky", icon: "📨" },
    { key: "cc", label: "CC", value: spec.cc, tone: "mint", icon: "👥" },
    { key: "bcc", label: "BCC", value: spec.bcc, tone: "pink", icon: "🔒" },
    { key: "subject", label: "件{けん}名{めい}", value: spec.subject, tone: "sun", icon: "✨" },
    { key: "attachment", label: "添{てん}付{ぷ}", value: spec.attachment, tone: "pink", icon: "📎" },
  ];
  const visibleFields = headerFields.filter((f) => f.value !== undefined);
  const bodyFocused = focus === "body";
  const sigFocused = focus === "signature";
  const isTight = compact || vertical;
  const twoColHeader = !isTight && visibleFields.length > 2;

  // Normalize item.atLine: authors may pass 0-based scene line index OR absolute script cue index.
  const normAtLine = (atLine?: number): number | undefined => {
    if (atLine === undefined) return undefined;
    return atLine >= cueOffset && cueOffset > 0 ? atLine - cueOffset : atLine;
  };
  let activeBodyIdx = -1;
  if (activeLineIdx !== undefined) {
    spec.body.forEach((b, bi) => {
      if (typeof b !== "string") {
        const rel = normAtLine(b.atLine);
        if (rel !== undefined && activeLineIdx >= rel) activeBodyIdx = bi;
      }
    });
  }
  const hasAnyAtLine = spec.body.some((b) => typeof b !== "string" && b.atLine !== undefined);

  return (
    <div
      data-audit-role="board"
      data-audit-id="email-window"
      style={{
        width: isTight ? "100%" : 1320,
        background: "#ffffff",
        borderRadius: isTight ? 22 : 28,
        border: "4px solid #38bdf8",
        boxShadow: "0 20px 44px rgba(14, 116, 144, 0.18), 0 4px 12px rgba(15, 23, 42, 0.08)",
        overflow: "hidden",
        display: "flex",
        flexDirection: "column",
      }}
    >
      {/* Vibrant macOS-style Email Client Top Bar */}
      <div
        style={{
          background: "linear-gradient(90deg, #0284c7 0%, #2563eb 52%, #7c3aed 100%)",
          padding: isTight ? "8px 16px" : "10px 22px",
          display: "flex",
          alignItems: "center",
          justifyContent: "space-between",
        }}
      >
        <div style={{ display: "flex", alignItems: "center", gap: 10, minWidth: 0 }}>
          <span style={{ width: 14, height: 14, borderRadius: "50%", background: "#fb7185", border: "2px solid #fff", flexShrink: 0 }} />
          <span style={{ width: 14, height: 14, borderRadius: "50%", background: "#facc15", border: "2px solid #fff", flexShrink: 0 }} />
          <span style={{ width: 14, height: 14, borderRadius: "50%", background: "#4ade80", border: "2px solid #fff", flexShrink: 0 }} />
          <span style={{ marginLeft: 8, fontSize: Math.round((isTight ? 22 : 28) * fontScale), fontWeight: 800, color: "#ffffff", letterSpacing: 0.3, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
            ✉️ <Jp text={spec.windowTitle ?? "ビジネスメール — 基本{きほん}の書式{しょしき}"} style={{ color: "#ffffff" }} />
          </span>
        </div>
        {!vertical ? (
          <div
            style={{
              background: "rgba(255, 255, 255, 0.22)",
              borderRadius: 999,
              padding: "3px 16px",
              fontSize: compact ? 18 : 22,
              fontWeight: 800,
              color: "#fef08a",
              flexShrink: 0,
            }}
          >
            <Jp text="送信{そうしん}準備{じゅんび} OK ✨" style={{ color: "#fef08a" }} />
          </div>
        ) : null}
      </div>

      {/* Main Email Body + Optional Callout Card (bottom in 9:16 vertical mode, side in 16:9) */}
      <div style={{ display: "flex", flexDirection: vertical ? "column" : "row", alignItems: "stretch", gap: isTight ? 12 : 16, padding: isTight ? "10px 14px" : "12px 20px" }}>
        <div style={{ flex: 1, display: "flex", flexDirection: "column", gap: compact ? 6 : 8, minWidth: 0 }}>
          {/* Header Fields: TO, CC, BCC, 件名, 添付 */}
          <div
            style={{
              display: "grid",
              gridTemplateColumns: twoColHeader ? "1fr 1fr" : "1fr",
              gap: compact ? 6 : 8,
            }}
          >
            {visibleFields.map((f, idx) => {
              const isFocus = focus === f.key || (activeLineIdx !== undefined && activeBodyIdx < 0 && f.key === "subject");
              const tone = TONES[f.tone];
              const badge = spec.badges?.[f.key];
              return (
                <Pop key={f.key} at={0.1 + idx * 0.1} from="left">
                  <div
                    data-audit-role="text"
                    data-audit-id={`email-field-${f.key}`}
                    style={{
                      display: "flex",
                      alignItems: "center",
                      gap: 10,
                      padding: compact ? "5px 12px" : "6px 14px",
                      borderRadius: 14,
                      background: isFocus ? "#fef9c3" : C.cream,
                      border: isFocus ? "3px solid #f59e0b" : `2px solid ${tone.line}`,
                      boxShadow: isFocus ? "0 6px 16px rgba(245, 158, 11, 0.22)" : "none",
                    }}
                  >
                    {badge ? (
                      <span
                        style={{
                          background: "linear-gradient(135deg, #f43f5e, #fb923c)",
                          color: "#fff",
                          borderRadius: 999,
                          padding: "2px 10px",
                          fontSize: compact ? 18 : 22,
                          fontWeight: 800,
                          flexShrink: 0,
                        }}
                      >
                        {badge}
                      </span>
                    ) : null}
                    <span
                      style={{
                        minWidth: compact ? 84 : 100,
                        background: tone.bg,
                        color: C.navy,
                        borderRadius: 10,
                        padding: "2px 10px",
                        fontSize: compact ? 20 : 24,
                        fontWeight: 800,
                        textAlign: "center",
                        border: `2px solid ${tone.line}`,
                        flexShrink: 0,
                      }}
                    >
                      {f.icon} <Jp text={f.label} />
                    </span>
                    <Jp
                      text={f.value!}
                      style={{
                        fontSize: compact ? 26 : 32,
                        fontWeight: isFocus || f.key === "subject" ? 800 : 700,
                        color: C.ink,
                        overflow: "hidden",
                        textOverflow: "ellipsis",
                        whiteSpace: "nowrap",
                      }}
                    />
                  </div>
                </Pop>
              );
            })}
          </div>

          {/* Email Text Body (本文) */}
          <div
            style={{
              background: bodyFocused ? "#fffbeb" : "#ffffff",
              borderRadius: 16,
              border: bodyFocused ? "3px solid #f59e0b" : "3px solid #bae6fd",
              padding: compact ? "8px 14px" : "10px 18px",
              display: "flex",
              flexDirection: "column",
              gap: compact ? 5 : 6,
              position: "relative",
            }}
          >
            {spec.badges?.body ? (
              <div
                style={{
                  position: "absolute",
                  right: 14,
                  top: 8,
                  background: "linear-gradient(135deg, #0ea5e9, #6366f1)",
                  color: "#fff",
                  borderRadius: 999,
                  padding: "3px 14px",
                  fontSize: compact ? 18 : 22,
                  fontWeight: 800,
                  zIndex: 2,
                }}
              >
                {spec.badges.body}
              </div>
            ) : null}
            {spec.body.map((b, bi) => {
              const item = typeof b === "string" ? { text: b } : b;
              const relAt = normAtLine(item.atLine);
              const isRowActive =
                (item.tag && focus === item.tag.toLowerCase()) ||
                (activeBodyIdx >= 0 && (bi === activeBodyIdx || (relAt !== undefined && normAtLine((spec.body[activeBodyIdx] as { atLine?: number })?.atLine) === relAt)));
              const lineReached = !hasAnyAtLine || activeLineIdx === undefined || relAt === undefined || activeLineIdx >= relAt;
              const bTone = item.tone ? TONES[item.tone] : undefined;
              const availW = vertical ? SHORTS_SAFE.width - 120 : compact ? 780 : spec.callout ? 780 : 1140;
              const maxFs = Math.round((isRowActive ? (compact ? 36 : 42) : (compact ? 32 : 36)) * fontScale);
              const minFs = vertical ? 24 : 34;
              return (
                <div
                  key={bi}
                  data-audit-role="text"
                  data-audit-id={`email-body-${bi}`}
                  style={{
                    display: "flex",
                    alignItems: "baseline",
                    gap: 12,
                    padding: item.tag || isRowActive ? "6px 12px" : "2px 6px",
                    borderRadius: 12,
                    background: isRowActive ? "#fef08a" : bTone ? bTone.bg : "transparent",
                    border: isRowActive ? "3px solid #f59e0b" : bTone ? `2px solid ${bTone.line}` : "none",
                    opacity: lineReached ? 1 : 0.42,
                    transform: isRowActive ? "scale(1.015)" : "none",
                    transformOrigin: "left center",
                    boxShadow: isRowActive ? "0 8px 20px rgba(245, 158, 11, 0.22)" : "none",
                  }}
                >
                  {item.tag ? (
                    <span
                      style={{
                        background: isRowActive ? C.red : C.navy,
                        color: "#ffffff",
                        borderRadius: 8,
                        padding: "2px 10px",
                        fontSize: compact ? 22 : 24,
                        fontWeight: 800,
                        flexShrink: 0,
                      }}
                    >
                      {item.tag}
                    </span>
                  ) : null}
                  <Jp
                    text={item.text}
                    style={{
                      fontSize: fitTextOnNLines({
                        text: item.text,
                        withinWidth: availW,
                        maxLines: 2,
                        fontFamily: FONT,
                        fontWeight: isRowActive ? 800 : 700,
                        maxFontSize: maxFs,
                        minFontSize: minFs,
                      }).fontSize,
                      fontWeight: isRowActive ? 800 : 700,
                      color: C.ink,
                      lineHeight: 1.42,
                    }}
                  />
                </div>
              );
            })}

            {/* Signature Block (署名) */}
            {spec.signature?.length ? (
              <div
                data-audit-role="text"
                data-audit-id="email-signature"
                style={{
                  marginTop: 4,
                  padding: compact ? "6px 12px" : "8px 16px",
                  borderRadius: 14,
                  background: sigFocused ? "#ecfdf5" : "#f1f5f9",
                  border: sigFocused ? "3px solid #10b981" : "2px dashed #94a3b8",
                  display: "flex",
                  flexDirection: "column",
                  gap: 2,
                  position: "relative",
                }}
              >
                {spec.badges?.signature ? (
                  <span
                    style={{
                      position: "absolute",
                      right: 12,
                      top: 6,
                      background: "linear-gradient(135deg, #10b981, #059669)",
                      color: "#fff",
                      borderRadius: 999,
                      padding: "2px 12px",
                      fontSize: compact ? 18 : 20,
                      fontWeight: 800,
                    }}
                  >
                    {spec.badges.signature}
                  </span>
                ) : null}
                {spec.signature.map((s, si) => (
                  <Jp
                    key={si}
                    text={s}
                    style={{
                      fontSize: compact ? 24 : 28,
                      fontWeight: sigFocused ? 800 : 700,
                      color: "#334155",
                      lineHeight: 1.35,
                    }}
                  />
                ))}
              </div>
            ) : null}
          </div>
        </div>

        {/* Optional Callout Card (Bad vs Good / Pro Tip) */}
        {spec.callout ? (
          <Pop at={0.35} from={vertical ? "up" : "right"} style={{ width: vertical ? "100%" : compact ? 340 : 390, flexShrink: 0, display: "flex" }}>
            <div
              data-audit-role="text"
              data-audit-id="email-callout"
              style={{
                width: "100%",
                background: "linear-gradient(180deg, #fffbeb 0%, #fef3c7 100%)",
                borderRadius: vertical ? 18 : 24,
                border: "4px solid #f59e0b",
                padding: vertical ? "12px 14px" : compact ? "14px 16px" : "18px 20px",
                display: "flex",
                flexDirection: "column",
                justifyContent: "center",
                gap: vertical ? 10 : 12,
                boxShadow: SHADOW,
              }}
            >
              {spec.callout.badge ? (
                <div
                  style={{
                    alignSelf: "flex-start",
                    background: "#d97706",
                    color: "#fff",
                    borderRadius: 999,
                    padding: "4px 16px",
                    fontSize: compact ? 22 : 26,
                    fontWeight: 800,
                  }}
                >
                  💡 <Jp text={spec.callout.badge} style={{ color: "#fff" }} />
                </div>
              ) : null}
              {spec.callout.bad ? (
                <div style={{ background: "#ffe4e6", borderRadius: 16, padding: "10px 14px", border: "3px solid #fb7185" }}>
                  <div style={{ fontSize: 22, fontWeight: 800, color: "#be123c" }}>
                    ❌ <Jp text="Chưa tốt (NG)" style={{ color: "#be123c" }} />
                  </div>
                  <Jp text={spec.callout.bad} style={{ fontSize: compact ? 26 : 30, fontWeight: 700, color: "#881337" }} />
                </div>
              ) : null}
              {spec.callout.good ? (
                <div style={{ background: "#d1fae5", borderRadius: 16, padding: "10px 14px", border: "3px solid #34d399" }}>
                  <div style={{ fontSize: 22, fontWeight: 800, color: "#047857" }}>
                    ⭕ <Jp text="Nên viết (OK!)" style={{ color: "#047857" }} />
                  </div>
                  <Jp text={spec.callout.good} style={{ fontSize: compact ? 26 : 30, fontWeight: 800, color: "#065f46" }} />
                </div>
              ) : null}
              {spec.callout.note ? (
                <div style={{ fontSize: compact ? 24 : 28, fontWeight: 700, color: C.navy, lineHeight: 1.4 }}>
                  <Jp text={spec.callout.note} />
                </div>
              ) : null}
            </div>
          </Pop>
        ) : null}
      </div>
    </div>
  );
};

/** Virtual camera + red circle for a whole frame: zoom while the focus pans, and draw a ring around the error. */
const CameraRing: React.FC<{ camera?: { scale: number; from: number; to: number }; ring?: { x: number; y: number; w: number; h: number; at?: number }; duration: number; children: ReactNode }> = ({ camera, ring, duration, children }) => {
  const t = useCurrentFrame() / useVideoConfig().fps;
  const opt = { extrapolateLeft: "clamp", extrapolateRight: "clamp" } as const;
  const pan = camera ? interpolate(t, [0, Math.max(0.5, duration)], [camera.from, camera.to], opt) : 0.5;
  const scale = camera ? interpolate(t, [0, Math.max(0.5, duration)], [1, camera.scale], opt) : 1;
  const at = ring?.at ?? 1;
  const draw = ring ? interpolate(t, [at, at + 1], [1, 0], opt) : 0;
  return (
    <AbsoluteFill>
      <div style={{ position: "absolute", inset: 0, transformOrigin: `${pan * 100}% 50%`, transform: `scale(${scale})` }}>
        {children}
        {ring ? (
          <svg viewBox="0 0 1920 1080" style={{ position: "absolute", inset: 0, width: 1920, height: 1080, pointerEvents: "none" }}>
            <ellipse cx={(ring.x + ring.w / 2) * 1920} cy={(ring.y + ring.h / 2) * 1080} rx={(ring.w / 2) * 1920} ry={(ring.h / 2) * 1080} fill="none" stroke={C.red} strokeWidth={9} strokeLinecap="round" pathLength={1} strokeDasharray={1} strokeDashoffset={draw} />
          </svg>
        ) : null}
      </div>
    </AbsoluteFill>
  );
};

export const Email: React.FC<P<EmailScene> & { beats?: number[]; length?: number; cueOffset?: number }> = ({
  scene,
  duration,
  beats,
  length,
  cueOffset = 0,
}) => {
  const frame = useCurrentFrame();
  const { fps, width, height } = useVideoConfig();
  const isShort = width < height || scene.layout?.callout_position === "bottom";
  const fs = scaleOf(scene);
  const t = frame / fps;
  let activeLineIdx = 0;
  if (Array.isArray(beats) && beats.length > 0) {
    for (let i = 0; i < beats.length; i++) {
      if (t >= beats[i] - 0.05) activeLineIdx = i;
    }
  } else if (Number.isFinite(length ?? duration)) {
    const span = Math.max(1, (scene.until_cue ?? scene.cue) - scene.cue + 1);
    const total = Math.max(1, length ?? duration);
    activeLineIdx = Math.min(span - 1, Math.floor((t / total) * span));
  }
  return (
    <CameraRing camera={scene.camera} ring={scene.ring} duration={duration}>
      <SceneFrame duration={duration} title={scene.title}>
        <EmailWindow spec={scene} vertical={isShort} fontScale={fs} activeLineIdx={activeLineIdx} cueOffset={cueOffset} />
      </SceneFrame>
    </CameraRing>
  );
};

