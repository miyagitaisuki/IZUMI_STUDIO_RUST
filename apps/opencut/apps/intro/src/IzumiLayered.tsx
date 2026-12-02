import type React from "react";
import { Img, staticFile } from "remotion";
import type { Mouth, Viseme } from "./visemes";

export type EyeState = "open" | "half" | "closed" | "smile";
export type EyebrowState = "neutral" | "happy" | "thinking" | "surprised";

export type IzumiRigSpec = {
  body: string;
  eyebrows?: EyebrowState;
  eyes?: EyeState;
};

const VALID_EYES = new Set<EyeState>(["open", "half", "closed", "smile"]);
const VALID_EYEBROWS = new Set<EyebrowState>(["neutral", "happy", "thinking", "surprised"]);

/**
 * Parses `izumi-layers:<bodyName>[:<eyebrows>[:<eyes>]]` into a layered rig spec.
 * Returns null for regular flat sprite paths.
 */
export function parseIzumiSpec(sprite?: string, rig?: IzumiRigSpec): IzumiRigSpec | null {
  if (rig?.body) {
    return {
      body: rig.body,
      eyebrows: rig.eyebrows ?? "neutral",
      eyes: rig.eyes ?? "open",
    };
  }
  if (!sprite || !sprite.startsWith("izumi-layers:")) return null;
  const [, body = "default", rawBrows = "neutral", rawEyes = "open"] = sprite.split(":");
  return {
    body,
    eyebrows: VALID_EYEBROWS.has(rawBrows as EyebrowState) ? (rawBrows as EyebrowState) : "neutral",
    eyes: VALID_EYES.has(rawEyes as EyeState) ? (rawEyes as EyeState) : "open",
  };
}

/** Deterministic blink state following IMEJI slots.json blink_rule (~3.4 s period, 140 ms blink). */
function blinkEyeState(frame: number, fps: number, baseEyes: EyeState): EyeState {
  if (baseEyes === "smile" || baseEyes === "closed") return baseEyes;
  const tMs = (frame / fps) * 1000;
  const periodMs = 3400;
  const phase = tMs % periodMs;
  if (phase < 35) return "half";
  if (phase < 105) return "closed";
  if (phase < 140) return "half";
  return baseEyes;
}

function mouthFile(mouth: Mouth): string {
  return mouth === "n" ? "closed" : mouth;
}

const VOWEL_BY_KANA: Record<string, Mouth> = {};
for (const [vowel, chars] of Object.entries({
  a: "あかさたなはまやらわがざだばぱぁゃアカサタナハマヤラワガザダバパァャ",
  i: "いきしちにひみりゐぎじぢびぴぃイキシチニヒミリヰギジヂビピィ",
  u: "うくすつぬふむゆるぐずづぶぷぅゅゔウクスツヌフムユルグズヅブプゥュヴ",
  e: "えけせてねへめれゑげぜでべぺぇエケセテネヘメレヱゲゼデベペェ",
  o: "おこそとのほもよろをごぞどぼぽぉょオコソトノホモヨロヲゴゾドボポォョ",
})) {
  for (const ch of chars) VOWEL_BY_KANA[ch] = vowel as Mouth;
}

/**
 * Generates approximate Japanese mora visemes for a list of VN lines using their
 * beat start/end times and furigana readings (`漢字{かんじ}` -> `かんじ`).
 */
export function buildVnVisemes(
  lines: { text: string }[],
  beats: number[] | undefined,
  duration: number,
): Viseme[] {
  const n = lines.length;
  if (!n) return [];
  const out: Viseme[] = [];
  for (let i = 0; i < n; i++) {
    const start = beats && beats[i] !== undefined ? beats[i] : (i * duration) / n;
    const rawEnd = beats && beats[i + 1] !== undefined ? beats[i + 1] : ((i + 1) * duration) / n;
    const speakEnd = Math.max(start + 0.1, rawEnd - 0.18);
    // Replace `漢字{kana}` with `kana` so every kanji yields its real mora vowels.
    const reading = lines[i].text.replace(/[^\s{}]+\{([^}]+)\}/g, "$1");
    const moras: Mouth[] = [];
    for (const ch of reading) {
      if (VOWEL_BY_KANA[ch]) moras.push(VOWEL_BY_KANA[ch]);
      else if (ch === "ー" && moras.length) moras.push(moras[moras.length - 1]);
      else if (ch === "ん" || ch === "ン" || ch === "っ" || ch === "ッ" || ch === "、" || ch === "。") moras.push("n");
    }
    if (!moras.length) continue;
    const step = (speakEnd - start) / moras.length;
    for (let m = 0; m < moras.length; m++) {
      const mStart = start + m * step;
      const mEnd = mStart + step;
      const last = out[out.length - 1];
      if (last && last.mouth === moras[m] && Math.abs(last.end - mStart) < 1e-4) {
        last.end = mEnd;
      } else {
        out.push({ start: mStart, end: mEnd, mouth: moras[m] });
      }
    }
  }
  return out;
}

const BODY_OFFSETS: Record<string, [number, number]> = {
  apron_cooking: [2, 16],
  baito_welcome: [18, 24],
  casual_pointing: [12, 26],
  school_wave: [-4, 8],
  tradition_bow: [9, 18],
  winter_cheer: [19, -6],
};

/**
 * Renders the 5-layer Izumi rig (1432x2000 canvas from IMEJI slots.json) scaled to `height`,
 * with automatic blinking and vowel lip-sync.
 */
export const IzumiLayered: React.FC<{
  spec: IzumiRigSpec;
  frame: number;
  fps: number;
  mouth: Mouth;
  height?: number;
  style?: React.CSSProperties;
}> = ({ spec, frame, fps, mouth, height = 760, style }) => {
  const scale = height / 2000;
  const width = Math.round(1432 * scale);
  const eyes = blinkEyeState(frame, fps, spec.eyes ?? "open");
  const eyebrows = spec.eyebrows ?? "neutral";
  const mouthKey = mouthFile(mouth);
  const [dx, dy] = BODY_OFFSETS[spec.body] ?? [0, 0];

  return (
    <div style={{ position: "relative", width, height, ...style }}>
      <div
        style={{
          position: "absolute",
          left: 0,
          top: 0,
          width: 1432,
          height: 2000,
          transformOrigin: "0 0",
          transform: `scale(${scale})`,
        }}
      >
        <Img
          src={staticFile(`izumi-layers/body/${spec.body}.png`)}
          style={{ position: "absolute", left: 0, top: 0, width: 1432, height: 2000 }}
        />
        <Img
          src={staticFile(`izumi-layers/eyes/${eyes}.png`)}
          style={{ position: "absolute", left: 439 + dx, top: 468 + dy, width: 500, height: 185 }}
        />
        <Img
          src={staticFile(`izumi-layers/eyebrows/${eyebrows}.png`)}
          style={{ position: "absolute", left: 439 + dx, top: 395 + dy, width: 500, height: 95 }}
        />
        <Img
          src={staticFile(`izumi-layers/mouth/${mouthKey}.png`)}
          style={{ position: "absolute", left: 575 + dx, top: 658 + dy, width: 190, height: 100 }}
        />
      </div>
    </div>
  );
};
