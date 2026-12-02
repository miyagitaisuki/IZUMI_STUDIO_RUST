import { AbsoluteFill, Img, staticFile } from "remotion";

import { FONT } from "./theme";

/**
 * Thumbnail loạt 【ビジネス日本語】 (Tiếng Nhật công sở), theo mẫu người dùng duyệt 2026-11-26:
 * nền minh họa có nhân vật ở giữa (không chữ), cột trái là tiêu đề tiếng Nhật xếp dòng, cột phải là tiêu đề tiếng
 * Việt in hoa; chữ trắng, viền tím đậm, quầng sáng tím nhạt.
 */
export type BusinessThumbnailProps = {
  /** Ảnh nền 16:9 tương đối với public/, ví dụ "thumbnails/biz/ch4.webp". */
  background: string;
  /** Tiêu đề tiếng Nhật, mỗi phần tử một dòng: ["第4章", "ビジネス", "メールの", "マナー"]. */
  jpLines: string[];
  /** Tiêu đề tiếng Việt, mỗi phần tử một dòng (in hoa khi vẽ): ["Chương 4:", "Cách viết", "mail", "thương mại"]. */
  viLines: string[];
  short?: boolean;
};

const INK = "#2a0e5c";
const GLOW = "drop-shadow(0 0 10px rgba(200,170,255,0.95)) drop-shadow(0 6px 12px rgba(30,8,70,0.55))";

const strip = (s: string) => s.replace(/\{[^}]*\}/g, "");

/** Cỡ chữ để dòng dài nhất vừa `width` (chữ Nhật gần vuông: hệ số ~1; chữ Việt in hoa đã ép ngang: ~0.62). */
const fit = (lines: string[], width: number, max: number, min: number, factor: number) => {
  const longest = Math.max(1, ...lines.map((l) => [...l].length));
  return Math.max(min, Math.min(max, Math.floor(width / (longest * factor))));
};

const Stack: React.FC<{
  lines: string[];
  size: number;
  stroke: number;
  align: "flex-start" | "center";
  condensed?: boolean;
  lineHeight: number;
}> = ({ lines, size, stroke, align, condensed, lineHeight }) => (
  <div style={{ display: "flex", flexDirection: "column", alignItems: align, filter: GLOW }}>
    {lines.map((l, i) => (
      <div
        key={i}
        style={{
          fontFamily: FONT,
          fontSize: size,
          fontWeight: 900,
          lineHeight,
          color: "#ffffff",
          WebkitTextStroke: `${stroke}px ${INK}`,
          paintOrder: "stroke fill",
          whiteSpace: "nowrap",
          letterSpacing: condensed ? -1 : 2,
          transform: condensed ? "scaleX(0.86)" : undefined,
          transformOrigin: align === "center" ? "center" : "left",
          textAlign: align === "center" ? "center" : "left",
        }}
      >
        {condensed ? strip(l).toUpperCase() : strip(l)}
      </div>
    ))}
  </div>
);

export const BusinessThumbnail: React.FC<BusinessThumbnailProps> = ({ background, jpLines, viLines, short }) => {
  if (short) {
    // 1080x1920: phóng nền 16:9 lấp khung dọc sẽ làm nhân vật to và bị chữ che mặt. Nên: nền mờ phủ kín, ảnh 16:9
    // nguyên vẹn ở giữa (1080x608, y 656–1264), tiêu đề Nhật phía trên, tiêu đề Việt phía dưới.
    const jp = fit(jpLines, 980, 150, 70, 1.0);
    const vi = fit(viLines, 1000, 120, 60, 0.6);
    const top = 656;
    return (
      <AbsoluteFill style={{ background: "#2a0e5c" }}>
        <Img
          src={staticFile(background)}
          style={{ position: "absolute", inset: 0, width: 1080, height: 1920, objectFit: "cover", filter: "blur(22px) brightness(0.9) saturate(1.2)", transform: "scale(1.08)" }}
        />
        <Img
          src={staticFile(background)}
          style={{ position: "absolute", left: 0, top, width: 1080, height: 608, objectFit: "cover", borderTop: "6px solid #ffffff", borderBottom: "6px solid #ffffff", boxShadow: "0 0 40px rgba(42,14,92,0.7)" }}
        />
        <div style={{ position: "absolute", left: 0, right: 0, top: 40, height: top - 70, display: "flex", alignItems: "center", justifyContent: "center" }}>
          <Stack lines={jpLines} size={jp} stroke={Math.round(jp * 0.24)} align="center" lineHeight={1.16} />
        </div>
        <div style={{ position: "absolute", left: 0, right: 0, top: top + 640, bottom: 40, display: "flex", alignItems: "center", justifyContent: "center" }}>
          <Stack lines={viLines} size={vi} stroke={Math.round(vi * 0.22)} align="center" condensed lineHeight={1.04} />
        </div>
      </AbsoluteFill>
    );
  }
  // 1280x720: nhân vật chiếm khoảng 470–830 px ở giữa nền; hai cột chữ nằm hai bên.
  const jp = fit(jpLines, 410, 118, 56, 1.0);
  const vi = fit(viLines, 470, 92, 44, 0.6);
  return (
    <AbsoluteFill>
      <Img src={staticFile(background)} style={{ width: 1280, height: 720, objectFit: "cover" }} />
      <div style={{ position: "absolute", left: 24, top: 58, width: 450 }}>
        <Stack lines={jpLines} size={jp} stroke={Math.round(jp * 0.24)} align="flex-start" lineHeight={1.3} />
      </div>
      <div
        style={{
          position: "absolute",
          right: 18,
          bottom: 46,
          width: 470,
          height: 470,
          display: "flex",
          alignItems: "flex-end",
          justifyContent: "center",
        }}
      >
        <Stack lines={viLines} size={vi} stroke={Math.round(vi * 0.22)} align="center" condensed lineHeight={1.06} />
      </div>
    </AbsoluteFill>
  );
};
