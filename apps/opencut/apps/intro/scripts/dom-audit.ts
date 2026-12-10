/**
 * Headless DOM Bounding-Box & Shorts Safe-Zone audit runner for `lesson.ts check --audit-mode`.
 *
 * Uses Remotion's bundled headless Chrome (`openBrowser` + `renderStill({ output: null })`)
 * with `auditMode: true` so `DomAuditProbe` measures live `getBoundingClientRect()` coordinates
 * across every scene and writes `layout_report.json`.
 */
import { openBrowser, renderStill, selectComposition } from "@remotion/renderer";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { basename, dirname, resolve } from "node:path";

import { bundleApp } from "./bundle.ts";
import {
  DOM_AUDIT_PREFIX,
  characterOverlapViolations,
  getSafeZoneSpec,
  type DomAuditFramePayload,
  type DomAuditViolation,
  type CharacterRegion,
} from "../src/lesson/dom-audit-core.ts";
import type { Aspect, LessonProps } from "../src/lesson/types.ts";
import { isCharacterShot } from "../src/lesson/video-bg.ts";

const FPS = 30;
const CHROMIUM_OPTIONS = { gl: "angle" as const };
const TIMEOUT_MS = 180_000;

export type LayoutReport = {
  version: 1;
  visuals: string;
  aspect: Aspect;
  viewport: { width: number; height: number };
  safe_zone: ReturnType<typeof getSafeZoneSpec>;
  summary: {
    ok: boolean;
    total_scenes: number;
    passed_scenes: number;
    error_count: number;
    warning_count: number;
    duration_ms: number;
  };
  scenes: {
    scene_index: number;
    template: string;
    cue: number;
    frame: number;
    ok: boolean;
    metrics?: DomAuditFramePayload["metrics"];
    elements: DomAuditFramePayload["elements"];
    violations: DomAuditViolation[];
  }[];
};

/** Đọc `<shot>.layout.json` mà `izumi_blender` ghi cạnh video; shot cũ chưa có file thì lấy nửa phải mặc định. */
export function characterRegions(root: string, background: unknown): CharacterRegion[] {
  if (typeof background !== "string" || !isCharacterShot(background)) return [];
  const sidecar = resolve(root, "public", background.replace(/\.[^./]+$/, ".layout.json"));
  if (!existsSync(sidecar)) return [{ name: "default", x: 0.57, y: 0.12, w: 0.36, h: 0.88 }];
  return (JSON.parse(readFileSync(sidecar, "utf8")) as { characters: CharacterRegion[] }).characters;
}

export type SharedBrowser = Awaited<ReturnType<typeof openBrowser>>;

/** Đọc và chuẩn hoá `REMOTION_BROWSER` (loại bỏ khoảng trắng / dấu ngoặc kép thừa trên Windows). */
export function resolveBrowserExecutable(): string | null {
  const raw = process.env.REMOTION_BROWSER?.trim().replace(/^"(.*)"$/, "$1");
  return raw ? raw : null;
}

/** Chọn `chromeMode` phù hợp với `REMOTION_BROWSER` (trình duyệt đầy đủ như Edge/Chrome cần `chrome-for-testing`). */
export function resolveChromeMode(
  browserExecutable: string | null | undefined,
): "headless-shell" | "chrome-for-testing" | undefined {
  const env = process.env.REMOTION_CHROME_MODE?.trim();
  if (env) {
    if (env === "headless-shell" || env === "chrome-for-testing") return env;
    console.warn(`[remotion] REMOTION_CHROME_MODE=${JSON.stringify(env)} không hợp lệ; bỏ qua.`);
  }
  if (browserExecutable && !/headless-shell/i.test(basename(browserExecutable))) {
    return "chrome-for-testing";
  }
  return undefined;
}

/** Mở Chromium với đúng tuỳ chọn của audit; preview dùng chung được. */
export function openAuditBrowser(): Promise<SharedBrowser> {
  const browserExecutable = resolveBrowserExecutable();
  return openBrowser("chrome", {
    browserExecutable,
    chromeMode: resolveChromeMode(browserExecutable),
    chromiumOptions: CHROMIUM_OPTIONS,
    logLevel: "error",
  });
}

