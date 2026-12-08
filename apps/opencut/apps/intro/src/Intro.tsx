import {
  AbsoluteFill,
  Audio,
  Img,
  OffthreadVideo,
  Sequence,
  interpolate,
  spring,
  staticFile,
  useCurrentFrame,
  useVideoConfig,
} from "remotion";

import { IzumiLayered, parseIzumiSpec } from "./IzumiLayered";

import type { IntroProps } from "./types";
import type { Mouth } from "./visemes";
import { C, DIALOGUE_RT, FONT, Jp, SERIF, SHADOW } from "./lesson/theme";
import { mouthAt } from "./visemes";

/** Seconds before the avatar starts talking, and after it stops. */
export const LEAD_IN = 0.8;
export const TAIL = 1.2;

function titleSize(title: string): number {
  const plain = title.replace(/\{[^}]+\}/g, "");
  if (plain.length <= 6) return 120;
  if (plain.length <= 12) return 92;
  if (plain.length <= 18) return 72;
  return 58;
}

export const Intro: React.FC<IntroProps> = ({ scene, avatar, voice, voiceSeconds, visemes }) => {
  const frame = useCurrentFrame();
  const { fps, durationInFrames } = useVideoConfig();
  const seconds = frame / fps;
  const isOutro = scene.scene_type === "outro";
  const [from, to] = scene.colors ?? (isOutro ? [C.ink, C.navy] : [C.navy, C.navySoft]);

  const enter = spring({ frame, fps, config: { damping: 14 } });
  const card = spring({ frame: frame - fps * 0.25, fps, config: { damping: 16 } });
  const talking = seconds - LEAD_IN;
  const vnSprite = scene.sprite ?? avatar.vn?.sprite;
  const fadeIn = interpolate(frame, [0, Math.round(fps * 0.25)], [0, 1], { extrapolateLeft: "clamp", extrapolateRight: "clamp" });
  const fadeOut = interpolate(frame, [Math.max(0, durationInFrames - Math.round(fps * 0.3)), durationInFrames], [1, 0], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });

  return (
    <AbsoluteFill
      style={{
        background: `linear-gradient(150deg, ${from} 0%, ${to} 100%)`,
        overflow: "hidden",
        opacity: fadeIn * fadeOut,
      }}
    >
      {/* Optional background: a looping video, or a still picture with a slow zoom, under a readability scrim */}
      {scene.video_bg ? (
        <AbsoluteFill>
          {/\.(png|jpe?g|webp)$/i.test(scene.video_bg) ? (
            <Img
              src={staticFile(scene.video_bg)}
              style={{
                width: "100%",
                height: "100%",
                objectFit: "cover",
                transform: `scale(${1 + 0.05 * (frame / durationInFrames)})`,
              }}
            />
          ) : (
            <OffthreadVideo
              src={staticFile(scene.video_bg)}
              muted
              playbackRate={0.5}
              style={{
                width: "100%",
                height: "100%",
                objectFit: "cover",
                transform: `scale(${1 + 0.04 * (frame / Math.max(1, durationInFrames))})`,
              }}
            />
          )}
          <AbsoluteFill
            style={{
              background: isOutro
                ? "linear-gradient(150deg, rgba(15, 23, 42, 0.52) 0%, rgba(30, 58, 138, 0.44) 100%)"
                : "linear-gradient(150deg, rgba(15, 23, 42, 0.45) 0%, rgba(30, 58, 138, 0.38) 100%)",
            }}
          />
        </AbsoluteFill>
      ) : null}

      {/* Subtle IMEJI ambient glow behind the avatar and top accent bar */}
      <div
        style={{
          position: "absolute",
          left: -120,
          bottom: -160,
          width: 1050,
          height: 1050,
          borderRadius: "50%",
          background: `radial-gradient(circle, ${isOutro ? "rgba(96,165,250,0.22)" : "rgba(191,219,254,0.26)"} 0%, rgba(30,58,138,0) 70%)`,
          pointerEvents: "none",
        }}
      />
      <div
        style={{
          position: "absolute",
          top: 0,
          left: 0,
          right: 0,
          height: 8,
          background: `linear-gradient(90deg, ${C.rose}, ${C.pink}, ${C.navySoft})`,
        }}
      />

      <div
        style={{
          position: "absolute",
          left: vnSprite ? 40 : 0,
          bottom: vnSprite ? -20 : -60,
          transform: `translateY(${(1 - enter) * 400}px)`,
        }}
      >
        {vnSprite ? (
          <VnSpriteAvatar
            sprite={vnSprite}
            frame={frame}
            fps={fps}
            mouth={mouthAt(visemes, talking)}
            speaking={talking > 0 && talking < voiceSeconds}
          />
        ) : avatar.poses ? (
          <PoseAvatar
            avatar={avatar}
            frame={frame}
            fps={fps}
            gesture={gestureTimeline(scene.gestures, talking, LEAD_IN, fps)}
            speaking={talking > 0 && talking < voiceSeconds}
          />
        ) : (
          <Avatar
            avatar={avatar}
            frame={frame}
            fps={fps}
            mouth={mouthAt(visemes, talking)}
            gesture={gestureTimeline(scene.gestures, talking, LEAD_IN, fps)}
            smiling={talking > voiceSeconds + 0.3}
          />
        )}
        {scene.effects && <Effects avatar={avatar} effects={scene.effects} frame={frame} fps={fps} />}
      </div>
      <div
        style={{
          position: "absolute",
          right: 80,
          top: isOutro ? 64 : 76,
          width: 960,
          opacity: card,
          transform: `translateX(${(1 - card) * 120}px)`,
          fontFamily: FONT,
          color: "#fff",
          textShadow: "0 6px 24px rgba(15, 23, 42, 0.38)",
        }}
      >
        {scene.subtitle && (
          <div
            style={{
              display: "inline-block",
              fontSize: scene.subtitle.replace(/\{[^}]+\}/g, "").length > 16 ? 38 : 44,
              fontWeight: 700,
              padding: "10px 30px",
              borderRadius: 999,
              background: isOutro ? C.rose : C.navySoft,
              color: isOutro ? C.ink : "#fff",
              boxShadow: SHADOW,
              textShadow: "none",
              whiteSpace: "nowrap",
            }}
          >
            <Jp text={scene.subtitle} />
          </div>
        )}
        {scene.title && (
          <div
            style={{
              fontFamily: SERIF,
              fontSize: titleSize(scene.title),
              fontWeight: 700,
              marginTop: 20,
              lineHeight: 1.2,
              textWrap: "balance",
              wordBreak: "keep-all",
            }}
          >
            <Jp text={scene.title} style={{ fontFamily: SERIF }} />
          </div>
        )}
        {isOutro && (
          <div style={{ display: "flex", gap: 16, marginTop: 22, flexWrap: "wrap", textShadow: "none" }}>
            <div
              style={{
                padding: "10px 24px",
                borderRadius: 18,
                background: "rgba(15, 23, 42, 0.55)",
                border: `2px solid ${C.rose}`,
                color: C.pinkSoft,
                fontSize: 28,
                fontWeight: 600,
              }}
            >
              Nhớ đọc to để ôn bài
            </div>
            <div
              style={{
                padding: "10px 24px",
                borderRadius: 18,
                background: "rgba(15, 23, 42, 0.55)",
                border: "2px solid #ffd230",
                color: "#ffd230",
                fontSize: 28,
                fontWeight: 600,
              }}
            >
              Đón xem bài tiếp theo
            </div>
          </div>
        )}
      </div>
      <Caption text={scene.text} translation={scene.translation} visible={talking > -0.2} />
      {voice && (
        <Sequence from={Math.round(LEAD_IN * fps)}>
          <Audio src={staticFile(voice)} />
        </Sequence>
      )}
    </AbsoluteFill>
  );
};

