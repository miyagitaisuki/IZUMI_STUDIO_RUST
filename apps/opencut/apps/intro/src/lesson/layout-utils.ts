/**
 * Browser-measured dynamic typography utilities modelled directly on `@remotion/layout-utils`
 * (`measureText`, `fitText`, `fitTextOnNLines`) with ruby-aware Japanese width calculation.
 *
 * For every furigana cluster (`漢字{かな}` or `{base|rt}`), computes:
 *   clusterWidth = Math.max(width(base), width(rt) * 0.55)
 * so single-kanji words with long readings (e.g. `承{うけたまわ}`) never overflow horizontally.
 */

const BOOKMARK_TAG_RE = /<bookmark\s+mark\s*=\s*['"][^'"]+['"]\s*\/?>/g;
const RUBY_CLUSTER_RE = /\{([^{}|]+)\|([^{}|]+)\}|([一-鿿々]+)\{([^}]+)\}/g;
const HAS_FURIGANA_RE = /\{[^{}|]+\|[^{}|]+\}|[一-鿿々]+\{[^}]+\}/;

export const RUBY_RT_WIDTH_RATIO = 0.55;

export type RubySegment =
  | { kind: "plain"; text: string }
  | { kind: "ruby"; base: string; rt: string };

export function parseRubySegments(text: string): RubySegment[] {
  const cleaned = String(text || "")
    .replace(BOOKMARK_TAG_RE, "")
    .replace(/\[\[|\]\]/g, "");
  const out: RubySegment[] = [];
  let last = 0;
  for (const m of cleaned.matchAll(RUBY_CLUSTER_RE)) {
    const at = m.index ?? 0;
    if (at > last) {
      out.push({ kind: "plain", text: cleaned.slice(last, at) });
    }
    const base = m[1] ?? m[3] ?? "";
    const rt = m[2] ?? m[4] ?? "";
    out.push({ kind: "ruby", base, rt });
    last = at + m[0].length;
  }
  if (last < cleaned.length) {
    out.push({ kind: "plain", text: cleaned.slice(last) });
  }
  return out;
}

export function stripMarkupForMeasure(text: string): string {
  return parseRubySegments(text)
    .map((seg) => (seg.kind === "ruby" ? seg.base : seg.text))
    .join("");
}

export function hasFuriganaText(text: string): boolean {
  return HAS_FURIGANA_RE.test(String(text || ""));
}

export type MeasureTextOptions = {
  text: string;
  fontFamily: string;
  fontSize: number;
  fontWeight?: number | string;
  letterSpacing?: number;
};

export type MeasureTextResult = {
  width: number;
  height: number;
};

let cachedCtx: CanvasRenderingContext2D | null | undefined;

function getMeasureContext(): CanvasRenderingContext2D | null {
  if (cachedCtx !== undefined) return cachedCtx;
  if (typeof document === "undefined") {
    cachedCtx = null;
    return null;
  }
  try {
    const canvas = document.createElement("canvas");
    cachedCtx = canvas.getContext("2d");
  } catch {
    cachedCtx = null;
  }
  return cachedCtx;
}

function estimateFallbackRunWidth(run: string, fontSize: number, letterSpacing = 0): number {
  let units = 0;
  for (const ch of run) {
    const code = ch.charCodeAt(0);
    if (code <= 0x007f) units += 0.56;
    else if (code >= 0xff61 && code <= 0xff9f) units += 0.62;
    else units += 1.0;
  }
  return units * fontSize + Math.max(0, [...run].length - 1) * letterSpacing;
}

function measureRunWidth(
  ctx: CanvasRenderingContext2D | null,
  run: string,
  fontSize: number,
  letterSpacing = 0,
): number {
  if (!run) return 0;
  if (ctx) {
    const m = ctx.measureText(run);
    const extraSpacing = Math.max(0, [...run].length - 1) * letterSpacing;
    return m.width + extraSpacing;
  }
  return estimateFallbackRunWidth(run, fontSize, letterSpacing);
}

/**
 * Measure rendered width and height of `text` using the browser text engine (Canvas 2D)
 * with ruby cluster width accounting: `Math.max(width(base), width(rt) * 0.55)`.
 */
export function measureText(options: MeasureTextOptions): MeasureTextResult {
  const { text, fontFamily, fontSize, fontWeight = 700, letterSpacing = 0 } = options;
  const segments = parseRubySegments(text);
  const furi = hasFuriganaText(text);
  const lineHeightFactor = furi ? 1.62 : 1.35;
  if (segments.length === 0) return { width: 0, height: fontSize * lineHeightFactor };

  const ctx = getMeasureContext();
  if (ctx) {
    ctx.font = `${fontWeight} ${fontSize}px ${fontFamily}`;
  }

  let totalWidth = 0;
  for (const seg of segments) {
    if (seg.kind === "plain") {
      totalWidth += measureRunWidth(ctx, seg.text, fontSize, letterSpacing);
    } else {
      const baseW = measureRunWidth(ctx, seg.base, fontSize, letterSpacing);
      const rtW = measureRunWidth(ctx, seg.rt, fontSize, 0) * RUBY_RT_WIDTH_RATIO;
      totalWidth += Math.max(baseW, rtW);
    }
  }

  let height = fontSize * lineHeightFactor;
  if (ctx) {
    const plain = segments.map((s) => (s.kind === "ruby" ? s.base : s.text)).join("");
    const m = ctx.measureText(plain || "あ");
    const ascent = m.actualBoundingBoxAscent || fontSize * 0.85;
    const descent = m.actualBoundingBoxDescent || fontSize * 0.25;
    height = Math.max(height, (ascent + descent) * (furi ? 1.55 : 1.2));
  }

  return { width: totalWidth, height };
}

export type FitTextOptions = {
  text: string;
  withinWidth: number;
  fontFamily: string;
  fontWeight?: number | string;
  letterSpacing?: number;
  maxFontSize?: number;
  minFontSize?: number;
};

/** Compute the largest `fontSize` (clamped to `[minFontSize, maxFontSize]`) so `text` fits inside `withinWidth`. */
export function fitText(options: FitTextOptions): { fontSize: number; width: number } {
  const {
    text,
    withinWidth,
    fontFamily,
    fontWeight = 700,
    letterSpacing = 0,
    maxFontSize = 120,
    minFontSize = 18,
  } = options;
  const safeWidth = Math.max(40, withinWidth);
  const refSize = maxFontSize;
  const measured = measureText({ text, fontFamily, fontSize: refSize, fontWeight, letterSpacing });
  if (measured.width <= safeWidth || measured.width <= 0) {
    return { fontSize: Math.max(minFontSize, Math.round(refSize)), width: measured.width };
  }
  const scaled = Math.floor(refSize * (safeWidth / measured.width) * 0.96);
  const clamped = Math.max(minFontSize, Math.min(maxFontSize, scaled));
  const finalM = measureText({ text, fontFamily, fontSize: clamped, fontWeight, letterSpacing });
  return { fontSize: clamped, width: finalM.width };
}

/** Fit `text` across at most `maxLines` lines inside `withinWidth`. */
export function fitTextOnNLines(
  options: FitTextOptions & { maxLines: number },
): { fontSize: number } {
  const { maxLines, withinWidth, ...rest } = options;
  const effectiveWidth = Math.max(40, withinWidth * Math.max(1, maxLines) * 0.92);
  const { fontSize } = fitText({ ...rest, withinWidth: effectiveWidth });
  return { fontSize };
}
