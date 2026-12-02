// Điểm vào Remotion cho CLI. Props đầu vào là PreparedScene (đã chuẩn bị phía Node).
import React from 'react';
import { Composition, registerRoot } from 'remotion';
import { Scene } from './Scene';
import type { PreparedScene } from './prepare';

const fallback: PreparedScene = { width: 1920, height: 1080, fps: 30, durationInFrames: 30, items: [], warnings: [] };

const Root: React.FC = () => (
  <Composition
    id="Ink"
    component={({ scene }: { scene: PreparedScene }) => <Scene scene={scene} />}
    durationInFrames={fallback.durationInFrames}
    fps={fallback.fps}
    width={fallback.width}
    height={fallback.height}
    defaultProps={{ scene: fallback }}
  />
);

registerRoot(Root);
