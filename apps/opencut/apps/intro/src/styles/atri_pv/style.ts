export const ATRI_PV_FPS = 24;

export const ATRI_PV_DIMENSIONS = {
  width: 1920,
  height: 1080,
} as const;

export const ATRI_PV_PALETTE = {
  background: "#071A2B",
  primary: "#00A8E8",
  secondary: "#F48FB1",
  accent: "#64FFDA",
  text: "#FFFFFF",
  highlight: "#A5F3FC",
  paperWhite: "#FFFFFF",
  sunsetAmber: "#FFB74D",
  inkDark: "#1E293B",
} as const;

export const ATRI_PV_FONTS = {
  heading: '"Noto Serif JP", "Kaisei Decol", Georgia, serif',
  body: '"Be Vietnam Pro", "Noto Sans JP", sans-serif',
  subtitle: '"Noto Serif JP", "Be Vietnam Pro", serif',
} as const;

export const ATRI_PV_SAFE_ZONE = {
  topPct: 0.05,
  bottomPct: 0.08,
  leftPct: 0.06,
  rightPct: 0.06,
} as const;

export const ATRI_PV_LAYOUT = {
  titleCenter: { x: 0.15, y: 0.43, w: 0.7, h: 0.14 },
  lyricSubtitle: { x: 0.15, y: 0.88, w: 0.7, h: 0.07 },
  kanjiWatermark: { x: 0.03, y: 0.78, w: 0.45, h: 0.2 },
  characterFocus: { x: 0.18, y: 0.1, w: 0.64, h: 0.85 },
} as const;

export const ATRI_PV_SPRINGS = {
  keywordEmphasis: { damping: 20, stiffness: 120, mass: 1 },
  popIn: { damping: 16, stiffness: 180, mass: 0.9 },
  whipPan: { damping: 18, stiffness: 240, mass: 0.8 },
} as const;