const VnSpriteAvatar: React.FC<{
  sprite: string;
  frame: number;
  fps: number;
  mouth: Mouth;
  speaking: boolean;
}> = ({ sprite, frame, fps, mouth, speaking }) => {
  const breath = 1 + Math.sin(frame / 22) * 0.006 + (speaking ? Math.sin(frame / 5) * 0.004 : 0);
  const sway = Math.sin(frame / 38) * 0.8;
  const layered = parseIzumiSpec(sprite);
  const motionStyle: React.CSSProperties = {
    transformOrigin: "50% 100%",
    transform: `rotate(${sway}deg) scaleY(${breath})`,
    filter: "drop-shadow(0 18px 34px rgba(15, 23, 42, 0.35))",
  };
  if (layered) {
    return (
      <IzumiLayered
        spec={layered}
        frame={frame}
        fps={fps}
        mouth={speaking ? mouth : "n"}
        height={980}
        style={motionStyle}
      />
    );
  }
  return (
    <Img
      src={staticFile(sprite)}
      style={{
        height: 980,
        width: "auto",
        ...motionStyle,
      }}
    />
  );
};

type GestureState = {
  current?: string;
  previous?: string;
  /** Video frame the current gesture began on. */
  startFrame: number;
};

/** A whole-picture pose per sentence: crossfade with a small hop, a slow sway and a breath. */
const PoseAvatar: React.FC<{
  avatar: IntroProps["avatar"];
  frame: number;
  fps: number;
  gesture: GestureState;
  speaking: boolean;
}> = ({ avatar, frame, fps, gesture, speaking }) => {
  const poses = avatar.poses ?? {};
  const [w, h] = avatar.size;
  const scale = 1040 / h;
  const base = `avatars/${avatar.folder}/`;
  const first = Object.values(poses)[0];
  const current = poses[gesture.current ?? ""] ?? first;
  const previous = gesture.previous ? poses[gesture.previous] : undefined;
  const since = frame - gesture.startFrame;
  const fade = previous ? Math.min(1, Math.max(0, since / 4)) : 1;
  const hop = previous ? Math.max(0, 1 - since / 10) * -16 * Math.sin((Math.min(since, 10) / 10) * Math.PI) : 0;
  const sway = Math.sin(frame / 34) * 1.2;
  const breath = 1 + Math.sin(frame / 20) * 0.006 + (speaking ? Math.sin(frame / 5) * 0.003 : 0);
  const pic = (file: string, opacity: number) => (
    <Img
      key={file}
      src={staticFile(base + file)}
      style={{ position: "absolute", left: 0, top: 0, width: w * scale, height: h * scale, opacity }}
    />
  );
  return (
    <div
      style={{
        position: "relative",
        width: w * scale,
        height: h * scale,
        transformOrigin: "50% 100%",
        transform: `translateY(${hop}px) rotate(${sway}deg) scaleY(${breath})`,
      }}
    >
      {previous && fade < 1 && pic(previous, 1)}
      {pic(current, fade)}
    </div>
  );
};

