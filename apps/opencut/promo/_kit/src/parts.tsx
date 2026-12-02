/** Camera, atmosphere and lettering of the promo kit (opening-movie style). See ../../README.md. */
import { AbsoluteFill, Easing, Img, interpolate, random, staticFile, useCurrentFrame, useVideoConfig } from "remotion";

import { FONT, Jp, SERIF } from "../../../apps/intro/src/lesson/theme";

export const W = 1920;
export const H = 1080;
export const GOLD = "#ffe3a1";
export const GLOW = "0 4px 18px rgba(45, 22, 4, 0.85), 0 0 46px rgba(45, 22, 4, 0.55)";

export const useSeconds = () => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  return frame / fps;
};

export const fade = (t: number, from: number, length = 0.6) =>
  interpolate(t, [from, from + length], [0, 1], { extrapolateLeft: "clamp", extrapolateRight: "clamp", easing: Easing.out(Easing.cubic) });

// ---------------------------------------------------------------- camera

/** `x`,`y`: the point of the picture (0..1) the camera looks at. `cut`: jump here instead of travelling. */
export type Key = { t: number; x: number; y: number; s: number; cut?: boolean };

export function cameraAt(keys: Key[], t: number) {
  let i = 0;
  while (i < keys.length - 1 && t >= keys[i + 1].t) i += 1;
  const a = keys[i];
  const b = keys[i + 1];
  let x = a.x;
  let y = a.y;
  let s = a.s;
  if (b && !b.cut && b.t > a.t) {
    const k = interpolate(t, [a.t, b.t], [0, 1], { extrapolateLeft: "clamp", extrapolateRight: "clamp", easing: Easing.inOut(Easing.cubic) });
    x = a.x + (b.x - a.x) * k;
    y = a.y + (b.y - a.y) * k;
    s = a.s + (b.s - a.s) * k;
  } else {
    s = a.s * (1 + 0.012 * (t - a.t)); // held shots still creep in
  }
  const clamp = (v: number, min: number) => Math.min(0, Math.max(min, v));
  const tx = clamp(W / 2 - x * W * s, W * (1 - s));
  const ty = clamp(H / 2 - y * H * s, H * (1 - s));
  return { s, tx, ty, at: (px: number, py: number) => [tx + px * W * s, ty + py * H * s] as const };
}

/** A key picture seen through the camera. It starts out of focus and snaps sharp, also after every cut. */
export const Camera: React.FC<{ src: string; keys: Key[] }> = ({ src, keys }) => {
  const t = useSeconds();
  const { s, tx, ty } = cameraAt(keys, t);
  const since = t - Math.max(...keys.filter((k) => k.cut || k.t === 0).map((k) => (k.t <= t ? k.t : 0)));
  const blur = interpolate(since, [0, 0.55], [16, 0], { extrapolateLeft: "clamp", extrapolateRight: "clamp" });
  return (
    <AbsoluteFill style={{ overflow: "hidden" }}>
      <Img
        src={staticFile(src)}
        style={{ position: "absolute", left: 0, top: 0, width: W, height: H, objectFit: "cover", transformOrigin: "0 0", transform: `translate(${tx}px, ${ty}px) scale(${s})`, filter: `saturate(1.08) brightness(1.02) blur(${blur}px)` }}
      />
    </AbsoluteFill>
  );
};

// ---------------------------------------------------------------- atmosphere

