import { AbsoluteFill, Img, staticFile } from "remotion";

import { FONT } from "./theme";

/**
 * Thumbnail loạt TRY! N2, theo mẫu người dùng duyệt 2026-11-29:
 * nền lễ hội pháo hoa với cô Izumi mặc yukata đứng ở giữa (không chữ), 4 khối chữ ở 4 góc:
 *   - Trên trái: `TRY!` / `N2` — vàng sáng + vệt cọ vàng nền + viền trắng dày
 *   - Dưới trái: `第N課` / `(X〜Y)` — xanh dương đậm + viền trắng dày + viền ngoài xanh đen
 *   - Trên phải: tiêu đề tiếng Nhật 2 dòng — đỏ hồng + viền trắng dày + viền ngoài đỏ sẫm
 *   - Dưới phải: tiêu đề tiếng Việt 2 dòng — tím hồng + viền trắng dày + viền ngoài tím đậm
 */
export type TryN2ThumbnailProps = {
  /** Ảnh nền 16:9 tương đối với public/, mặc định "thumbnails/try-n2/bg.webp". */
  background: string;
  /** Góc trên trái, mặc định ["TRY!", "N2"]. */
  seriesLines?: string[];
  /** Góc dưới trái, ví dụ ["第7課", "(61〜65)"]. */
  lessonLines: string[];
  /** Góc trên phải (tiếng Nhật, 1–2 dòng), ví dụ ["オオカミと", "生態系(1)"]. */
  jpLines: string[];
  /** Góc dưới phải (tiếng Việt, 1–2 dòng), ví dụ ["Sói xám &", "hệ sinh thái"]. */
  viLines: string[];
  short?: boolean;
};

const strip = (s: string) => s.replace(/\{[^}]*\}/g, "");

/** Tính cỡ chữ lớn nhất sao cho dòng dài nhất vừa gọn `maxWidth`. */
const fit = (lines: string[], maxWidth: number, maxPx: number, minPx: number, factor: number) => {
  const longest = Math.max(
    1,
    ...lines.map((l) => {
      const clean = strip(l);
      // Ký tự ASCII hẹp hơn chữ Nhật
      return [...clean].reduce((sum, ch) => sum + (ch.charCodeAt(0) <= 0x007f ? 0.62 : 1.0), 0);
    }),
  );
  return Math.max(minPx, Math.min(maxPx, Math.floor(maxWidth / (longest * factor))));
};

type StyledBlockProps = {
  lines: string[];
  size: number;
  fill: string;
  innerStroke: string;
  outerStroke: string;
  align: "flex-start" | "center" | "flex-end";
  lineHeight?: number;
  letterSpacing?: number;
  italic?: boolean;
};

/**
 * Chữ 3 lớp (viền ngoài đậm → viền trắng dày → chữ màu nổi) cho độ tương phản cực cao trên nền lễ hội.
 */