export async function runDomAudit(params: {
  root: string;
  visualsPath: string;
  aspect: Aspect;
  props: LessonProps;
  reportPath: string;
  /** Trình duyệt dùng chung; người gọi tự đóng. */
  browser?: SharedBrowser;
}): Promise<LayoutReport> {
  const { root, visualsPath, aspect, props, reportPath } = params;
  const startedAt = Date.now();
  const compId = aspect === "9:16" ? "LessonShort" : "Lesson";
  const auditProps: LessonProps = { ...props, aspect, auditMode: true };

  const serveUrl = await bundleApp(root);
  const browserExecutable = process.env.REMOTION_BROWSER || null;
  const browser = params.browser ?? (await openAuditBrowser());

  const sceneResults: LayoutReport["scenes"] = [];
  let viewport = { width: aspect === "9:16" ? 1080 : 1920, height: aspect === "9:16" ? 1920 : 1080 };

  try {
    const composition = await selectComposition({
      serveUrl,
      id: compId,
      inputProps: auditProps,
      puppeteerInstance: browser,
      chromiumOptions: CHROMIUM_OPTIONS,
      timeoutInMilliseconds: TIMEOUT_MS,
    });
    viewport = { width: composition.width, height: composition.height };

    const textBoxes: {
      scene_index: number;
      scene_id: string;
      template: string;
      aspect: Aspect;
      frame: number;
      timestamp_s: number;
      boxes: { id: string; rect: { x: number; y: number; w: number; h: number }; fontSizePx?: number }[];
    }[] = [];

    for (let idx = 0; idx < props.segments.length; idx++) {
      const seg = props.segments[idx];
      const span = Math.max(0.4, seg.end - seg.start);
      const isCustom = seg.scene.template === "custom_scene";
      const ratios = isCustom ? [0.2, 0.5, 0.85] : [0.78];

      const mergedViolations: DomAuditViolation[] = [];
      let lastElements: DomAuditFramePayload["elements"] = [];
      let lastMetrics: DomAuditFramePayload["metrics"] | undefined;
      let lastFrame = 0;

      for (const ratio of ratios) {
        const sec = Math.min(seg.start + Math.max(0.2, span * ratio), seg.end - 0.08);
        const frame = Math.max(0, Math.min(composition.durationInFrames - 1, Math.round(sec * FPS)));
        lastFrame = frame;

        let captured: DomAuditFramePayload | undefined;
        await renderStill({
          composition,
          serveUrl,
          output: null,
          frame,
          inputProps: auditProps,
          puppeteerInstance: browser,
          chromiumOptions: CHROMIUM_OPTIONS,
          timeoutInMilliseconds: TIMEOUT_MS,
          logLevel: "error",
          onBrowserLog: (log) => {
            const text = log.text || "";
            const pos = text.indexOf(DOM_AUDIT_PREFIX);
            if (pos !== -1) {
              try {
                captured = JSON.parse(text.slice(pos + DOM_AUDIT_PREFIX.length)) as DomAuditFramePayload;
              } catch {
                // ignore malformed log line
              }
            }
          },
        });

        const background = (seg.scene as { background?: unknown }).background;
        const vList = [
          ...(captured?.violations ?? []),
          ...(aspect === "16:9"
            ? characterOverlapViolations(captured?.elements ?? [], characterRegions(root, background), viewport.width, viewport.height)
            : []),
        ];
        mergedViolations.push(...vList);
        lastElements = captured?.elements ?? [];
        lastMetrics = captured?.metrics;

        const boxes = lastElements
          .filter((e) => e.role === "text" || e.role === "ruby")
          .map((e) => ({ id: e.id, rect: e.rect, fontSizePx: e.fontSizePx }));
        if (boxes.length > 0) {
          textBoxes.push({
            scene_index: idx,
            scene_id: (seg.scene as { id?: string }).id ?? `scene-${idx}`,
            template: seg.scene.template,
            aspect,
            frame,
            timestamp_s: Math.round(sec * 100) / 100,
            boxes,
          });
        }
      }

      const hasError = mergedViolations.some((v) => v.severity === "error");
      sceneResults.push({
        scene_index: idx,
        template: seg.scene.template,
        cue: seg.cues[0],
        frame: lastFrame,
        ok: !hasError,
        metrics: lastMetrics,
        elements: lastElements,
        violations: mergedViolations,
      });
    }
    const boxOut = resolve(dirname(resolve(reportPath)), "build", "dom_text_boxes.json");
    mkdirSync(dirname(boxOut), { recursive: true });
    writeFileSync(boxOut, JSON.stringify({ aspect, viewport, snapshots: textBoxes }, null, 2) + "\n", "utf8");
  } finally {
    if (!params.browser) await browser.close({ silent: true });
  }

  const errorCount = sceneResults.reduce(
    (acc, s) => acc + s.violations.filter((v) => v.severity === "error").length,
    0,
  );
  const warningCount = sceneResults.reduce(
    (acc, s) => acc + s.violations.filter((v) => v.severity === "warning").length,
    0,
  );
  const passedScenes = sceneResults.filter((s) => s.ok).length;

  const report: LayoutReport = {
    version: 1,
    visuals: resolve(visualsPath),
    aspect,
    viewport,
    safe_zone: getSafeZoneSpec(aspect, viewport.width, viewport.height),
    summary: {
      ok: errorCount === 0,
      total_scenes: sceneResults.length,
      passed_scenes: passedScenes,
      error_count: errorCount,
      warning_count: warningCount,
      duration_ms: Date.now() - startedAt,
    },
    scenes: sceneResults,
  };

  const outFile = resolve(reportPath);
  mkdirSync(dirname(outFile), { recursive: true });
  writeFileSync(outFile, JSON.stringify(report, null, 2) + "\n", "utf8");
  return report;
}
