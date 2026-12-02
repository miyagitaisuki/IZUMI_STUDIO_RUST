export const VODYANITSA_FPS = 30;

export const VODYANITSA_DIMENSIONS = {
  width: 1920,
  height: 1080,
} as const;

export const VODYANITSA_PALETTE = {
  background: "#070B12",
  primary: "#0F4C5C",
  secondary: "#E6F0F8",
  accent: "#38BDF8",
  text: "#F8FAFC",
  highlight: "#FDE68A",
  noirShadow: "#030508",
  iceGlow: "#BAE6FD",
} as const;

export const VODYANITSA_FONTS = {
  heading: '"Be Vietnam Pro", "Noto Sans JP", sans-serif',
  body: '"Be Vietnam Pro", "Noto Sans JP", sans-serif',
  subtitle: '"Be Vietnam Pro", "Noto Sans JP", sans-serif',
  accentJp: '"Noto Sans JP", "Be Vietnam Pro", sans-serif',
} as const;

export const VODYANITSA_SAFE_ZONE = {
  topPct: 0.12,
  bottomPct: 0.12,
  leftPct: 0.06,
  rightPct: 0.06,
} as const;

export const VODYANITSA_LAYOUT = {
  titleCenter: { x: 0.1, y: 0.38, w: 0.8, h: 0.24 },
  subtitleBottom: { x: 0.12, y: 0.78, w: 0.76, h: 0.1 },
  contentArea: { x: 0.06, y: 0.12, w: 0.88, h: 0.76 },
} as const;

export const VODYANITSA_SPRINGS = {
  keywordShift: { damping: 18, stiffness: 180, mass: 0.8 },
  popIn: { damping: 14, stiffness: 220, mass: 0.7 },
  ribbonSweep: { damping: 20, stiffness: 150, mass: 0.9 },
} as const;
