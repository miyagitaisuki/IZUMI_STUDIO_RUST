/** Turns a promo spec (`promo/<name>/video.json`) into the video. See ../../README.md for the spec. */
import { AbsoluteFill, Audio, Easing, Img, Sequence, Series, interpolate, staticFile } from "remotion";

import { C, FONT, Jp, SERIF } from "../../../apps/intro/src/lesson/theme";
import { BottomTitle, Camera, Flash, GLOW, GOLD, Gold, Grade, LightLeak, NameTitle, Rule, TopTitle, Trait, cameraAt, fade, useSeconds, type Corner, type Key, type Person } from "./parts";

export const FPS = 30;

type Text =
  | { kind: "title-bottom"; at: number; title: string; sub: string }
  | { kind: "title-top"; at: number; title: string; channel: string }
  | { kind: "name"; at: number; who: string; corner: Corner; more?: string }
  | { kind: "trait"; at: number; who: string; corner: Corner; big: string; small: string };

type Chibi = { at: number; caption: string; sprites: string[] };

type ArtShot = {
  type: "art";
  id: string;
  seconds: number;
  file: string;
  camera: Key[];
  /** Where the face is in the picture (0..1): one point, or `[from_second, x, y]` steps. Particles keep off it. */
  face: [number, number] | [number, number, number][];
  seed?: string;
  leak?: number;
  cuts?: number[];
  text?: Text;
  chibi?: Chibi;
  endScreen?: boolean;
  review?: number[];
};

type QuoteShot = {
  type: "quote";
  id: string;
  seconds: number;
  who: string;
  back: string;
  cutout: string;
  jp: string;
  vi: string;
  voiceAt?: number;
  review?: number[];
};

export type Shot = ArtShot | QuoteShot;
export type Spec = { art: string; people: Record<string, Person>; shots: Shot[] };
export type Props = { spec: Spec; voices: Record<string, string>; leak: string; guides: boolean };

export const totalSeconds = (spec: Spec) => spec.shots.reduce((sum, s) => sum + s.seconds, 0);

const faceAt = (face: ArtShot["face"], t: number): [number, number] => {
  if (typeof face[0] === "number") return face as [number, number];
  const steps = face as [number, number, number][];
  const [, x, y] = steps.reduce((now, step) => (t >= step[0] ? step : now), steps[0]);
  return [x, y];
};

const ChibiCard: React.FC<{ chibi: Chibi }> = ({ chibi }) => {
  const a = fade(useSeconds(), chibi.at);
  return (
    <div style={{ position: "absolute", right: 36, top: 220, width: 420, padding: "14px 16px", borderRadius: 26, background: "rgba(255,255,255,0.94)", border: `3px solid ${GOLD}`, fontFamily: FONT, opacity: a, transform: `translateX(${(1 - a) * 80}px)` }}>
      <div style={{ fontSize: 28, fontWeight: 800, color: C.navy, textAlign: "center" }}>{chibi.caption}</div>
      <div style={{ display: "flex", justifyContent: "center", alignItems: "flex-end", height: 290 }}>
        {chibi.sprites.map((src, i) => (
          <Img key={src} src={staticFile(src)} style={{ height: i === 1 ? 290 : 272, marginLeft: i ? -58 : 0 }} />
        ))}
      </div>
    </div>
  );
};

/** Dashed boxes where YouTube's end-screen elements go. Review stills only. */
const Guides: React.FC = () => {
  const box: React.CSSProperties = { position: "absolute", border: "5px dashed #fff", background: "rgba(15, 23, 42, 0.45)", color: "#fff", fontFamily: FONT, fontSize: 30, fontWeight: 700, display: "flex", alignItems: "center", justifyContent: "center", textAlign: "center" };
  return (
    <>
      <div style={{ ...box, left: 80, top: 690, width: 560, height: 315 }}>chỗ thẻ danh sách phát</div>
      <div style={{ ...box, right: 80, top: 690, width: 560, height: 315 }}>chỗ thẻ video</div>
      <div style={{ ...box, left: 845, top: 735, width: 230, height: 230, borderRadius: "50%" }}>đăng ký</div>
    </>
  );
};

const Lettering: React.FC<{ text: Text; people: Spec["people"] }> = ({ text, people }) => {
  if (text.kind === "title-bottom") return <BottomTitle {...text} />;
  if (text.kind === "title-top") return <TopTitle {...text} />;
  if (text.kind === "name") return <NameTitle who={people[text.who]} at={text.at} corner={text.corner} more={text.more} />;
  return <Trait who={people[text.who]} at={text.at} corner={text.corner} big={text.big} small={text.small} />;
};

