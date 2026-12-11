/**
 * Pure TypeScript DOM Bounding-Box & Shorts Safe-Zone analyzer (no JSX/React imports),
 * so both Node (`apps/intro/scripts/lesson.ts`) and Remotion (`DomAudit.tsx`) can share it.
 */
import { SHORTS } from "./shorts.ts";
import type { Aspect } from "./types.ts";

export const DOM_AUDIT_PREFIX = "@@OPENCUT_DOM_AUDIT@@";

/** Matches `SAFE` in `theme.tsx`. */
export const SAFE_16X9_RECT = { left: 60, top: 36, width: 1320, height: 740 } as const;

export type DomAuditRect = {
  x: number;
  y: number;
  w: number;
  h: number;
};

export type DomAuditRole = "text" | "ruby" | "board" | "sprite" | "dialogue-box" | "caption";

export type DomAuditElement = {
  id: string;
  role: DomAuditRole;
  rect: DomAuditRect;
  fontSizePx?: number;
  clipped?: { overflowX: number; overflowY: number };
  rubyClippedTopPx?: number;
  customCrash?: boolean;
};

export type DomAuditViolationCode =
  | "OUT_OF_VIEWPORT"
  | "SHORTS_SAFE_ZONE_VIOLATION"
  | "SAFE_ZONE_VIOLATION"
  | "OVERLAP_COLLISION"
  | "TEXT_CLIPPED"
  | "FURIGANA_CLIPPED"
  | "FONT_TOO_SMALL"
  | "EXCESS_EMPTY_SPACE"
  | "CUSTOM_SCENE_CRASH";

export type DomAuditViolation = {
  code: DomAuditViolationCode;
  severity: "error" | "warning";
  element_id: string;
  role: DomAuditRole;
  region?: string;
  other_element_id?: string;
  overflow_px?: Record<string, number>;
  rect: DomAuditRect;
  message: string;
};

export type DomAuditMetrics = {
  min_font_size_px: number | null;
  empty_space_ratio: number;
  subtitle_overlaps_board: boolean;
  text_covers_face: boolean;
};

export type DomAuditFramePayload = {
  frame: number;
  aspect: Aspect;
  viewport: { width: number; height: number };
  scene_index?: number;
  template?: string;
  cue?: number;
  metrics?: DomAuditMetrics;
  elements: DomAuditElement[];
  violations: DomAuditViolation[];
  ok: boolean;
};

export type ForbiddenRegion = {
  name: string;
  x: number;
  y: number;
  w: number;
  h: number;
};

export function getSafeZoneSpec(aspect: Aspect, width: number, height: number): {
  left: number;
  top: number;
  right: number;
  bottom: number;
  forbidden_regions: ForbiddenRegion[];
} {
  if (aspect === "9:16") {
    const right = width - SHORTS.coveredRight;
    const bottom = height - SHORTS.coveredBottom;
    return {
      left: SHORTS.margin,
      top: SHORTS.coveredTop,
      right,
      bottom,
      forbidden_regions: [
        { name: "shorts_top_header", x: 0, y: 0, w: width, h: SHORTS.coveredTop },
        { name: "shorts_right_actions", x: right, y: 0, w: SHORTS.coveredRight, h: height },
        { name: "shorts_bottom_overlay", x: 0, y: bottom, w: width, h: SHORTS.coveredBottom },
      ],
    };
  }
  return {
    left: SAFE_16X9_RECT.left,
    top: SAFE_16X9_RECT.top,
    right: SAFE_16X9_RECT.left + SAFE_16X9_RECT.width,
    bottom: SAFE_16X9_RECT.top + SAFE_16X9_RECT.height,
    forbidden_regions: [],
  };
}

function round1(v: number): number {
  return Math.round(v * 10) / 10;
}

