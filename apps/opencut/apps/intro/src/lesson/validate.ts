/** Checks a visuals file against what the templates need, before a long render finds out. */

import { existsSync, readdirSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { validateInk, findFontFor } from "line_cut/core";
import { loadFonts } from "line_cut/node";

const TEMPLATES = ["title", "grammar", "compare", "chart", "dialogue", "email", "image", "practice", "examples", "vn", "custom_scene"];
const TONES = ["pink", "navy", "mint", "sun", "sky"];
// Every Lottie file is a valid accent: add one to the folder and it is usable.
const ACCENTS = readdirSync(fileURLToPath(new URL("../../public/lottie/", import.meta.url)))
  .filter((f) => f.endsWith(".json"))
  .map((f) => f.slice(0, -5))
  .sort();
const ASPECTS = ["16:9", "9:16"];
const SFX_KINDS = [
  "whoosh", "pop", "ting", "click", "chalk",
  "camera_shutter", "sub_bass_drop", "ui_window_snap",
  "anime_speed_whoosh", "ethereal_swell", "impact_flash_hit",
];
const OVERLAY_KINDS = [
  "dust_particles", "progress_pill",
  "cinema_letterbox", "white_flash", "god_ray", "luminous_ribbon",
  "speedlines", "impact_flash", "camera_viewfinder",
  "magical_transition", "grid_notebook", "washi_paper",
  "next_stop_hud", "line_badge",
  "shutter_flash", "eye_blink_reveal", "chromatic_pulse", "striped_iris_wipe",
];

export type Report = { errors: string[]; warnings: string[] };

type Obj = Record<string, unknown>;
const isObj = (v: unknown): v is Obj => typeof v === "object" && v !== null && !Array.isArray(v);
const str = (v: unknown) => typeof v === "string" && v.trim().length > 0;
const list = (v: unknown, min = 1) => Array.isArray(v) && v.length >= min;
const stripTags = (s: string) => s.replace(/\{[^}]*\}/g, "").replace(/\[\[|\]\]/g, "").trim();
const wordCount = (s: string) => stripTags(s).split(/\s+/).filter(Boolean).length;

// DESIGN.md 2.6, mirrors scripts/vislib/guardrails.py: explanations on screen are Vietnamese.
export const VI_TITLE_MAX = 42;
export const VI_COMPARE_ITEM_MAX = 48;
export const VI_MARK_LABEL_MAX = 28;
const JP_CHAR = /[\u3041-\u3096\u30a1-\u30fa\u3400-\u4dbf\u4e00-\u9fff\uff66-\uff9d\u3005]/;
const outsideQuotes = (s: string) => stripTags(s.replace(/\{([^{}|]+)\|[^{}]*\}/g, "$1")).replace(/「[^」]*」|『[^』]*』/g, "");
export const japaneseOutsideQuotes = (s: string) => JP_CHAR.test(outsideQuotes(s));
export const isVietnamese = (s: string) => /[A-Za-zÀ-ỹĐđ]/.test(outsideQuotes(s)) && !japaneseOutsideQuotes(s);

const asObj = (v: unknown): Obj => (isObj(v) ? v : {});
const objs = (v: unknown): Obj[] => (Array.isArray(v) ? v.filter(isObj) : []);

