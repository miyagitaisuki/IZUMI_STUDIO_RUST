import { FIRST, STAGGER } from "../theme";
import type { SceneLayoutMeta } from "../types";

export type P<T> = { scene: T; duration: number };

export const at = (i: number) => FIRST + i * STAGGER;

export const scaleOf = (scene: { layout?: unknown }): number => {
  const m = scene.layout;
  if (m && typeof m === "object" && "font_scale" in m && typeof (m as SceneLayoutMeta).font_scale === "number") {
    return (m as SceneLayoutMeta).font_scale!;
  }
  return 1;
};

export const hasFuriLayout = (scene: { layout?: unknown }): boolean => {
  const m = scene.layout;
  return Boolean(m && typeof m === "object" && (m as SceneLayoutMeta).has_furigana);
};
