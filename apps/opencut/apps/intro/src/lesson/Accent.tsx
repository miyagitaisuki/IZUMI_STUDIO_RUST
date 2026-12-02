import { Lottie, type LottieAnimationData } from "@remotion/lottie";
import type { CSSProperties } from "react";
import { useEffect, useState } from "react";
import { AbsoluteFill, cancelRender, continueRender, delayRender, interpolate, Sequence, staticFile, useCurrentFrame, useVideoConfig } from "remotion";

import { SHORTS } from "./shorts";
import { SAFE, SHORTS_SAFE } from "./theme";
import type { AccentPos } from "./types";

const SIZE = 124;
/** Box (width, height) overrides; other files get a box from their own canvas ratio. */
const SIZES: Record<string, [number, number]> = {
  arrow_handdrawn: [180, 104],
  audio_wave: [170, 96],
  underline_draw: [190, 110],
  arrow_handdrawn_blue: [180, 120],
  underline_draw_blue: [240, 60],
  speech_typing: [168, 84],
  subscribe_cta_vi: [400, 120],
  confetti_burst: [360, 360],
  water_ripple_loop: [220, 220],
  mic_speak: [116, 116],
  timer_ring: [110, 110],
  countdown_5s: [110, 110],
};
const LOOPING = new Set([
  "audio_wave", "badge_thinking", "speech_typing", "mic_speak", "swipe_up", "water_ripple_loop", "sparkle_ambient_loop",
]);
const TIMED = new Set(["timer_ring", "countdown_5s"]);
const FULL_FRAME = new Set(["sparkle_ambient_loop"]);
const EMOTION_BADGES = new Set([
  "badge_aha", "badge_angry", "badge_exclaim", "badge_heart",
  "badge_question", "badge_shy", "badge_sigh", "badge_sparkle", "badge_sweat",
]);
const VOICE_PROMPTS = new Set(["badge_thinking", "mic_speak", "audio_wave", "speech_typing", "tap_hand"]);
const CELEBRATION = new Set(["star", "crown_perfect"]);

const AccentInner: React.FC<{
  data: LottieAnimationData;
  kind: string;
  durFrames: number;
  maxOpacity: number;
  box: CSSProperties;
}> = ({ data, kind, durFrames, maxOpacity, box }) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const fadeIn = Math.max(2, Math.round(fps * 0.16));
  const fadeOut = Math.max(3, Math.round(fps * 0.28));
  const alphaIn = interpolate(frame, [0, fadeIn], [0, 1], { extrapolateLeft: "clamp", extrapolateRight: "clamp" });
  const alphaOut = durFrames > fadeOut + fadeIn
    ? interpolate(frame, [durFrames - fadeOut, durFrames - 1], [1, 0], { extrapolateLeft: "clamp", extrapolateRight: "clamp" })
    : 1;
  return (
    <AbsoluteFill style={{ pointerEvents: "none", opacity: Math.min(alphaIn, alphaOut) * maxOpacity }}>
      <div style={box}>
        <Lottie animationData={data} loop={LOOPING.has(kind) || kind.endsWith("_loop")} style={{ width: "100%", height: "100%" }} />
      </div>
    </AbsoluteFill>
  );
};