/** Gold motes and soft bokeh drifting up, kept off the face. */
export const Gold: React.FC<{ seed: string; face?: readonly [number, number] }> = ({ seed, face }) => {
  const t = useSeconds();
  const mask = face ? `radial-gradient(ellipse 520px 540px at ${face[0]}px ${face[1]}px, transparent 38%, black 100%)` : undefined;
  const dot = (i: number, big: boolean) => {
    const r = (k: string) => random(`${seed}-${big ? "b" : "s"}-${i}-${k}`);
    const size = big ? 70 + r("size") * 150 : 4 + r("size") * 9;
    const speed = (big ? 10 : 18) + r("speed") * 34;
    const y = (((r("y") * (H + 200) - t * speed) % (H + 200)) + H + 200) % (H + 200) - 100;
    const x = r("x") * W + Math.sin(t * (0.4 + r("sway")) + i) * (big ? 30 : 18);
    const twinkle = 0.55 + 0.45 * Math.sin(t * (1.2 + r("tw") * 2.4) + i * 1.7);
    return (
      <div
        key={`${big}-${i}`}
        style={{
          position: "absolute",
          left: x - size / 2,
          top: y - size / 2,
          width: size,
          height: size,
          borderRadius: "50%",
          background: big
            ? "radial-gradient(circle, rgba(255,214,120,0.55) 0%, rgba(255,196,90,0.28) 55%, rgba(255,196,90,0) 72%)"
            : "radial-gradient(circle, #fff8e1 0%, #ffd56b 45%, rgba(255,190,70,0) 72%)",
          opacity: (big ? 0.5 : 0.95) * twinkle,
          boxShadow: big ? undefined : "0 0 12px 3px rgba(255, 205, 95, 0.65)",
        }}
      />
    );
  };
  return (
    <AbsoluteFill style={{ mixBlendMode: "screen", pointerEvents: "none", maskImage: mask, WebkitMaskImage: mask }}>
      {Array.from({ length: 16 }, (_, i) => dot(i, true))}
      {Array.from({ length: 120 }, (_, i) => dot(i, false))}
    </AbsoluteFill>
  );
};

/** Warm grade and vignette over a picture. */
export const Grade: React.FC = () => (
  <>
    <AbsoluteFill style={{ background: "linear-gradient(135deg, rgba(255,170,60,0.55), rgba(255,120,80,0.15) 55%, rgba(80,90,180,0.35))", mixBlendMode: "soft-light" }} />
    <AbsoluteFill style={{ background: "radial-gradient(ellipse at 50% 45%, rgba(0,0,0,0) 55%, rgba(25,10,0,0.45) 100%)" }} />
  </>
);

/** Frames of the light-leak clip, extracted by build.py (decoding the video inside Remotion was flaky). */
export const LEAK_SECONDS = 3.2;
export const LightLeak: React.FC<{ folder: string; opacity: number }> = ({ folder, opacity }) => {
  const t = useSeconds();
  const frame = useCurrentFrame();
  const level = interpolate(t, [0, 0.4, 2.2, LEAK_SECONDS], [opacity, opacity, opacity * 0.6, 0], { extrapolateRight: "clamp" });
  if (!folder || level <= 0) return null;
  return (
    <AbsoluteFill style={{ mixBlendMode: "screen", opacity: level }}>
      <Img src={staticFile(`${folder}/f${String(frame + 1).padStart(4, "0")}.jpg`)} style={{ width: "100%", height: "100%", objectFit: "cover" }} />
    </AbsoluteFill>
  );
};

/** White flash into and out of a shot, and at hard cuts inside it. */
export const Flash: React.FC<{ cuts?: number[] }> = ({ cuts = [] }) => {
  const frame = useCurrentFrame();
  const { fps, durationInFrames } = useVideoConfig();
  const t = frame / fps;
  let level = Math.max(
    interpolate(frame, [0, 9], [0.92, 0], { extrapolateRight: "clamp" }),
    interpolate(frame, [durationInFrames - 6, durationInFrames - 1], [0, 0.85], { extrapolateLeft: "clamp" }),
  );
  for (const c of cuts) level = Math.max(level, interpolate(t, [c - 0.06, c, c + 0.2], [0, 0.8, 0], { extrapolateLeft: "clamp", extrapolateRight: "clamp" }));
  return <AbsoluteFill style={{ background: "#fffaf0", opacity: level }} />;
};

// ---------------------------------------------------------------- lettering

export type Person = { kanji: string; romaji: string; role: string; accent: string; voice?: string };
export type Corner = ["left" | "right", "top" | "bottom"];

/** Soft dark pool behind lettering, so white type reads on any picture without a box. */
const Pool: React.FC<{ corner: Corner; opacity: number }> = ({ corner: [side, edge], opacity }) => (
  <AbsoluteFill style={{ opacity, background: `radial-gradient(ellipse 980px 640px at ${side === "left" ? "0%" : "100%"} ${edge === "top" ? "0%" : "100%"}, rgba(30,14,2,0.72), rgba(30,14,2,0) 72%)` }} />
);

const place = ([side, edge]: Corner): React.CSSProperties => ({
  position: "absolute",
  [side]: 100,
  [edge]: 70,
  textAlign: side,
  display: "flex",
  flexDirection: "column",
  alignItems: side === "left" ? "flex-start" : "flex-end",
  fontFamily: FONT,
  color: "#fff",
  textShadow: GLOW,
});