function intersection(a: DomAuditRect, b: DomAuditRect): { w: number; h: number; area: number } {
  const x1 = Math.max(a.x, b.x);
  const y1 = Math.max(a.y, b.y);
  const x2 = Math.min(a.x + a.w, b.x + b.w);
  const y2 = Math.min(a.y + a.h, b.y + b.h);
  const w = Math.max(0, x2 - x1);
  const h = Math.max(0, y2 - y1);
  return { w, h, area: w * h };
}

/** Pure bounding-box analyzer (testable outside the browser). */
/** Vùng nhân vật trong video nền, toạ độ 0..1 từ góc trên trái (`<shot>.layout.json`). */
export type CharacterRegion = { name: string; x: number; y: number; w: number; h: number };

/** Chữ/bảng đè lên nhân vật nằm *bên trong* video nền: DOM không thấy được nên phải nhận vùng từ ngoài. */
export function characterOverlapViolations(
  elements: DomAuditElement[],
  regions: CharacterRegion[],
  width: number,
  height: number,
): DomAuditViolation[] {
  const violations: DomAuditViolation[] = [];
  for (const region of regions) {
    // Chỉ chặn phần đầu và thân (55% trên), bỏ 8% mép tóc/tay áo mỗi bên.
    const core: DomAuditRect = {
      x: (region.x + region.w * 0.08) * width,
      y: region.y * height,
      w: region.w * 0.84 * width,
      h: region.h * 0.55 * height,
    };
    for (const el of elements) {
      const readable = el.role === "text" || el.role === "ruby" || (el.role === "board" && el.id !== "scene-frame");
      if (!readable) continue;
      const hit = intersection(el.rect, core);
      if (hit.w <= 18 || hit.h <= 18) continue;
      violations.push({
        code: "OVERLAP_COLLISION",
        severity: "error",
        element_id: el.id,
        other_element_id: `video-character-${region.name}`,
        role: el.role,
        overflow_px: { overlap_w: round1(hit.w), overlap_h: round1(hit.h) },
        rect: el.rect,
        message: `${el.id} covers character ${region.name} inside the background video (${round1(hit.w)}x${round1(hit.h)}px)`,
      });
    }
  }
  return violations;
}

