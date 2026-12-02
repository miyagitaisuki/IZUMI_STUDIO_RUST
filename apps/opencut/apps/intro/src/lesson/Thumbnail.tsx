import { AbsoluteFill, Img, staticFile } from "remotion";

import { BusinessThumbnail } from "./BusinessThumbnail";
import { TryN2Thumbnail } from "./TryN2Thumbnail";
import { Backdrop, C, FONT, Jp, SHADOW } from "./theme";

export type ThumbnailExample = {
  jp: string;
  vi?: string;
};

export type ThumbnailProps = {
  /** Legacy/fallback title: `第{だい}5課{か}`. */
  title?: string;
  /** Legacy/fallback subtitle (Vietnamese). */
  subtitle?: string;
  /** Legacy round badge: `N5`. */
  badge?: string;
  /** Legacy top tag: `Minna no Nihongo`. */
  tag?: string;
  /** Legacy chibi pose path relative to public/. */
  pose?: string;
  /** New Hybrid layout: e.g. "BÀI 15". */
  lessonLabel?: string;
  /** New Hybrid layout: e.g. "Minna no Nihongo". */
  seriesLabel?: string;
  /** New Hybrid layout: short Vietnamese topic, e.g. "Xin Phép & Cấm Đoán". */
  topic?: string;
  /** New Hybrid layout: grammar pattern on the red ribbon, e.g. "〜てもいいです". */
  ribbon?: string;
  /** New Hybrid layout: up to 3 chalk examples on the chalkboard. */
  examples?: ThumbnailExample[];
  /** Background template image relative to public/. Defaults to "thumbnail-template.png". */
  templateBg?: string;
  /** True for 9:16 YouTube Shorts thumbnail (1080x1920). */
  short?: boolean;
  /** "business": mẫu loạt 【ビジネス日本語】; "try-n2": mẫu loạt TRY! N2 (4 góc chữ + cô Izumi yukata ở giữa). */
  layout?: "business" | "try-n2";
  background?: string;
  seriesLines?: string[];
  lessonLines?: string[];
  jpLines?: string[];
  viLines?: string[];
};

const business = (props: ThumbnailProps, short: boolean) =>
  props.layout === "business" && props.background && props.jpLines ? (
    <BusinessThumbnail background={props.background} jpLines={props.jpLines} viLines={props.viLines ?? []} short={short} />
  ) : null;

const tryN2 = (props: ThumbnailProps, short: boolean) =>
  props.layout === "try-n2" && props.background && props.lessonLines && props.jpLines ? (
    <TryN2Thumbnail
      background={props.background}
      seriesLines={props.seriesLines}
      lessonLines={props.lessonLines}
      jpLines={props.jpLines}
      viLines={props.viLines ?? []}
      short={short}
    />
  ) : null;

const stripFurigana = (s: string) => s.replace(/\{[^}]*\}/g, "");

const fitFontSize = (text: string, maxWidthPx: number, maxPx: number, minPx: number, factor = 0.62) => {
  const len = Math.max(1, [...text].length);
  return Math.max(minPx, Math.min(maxPx, Math.floor(maxWidthPx / (len * factor))));
};

/** Chalkboard ribbon SVG matching the teacher's reference thumbnail. */
const RedRibbon: React.FC<{ text: string }> = ({ text }) => {
  const clean = stripFurigana(text);
  const size = fitFontSize(clean, 430, 58, 30, 0.78);
  return (
    <div style={{ position: "relative", width: 550, height: 102, display: "flex", alignItems: "center", justifyContent: "center" }}>
      <svg viewBox="0 0 560 96" width="550" height="102" style={{ position: "absolute", inset: 0, filter: "drop-shadow(0 6px 10px rgba(0,0,0,0.5))" }}>
        <path d="M12 24 L82 28 L82 82 L12 78 L34 51 Z" fill="#a82020" stroke="#4a0d0d" strokeWidth="3" strokeLinejoin="round" />
        <path d="M548 24 L478 28 L478 82 L548 78 L526 51 Z" fill="#a82020" stroke="#4a0d0d" strokeWidth="3" strokeLinejoin="round" />
        <polygon points="62,72 82,82 82,70" fill="#5e0f0f" />
        <polygon points="498,72 478,82 478,70" fill="#5e0f0f" />
        <path d="M58 10 Q280 2 502 10 L492 74 Q280 66 68 74 Z" fill="#d93838" stroke="#ffe4e4" strokeWidth="3" strokeLinejoin="round" />
        <path d="M64 16 Q280 8 496 16" fill="none" stroke="#ff9b9b" strokeWidth="2" opacity="0.55" />
      </svg>
      <div
        style={{
          position: "relative",
          zIndex: 1,
          marginTop: -12,
          color: "#ffffff",
          fontSize: size,
          fontWeight: 900,
          letterSpacing: 1,
          textShadow: "0 3px 6px rgba(0,0,0,0.55)",
          whiteSpace: "nowrap",
        }}
      >
        {clean}
      </div>
    </div>
  );
};

