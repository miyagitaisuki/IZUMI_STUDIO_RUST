export const CITLALI_FPS = 60;

export const CITLALI_DIMENSIONS = {
  width: 1920,
  height: 1080,
} as const;

export const CITLALI_PALETTE = {
  background: "#1E1B4B",
  primary: "#A855F7",
  secondary: "#F472B6",
  accent: "#22D3EE",
  text: "#FFFFFF",
  highlight: "#FDE047",
  deepGrid: "#2E1065",
  windowChrome: "#F5F3FF",
  inkDark: "#0F0720",
} as const;

export const CITLALI_FONTS = {
  heading: '"Be Vietnam Pro", "Noto Sans JP", sans-serif',
  body: '"Be Vietnam Pro", "Noto Sans JP", sans-serif',
  subtitle: '"Be Vietnam Pro", "Noto Sans JP", sans-serif',
  accentJp: '"Noto Sans JP", "Be Vietnam Pro", sans-serif',
} as const;

export const CITLALI_SAFE_ZONE = {
  topPct: 0.06,
  bottomPct: 0.08,
  leftPct: 0.05,
  rightPct: 0.05,
} as const;

export const CITLALI_SPRINGS = {
  popWindow: { damping: 13, stiffness: 260, mass: 0.7 },
  stickyPop: { damping: 12, stiffness: 280, mass: 0.6 },
  irisWipe: { damping: 18, stiffness: 220, mass: 0.8 },
} as const;