export function analyzeDomSnapshot(params: {
  frame: number;
  aspect: Aspect;
  width: number;
  height: number;
  template?: string;
  scene_index?: number;
  cue?: number;
  elements: DomAuditElement[];
}): DomAuditFramePayload {
  const { frame, aspect, width, height, template, scene_index, cue, elements } = params;
  const violations: DomAuditViolation[] = [];
  const zone = getSafeZoneSpec(aspect, width, height);
  const TOLERANCE = 4;

  const isReadable = (role: DomAuditRole) =>
    role === "text" || role === "ruby" || role === "dialogue-box" || role === "board";

  for (const el of elements) {
    const r = el.rect;
    if (el.customCrash) {
      violations.push({
        code: "CUSTOM_SCENE_CRASH",
        severity: "error",
        element_id: el.id,
        role: el.role,
        rect: r,
        message: `${el.id} crashed during render (data-audit-error="custom-scene-crash")`,
      });
    }
    const right = r.x + r.w;
    const bottom = r.y + r.h;

    // 1. Out of viewport bounds
    if (el.role !== "sprite") {
      const ov: Record<string, number> = {};
      if (r.x < -TOLERANCE) ov.left = round1(-r.x);
      if (r.y < -TOLERANCE) ov.top = round1(-r.y);
      if (right > width + TOLERANCE) ov.right = round1(right - width);
      if (bottom > height + TOLERANCE) ov.bottom = round1(bottom - height);
      if (Object.keys(ov).length > 0) {
        violations.push({
          code: "OUT_OF_VIEWPORT",
          severity: "error",
          element_id: el.id,
          role: el.role,
          overflow_px: ov,
          rect: r,
          message: `${el.id} (${el.role}) overflows viewport ${width}x${height} by ${JSON.stringify(ov)}`,
        });
      }
    }

    // 2. Text / container clipping & furigana clipping
    if (el.clipped && (el.clipped.overflowX > 4 || el.clipped.overflowY > 4)) {
      violations.push({
        code: "TEXT_CLIPPED",
        severity: "error",
        element_id: el.id,
        role: el.role,
        overflow_px: { x: round1(el.clipped.overflowX), y: round1(el.clipped.overflowY) },
        rect: r,
        message: `${el.id} content clipped inside container (+${round1(el.clipped.overflowX)}px X, +${round1(el.clipped.overflowY)}px Y)`,
      });
    }
    if (el.rubyClippedTopPx !== undefined && el.rubyClippedTopPx > 3) {
      violations.push({
        code: "FURIGANA_CLIPPED",
        severity: "error",
        element_id: el.id,
        role: el.role,
        overflow_px: { top: round1(el.rubyClippedTopPx) },
        rect: r,
        message: `${el.id} furigana <rt> extends ${round1(el.rubyClippedTopPx)}px above clipped card edge`,
      });
    }

    // 3. Shorts 9:16 Safe-Zone Mask (top 200px, right 200px, bottom 640px, left margin 60px)
    if (aspect === "9:16" && isReadable(el.role)) {
      const ov: Record<string, number> = {};
      const regions: string[] = [];
      if (r.y < zone.top - TOLERANCE) {
        ov.top = round1(zone.top - r.y);
        regions.push("shorts_top_header");
      }
      if (right > zone.right + TOLERANCE) {
        ov.right = round1(right - zone.right);
        regions.push("shorts_right_actions");
      }
      if (bottom > zone.bottom + TOLERANCE) {
        ov.bottom = round1(bottom - zone.bottom);
        regions.push("shorts_bottom_overlay");
      }
      if (regions.length > 0) {
        violations.push({
          code: "SHORTS_SAFE_ZONE_VIOLATION",
          severity: "error",
          element_id: el.id,
          role: el.role,
          region: regions.join("+"),
          overflow_px: ov,
          rect: r,
          message: `${el.id} (${el.role}) intrudes into YouTube Shorts UI zone (${regions.join(", ")}) by ${JSON.stringify(ov)}`,
        });
      }
      if (r.x < zone.left - TOLERANCE) {
        violations.push({
          code: "SHORTS_SAFE_ZONE_VIOLATION",
          severity: "warning",
          element_id: el.id,
          role: el.role,
          region: "shorts_left_margin",
          overflow_px: { left: round1(zone.left - r.x) },
          rect: r,
          message: `${el.id} (${el.role}) crosses left safe margin (${zone.left}px) by ${round1(zone.left - r.x)}px`,
        });
      }
    }

    // 4. Minimum readable font size check (px)
    if (el.role === "text" && typeof el.fontSizePx === "number" && el.fontSizePx > 0) {
      const minReadable = template === "custom_scene" ? 28 : aspect === "9:16" ? 20 : 22;
      if (el.fontSizePx < minReadable - 0.5) {
        violations.push({
          code: "FONT_TOO_SMALL",
          severity: "warning",
          element_id: el.id,
          role: el.role,
          overflow_px: { font_size_px: round1(el.fontSizePx), min_px: minReadable },
          rect: r,
          message: `${el.id} font size (${round1(el.fontSizePx)}px) is smaller than readable floor (${minReadable}px)`,
        });
      }
    }
  }

  // 5. Pairwise collision checks: board vs dialogue-box/caption, text vs sprite face
  const boards = elements.filter((e) => e.role === "board" && e.id !== "scene-frame");
  const dialogueBoxes = elements.filter((e) => e.role === "dialogue-box" || e.role === "caption");
  const sprites = elements.filter((e) => e.role === "sprite");
  const texts = elements.filter((e) => e.role === "text");
  let subtitleOverlapsBoard = false;
  let textCoversFace = false;

  for (const b of boards) {
    for (const db of dialogueBoxes) {
      const hit = intersection(b.rect, db.rect);
      if (hit.w > 16 && hit.h > 12) {
        subtitleOverlapsBoard = true;
        violations.push({
          code: "OVERLAP_COLLISION",
          severity: "error",
          element_id: b.id,
          other_element_id: db.id,
          role: b.role,
          overflow_px: { overlap_w: round1(hit.w), overlap_h: round1(hit.h) },
          rect: b.rect,
          message: `${b.id} overlaps ${db.id} (${round1(hit.w)}x${round1(hit.h)}px)`,
        });
      }
    }
  }

  for (const t of texts) {
    if (t.id.startsWith("vn-dialogue-") || t.id.startsWith("caption-")) continue;
    const tArea = Math.max(1, t.rect.w * t.rect.h);
    for (const sp of sprites) {
      // Check against the upper 45% (head/face region) for 16:9 full-body sprites, or full sprite box in 9:16
      const faceRect: DomAuditRect =
        aspect === "16:9"
          ? { x: sp.rect.x + sp.rect.w * 0.12, y: sp.rect.y, w: sp.rect.w * 0.76, h: sp.rect.h * 0.48 }
          : sp.rect;
      const hit = intersection(t.rect, faceRect);
      if (hit.w > 18 && hit.h > 18 && hit.area / tArea > 0.08) {
        textCoversFace = true;
        violations.push({
          code: "OVERLAP_COLLISION",
          severity: "error",
          element_id: t.id,
          other_element_id: sp.id,
          role: t.role,
          overflow_px: { overlap_w: round1(hit.w), overlap_h: round1(hit.h) },
          rect: t.rect,
          message: `${t.id} collides with sprite ${sp.id} (${round1(hit.w)}x${round1(hit.h)}px)`,
        });
      }
    }
  }

  // 6. Compute viewer-centric layout metrics: min_font_size_px, empty_space_ratio, subtitle_overlaps_board, text_covers_face
  const fontSizes = texts
    .map((t) => t.fontSizePx)
    .filter((v): v is number => typeof v === "number" && v > 0);
  const minFontSizePx = fontSizes.length > 0 ? round1(Math.min(...fontSizes)) : null;

  const usableArea =
    aspect === "9:16"
      ? Math.max(1, (zone.right - zone.left) * (zone.bottom - zone.top))
      : Math.max(1, width * height);
  const majorBoxes = elements.filter(
    (e) => (e.role === "board" && e.id !== "scene-frame") || e.role === "dialogue-box" || e.role === "caption" || e.role === "sprite",
  );
  const coveredArea = Math.min(
    usableArea,
    majorBoxes.reduce((sum, e) => sum + Math.max(0, e.rect.w) * Math.max(0, e.rect.h) * (e.role === "sprite" ? 0.55 : 1), 0),
  );
  const emptySpaceRatio = round1(Math.max(0, Math.min(1, 1 - coveredArea / usableArea)) * 100) / 100;
  if (majorBoxes.length > 0 && emptySpaceRatio > 0.82) {
    violations.push({
      code: "EXCESS_EMPTY_SPACE",
      severity: "warning",
      element_id: "viewport",
      role: "board",
      overflow_px: { empty_ratio_pct: round1(emptySpaceRatio * 100) },
      rect: { x: 0, y: 0, w: width, h: height },
      message: `Scene leaves ${round1(emptySpaceRatio * 100)}% of the usable frame empty`,
    });
  }

  const hasErrors = violations.some((v) => v.severity === "error");
  return {
    frame,
    aspect,
    viewport: { width, height },
    scene_index,
    template,
    cue,
    metrics: {
      min_font_size_px: minFontSizePx,
      empty_space_ratio: emptySpaceRatio,
      subtitle_overlaps_board: subtitleOverlapsBoard,
      text_covers_face: textCoversFace,
    },
    elements,
    violations,
    ok: !hasErrors,
  };
}
