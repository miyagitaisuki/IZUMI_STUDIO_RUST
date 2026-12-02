export const TEYVAT_STYLE_FPS = 60;

export const TEYVAT_STYLE_DIMENSIONS = {
  width: 1920,
  height: 1080,
} as const;

export const TEYVAT_STYLE_PALETTE = {
  background: "#1E1B4B",
  primary: "#4F46E5",
  secondary: "#F472B6",
  accent: "#38BDF8",
  text: "#FFFFFF",
  highlight: "#FBBF24",
  polaroidFrame: "#F8FAFC",
  inkDark: "#0F172A",
} as const;

export const TEYVAT_STYLE_FONTS = {
  heading: '"Be Vietnam Pro", "Noto Sans JP", sans-serif',
  body: '"Be Vietnam Pro", "Noto Sans JP", sans-serif',
  subtitle: '"Be Vietnam Pro", "Noto Sans JP", sans-serif',
  accentJp: '"Noto Sans JP", "Be Vietnam Pro", sans-serif',
} as const;

export const TEYVAT_STYLE_SPRINGS = {
  panelSlide: { damping: 16, stiffness: 220, mass: 0.75 },
  polaroidPop: { damping: 14, stiffness: 240, mass: 0.7 },
} as const;