const Avatar: React.FC<{
  avatar: IntroProps["avatar"];
  frame: number;
  fps: number;
  mouth: Mouth;
  gesture: GestureState;
  smiling: boolean;
}> = ({ avatar, frame, fps, mouth, gesture, smiling }) => {
  const layers = avatar.layers;
  if (!layers) return null;
  const [w, h] = avatar.size;
  const scale = 1040 / h;
  const height = h * scale;
  const base = `avatars/${avatar.folder}/`;
  const layer = (file: string, style?: React.CSSProperties) => (
    <Img
      key={file}
      src={staticFile(base + file)}
      style={{ position: "absolute", inset: 0, width: "100%", height: "100%", ...style }}
    />
  );
  const eyes =
    smiling && layers.eyes_happy
      ? layers.eyes_happy
      : blinking(frame, fps)
        ? layers.eyes_closed
        : layers.eyes_open;
  const box: React.CSSProperties = { position: "relative", width: w * scale, height };

  const rig = avatar.rig;
  if (!rig) {
    // One still picture: breathe and sway the whole of it.
    const bob = Math.sin((frame / fps) * Math.PI * 0.9) * 8;
    const sway = Math.sin((frame / fps) * Math.PI * 0.45) * 1.5;
    return (
      <div style={{ ...box, transform: `translateY(${bob}px) rotate(${sway}deg)`, transformOrigin: "50% 100%" }}>
        {layers.body && layer(layers.body)}
        {layer(eyes)}
        {layer(layers.mouth[mouth])}
      </div>
    );
  }

  const [nx, ny] = rig.neck;
  const speaking = mouth !== "n";

  // Breathing: the torso stretches from the hips (scaleY); whatever sits on
  // it (arms at the shoulders, the head at the neck) rides up with it.
  const breathe = 1 + Math.sin(frame / 22) * 0.012;
  const lift = (yFraction: number) => -(breathe - 1) * height * (1 - yFraction);

  // A gesture change is a beat, not a cut: the arms dip and spring back while
  // the old pose fades out over 3 frames, the body dips a little with them.
  const since = frame - gesture.startFrame;
  const swap = spring({ frame: since, fps, config: { damping: 14, stiffness: 220 } });
  const armBounce = gesture.previous ? (1 - swap) * 14 : 0;
  const bodyDip = gesture.previous ? (1 - swap) * 6 : 0;
  const fadeIn = gesture.previous ? Math.min(1, Math.max(0, since / 3)) : 1;
  const arms = rig.arms[gesture.current ?? ""] ?? Object.values(rig.arms)[0];
  const previousArms = gesture.previous ? rig.arms[gesture.previous] : undefined;

  // Head: slow tilt, leaning with the gesture, a small nod while speaking.
  const headTilt = Math.sin(frame / 28) * 2.5 + (gesture.current === "tip" ? -2 : gesture.current ? 1.5 : 0);
  const nod = speaking ? Math.sin(frame * 0.6) * 1.5 : 0;
  const hairRotate = Math.sin((frame - 6) / 30) * 3.5;

  // A glance towards the board (on her left, the viewer's right) for a second
  // after she starts presenting it, then back to the learners.
  const presenting = ["explain", "point", "pointer"].includes(gesture.current ?? "");
  const glance = presenting
    ? interpolate(since, [0, 6, fps * 0.9, fps * 1.2], [0, 1, 1, 0], { extrapolateLeft: "clamp", extrapolateRight: "clamp" })
    : 0;
  const glanceX = glance * 5;

  const shoulderY = lift(0.425) + bodyDip;
  return (
    <div style={box}>
      {rig.hair_back &&
        layer(rig.hair_back, {
          transform: `translateY(${lift(ny) + bodyDip}px) rotate(${hairRotate}deg)`,
          transformOrigin: `${nx * 100}% ${ny * 100 - 10}%`,
        })}
      {layer(rig.torso, {
        transform: `translateY(${bodyDip}px) scaleY(${breathe})`,
        transformOrigin: "50% 100%",
      })}
      {/* The old pose stays solid underneath until the new one, fading in
          on top, has covered it: no see-through arms mid-swap. */}
      {previousArms && fadeIn < 1 && layer(previousArms, { transform: `translateY(${shoulderY}px)` })}
      {arms && layer(arms, { opacity: fadeIn, transform: `translateY(${shoulderY + armBounce}px)` })}
      {rig.shoulders && layer(rig.shoulders, { transform: `translateY(${shoulderY}px)` })}
      <div
        style={{
          position: "absolute",
          inset: 0,
          transform: `translateY(${lift(ny) + bodyDip + nod}px) rotate(${headTilt}deg)`,
          transformOrigin: `${nx * 100}% ${ny * 100}%`,
        }}
      >
        {layer(rig.head)}
        {layer(eyes, { transform: `translateX(${glanceX}px)` })}
        {layer(layers.mouth[mouth])}
      </div>
    </div>
  );
};

