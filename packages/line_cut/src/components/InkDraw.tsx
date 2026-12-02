import React, { useId } from 'react';
import { useCurrentFrame, useVideoConfig } from 'remotion';
import type { DrawInk } from '../ink/schema';
import type { SvgDrawData } from '../ink/svg-draw';
import { inkWindow, progressAt } from '../ink/timing';
import { strokeProgress } from '../ink/kanji-timing';
import { jitterAt } from '../ink/rng';
import { PRESET_COLORS, DEFAULT_PRESET } from '../ink/presets';
import { TOOL_SPECS, DEFAULT_TOOL } from '../ink/tools';
import { GrainFilter } from './Grain';

export interface InkDrawProps {
  ink: DrawInk;
  svg: SvgDrawData;
  width: number;
  height: number;
}

/**
 * Vẽ dần các path của một file SVG theo thứ tự xuất hiện (R10).
 * Hình được co theo `size` (chiều rộng, tỉ lệ khung hình) và đặt tại (x, y).
 */
export const InkDraw: React.FC<InkDrawProps> = ({ ink, svg, width, height }) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const p = progressAt(frame, inkWindow(ink, fps));

  const seed = ink.style?.seed ?? 1;
  const tool = TOOL_SPECS[ink.style?.tool ?? DEFAULT_TOOL];
  const jitterAmp = ink.style?.jitter ?? tool.jitter;
  const color = PRESET_COLORS[ink.style?.preset ?? DEFAULT_PRESET];
  const { dx: jx, dy: jy } = jitterAt(seed, frame, jitterAmp);

  const [vbX, vbY, vbW] = svg.viewBox;
  const boxW = (ink.size ?? 0.3) * width;
  const scale = boxW / vbW;
  const left = ink.x * width + jx - vbX * scale;
  const top = ink.y * height + jy - vbY * scale;
  const count = svg.paths.length;
  const uid = useId().replace(/:/g, '');
  const filterId = `grain-draw-${uid}`;

  return (
    <svg width={width} height={height} viewBox={`0 0 ${width} ${height}`} style={{ position: 'absolute', left: 0, top: 0, overflow: 'visible' }}>
      {tool.grain && <GrainFilter id={filterId} seed={seed} width={width} height={height} />}
      <g transform={`translate(${left.toFixed(2)} ${top.toFixed(2)}) scale(${scale.toFixed(5)})`} fill="none" stroke={color} strokeLinecap="round" strokeLinejoin="round" strokeWidth={vbW * 0.025 * tool.widthFactor} opacity={tool.opacity} filter={tool.grain ? `url(#${filterId})` : undefined}>
        {svg.paths.map((d, i) => {
          const g = strokeProgress(p, i, count);
          if (g <= 0) return null;
          return <path key={i} d={d} pathLength={1} strokeDasharray="1 1" strokeDashoffset={1 - g} />;
        })}
      </g>
    </svg>
  );
};