/** `[path, text]` of the on-screen text that explains, so must be Vietnamese. */
export function explanationFields(scene: Obj): [string, string][] {
  const t = scene.template;
  const out: [string, unknown][] = [["title", scene.title]];
  if (t === "title") out.push(["subtitle", scene.subtitle]);
  else if (t === "grammar") {
    objs(scene.parts).forEach((p, i) => out.push([`parts[${i}].label`, p.label]));
    out.push(["result.label", asObj(scene.result).label], ["note", scene.note]);
  } else if (t === "compare") out.push(["left.title", asObj(scene.left).title], ["right.title", asObj(scene.right).title]);
  else if (t === "practice") out.push(["explain", scene.explain]);
  else if (t === "image" || t === "examples") out.push(["note", scene.note]);
  else if (t === "email") {
    out.push(["callout.note", asObj(scene.callout).note]);
    for (const [k, v] of Object.entries(asObj(scene.badges))) out.push([`badges.${k}`, v]);
  } else if (t === "vn") {
    objs(scene.lines).forEach((l, i) => {
      out.push([`lines[${i}].bubble.meaning`, asObj(l.bubble).meaning]);
      objs(l.danmaku).forEach((d, j) => out.push([`lines[${i}].danmaku[${j}].meaning`, d.meaning]));
    });
    const board = asObj(scene.board);
    for (const k of ["title", "meaning", "note"]) out.push([`board.${k}`, board[k]]);
    objs(board.rows).forEach((r, i) => out.push([`board.rows[${i}].vi`, r.vi]));
    objs(board.kaiwa).forEach((r, i) => out.push([`board.kaiwa[${i}].vi`, r.vi]));
    objs(asObj(board.document).marks).forEach((m, i) => out.push([`board.document.marks[${i}].label`, m.label]));
  }
  return out.filter((e): e is [string, string] => typeof e[1] === "string" && e[1].trim().length > 0);
}

/**
 * `cueCount`: how many subtitle cues the lesson has. `pictureExists` says whether a
 * picture can be found (default: a file on disk).
 */
/** Lazy: Yomogi and Kaisei Decol are read only when a scene has `ink` to check. */
let fonts: ReturnType<typeof loadFonts> | undefined;
const defaultHasGlyph = (ch: string) => {
  fonts ??= loadFonts();
  return findFontFor(fonts, ch) !== undefined;
};