/** The gesture at `seconds` of speech: the last one started by then. */
export function gestureAt(gestures: { at: number; gesture: string }[] | undefined, seconds: number): string | undefined {
  return gestureTimeline(gestures, seconds, 0, 1).current;
}

/** The current gesture, the one before it, and the frame it started on. */
export function gestureTimeline(
  gestures: { at: number; gesture: string }[] | undefined,
  seconds: number,
  leadIn: number,
  fps: number,
): GestureState {
  const sorted = [...(gestures ?? [])].sort((a, b) => a.at - b.at);
  let state: GestureState = { startFrame: 0 };
  for (const g of sorted) {
    if (g.at > seconds) break;
    state = { current: g.gesture, previous: state.current, startFrame: Math.round((leadIn + g.at) * fps) };
  }
  return state;
}

/** Anime sticker effects (💡 💧 ✨ ❗) popping beside her head. */
const Effects: React.FC<{
  avatar: IntroProps["avatar"];
  effects: { at: number; type: string; duration?: number }[];
  frame: number;
  fps: number;
}> = ({ avatar, effects, frame, fps }) => {
  const layers = avatar.layers;
  if (!layers) return null;
  const [w, h] = avatar.size;
  const scale = 1040 / h;
  return (
    <>
      {effects.map((effect, i) => {
        const file = avatar.fx?.[effect.type];
        const start = Math.round((LEAD_IN + effect.at) * fps);
        const end = start + Math.round((effect.duration ?? 1.6) * fps);
        if (!file || frame < start || frame > end + 8) return null;
        const pop = spring({ frame: frame - start, fps, config: { damping: 12, stiffness: 180 } });
        const out = interpolate(frame, [end, end + 8], [1, 0], { extrapolateLeft: "clamp", extrapolateRight: "clamp" });
        const bob = Math.sin((frame - start) / 6) * 4;
        return (
          <Img
            key={i}
            src={staticFile(`avatars/${avatar.folder}/${file}`)}
            style={{
              position: "absolute",
              // Up and to the right of her head.
              left: w * scale * 0.64,
              top: h * scale * 0.04 + bob,
              width: 150,
              transform: `scale(${pop})`,
              opacity: Math.min(1, pop * 1.5) * out,
            }}
          />
        );
      })}
    </>
  );
};

