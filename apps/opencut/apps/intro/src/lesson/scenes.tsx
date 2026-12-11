import type { ReactNode } from "react";
import { AbsoluteFill, Img, OffthreadVideo, interpolate, spring, staticFile, useCurrentFrame, useVideoConfig } from "remotion";

import { IzumiLayered, buildVnVisemes, parseIzumiSpec } from "../IzumiLayered";
import { mouthAt } from "../visemes";

import { Accent } from "./Accent";
import { CustomSceneShell } from "./CustomSceneShell";
import { CUSTOM_SCENE_REGISTRY } from "./_custom_registry.generated";
import { ChromaticPulse, EyeBlinkReveal, GodRaySpotlight, LuminousRibbon, WhiteFlashDissolve } from "../styles/genshin_vodyanitsa/effects";
import { ImpactFlash, SpeedlinesOverlay, StripedIrisWipe } from "../styles/genshin_citlali/effects";
import { CameraViewfinderOverlay, ShutterFlash } from "../styles/genshin_teyvat_style/effects";
import { LineBadgeOverlay, NextStopHudOverlay } from "../styles/subway_map_3d/effects";
import { fitText, fitTextOnNLines } from "./layout-utils";
import { SHORTS } from "./shorts";
import { C, FIRST, FONT, Jp, Pop, SAFE, SHADOW, SHORTS_SAFE, STAGGER, SceneFrame, TONES, useReveal, DIALOGUE_RT } from "./theme";
import { DockContext } from "./theme";
import { DOCK_RIGHT, isCharacterShot } from "./video-bg";
import { practiceTiming, questionEndOf } from "./practice";
import type { DocumentSpec, EmailFieldKey, EmailScene, EmailWindowSpec, ExamplesScene, OverlaySpec, PracticeScene, ChartScene, CompareScene, DialogueScene, GrammarScene, ImageScene, KeywordScene, LessonScene, SceneLayoutMeta, TitleScene, Tone, VnScene } from "./types";

type P<T> = { scene: T; duration: number };

const at = (i: number) => FIRST + i * STAGGER;

const scaleOf = (scene: { layout?: unknown }): number => {
  const m = scene.layout;
  if (m && typeof m === "object" && "font_scale" in m && typeof (m as SceneLayoutMeta).font_scale === "number") {
    return (m as SceneLayoutMeta).font_scale!;
  }
  return 1;
};

const hasFuriLayout = (scene: { layout?: unknown }): boolean => {
  const m = scene.layout;
  return Boolean(m && typeof m === "object" && (m as SceneLayoutMeta).has_furigana);
};

import { Title, Grammar, Compare, Picture, Chart, Dialogue, Keyword, exampleTimes, Examples, Practice } from "./scenes/BasicScenes";
import { Vn, VnAvatar } from "./scenes/VnScene";
import { EmailWindow, Email } from "./scenes/EmailScene";

