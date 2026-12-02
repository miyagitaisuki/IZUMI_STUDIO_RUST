/**
 * The Shorts frame (1080 x 1920). Measured on a phone (the Shorts app, fullscreen video):
 * the top 200 px (back, search, title bar), the bottom ~640 px (channel, title, description,
 * share bar, nav) and the right ~200 px (like, comment, save, share, remix column, from about
 * y 960 to 1680) are covered. Anything a viewer must read stays clear of those zones.
 * Kept in one place so every Short uses the same zone.
 */
export const SHORTS = {
  width: 1080,
  height: 1920,
  coveredTop: 200,
  coveredBottom: 640,
  /** Width of the right-hand column of buttons. */
  coveredRight: 200,
  /** Side margin of the grammar and examples column (left; the right uses coveredRight). */
  margin: 60,
  /** Top of the grammar column (below the top cover, with air). */
  contentTop: 230,
  /** Side margin and top of the practice question (a little narrower and lower). */
  practiceMargin: 70,
  practiceTop: 330,
  /** Bottom of the footer line (above the bottom cover). */
  footerBottom: 660,
} as const;

/** Safe-zone blackboard rect (px) for line_cut ink on 1080x1920 Shorts. */
export const SHORT_BOARD_RECT = {
  left: SHORTS.margin,
  top: SHORTS.contentTop,
  width: SHORTS.width - SHORTS.margin - SHORTS.coveredRight,
  height: SHORTS.height - SHORTS.contentTop - SHORTS.coveredBottom - 40,
} as const;