export const Rule: React.FC<{ width: number; side: "left" | "right" }> = ({ width, side }) => (
  <div style={{ width, height: 3, margin: "14px 0", background: `linear-gradient(${side === "left" ? 90 : 270}deg, ${GOLD}, rgba(255,227,161,0))` }} />
);

/** Large name over the art, opening-movie style. */
export const NameTitle: React.FC<{ who: Person; corner: Corner; at: number; more?: string }> = ({ who, corner, at, more }) => {
  const t = useSeconds();
  const a = fade(t, at);
  const b = fade(t, at + 0.35);
  const dx = (corner[0] === "left" ? -1 : 1) * (1 - a) * 90;
  return (
    <>
      <Pool corner={corner} opacity={a} />
      <div style={place(corner)}>
        <div style={{ opacity: a, transform: `translateX(${dx}px)` }}>
          <Jp text={who.kanji} rtScale={0.22} style={{ fontFamily: SERIF, fontSize: 210, fontWeight: 700, lineHeight: 1.2, letterSpacing: 6 }} />
        </div>
        <div style={{ opacity: a, fontFamily: SERIF, fontSize: 46, color: GOLD, letterSpacing: 18 + (1 - a) * 22 }}>{who.romaji}</div>
        <Rule width={440 * b} side={corner[0]} />
        <div style={{ opacity: b, fontSize: 60, fontWeight: 800 }}>{who.role}</div>
        {more ? <div style={{ opacity: b, fontSize: 38, fontWeight: 700, marginTop: 4 }}>{more}</div> : null}
      </div>
    </>
  );
};

/** One trait: a big line and a small one, with the name small above. */
export const Trait: React.FC<{ who: Person; corner: Corner; at: number; big: string; small: string }> = ({ who, corner, at, big, small }) => {
  const t = useSeconds();
  const a = fade(t, at);
  return (
    <>
      <Pool corner={corner} opacity={a} />
      <div style={{ ...place(corner), opacity: a, transform: `translateY(${(1 - a) * 40}px)` }}>
        <div style={{ fontFamily: SERIF, fontSize: 36, color: GOLD, letterSpacing: 14 }}>{who.romaji}</div>
        <div style={{ fontSize: 82, fontWeight: 800, lineHeight: 1.35 }}>{big}</div>
        <Rule width={520 * a} side={corner[0]} />
        <div style={{ fontSize: 42, fontWeight: 700 }}>{small}</div>
      </div>
    </>
  );
};

/** Opening title along the bottom. */
export const BottomTitle: React.FC<{ at: number; title: string; sub: string }> = ({ at, title, sub }) => {
  const a = fade(useSeconds(), at, 0.8);
  return (
    <>
      <AbsoluteFill style={{ opacity: a, background: "linear-gradient(180deg, rgba(30,14,2,0) 55%, rgba(30,14,2,0.85) 100%)" }} />
      <div style={{ position: "absolute", left: 0, right: 0, bottom: 66, textAlign: "center", color: "#fff", textShadow: GLOW, fontFamily: FONT, opacity: a }}>
        <div style={{ fontSize: 98, fontWeight: 800, letterSpacing: (1 - a) * 12 }}>{title}</div>
        <div style={{ fontFamily: SERIF, fontSize: 46, letterSpacing: 16, color: GOLD }}>{sub}</div>
      </div>
    </>
  );
};

/** Closing title along the top, with the channel name in a pill. */
export const TopTitle: React.FC<{ at: number; title: string; channel: string }> = ({ at, title, channel }) => {
  const a = fade(useSeconds(), at);
  return (
    <>
      <AbsoluteFill style={{ opacity: a, background: "linear-gradient(180deg, rgba(30,14,2,0.78) 0%, rgba(30,14,2,0) 26%)" }} />
      <div style={{ position: "absolute", left: 0, right: 0, top: 26, textAlign: "center", color: "#fff", textShadow: GLOW, fontFamily: FONT, opacity: a }}>
        <div style={{ fontSize: 80, fontWeight: 800 }}>{title}</div>
        <span style={{ display: "inline-block", padding: "4px 30px", borderRadius: 999, background: "rgba(45, 22, 4, 0.82)", border: `2px solid ${GOLD}`, fontFamily: SERIF, fontSize: 40, color: GOLD, letterSpacing: 4 }}>{channel}</span>
      </div>
    </>
  );
};