const HybridThumbnail: React.FC<ThumbnailProps> = ({
  lessonLabel = "BÀI 13",
  seriesLabel = "Minna no Nihongo",
  topic = "Ngữ Pháp",
  ribbon = "〜たいです",
  examples = [],
  templateBg = "thumbnail-template.png",
}) => {
  // Hai dòng nếu dài (chủ đề loạt ビジネス日本語 thường dài): cỡ chữ tính theo nửa độ dài.
  const topicLen = [...topic].length;
  const topicSize = fitFontSize(topicLen > 16 ? topic.slice(0, Math.ceil(topicLen / 2)) : topic, 495, 48, 28, 0.54);
  const labelSize = Math.min(124, Math.floor(500 / Math.max(1, [...lessonLabel].length * 0.72)));
  const items = examples.slice(0, 3);

  return (
    <AbsoluteFill style={{ fontFamily: FONT }}>
      <Img src={staticFile(templateBg)} style={{ width: 1280, height: 720, objectFit: "cover" }} />

      {/* Upper-left title block — bold & high-contrast */}
      <div
        style={{
          position: "absolute",
          left: 24,
          top: 22,
          width: 510,
          display: "flex",
          flexDirection: "column",
          alignItems: "flex-start",
          gap: 2,
        }}
      >
        <div
          style={{
            fontSize: labelSize,
            fontWeight: 900,
            lineHeight: 0.96,
            color: "#ffe44d",
            whiteSpace: "nowrap",
            transform: "rotate(-2.5deg)",
            WebkitTextStroke: "8px #4a2a04",
            paintOrder: "stroke fill",
            filter: "drop-shadow(0 6px 0 rgba(36,18,2,0.75)) drop-shadow(0 10px 16px rgba(0,0,0,0.45))",
            letterSpacing: 2,
          }}
        >
          {lessonLabel}
        </div>
        <div
          style={{
            fontSize: 54,
            fontWeight: 900,
            lineHeight: 1.12,
            marginTop: 4,
            color: "#1e80e8",
            transform: "rotate(-1deg)",
            WebkitTextStroke: "11px #ffffff",
            paintOrder: "stroke fill",
            filter: "drop-shadow(0 4px 0 #0c223b) drop-shadow(0 6px 12px rgba(0,0,0,0.45))",
            whiteSpace: "nowrap",
          }}
        >
          {seriesLabel}
        </div>
        <div
          style={{
            fontSize: topicSize,
            fontWeight: 900,
            lineHeight: 1.12,
            marginTop: 4,
            color: "#ff7417",
            transform: "rotate(-1.5deg)",
            WebkitTextStroke: "10px #1a0c03",
            paintOrder: "stroke fill",
            filter: "drop-shadow(0 3px 0 #ffffff) drop-shadow(0 7px 14px rgba(0,0,0,0.5))",
            maxWidth: 500,
            whiteSpace: "normal",
            wordBreak: "keep-all",
            overflowWrap: "anywhere",
          }}
        >
          {topic}
        </div>
      </div>

      {/* Right chalkboard overlay — aligned between the template's gold stars (left) and chalk icons (right) */}
      <div
        style={{
          position: "absolute",
          left: 562,
          top: 64,
          width: 684,
          height: 486,
          transform: "rotate(-2.2deg)",
          display: "flex",
          flexDirection: "column",
          alignItems: "center",
          padding: "8px 16px 24px",
          boxSizing: "border-box",
        }}
      >
        <RedRibbon text={ribbon} />
        <div
          style={{
            position: "relative",
            zIndex: 1,
            width: "100%",
            flex: 1,
            display: "flex",
            flexDirection: "column",
            justifyContent: "space-between",
            paddingLeft: 86,
            paddingRight: 108,
            paddingTop: 22,
            paddingBottom: 34,
            boxSizing: "border-box",
          }}
        >
          {items.map((ex, i) => {
            const jp = stripFurigana(ex.jp);
            const full = ex.vi ? `${jp} - ${ex.vi}` : jp;
            const units = [...full].reduce((s, ch) => s + (ch.charCodeAt(0) <= 0x007f ? 0.58 : 1.06), 0) || 1;
            const size = Math.max(18, Math.min(38, Math.floor(432 / units)));
            return (
              <div
                key={i}
                style={{
                  display: "flex",
                  alignItems: "center",
                  color: "#ffffff",
                  fontSize: size,
                  fontWeight: 900,
                  lineHeight: 1.2,
                  textShadow: "0 3px 6px rgba(0,0,0,0.65)",
                  maxWidth: 458,
                  whiteSpace: "nowrap",
                }}
              >
                <span style={{ borderBottom: "3px solid rgba(255,255,255,0.65)", paddingBottom: 3 }}>
                  {jp}
                  {ex.vi ? ` - ${ex.vi}` : ""}
                </span>
              </div>
            );
          })}
        </div>
      </div>
    </AbsoluteFill>
  );
};