export { Title, Grammar, Compare, Picture, Chart, Dialogue, Vn, Keyword, exampleTimes, Examples, Practice, EmailWindow, Email };
const SceneOverlay: React.FC<{ overlay?: OverlaySpec; isShort?: boolean }> = ({ overlay, isShort = false }) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  if (!overlay) return null;
  if (overlay.kind === "dust_particles") {
    const opacity = overlay.opacity ?? 0.35;
    const dots = [
      { x: 18, y: 24, r: 4, s: 0.7 },
      { x: 34, y: 16, r: 3, s: 0.5 },
      { x: 52, y: 31, r: 5, s: 0.9 },
      { x: 68, y: 20, r: 3, s: 0.6 },
      { x: 82, y: 38, r: 4, s: 0.8 },
      { x: 25, y: 48, r: 3, s: 0.55 },
    ];
    return (
      <AbsoluteFill style={{ pointerEvents: "none", opacity }}>
        {dots.map((d, i) => (
          <div
            key={i}
            style={{
              position: "absolute",
              left: `${d.x}%`,
              top: `${d.y + Math.sin(frame * 0.04 * d.s + i) * 1.4}%`,
              width: d.r * 2,
              height: d.r * 2,
              borderRadius: "50%",
              background: "rgba(255, 255, 255, 0.75)",
              filter: "blur(1px)",
            }}
          />
        ))}
      </AbsoluteFill>
    );
  }
  if (overlay.kind === "progress_pill" && overlay.total && overlay.total > 0) {
    return (
      <div
        style={{
          position: "absolute",
          right: isShort ? SHORTS.coveredRight + 16 : 56,
          top: isShort ? SHORTS.coveredTop + 8 : 22,
          zIndex: 6,
          background: "rgba(30, 58, 138, 0.88)",
          color: "#ffffff",
          borderRadius: 999,
          padding: isShort ? "4px 14px" : "6px 18px",
          fontSize: isShort ? 20 : 22,
          fontWeight: 800,
          fontFamily: FONT,
          boxShadow: SHADOW,
          pointerEvents: "none",
        }}
      >
        {overlay.current ? `${overlay.current} / ${overlay.total}` : `${overlay.total} mục`}
      </div>
    );
  }
  if (overlay.kind === "white_flash") return <WhiteFlashDissolve />;
  if (overlay.kind === "god_ray") return <GodRaySpotlight intensity={overlay.opacity ?? 0.28} />;
  if (overlay.kind === "luminous_ribbon") return <LuminousRibbon />;
  if (overlay.kind === "speedlines") return <SpeedlinesOverlay />;
  if (overlay.kind === "impact_flash") return <ImpactFlash color={overlay.color} />;
  if (overlay.kind === "camera_viewfinder") return <CameraViewfinderOverlay label={overlay.label} />;
  if (overlay.kind === "shutter_flash") return <ShutterFlash />;
  if (overlay.kind === "next_stop_hud") {
    return <NextStopHudOverlay label={overlay.label} opacity={overlay.opacity} isShort={isShort} />;
  }
  if (overlay.kind === "line_badge") {
    return <LineBadgeOverlay label={overlay.label} color={overlay.color} opacity={overlay.opacity} isShort={isShort} />;
  }
  if (overlay.kind === "magical_transition") {
    const t = frame / fps;
    if (t > 1.1) return null;
    const progress = Math.min(1, t / 0.9);
    const scale = interpolate(progress, [0, 1], [0.55, 1.35]);
    const opacity = interpolate(progress, [0, 0.25, 1], [0, 0.9, 0]);
    const rotate = interpolate(progress, [0, 1], [-18, 22]);
    return (
      <AbsoluteFill style={{ pointerEvents: "none", alignItems: "center", justifyContent: "center", mixBlendMode: "screen", opacity }}>
        <Img
          src={staticFile("illustrations/overlays/magical_transition_cutout.png")}
          style={{ width: 1150, height: 1150, transform: `scale(${scale}) rotate(${rotate}deg)` }}
        />
      </AbsoluteFill>
    );
  }
  if (overlay.kind === "grid_notebook" || overlay.kind === "washi_paper") {
    const opacity = overlay.opacity ?? 0.32;
    const file = overlay.kind === "grid_notebook" ? "tex_grid_notebook.png" : "tex_washi_paper.png";
    return (
      <AbsoluteFill style={{ pointerEvents: "none", opacity, mixBlendMode: "multiply" }}>
        <Img
          src={staticFile(`illustrations/overlays/${file}`)}
          style={{ width: "100%", height: "100%", objectFit: "cover", transform: "scale(1.38)" }}
        />
      </AbsoluteFill>
    );
  }
  return null;
};


const isBackgroundOverlay = (overlay?: OverlaySpec): boolean =>
  overlay?.kind === "grid_notebook" ||
  overlay?.kind === "washi_paper" ||
  overlay?.kind === "dust_particles" ||
  overlay?.kind === "god_ray" ||
  overlay?.kind === "luminous_ribbon";