/** Blinks every 2.5–4 s for about 0.12 s, the same way on every render. */
function blinking(frame: number, fps: number): boolean {
  const t = frame / fps;
  let next = 1.6;
  let i = 0;
  while (next <= t) {
    if (t < next + 0.12) return true;
    i += 1;
    next += 2.5 + ((i * 7919) % 15) / 10;
  }
  return false;
}

/** Same light dialogue box as the lesson scenes (DESIGN.md 2.5): Vietnamese on top, Japanese below. */
const Caption: React.FC<{ text: string; translation?: string; visible: boolean }> = ({
  text,
  translation,
  visible,
}) => {
  const vi = translation?.trim() ?? "";
  const jpPlainLen = text.replace(/\{[^}]+\}/g, "").length;
  return (
    <div
      style={{
        position: "absolute",
        // Right of the avatar, strictly in the lower half so it never overlaps the title card above.
        left: 730,
        right: 60,
        bottom: 28,
        opacity: visible ? 1 : 0,
        fontFamily: FONT,
        background: "rgba(255, 255, 255, 0.97)",
        borderRadius: 28,
        border: `4px solid ${C.pink}`,
        boxShadow: SHADOW,
        padding: "42px 40px 22px",
        textAlign: "center",
        textWrap: "balance",
      }}
    >
      <div
        style={{
          position: "absolute",
          top: -26,
          right: 36,
          background: C.navy,
          color: "#fff",
          borderRadius: 20,
          padding: "6px 28px",
          boxShadow: SHADOW,
        }}
      >
        <Jp text="いずみ先生" style={{ fontSize: 34, fontWeight: 800 }} />
      </div>
      {vi ? (
        <div style={{ fontSize: vi.length > 90 ? 32 : 40, fontWeight: 700, color: C.ink, lineHeight: 1.32 }}>{vi}</div>
      ) : null}
      <div style={{ marginTop: vi ? 8 : 0 }}>
        <Jp
          text={text}
          rtScale={DIALOGUE_RT}
          style={{ fontSize: vi ? (jpPlainLen > 44 ? 32 : 36) : 44, fontWeight: vi ? 600 : 700, color: C.ink, lineHeight: 1.5 }}
        />
      </div>
    </div>
  );
};