const StyledStack: React.FC<StyledBlockProps> = ({
  lines,
  size,
  fill,
  innerStroke,
  outerStroke,
  align,
  lineHeight = 1.08,
  letterSpacing = 1,
  italic = false,
}) => {
  const innerW = Math.max(10, Math.round(size * 0.2));
  const outerW = Math.max(16, Math.round(size * 0.3));
  const textAlign = align === "flex-start" ? "left" : align === "flex-end" ? "right" : "center";

  return (
    <div style={{ display: "flex", flexDirection: "column", alignItems: align }}>
      {lines.map((raw, i) => {
        const text = strip(raw);
        const baseStyle: React.CSSProperties = {
          fontFamily: FONT,
          fontSize: size,
          fontWeight: 900,
          fontStyle: italic ? "italic" : "normal",
          lineHeight,
          letterSpacing,
          whiteSpace: "nowrap",
          textAlign,
        };
        return (
          <div key={i} style={{ position: "relative", display: "inline-block" }}>
            {/* Lớp 1: viền ngoài tối + bóng đổ */}
            <div
              aria-hidden
              style={{
                ...baseStyle,
                position: "absolute",
                inset: 0,
                color: outerStroke,
                WebkitTextStroke: `${outerW}px ${outerStroke}`,
                paintOrder: "stroke fill",
                filter: "drop-shadow(0 6px 10px rgba(0,0,0,0.65))",
              }}
            >
              {text}
            </div>
            {/* Lớp 2: viền trắng dày */}
            <div
              aria-hidden
              style={{
                ...baseStyle,
                position: "absolute",
                inset: 0,
                color: innerStroke,
                WebkitTextStroke: `${innerW}px ${innerStroke}`,
                paintOrder: "stroke fill",
              }}
            >
              {text}
            </div>
            {/* Lớp 3: chữ màu chính */}
            <div
              style={{
                ...baseStyle,
                position: "relative",
                color: fill,
                WebkitTextStroke: `${Math.max(2, Math.round(size * 0.03))}px ${outerStroke}`,
                paintOrder: "stroke fill",
              }}
            >
              {text}
            </div>
          </div>
        );
      })}
    </div>
  );
};

/** Vệt cọ vàng sáng đặt sau khối chữ TRY! N2 góc trên trái. */
const YellowBrushSplash: React.FC<{ width: number; height: number }> = ({ width, height }) => (
  <svg
    viewBox="0 0 420 310"
    width={width}
    height={height}
    style={{
      position: "absolute",
      left: -26,
      top: -22,
      pointerEvents: "none",
      filter: "drop-shadow(0 0 18px rgba(255,212,0,0.65))",
    }}
  >
    <defs>
      <radialGradient id="tryYellowGlow" cx="50%" cy="50%" r="55%">
        <stop offset="0%" stopColor="#ffe838" stopOpacity="0.92" />
        <stop offset="68%" stopColor="#f5b800" stopOpacity="0.72" />
        <stop offset="100%" stopColor="#e59400" stopOpacity="0" />
      </radialGradient>
    </defs>
    <path
      d="M28,44 C95,12 295,10 385,34 C408,92 402,226 368,280 C272,298 112,300 32,276 C8,214 10,104 28,44 Z"
      fill="url(#tryYellowGlow)"
    />
    <path
      d="M46,66 C140,42 290,48 362,62 C376,126 372,208 346,256 C250,270 120,272 50,248 C34,192 34,120 46,66 Z"
      fill="#ffd500"
      opacity="0.45"
    />
  </svg>
);

