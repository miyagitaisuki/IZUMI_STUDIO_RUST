import { expect, test } from "bun:test";
import type { CSSProperties, ReactElement } from "react";

import { C, Jp } from "./theme";

/** The style of the `[[...]]` span; `Jp` has no hooks, so it can be called directly. */
function highlightStyle(text: string, onDark = false): CSSProperties {
  const root = Jp({ text, onDark }) as ReactElement<{ children: (string | ReactElement<{ style: CSSProperties }>)[] }>;
  const span = root.props.children.find((n) => typeof n !== "string" && n.key?.startsWith("h"));
  if (!span || typeof span === "string") throw new Error("no highlight span");
  return span.props.style;
}

// DESIGN.md 2.1, EC-01: grammar points are blue; red is the teacher's marking ink.
test("grammar highlight is a solid navy pill with a sky ring", () => {
  const style = highlightStyle("清掃中[[につき]]");
  expect(style.color).toBe("#ffffff");
  expect(style.backgroundColor).toBe(C.navy);
  expect(style.boxShadow).toBe(`0 0 0 2px ${C.sky}`);
  expect(style.display).toBeUndefined();
});

test("on a navy background the pill inverts to sky", () => {
  const style = highlightStyle("清掃中[[につき]]", true);
  expect(style.color).toBe(C.navy);
  expect(style.backgroundColor).toBe(C.sky);
});

test("a highlight with furigana is an inline-block so the pill covers the reading", () => {
  expect(highlightStyle("立ち入り[[禁止{きんし}]]").display).toBe("inline-block");
});