/** A 1280x720 YouTube thumbnail: uses the Hybrid chalkboard template when lessonLabel/ribbon/examples are given. */
export const Thumbnail: React.FC<ThumbnailProps> = (props) => {
  const custom = tryN2(props, false) ?? business(props, false);
  if (custom) return custom;
  if (props.lessonLabel || props.ribbon || (props.examples && props.examples.length > 0)) {
    return <HybridThumbnail {...props} />;
  }
  const { title = "", subtitle, badge, tag, pose } = props;
  const plain = stripFurigana(title);
  const size = Math.max(70, Math.min(150, Math.floor(620 / (Math.max(1, [...plain].length) * 1.05))));
  return (
    <AbsoluteFill style={{ fontFamily: FONT }}>
      <Backdrop />
      {pose ? (
        <Img src={staticFile(pose)} style={{ position: "absolute", right: -10, bottom: -20, height: 760, filter: "drop-shadow(0 12px 24px rgba(43,58,103,0.25))" }} />
      ) : null}
      <div style={{ position: "absolute", left: 64, top: 60, display: "flex", flexDirection: "column", gap: 26, width: 780 }}>
        <div style={{ display: "flex", alignItems: "center", gap: 22 }}>
          {badge ? (
            <div
              style={{
                width: 100,
                height: 100,
                borderRadius: "50%",
                background: `linear-gradient(135deg, ${C.rose}, ${C.pink})`,
                color: "#fff",
                fontSize: 44,
                fontWeight: 800,
                display: "flex",
                alignItems: "center",
                justifyContent: "center",
                boxShadow: SHADOW,
                flexShrink: 0,
              }}
            >
              {badge}
            </div>
          ) : null}
          {tag ? <div style={{ background: C.navy, color: "#fff", fontSize: 32, fontWeight: 700, borderRadius: 40, padding: "8px 28px" }}>{tag}</div> : null}
        </div>
        <div style={{ background: "#fff", borderRadius: 40, padding: "20px 44px", boxShadow: SHADOW, border: `6px solid ${C.pink}`, alignSelf: "flex-start" }}>
          <Jp text={title} style={{ fontSize: size, fontWeight: 800, color: C.navy, lineHeight: 1.35, whiteSpace: "nowrap" }} />
        </div>
        {subtitle ? <div style={{ fontSize: 50, fontWeight: 800, color: C.rose, lineHeight: 1.25, textShadow: "0 2px 0 #fff" }}>{subtitle}</div> : null}
      </div>
    </AbsoluteFill>
  );
};

