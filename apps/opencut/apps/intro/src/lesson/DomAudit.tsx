/**
 * React probe mounted inside `Lesson` / `Short` compositions only when `auditMode === true`.
 */
import { useEffect } from "react";
import { continueRender, delayRender, useCurrentFrame, useVideoConfig } from "remotion";

import {
  DOM_AUDIT_PREFIX,
  analyzeDomSnapshot,
  type DomAuditElement,
  type DomAuditRect,
  type DomAuditRole,
} from "./dom-audit-core";
import type { Aspect } from "./types";

export * from "./dom-audit-core";

function round1(v: number): number {
  return Math.round(v * 10) / 10;
}

export const DomAuditProbe: React.FC<{
  aspect: Aspect;
  sceneIndex?: number;
  template?: string;
  cue?: number;
}> = ({ aspect, sceneIndex, template, cue }) => {
  const frame = useCurrentFrame();
  const { width, height } = useVideoConfig();

  useEffect(() => {
    const handle = delayRender(`dom-audit-frame-${frame}`);
    let cancelled = false;

    const run = async () => {
      try {
        if (typeof document !== "undefined" && document.fonts?.ready) {
          await document.fonts.ready;
        }
        await new Promise<void>((res) => requestAnimationFrame(() => requestAnimationFrame(() => res())));
        if (cancelled) return;

        const rootEl = document.querySelector<HTMLElement>('[data-audit-root="true"]');
        const rootRect = rootEl ? rootEl.getBoundingClientRect() : { left: 0, top: 0, width, height };
        const sx = rootRect.width > 0 ? width / rootRect.width : 1;
        const sy = rootRect.height > 0 ? height / rootRect.height : 1;

        const nodes = Array.from(document.querySelectorAll<HTMLElement>("[data-audit-role]"));
        const elements: DomAuditElement[] = [];
        const trackedElements = new Set<HTMLElement>(nodes);

        const crashNodes = Array.from(document.querySelectorAll<HTMLElement>('[data-audit-error="custom-scene-crash"]'));
        for (let ci = 0; ci < crashNodes.length; ci++) {
          const cel = crashNodes[ci];
          const cr = cel.getBoundingClientRect();
          elements.push({
            id: cel.getAttribute("data-scene-id") || `custom-crash-${ci}`,
            role: "text",
            customCrash: true,
            rect: {
              x: round1((cr.left - rootRect.left) * sx),
              y: round1((cr.top - rootRect.top) * sy),
              w: round1(Math.max(1, cr.width * sx)),
              h: round1(Math.max(1, cr.height * sy)),
            },
          });
        }

        for (let i = 0; i < nodes.length; i++) {
          const el = nodes[i];
          const role = el.getAttribute("data-audit-role") as DomAuditRole | null;
          if (!role) continue;
          const style = window.getComputedStyle(el);
          if (style.display === "none" || style.visibility === "hidden" || parseFloat(style.opacity || "1") < 0.05) {
            continue;
          }
          const r = el.getBoundingClientRect();
          if (r.width <= 0.5 || r.height <= 0.5) continue;

          const id = el.getAttribute("data-audit-id") || `${role}-${i}`;
          const mapped: DomAuditRect = {
            x: round1((r.left - rootRect.left) * sx),
            y: round1((r.top - rootRect.top) * sy),
            w: round1(r.width * sx),
            h: round1(r.height * sy),
          };
          const item: DomAuditElement = { id, role, rect: mapped };
          if (role === "text") {
            let maxFs = parseFloat(style.fontSize || "0") || 0;
            const textChildren = el.querySelectorAll<HTMLElement>("span, div, ruby");
            for (let ci = 0; ci < textChildren.length; ci++) {
              const child = textChildren[ci];
              if (!child.textContent?.trim()) continue;
              const cfs = parseFloat(window.getComputedStyle(child).fontSize || "0") || 0;
              if (cfs > maxFs) maxFs = cfs;
            }
            if (maxFs > 0) {
              const effScale = el.offsetWidth > 0 ? (r.width * sx) / el.offsetWidth : 1;
              item.fontSizePx = round1(maxFs * (effScale > 0.2 && effScale < 3 ? effScale : 1));
            }
          }

          if (style.overflow === "hidden" || style.overflowX === "hidden" || style.overflowY === "hidden") {
            const ovX = Math.max(0, el.scrollWidth - el.clientWidth);
            const ovY = Math.max(0, el.scrollHeight - el.clientHeight);
            if (ovX > 4 || ovY > 4) {
              item.clipped = { overflowX: round1(ovX), overflowY: round1(ovY) };
            }
          }

          if (role === "ruby") {
            const rt = el.querySelector("rt");
            if (rt) {
              const rtRect = rt.getBoundingClientRect();
              let cur: HTMLElement | null = el.parentElement;
              while (cur && cur !== rootEl) {
                const cs = window.getComputedStyle(cur);
                if (cs.overflow === "hidden" || cs.overflowY === "hidden") {
                  const pRect = cur.getBoundingClientRect();
                  const delta = (pRect.top - rtRect.top) * sy;
                  if (delta > 3) {
                    item.rubyClippedTopPx = round1(delta);
                  }
                  break;
                }
                cur = cur.parentElement;
              }
            }
          }

          elements.push(item);
        }

        // TreeWalker pass: catch ALL visible text nodes even without data-audit-role
        if (typeof document.createTreeWalker === "function" && typeof NodeFilter !== "undefined") {
          const walkerRoot = rootEl || document.body;
          const walker = document.createTreeWalker(walkerRoot, NodeFilter.SHOW_TEXT);
          let twIdx = 0;
          let textNode = walker.nextNode();
          while (textNode) {
            const rawText = (textNode.textContent || "").trim();
            const parent = textNode.parentElement;
            if (rawText && parent && !parent.closest("[data-audit-role]")) {
              const pStyle = window.getComputedStyle(parent);
              if (pStyle.display !== "none" && pStyle.visibility !== "hidden" && parseFloat(pStyle.opacity || "1") > 0.05) {
                const range = document.createRange();
                range.selectNodeContents(textNode);
                const tr = range.getBoundingClientRect();
                if (tr.width > 0.5 && tr.height > 0.5) {
                  const twItem: DomAuditElement = {
                    id: parent.getAttribute("data-audit-id") || `tw-text-${twIdx++}`,
                    role: "text",
                    rect: {
                      x: round1((tr.left - rootRect.left) * sx),
                      y: round1((tr.top - rootRect.top) * sy),
                      w: round1(tr.width * sx),
                      h: round1(tr.height * sy),
                    },
                    fontSizePx: round1(parseFloat(pStyle.fontSize || "0") || 0) || undefined,
                  };
                  if (pStyle.overflow === "hidden" || pStyle.overflowX === "hidden" || pStyle.overflowY === "hidden") {
                    const ovX = Math.max(0, parent.scrollWidth - parent.clientWidth);
                    const ovY = Math.max(0, parent.scrollHeight - parent.clientHeight);
                    if (ovX > 4 || ovY > 4) {
                      twItem.clipped = { overflowX: round1(ovX), overflowY: round1(ovY) };
                    }
                  }
                  if (!trackedElements.has(parent)) {
                    elements.push(twItem);
                  }
                }
              }
            }
            textNode = walker.nextNode();
          }
        }

        const payload = analyzeDomSnapshot({
          frame,
          aspect,
          width,
          height,
          template,
          scene_index: sceneIndex,
          cue,
          elements,
        });
        console.log(`${DOM_AUDIT_PREFIX}${JSON.stringify(payload)}`);
      } finally {
        continueRender(handle);
      }
    };

    void run();
    return () => {
      cancelled = true;
    };
  }, [frame, aspect, width, height, sceneIndex, template, cue]);

  return null;
};