/** A sticker (public/lottie/<kind>.json) placed by semantic role, auto-fading out when finished so it never freezes. */
export const Accent: React.FC<{ kind: string; at: number; duration?: number; pos?: AccentPos }> = ({ kind, at, duration, pos }) => {
  const { fps, width: frameW, height: frameH } = useVideoConfig();
  const [data, setData] = useState<LottieAnimationData | null>(null);
  const [handle] = useState(() => delayRender(`lottie ${kind}`));
  useEffect(() => {
    fetch(staticFile(`lottie/${kind}.json`))
      .then((r) => r.json())
      .then((json) => {
        setData(json);
        continueRender(handle);
      })
      .catch((e) => cancelRender(e));
  }, [kind, handle]);
  if (!data) return null;

  const isShort = frameW < frameH;
  const zone = isShort ? SHORTS_SAFE : SAFE;
  const raw = data as unknown as { w?: number; h?: number; fr?: number; ip?: number; op?: number };
  const w = raw.w || 200;
  const h = raw.h || 200;
  const fr = raw.fr || 30;
  const animSec = Math.max(0.8, ((raw.op ?? 60) - (raw.ip ?? 0)) / Math.max(1, fr));
  const ratio = w / h;
  const [baseW, baseH] = SIZES[kind] ?? (ratio > 1.3 ? [180, Math.round(180 / ratio)] : [SIZE, SIZE]);
  const scale = pos?.scale ?? 1;
  const width = Math.round(baseW * scale);
  const height = Math.round(baseH * scale);

  const isLoop = LOOPING.has(kind) || kind.endsWith("_loop");
  const resolvedSec = duration && duration > 0
    ? duration
    : TIMED.has(kind)
      ? 5.0
      : FULL_FRAME.has(kind) || kind === "subscribe_cta_vi"
        ? 4.2
        : isLoop
          ? 3.2
          : Math.max(1.8, Math.min(2.6, animSec + 0.45));
  const durFrames = Math.max(6, Math.round(resolvedSec * fps));

  let box: CSSProperties;
  if (pos && (pos.left !== undefined || pos.right !== undefined || pos.top !== undefined || pos.bottom !== undefined)) {
    box = {
      position: "absolute",
      ...(pos.left !== undefined ? { left: pos.left } : {}),
      ...(pos.right !== undefined ? { right: pos.right } : {}),
      ...(pos.top !== undefined ? { top: pos.top } : {}),
      ...(pos.bottom !== undefined ? { bottom: pos.bottom } : {}),
      width,
      height,
    };
  } else if (FULL_FRAME.has(kind)) {
    box = isShort
      ? {
          position: "absolute",
          left: (frameW - (frameH * 16) / 9) / 2,
          top: 0,
          width: (frameH * 16) / 9,
          height: frameH,
        }
      : { position: "absolute", inset: 0 };
  } else if (kind === "subscribe_cta_vi") {
    box = {
      position: "absolute",
      left: zone.left + (zone.width - width) / 2,
      top: zone.top + zone.height - height - 16,
      width,
      height,
    };
  } else if (kind === "confetti_burst") {
    box = isShort
      ? { position: "absolute", left: zone.left + (zone.width - width) / 2, top: zone.top + 80, width, height }
      : { position: "absolute", left: zone.left + (zone.width - width) / 2, top: zone.top + 30, width, height };
  } else if (EMOTION_BADGES.has(kind)) {
    box = isShort
      ? { position: "absolute", right: SHORTS.coveredRight + 190, top: zone.top + 48, width, height }
      : { position: "absolute", right: 420, top: 140, width, height };
  } else if (VOICE_PROMPTS.has(kind)) {
    box = isShort
      ? { position: "absolute", right: SHORTS.coveredRight + 18, top: zone.top + 40, width, height }
      : { position: "absolute", right: 270, bottom: 250, width, height };
  } else if (CELEBRATION.has(kind)) {
    box = isShort
      ? { position: "absolute", right: SHORTS.coveredRight + 18, top: zone.top + 40, width, height }
      : { position: "absolute", right: 210, top: 45, width, height };
  } else if (TIMED.has(kind)) {
    box = {
      position: "absolute",
      left: zone.left + zone.width - width - 24,
      top: zone.top + 22,
      width,
      height,
    };
  } else {
    box = {
      position: "absolute",
      left: zone.left + zone.width - width - 28,
      top: zone.top + 24,
      width,
      height,
    };
  }

  return (
    <Sequence from={Math.round(at * fps)} durationInFrames={durFrames} layout="none">
      <AccentInner
        data={data}
        kind={kind}
        durFrames={durFrames}
        maxOpacity={FULL_FRAME.has(kind) ? 0.65 : 1}
        box={box}
      />
    </Sequence>
  );
};
