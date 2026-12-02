import React from 'react';
import { AbsoluteFill } from 'remotion';
import { InkWrite } from '../components/InkWrite';
import { InkMark } from '../components/InkMark';
import { InkKanji } from '../components/InkKanji';
import { InkDraw } from '../components/InkDraw';
import type { PreparedScene } from './prepare';

/** Cảnh render: nền trong suốt (để xuất kênh alpha), vẽ mọi ink đã chuẩn bị. */
export const Scene: React.FC<{ scene: PreparedScene }> = ({ scene }) => {
  const { width, height } = scene;
  return (
    <AbsoluteFill style={{ background: 'transparent' }}>
      {scene.items.map((item, i) => {
        switch (item.kind) {
          case 'write':
            return <InkWrite key={i} ink={item.ink} layout={item.layout} width={width} height={height} />;
          case 'mark':
            return <InkMark key={i} ink={item.ink} width={width} height={height} />;
          case 'kanji':
            return (
              <InkKanji
                key={i}
                ink={item.ink}
                strokes={item.prep.strokes}
                fallback={item.prep.fallback}
                box={item.prep.box}
                furigana={item.prep.furigana}
                width={width}
                height={height}
              />
            );
          case 'draw':
            return <InkDraw key={i} ink={item.ink} svg={item.svg} width={width} height={height} />;
        }
      })}
    </AbsoluteFill>
  );
};