const BoardStage: React.FC<{ scene: LessonScene; hideBoard?: boolean; beats?: number[]; length?: number }> = ({
  scene,
  hideBoard = false,
  beats,
  length,
}) => {
  const frame = useCurrentFrame();
  const { fps, width, height } = useVideoConfig();
  const isShort = width < height;
  if (scene.template === "vn" || scene.template === "keyword") return null;
  const bg = "background" in scene && typeof scene.background === "string" ? scene.background : "scenes/background/modern_japanese_office_interior_b299132a.webp";
  const isVideoBg = /\.(mp4|webm|mov)$/i.test(bg);
  const isCastDialogue = scene.template === "dialogue" && scene.lines.every((l) => l.who && !l.who.includes("いずみ"));
  const hideSprite = "hide_sprite" in scene && Boolean(scene.hide_sprite);
  const showCast = !isShort && !hideBoard && !isCastDialogue && !hideSprite;
  const lineSprites = "lineSprites" in scene && Array.isArray(scene.lineSprites) ? scene.lineSprites : undefined;
  let activeIdx = 0;
  if (lineSprites && lineSprites.length > 1) {
    const n = lineSprites.length;
    const t = frame / fps;
    if (Array.isArray(beats) && beats.length >= n) {
      for (let i = 0; i < n; i++) {
        if (t >= beats[i] - 0.05) activeIdx = i;
      }
    } else if (Number.isFinite(length) && (length ?? 0) > 0) {
      activeIdx = Math.min(n - 1, Math.floor((t / length!) * n));
    }
  }
  const sp =
    (lineSprites && lineSprites[activeIdx]) ||
    ("sprite" in scene && typeof scene.sprite === "string" ? scene.sprite : "izumi-vn/izumi_teacher/O01_explaining.png");
  const isSoloTeacher = !lineSprites || new Set(lineSprites.map((s) => (s.includes("cast/fumi") ? "fumi" : s.includes("cast/hana") ? "hana" : "izumi"))).size <= 1;
  const lst =
    !isSoloTeacher && "listenerSprite" in scene && typeof scene.listenerSprite === "string" && scene.listenerSprite.trim()
      ? scene.listenerSprite
      : undefined;
  const overlay = "overlay" in scene ? scene.overlay : undefined;
  const breath = 1 + Math.sin(frame / 24) * 0.004;
  const camScale = isVideoBg ? interpolate(frame / fps, [0, Math.max(0.5, length ?? 5)], [1, 1.04], { extrapolateLeft: "clamp", extrapolateRight: "clamp" }) : 1;
  return (
    <AbsoluteFill style={{ pointerEvents: "none" }}>
      {bg ? (
        isVideoBg ? (
          <OffthreadVideo src={staticFile(bg)} muted style={{ width: "100%", height: "100%", objectFit: "cover", transform: `scale(${camScale})` }} />
        ) : (
          <Img src={staticFile(bg)} style={{ width: "100%", height: "100%", objectFit: "cover" }} />
        )
      ) : null}
      <AbsoluteFill style={{ background: "rgba(255, 255, 255, 0.36)" }} />
      {overlay && isBackgroundOverlay(overlay) ? <SceneOverlay overlay={overlay} isShort={isShort} /> : null}
      {showCast ? (
        <>
          {lst ? <VnAvatar sprite={lst} frame={frame} fps={fps} mouth="n" opacity={1} breath={breath} side="left" hasBoard /> : null}
          <VnAvatar sprite={sp} frame={frame} fps={fps} mouth="n" opacity={1} breath={breath} side="right" bob={1} hasBoard />
        </>
      ) : null}
    </AbsoluteFill>
  );
};

