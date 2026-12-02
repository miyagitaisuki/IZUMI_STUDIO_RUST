import React from 'react';
import { Composition, registerRoot } from 'remotion';
import { InkWrite } from '../src/components/InkWrite';
import { InkMark } from '../src/components/InkMark';
import { InkKanji } from '../src/components/InkKanji';
import demoKanji from './demo-kanji.json';
import demo from './demo-layout.json';
import type { WriteInk, MarkInk, KanjiInk } from '../src/ink/schema';

const kanji: KanjiInk = { type: 'kanji', text: '日', cue: 3.8, x: 0.78, y: 0.55, size: 0.2, furigana: 'ひ', style: { preset: 'chalk-white', seed: 5 } };

const W = 1920;
const H = 1080;
const FPS = 30;

const write: WriteInk = { type: 'write', text: 'Chữ Việt và 日本語', cue: 0.2, x: 0.1, y: 0.36, size: 0.14, style: { preset: 'chalk-white', seed: 3 } };
const underline: MarkInk = { type: 'mark', kind: 'underline', target: { x: 0.1, y: 0.36, w: 0.5, h: 0.14 }, cue: 2.5, style: { tool: 'marker', preset: 'chalk-yellow' } };
const circle: MarkInk = { type: 'mark', kind: 'circle', target: { x: 0.1, y: 0.6, w: 0.2, h: 0.12 }, cue: 3, style: { tool: 'pen', preset: 'chalk-yellow' } };
const arrow: MarkInk = { type: 'mark', kind: 'arrow', target: { x: 0.5, y: 0.6, w: 0.2, h: 0.12 }, from: 'left', cue: 3.5, style: { preset: 'chalk-white' } };
const highlight: MarkInk = { type: 'mark', kind: 'highlight', target: { x: 0.1, y: 0.3, w: 0.36, h: 0.11 }, cue: 1, color: '#ffe066' };

const Board: React.FC = () => (
  <div style={{ width: W, height: H, background: '#1f2a24', position: 'relative', overflow: 'hidden' }}>
    <InkWrite ink={write} layout={demo.layout as any} width={W} height={H} />
    <InkMark ink={highlight} width={W} height={H} />
    <InkMark ink={underline} width={W} height={H} />
    <InkMark ink={circle} width={W} height={H} />
    <InkMark ink={arrow} width={W} height={H} />
    <InkKanji ink={kanji} strokes={demoKanji.strokes as any} fallback={demoKanji.fallback as any} box={demoKanji.box} furigana={demoKanji.furigana as any} width={W} height={H} />
  </div>
);

const Root: React.FC = () => (
  <Composition id="InkDemo" component={Board} durationInFrames={FPS * 9} fps={FPS} width={W} height={H} />
);

registerRoot(Root);
export default Root;