export function validate(
  data: unknown,
  cueCount: number,
  pictureExists: (src: string) => boolean = existsSync,
  hasGlyph: (ch: string) => boolean = defaultHasGlyph,
): Report {
  const errors: string[] = [];
  const warnings: string[] = [];
  if (!isObj(data) || !Array.isArray(data.scenes)) return { errors: ['the file must be {"scenes": [...]}'], warnings };
  if (data.aspect !== undefined && !ASPECTS.includes(String(data.aspect))) {
    errors.push(`aspect must be one of ${ASPECTS.join(", ")} (got ${JSON.stringify(data.aspect)})`);
  }
  const seen = new Set<number>();

  data.scenes.forEach((raw, n) => {
    const at = `scenes[${n}]`;
    if (!isObj(raw)) return errors.push(`${at}: not an object`);
    const t = raw.template;
    if (typeof t !== "string" || !TEMPLATES.includes(t)) return errors.push(`${at}: template must be one of ${TEMPLATES.join(", ")} (got ${JSON.stringify(t)})`);
    const here = `${at} (${t})`;
    const cue = raw.cue;
    if (!Number.isInteger(cue) || (cue as number) < 0 || (cue as number) >= cueCount) errors.push(`${here}: cue must be an integer 0..${cueCount - 1} (got ${JSON.stringify(cue)})`);
    else {
      if (seen.has(cue as number)) warnings.push(`${here}: another scene already starts at cue ${cue}`);
      seen.add(cue as number);
    }
    if (raw.until_cue !== undefined && (!Number.isInteger(raw.until_cue) || (raw.until_cue as number) < (cue as number))) errors.push(`${here}: until_cue must be an integer >= cue`);
    if (raw.accent !== undefined && !ACCENTS.includes(raw.accent as string)) errors.push(`${here}: accent must be one of ${ACCENTS.join(", ")}`);
    if (raw.accent_at !== undefined && typeof raw.accent_at !== "number") errors.push(`${here}: accent_at must be a number of seconds`);
    if (raw.hide_sprite !== undefined && typeof raw.hide_sprite !== "boolean") errors.push(`${here}: hide_sprite must be a boolean`);
    const tone = (v: unknown, where: string) => {
      if (v !== undefined && !TONES.includes(v as string)) errors.push(`${here}: ${where} tone must be one of ${TONES.join(", ")}`);
    };
    tone(raw.tone, "scene");

    for (const [path, text] of explanationFields(raw)) {
      if (japaneseOutsideQuotes(text)) warnings.push(`${here}: ${path} should be Vietnamese (put Japanese terms in 「」): '${stripTags(text).slice(0, 30)}'`);
    }

    switch (t) {
      case "title":
        if (!str(raw.title)) errors.push(`${here}: title is required`);
        else if (stripTags(raw.title as string).length > (isVietnamese(raw.title as string) ? VI_TITLE_MAX : 24)) warnings.push(`${here}: title is long: it will shrink to fit`);
        break;
      case "grammar":
        if (!list(raw.parts, 2)) errors.push(`${here}: parts needs at least 2 items`);
        else
          (raw.parts as unknown[]).forEach((p, i) => {
            if (!isObj(p) || !str(p.text)) errors.push(`${here}: parts[${i}].text is required`);
            else {
              tone(p.tone, `parts[${i}]`);
              if (stripTags(p.text as string).length > 14) warnings.push(`${here}: parts[${i}].text is long (>14 chars): keep formula pills concise`);
            }
          });
        if (raw.result !== undefined && !(isObj(raw.result) && str(raw.result.text))) errors.push(`${here}: result needs text`);
        if (raw.join !== undefined && raw.join !== "+" && raw.join !== "→") errors.push(`${here}: join must be "+" or "→"`);
        break;
      case "compare":
        for (const side of ["left", "right"] as const) {
          const s = raw[side];
          if (!isObj(s) || !str(s.title) || !list(s.items)) errors.push(`${here}: ${side} needs a title and items`);
          else {
            tone(s.tone, side);
            if ((s.items as unknown[]).length > 5) warnings.push(`${here}: ${side} has more than 5 items`);
            else if ((s.items as unknown[]).length > 3) warnings.push(`${here}: ${side} has ${(s.items as unknown[]).length} items: the columns shrink; prefer board.style "cards" (one row per pair)`);
            if (!(s.items as unknown[]).every(str)) errors.push(`${here}: ${side}.items must be non-empty strings`);
            else {
              (s.items as string[]).forEach((it, idx) => {
                const long = isVietnamese(it) ? stripTags(it).length > VI_COMPARE_ITEM_MAX : wordCount(it) > 7 || stripTags(it).length > 36;
                if (long) warnings.push(`${here}: ${side}.items[${idx}] is wordy: keep cards concise`);
              });
            }
          }
        }
        break;
      case "chart":
        if (raw.kind !== "bar" && raw.kind !== "donut") errors.push(`${here}: kind must be "bar" or "donut"`);
        if (!list(raw.items, 2)) errors.push(`${here}: items needs at least 2 entries`);
        else {
          (raw.items as unknown[]).forEach((it, i) => {
            if (!isObj(it) || !str(it.label) || typeof it.value !== "number" || !Number.isFinite(it.value) || it.value < 0) errors.push(`${here}: items[${i}] needs a label and a number value >= 0`);
          });
          if ((raw.items as unknown[]).length > 6) warnings.push(`${here}: more than 6 items is crowded`);
          if (raw.highlight !== undefined && !(Number.isInteger(raw.highlight) && (raw.highlight as number) < (raw.items as unknown[]).length)) errors.push(`${here}: highlight must be an index into items`);
        }
        break;
      case "dialogue":
        if (!list(raw.lines)) errors.push(`${here}: lines is required`);
        else {
          (raw.lines as unknown[]).forEach((l, i) => {
            if (!isObj(l) || !str(l.text)) errors.push(`${here}: lines[${i}].text is required`);
          });
          if ((raw.lines as unknown[]).length > 5) warnings.push(`${here}: more than 5 lines is crowded`);
        }
        if (raw.layout !== undefined && raw.layout !== "bubbles" && raw.layout !== "timeline") errors.push(`${here}: layout must be "bubbles" or "timeline"`);
        break;
      case "email":
        if (!list(raw.body)) errors.push(`${here}: body needs at least 1 line`);
        else {
          (raw.body as unknown[]).forEach((b, i) => {
            if (typeof b === "string") {
              if (!str(b)) errors.push(`${here}: body[${i}] must be a non-empty string`);
            } else if (!isObj(b) || !str(b.text)) {
              errors.push(`${here}: body[${i}].text is required`);
            } else {
              tone(b.tone, `body[${i}]`);
            }
          });
          if ((raw.body as unknown[]).length > 8) warnings.push(`${here}: body has more than 8 lines and may crowd`);
        }
        if (raw.signature !== undefined && (!list(raw.signature) || !(raw.signature as unknown[]).every(str))) {
          errors.push(`${here}: signature must be a list of non-empty strings`);
        }
        break;
      case "examples":
        if (!list(raw.items) || (raw.items as unknown[]).length > 4) errors.push(`${here}: items needs 1 to 4 examples`);
        else
          (raw.items as unknown[]).forEach((it, i) => {
            if (!isObj(it) || !str(it.text)) return errors.push(`${here}: items[${i}].text is required`);
            if (stripTags(it.text as string).length > 38) warnings.push(`${here}: items[${i}].text is long (>38 chars) and may crowd`);
            if (it.cue !== undefined && (!Number.isInteger(it.cue) || (it.cue as number) < (cue as number))) errors.push(`${here}: items[${i}].cue must be an integer >= the scene's cue`);
            if (it.picture !== undefined && (!str(it.picture) || !pictureExists(it.picture as string))) warnings.push(`${here}: items[${i}] picture missing (${it.picture}): the card shows without it`);
          });
        break;
      case "practice":
        if (!str(raw.question)) errors.push(`${here}: question is required`);
        if (!list(raw.options, 2) || (raw.options as unknown[]).length > 4 || !(raw.options as unknown[]).every(str)) errors.push(`${here}: options needs 2 to 4 non-empty strings`);
        else if (!Number.isInteger(raw.answer) || (raw.answer as number) < 0 || (raw.answer as number) >= (raw.options as unknown[]).length) errors.push(`${here}: answer must be an index into options`);
        if (raw.think !== undefined && (typeof raw.think !== "number" || raw.think < 0 || raw.think > 30)) errors.push(`${here}: think must be 0..30 seconds`);
        break;
      case "vn": {
        const hideSprite = raw.hide_sprite === true;
        if (!hideSprite) {
          if (!str(raw.sprite)) errors.push(`${here}: sprite is required`);
          else if (!pictureExists(raw.sprite as string)) errors.push(`${here}: sprite not found: ${raw.sprite}`);
        } else if (raw.sprite !== undefined && (!str(raw.sprite) || !pictureExists(raw.sprite as string))) {
          errors.push(`${here}: sprite not found: ${raw.sprite}`);
        }
        if (!list(raw.lines) || (raw.lines as unknown[]).length < 1) errors.push(`${here}: lines needs at least one line`);
        else
          (raw.lines as unknown[]).forEach((l, i) => {
            if (!isObj(l) || !str(l.who) || !str(l.text)) errors.push(`${here}: lines[${i}] needs who and text`);
            else {
              if (l.sprite !== undefined && (!str(l.sprite) || !pictureExists(l.sprite as string))) errors.push(`${here}: lines[${i}].sprite not found: ${l.sprite}`);
              const jpPlain = (l.text as string).replace(/\{[^}]+\}|\[\[|\]\]/g, "");
              if (jpPlain.length > 48) warnings.push(`${here}: lines[${i}].text is long (${jpPlain.length} chars) and may crowd the VN box`);
              if (str(l.vi) && (l.vi as string).trim().length > 82) warnings.push(`${here}: lines[${i}].vi is long (${(l.vi as string).trim().length} chars) and may crowd the VN box`);
              if (isObj(l.bubble) && str(l.bubble.word)) {
                const plain = (l.bubble.word as string).replace(/\{[^}]+\}|\[\[|\]\]/g, "");
                if (plain.length > 28) warnings.push(`${here}: lines[${i}].bubble.word is long (${plain.length} chars) and may crowd`);
              }
              if (Array.isArray(l.danmaku)) {
                l.danmaku.forEach((d, di) => {
                  if (!isObj(d) || !str(d.word) || !str(d.meaning)) {
                    errors.push(`${here}: lines[${i}].danmaku[${di}] needs word and meaning`);
                  } else if (wordCount(d.meaning as string) > 6 || (d.meaning as string).trim().length > 30) {
                    warnings.push(`${here}: lines[${i}].danmaku[${di}].meaning is long (>6 words): keep 3s vocab cards punchy`);
                  }
                });
              }
            }
          });
        if (isObj(raw.board)) {
          const b = raw.board as Obj;
          if (list(b.kaiwa) && (b.kaiwa as unknown[]).length > 8) warnings.push(`${here}: board.kaiwa has more than 8 lines and may crowd`);
          if (b.image !== undefined && (!str(b.image) || !pictureExists(b.image as string))) errors.push(`${here}: board.image not found: ${b.image}`);
          const nLines = list(raw.lines) ? (raw.lines as unknown[]).length : 0;
          if (b.style === "cards" && list(b.rows)) {
            const rows = b.rows as Obj[];
            if (rows.length > 6) warnings.push(`${here}: board.rows has ${rows.length} cards: split into boards of at most 6 (they run under the dialogue box)`);
            let tall = 0;
            rows.forEach((r, i) => {
              const jp = stripTags(String(r.jp ?? "")).length;
              const vi = String(r.vi ?? "").length;
              // one card line fits about 740 px of Japanese at the 32 px minimum (~23 chars) and ~22 chars of Vietnamese
              if (jp > 23) { tall++; warnings.push(`${here}: board.rows[${i}].jp is long (${jp} chars): it wraps to two lines`); }
              else if (vi > 30) { tall++; warnings.push(`${here}: board.rows[${i}].vi is long (${vi} chars): it wraps`); }
              if (r.atLine !== undefined && (!Number.isInteger(r.atLine) || (r.atLine as number) < 0 || (r.atLine as number) >= nLines)) errors.push(`${here}: board.rows[${i}].atLine must index lines (0..${nLines - 1})`);
            });
            // title ~110 px, card ~84 px (+40 when it wraps): must end above the dialogue box (~790 px)
            if (110 + rows.length * 84 + tall * 40 > 750) warnings.push(`${here}: the cards board is too tall (${rows.length} cards, ${tall} wrapping): it runs under the dialogue box`);
          }
          if (isObj(b.document)) {
            const d = b.document as Obj;
            const lines = list(d.lines) ? (d.lines as Obj[]) : [];
            if (!lines.length) errors.push(`${here}: board.document.lines is required`);
            const ids = new Set(lines.map((l) => l.id).filter(Boolean));
            if (isObj(d.stamps) && (d.stamps as Obj).id) ids.add((d.stamps as Obj).id);
            if (isObj(d.decision) && (d.decision as Obj).id) ids.add((d.decision as Obj).id);
            const boxes = (isObj(d.stamps) ? 90 : 0) + (isObj(d.decision) ? 90 : 0);
            if (boxes + lines.length * 36 > 690) warnings.push(`${here}: board.document has ${lines.length} lines: the paper overflows (keep about 16 lines)`);
            lines.forEach((l, i) => { if (stripTags(String(l.text ?? "")).length > 30) warnings.push(`${here}: board.document.lines[${i}] is long (>30 chars): it wraps on the paper`); });
            (list(d.marks) ? (d.marks as Obj[]) : []).forEach((m, i) => {
              if (!ids.has(m.target)) errors.push(`${here}: board.document.marks[${i}].target "${m.target}" is not a line/stamps/decision id`);
              if (!Number.isInteger(m.atLine) || (m.atLine as number) < 0 || (m.atLine as number) >= nLines) errors.push(`${here}: board.document.marks[${i}].atLine must index lines (0..${nLines - 1})`);
              const label = String(m.label ?? "");
              if (stripTags(label).length > (isVietnamese(label) ? VI_MARK_LABEL_MAX : 18)) warnings.push(`${here}: board.document.marks[${i}].label is long: callouts should be short`);
            });
          }
        }
        if (raw.choice !== undefined) {
          const ch = raw.choice as Obj;
          if (!isObj(ch) || !str(ch.question)) errors.push(`${here}: choice.question is required`);
          else if (!list(ch.options, 2) || (ch.options as unknown[]).length > 4 || !(ch.options as unknown[]).every(str)) errors.push(`${here}: choice.options needs 2 to 4 strings`);
          else if (!Number.isInteger(ch.answer) || (ch.answer as number) < 0 || (ch.answer as number) >= (ch.options as unknown[]).length) errors.push(`${here}: choice.answer must be an index into options`);
        }
        break;
      }
      case "image":
        if (!list(raw.images) || (raw.images as unknown[]).length > 3) errors.push(`${here}: images needs 1 to 3 entries`);
        else
          (raw.images as unknown[]).forEach((im, i) => {
            if (!isObj(im) || !str(im.src)) errors.push(`${here}: images[${i}].src is required`);
            else if (!/^https?:\/\//.test(im.src as string) && !pictureExists(im.src as string)) errors.push(`${here}: picture not found: ${im.src}`);
          });
        break;
    }
    // `ink` (line_cut): one ink object or a list of them, checked by line_cut's own schema.
    if (raw.ink !== undefined) {
      const inks: unknown[] = Array.isArray(raw.ink) ? raw.ink : [raw.ink];
      inks.forEach((ink, i) => {
        const r = validateInk(ink, { hasGlyph });
        if (!r.ok) for (const e of r.errors) errors.push(`${here}: ink[${i}]: ${e}`);
      });
    }
    // Optional v2 metadata: anchor, layout, overlay, sfx
    if (raw.anchor !== undefined && !isObj(raw.anchor)) {
      errors.push(`${here}: anchor must be an object`);
    }
    if (t !== "dialogue" && raw.layout !== undefined) {
      if (!isObj(raw.layout)) errors.push(`${here}: layout must be an object`);
      else {
        if (raw.layout.aspect !== undefined && !ASPECTS.includes(String(raw.layout.aspect))) {
          errors.push(`${here}: layout.aspect must be one of ${ASPECTS.join(", ")}`);
        }
        if (raw.layout.font_scale !== undefined && (typeof raw.layout.font_scale !== "number" || raw.layout.font_scale < 0.5 || raw.layout.font_scale > 1.2)) {
          errors.push(`${here}: layout.font_scale must be between 0.5 and 1.2`);
        }
      }
    }
    if (raw.overlay !== undefined) {
      if (!isObj(raw.overlay) || !OVERLAY_KINDS.includes(String(raw.overlay.kind))) {
        errors.push(`${here}: overlay.kind must be one of ${OVERLAY_KINDS.join(", ")}`);
      }
    }
    if (raw.sfx !== undefined) {
      if (!Array.isArray(raw.sfx)) errors.push(`${here}: sfx must be an array`);
      else {
        raw.sfx.forEach((ev, si) => {
          if (!isObj(ev) || !SFX_KINDS.includes(String(ev.kind))) {
            errors.push(`${here}: sfx[${si}].kind must be one of ${SFX_KINDS.join(", ")}`);
          } else if (ev.at_s !== undefined && (typeof ev.at_s !== "number" || ev.at_s < 0)) {
            errors.push(`${here}: sfx[${si}].at_s must be a number >= 0`);
          }
        });
      }
    }
  });
  if (!data.scenes.length) warnings.push("no scenes: every sentence gets a keyword scene");
  return { errors, warnings };
}