const Body: React.FC<{ scene: LessonScene; duration: number; beats?: number[]; beatEnds?: number[]; length?: number; hideBoard?: boolean; cueOffset?: number }> = ({
  scene,
  duration,
  beats,
  beatEnds,
  length,
  hideBoard,
  cueOffset,
}) => {
  switch (scene.template) {
    case "title":
      return <Title scene={scene} duration={duration} />;
    case "grammar":
      return <Grammar scene={scene} duration={duration} />;
    case "compare":
      return <Compare scene={scene} duration={duration} />;
    case "chart":
      return <Chart scene={scene} duration={duration} />;
    case "dialogue":
      return <Dialogue scene={scene} duration={duration} length={length} beats={beats} />;
    case "email":
      return <Email scene={scene} duration={duration} beats={beats} length={length} cueOffset={cueOffset} />;
    case "image":
      return <Picture scene={scene} duration={duration} />;
    case "examples":
      return <Examples scene={scene} duration={duration} beats={beats} />;
    case "practice": {
      const realDuration = length ?? duration;
      const questionEndSec = questionEndOf(beatEnds);
      return (
        <>
          <Practice scene={scene} duration={realDuration} beatEnds={beatEnds} />
          <Accent kind="check" at={practiceTiming(realDuration, scene.think ?? 5, scene.options.length, scene.delay ?? 0, questionEndSec).reveal} duration={2.2} pos={{ right: 420, top: 140 }} />
        </>
      );
    }
    case "vn": {
      // Lesson passes a huge `duration` so the transition does the leaving; `length` is the real time.
      const vnW = useVideoConfig();
      const vnShort = vnW.width < vnW.height;
      return (
        <Vn
          scene={scene}
          duration={length ?? duration}
          beats={beats}
          hideBoard={hideBoard}
          bgOverlay={
            scene.overlay && isBackgroundOverlay(scene.overlay) ? (
              <SceneOverlay overlay={scene.overlay} isShort={vnShort} />
            ) : undefined
          }
        />
      );
    }
    case "keyword":
      return <Keyword scene={scene} duration={duration} />;
    case "custom_scene": {
      const { width, height, fps } = useVideoConfig();
      const isShort = width < height;
      const durationInFrames = Math.max(1, Math.round(duration * fps));
      const key = scene.lesson_id ? `${scene.lesson_id}/${scene.custom_component}` : scene.custom_component;
      const Comp = CUSTOM_SCENE_REGISTRY[key] ?? CUSTOM_SCENE_REGISTRY[scene.custom_component];
      if (!Comp) {
        return (
          <CustomSceneShell sceneId={scene.id ?? scene.custom_component} captionSafe={scene.caption_safe ?? true}>
            <div data-audit-error="custom-scene-crash" data-audit-role="text" style={{ color: "#991b1b", fontSize: 32 }}>
              {`Missing custom_scene component: ${key}`}
            </div>
          </CustomSceneShell>
        );
      }
      const dockLeft = !isShort && isCharacterShot(scene.background);
      // Panel nền trong suốt trên video (nhân vật Blender): phủ tối sẽ làm mờ nhân vật.
      const dim = !(scene.custom_props?.transparentBg === true && /\.(mp4|webm|mov)$/i.test(scene.background ?? ""));
      return (
        <CustomSceneShell sceneId={scene.id ?? scene.custom_component} captionSafe={scene.caption_safe ?? true} dim={dim && !dockLeft} dockLeft={dockLeft}>
          <Comp
            {...(scene.custom_props ?? {})}
            width={dockLeft ? DOCK_RIGHT - 60 : width}
            height={height}
            fps={fps}
            durationInFrames={durationInFrames}
            isShort={isShort}
          />
        </CustomSceneShell>
      );
    }
  }
};

/** A scene, with its accent sticker and optional Auto-Enrichment overlay over it. */
export const SceneView: React.FC<{
  scene: LessonScene;
  duration: number;
  beats?: number[];
  beatEnds?: number[];
  length?: number;
  hideBoard?: boolean;
  cueOffset?: number;
}> = ({ scene, duration, beats, beatEnds, length, hideBoard, cueOffset }) => {
  const { width, height } = useVideoConfig();
  const isShort = width < height;
  const overlay = "overlay" in scene ? scene.overlay : undefined;
  const content = (
    <>
      <BoardStage scene={scene} hideBoard={hideBoard} beats={beats} length={length ?? duration} />
      {overlay && scene.template === "keyword" && isBackgroundOverlay(overlay) ? (
        <div style={{ position: "absolute", inset: 0, zIndex: 0, pointerEvents: "none" }}>
          <SceneOverlay overlay={overlay} isShort={isShort} />
        </div>
      ) : null}
      <DockContext.Provider value={isCharacterShot("background" in scene ? scene.background : undefined)}>
        <Body scene={scene} duration={duration} beats={beats} beatEnds={beatEnds} length={length} hideBoard={hideBoard} cueOffset={cueOffset} />
      </DockContext.Provider>
      {overlay && !isBackgroundOverlay(overlay) ? (
        <SceneOverlay overlay={overlay} isShort={isShort} />
      ) : null}
      {"accent" in scene && scene.accent ? (
        <Accent
          kind={scene.accent}
          at={scene.accent_at ?? 0.8}
          duration={"accent_duration" in scene ? scene.accent_duration : undefined}
          pos={"accent_pos" in scene ? scene.accent_pos : undefined}
        />
      ) : null}
    </>
  );
  if (overlay && overlay.kind === "eye_blink_reveal") return <EyeBlinkReveal>{content}</EyeBlinkReveal>;
  if (overlay && overlay.kind === "chromatic_pulse") return <ChromaticPulse>{content}</ChromaticPulse>;
  if (overlay && overlay.kind === "striped_iris_wipe") return <StripedIrisWipe>{content}</StripedIrisWipe>;
  return content;
};