/** A key picture with its atmosphere; the particle mask follows the face as the camera moves. */
const ArtView: React.FC<{ shot: ArtShot } & Props> = ({ shot, spec, leak, guides }) => {
  const t = useSeconds();
  const [fx, fy] = faceAt(shot.face, t);
  return (
    <AbsoluteFill>
      <Camera src={`${spec.art}/${shot.file}`} keys={shot.camera} />
      <Grade />
      <Gold seed={shot.seed ?? shot.id} face={cameraAt(shot.camera, t).at(fx, fy)} />
      {shot.leak ? <LightLeak folder={leak} opacity={shot.leak} /> : null}
      {shot.text ? <Lettering text={shot.text} people={spec.people} /> : null}
      {shot.chibi ? <ChibiCard chibi={shot.chibi} /> : null}
      {guides && shot.endScreen ? <Guides /> : null}
      <Flash cuts={shot.cuts} />
    </AbsoluteFill>
  );
};

/** Head height inside each cut-out (fraction), so every quote shot frames the face the same way. */
const HEAD = 0.11;

const QuoteView: React.FC<{ shot: QuoteShot } & Props> = ({ shot, spec }) => {
  const who = spec.people[shot.who];
  const t = useSeconds();
  const k = interpolate(t, [0.9, 3.2], [0, 1], { extrapolateLeft: "clamp", extrapolateRight: "clamp", easing: Easing.inOut(Easing.cubic) });
  const height = 2000;
  const top = 60;
  const headY = top + HEAD * height;
  // After the pull-back, creep back toward the face so the picture never stands still while the line is read.
  const push = interpolate(t, [3.6, shot.seconds], [0, 0.24], { extrapolateLeft: "clamp", extrapolateRight: "clamp", easing: Easing.inOut(Easing.sin) });
  const scale = 1.75 - 0.75 * k + push;
  const a = fade(t, 1.4);
  const b = fade(t, 2.1);
  return (
    <AbsoluteFill style={{ fontFamily: FONT, background: "#2a1708" }}>
      <AbsoluteFill style={{ filter: "blur(26px) brightness(0.55) saturate(1.1)", transform: `scale(${1.12 + 0.12 * (t / shot.seconds)}) translateX(${-30 * (t / shot.seconds)}px)` }}>
        <Img src={staticFile(`${spec.art}/${shot.back}`)} style={{ width: "100%", height: "100%", objectFit: "cover" }} />
      </AbsoluteFill>
      <AbsoluteFill style={{ background: `radial-gradient(ellipse 760px 900px at 25% 40%, ${who.accent}66, transparent 70%)`, mixBlendMode: "screen" }} />
      <Gold seed={`q-${who.romaji}`} face={[480, headY]} />
      <Img
        src={staticFile(`${spec.art}/${shot.cutout}`)}
        style={{ position: "absolute", left: 480, top, height, transform: `translateX(-50%) scale(${scale})`, transformOrigin: `50% ${HEAD * 100}%`, filter: "drop-shadow(0 0 34px rgba(255, 214, 140, 0.45))" }}
      />
      <div style={{ position: "absolute", left: 900, right: 80, top: 0, bottom: 0, display: "flex", flexDirection: "column", justifyContent: "center", gap: 34, color: "#fff", textShadow: GLOW }}>
        <div style={{ opacity: a, fontFamily: SERIF, fontSize: 40, color: GOLD, letterSpacing: 10 }}>{who.romaji}</div>
        <div style={{ opacity: a, transform: `translateX(${(1 - a) * 60}px)` }}>
          <Jp text={shot.jp} rtScale={0.42} style={{ fontSize: 66, fontWeight: 800, lineHeight: 1.75, textWrap: "balance" }} />
        </div>
        <Rule width={420 * b} side="left" />
        <div style={{ opacity: b, fontSize: 48, fontWeight: 700, lineHeight: 1.5, textWrap: "balance" }}>{shot.vi}</div>
      </div>
      <Flash />
    </AbsoluteFill>
  );
};

export const Promo: React.FC<Props> = (props) => (
  <AbsoluteFill style={{ background: "#1b0f05" }}>
    <Series>
      {props.spec.shots.map((shot) => (
        <Series.Sequence key={shot.id} name={shot.id} durationInFrames={Math.round(shot.seconds * FPS)}>
          {shot.type === "art" ? <ArtView shot={shot} {...props} /> : <QuoteView shot={shot} {...props} />}
          {props.voices[shot.id] ? (
            <Sequence from={Math.round((shot.type === "quote" ? (shot.voiceAt ?? 1.5) : 1) * FPS)}>
              <Audio src={staticFile(props.voices[shot.id])} />
            </Sequence>
          ) : null}
        </Series.Sequence>
      ))}
    </Series>
  </AbsoluteFill>
);