export const TryN2Thumbnail: React.FC<TryN2ThumbnailProps> = ({
  background,
  seriesLines = ["TRY!", "N2"],
  lessonLines,
  jpLines,
  viLines,
  short,
}) => {
  if (short) {
    const seriesSize = fit(seriesLines, 420, 118, 64, 0.92);
    const lessonSize = fit(lessonLines, 500, 96, 56, 0.95);
    const jpSize = fit(jpLines, 960, 118, 60, 0.98);
    const viSize = fit(viLines, 960, 98, 54, 0.92);
    const top = 656;
    return (
      <AbsoluteFill style={{ background: "#121633" }}>
        <Img
          src={staticFile(background)}
          style={{
            position: "absolute",
            inset: 0,
            width: 1080,
            height: 1920,
            objectFit: "cover",
            filter: "blur(22px) brightness(0.75) saturate(1.2)",
            transform: "scale(1.08)",
          }}
        />
        <Img
          src={staticFile(background)}
          style={{
            position: "absolute",
            left: 0,
            top,
            width: 1080,
            height: 608,
            objectFit: "cover",
            borderTop: "6px solid #ffffff",
            borderBottom: "6px solid #ffffff",
            boxShadow: "0 0 40px rgba(0,0,0,0.7)",
          }}
        />
        {/* Khối trên: TRY! N2 + Bài & phạm vi */}
        <div
          style={{
            position: "absolute",
            left: 36,
            right: 36,
            top: 70,
            height: top - 110,
            display: "flex",
            flexDirection: "column",
            alignItems: "center",
            justifyContent: "center",
            gap: 24,
          }}
        >
          <StyledStack
            lines={[seriesLines.join(" ")]}
            size={seriesSize}
            fill="#ffd600"
            innerStroke="#ffffff"
            outerStroke="#7a4200"
            align="center"
            italic
          />
          <StyledStack
            lines={[lessonLines.join(" ")]}
            size={lessonSize}
            fill="#257ce8"
            innerStroke="#ffffff"
            outerStroke="#0b2250"
            align="center"
          />
        </div>
        {/* Khối dưới: Tiêu đề Nhật + Việt */}
        <div
          style={{
            position: "absolute",
            left: 36,
            right: 36,
            top: top + 640,
            bottom: 80,
            display: "flex",
            flexDirection: "column",
            alignItems: "center",
            justifyContent: "center",
            gap: 28,
          }}
        >
          <StyledStack
            lines={jpLines}
            size={jpSize}
            fill="#e53955"
            innerStroke="#ffffff"
            outerStroke="#630c1c"
            align="center"
            lineHeight={1.12}
          />
          <StyledStack
            lines={viLines}
            size={viSize}
            fill="#a824a8"
            innerStroke="#ffffff"
            outerStroke="#3d0845"
            align="center"
            lineHeight={1.12}
          />
        </div>
      </AbsoluteFill>
    );
  }

  // 1280x720: cô Izumi yukata đứng chính giữa (~435..845 px), 4 khối chữ nằm gọn 4 góc.
  const seriesSize = fit(seriesLines, 390, 132, 92, 0.88);
  const lessonSize = fit(lessonLines, 430, 110, 68, 0.94);
  const jpSize = fit(jpLines, 450, 92, 58, 0.96);
  const viSize = fit(viLines, 455, 84, 54, 0.78);

  return (
    <AbsoluteFill>
      <Img src={staticFile(background)} style={{ width: 1280, height: 720, objectFit: "cover" }} />

      {/* Góc trên trái: TRY! / N2 */}
      <div style={{ position: "absolute", left: 24, top: 22, width: 390, display: "flex", justifyContent: "center" }}>
        <YellowBrushSplash width={410} height={310} />
        <StyledStack
          lines={seriesLines}
          size={seriesSize}
          fill="#ffd600"
          innerStroke="#ffffff"
          outerStroke="#9c6b00"
          align="center"
          lineHeight={0.98}
          letterSpacing={2}
        />
      </div>

      {/* Góc dưới trái: 第N課 / (X〜Y) */}
      <div style={{ position: "absolute", left: 20, bottom: 32, width: 435 }}>
        <StyledStack
          lines={lessonLines}
          size={lessonSize}
          fill="#2076e5"
          innerStroke="#ffffff"
          outerStroke="#0b2250"
          align="center"
          lineHeight={1.06}
        />
      </div>

      {/* Góc trên phải: Tiêu đề tiếng Nhật */}
      <div style={{ position: "absolute", right: 20, top: 32, width: 455, display: "flex", justifyContent: "center" }}>
        <StyledStack
          lines={jpLines}
          size={jpSize}
          fill="#e63956"
          innerStroke="#ffffff"
          outerStroke="#630c1c"
          align="center"
          lineHeight={1.08}
        />
      </div>

      {/* Góc dưới phải: Tiêu đề tiếng Việt */}
      <div style={{ position: "absolute", right: 20, bottom: 38, width: 460, display: "flex", justifyContent: "center" }}>
        <StyledStack
          lines={viLines}
          size={viSize}
          fill="#a624a8"
          innerStroke="#ffffff"
          outerStroke="#3d0845"
          align="center"
          lineHeight={1.08}
        />
      </div>
    </AbsoluteFill>
  );
};