/** A 1080x1920 YouTube Shorts thumbnail: giant lesson number on top, grammar & examples on the chalkboard. */
const ShortHybridThumbnail: React.FC<ThumbnailProps> = ({
  lessonLabel = "BÀI 15",
  seriesLabel = "Minna no Nihongo",
  topic = "Ngữ Pháp",
  ribbon = "〜てもいいです",
  examples = [],
  templateBg = "thumbnail-short-template.png",
}) => {
  const topicSize = fitFontSize(topic, 660, 48, 30, 0.54);
  const items = examples.slice(0, 2);

  return (
    <AbsoluteFill style={{ fontFamily: FONT }}>
      <Img src={staticFile(templateBg)} style={{ width: 1080, height: 1920, objectFit: "cover" }} />

      {/* Top banner area: giant lesson number + series */}
      <div
        style={{
          position: "absolute",
          left: 40,
          top: 34,
          width: 1000,
          display: "flex",
          flexDirection: "column",
          alignItems: "center",
        }}
      >
        <div
          style={{
            fontSize: 158,
            fontWeight: 900,
            lineHeight: 0.95,
            color: "#ffe44d",
            transform: "rotate(-2deg)",
            WebkitTextStroke: "11px #4a2a04",
            paintOrder: "stroke fill",
            filter: "drop-shadow(0 8px 0 rgba(36,18,2,0.8)) drop-shadow(0 14px 20px rgba(0,0,0,0.4))",
            letterSpacing: 3,
          }}
        >
          {lessonLabel}
        </div>
        <div
          style={{
            fontSize: 52,
            fontWeight: 900,
            lineHeight: 1.15,
            marginTop: 6,
            color: "#1e80e8",
            WebkitTextStroke: "11px #ffffff",
            paintOrder: "stroke fill",
            filter: "drop-shadow(0 4px 0 #0c223b) drop-shadow(0 6px 12px rgba(0,0,0,0.4))",
            whiteSpace: "nowrap",
          }}
        >
          {seriesLabel}
        </div>
      </div>

      {/* Chalkboard area (x: 84..822, y: 318..740) */}
      <div
        style={{
          position: "absolute",
          left: 84,
          top: 318,
          width: 738,
          height: 416,
          display: "flex",
          flexDirection: "column",
          alignItems: "center",
          justifyContent: "space-between",
          padding: "12px 24px 52px",
          boxSizing: "border-box",
        }}
      >
        <RedRibbon text={ribbon} />
        <div
          style={{
            fontSize: topicSize,
            fontWeight: 900,
            color: "#ffd166",
            textShadow: "0 3px 6px rgba(0,0,0,0.7)",
            whiteSpace: "nowrap",
            marginTop: -6,
          }}
        >
          {topic}
        </div>
        <div
          style={{
            width: "100%",
            display: "flex",
            flexDirection: "column",
            alignItems: "center",
            gap: 14,
          }}
        >
          {items.map((ex, i) => {
            const jp = stripFurigana(ex.jp);
            const size = fitFontSize(jp, 620, 42, 26, 0.78);
            return (
              <div
                key={i}
                style={{
                  color: "#ffffff",
                  fontSize: size,
                  fontWeight: 900,
                  lineHeight: 1.2,
                  textShadow: "0 3px 6px rgba(0,0,0,0.65)",
                  borderBottom: "3px solid rgba(255,255,255,0.6)",
                  paddingBottom: 2,
                  whiteSpace: "nowrap",
                }}
              >
                ✦ {jp}
              </div>
            );
          })}
        </div>
      </div>
    </AbsoluteFill>
  );
};

/** A 1080x1920 YouTube Shorts thumbnail (try-n2 / business layout when configured). */
export const ShortThumbnail: React.FC<ThumbnailProps> = (props) =>
  tryN2(props, true) ?? business(props, true) ?? <ShortHybridThumbnail {...props} />;
