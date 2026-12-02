import React, { useId } from 'react';
import { useCurrentFrame, useVideoConfig } from 'remotion';
import type { MarkInk } from '../ink/schema';
import { inkWindow, progressAt } from '../ink/timing';
import { jitterAt } from '../ink/rng';
import { PRESET_COLORS, DEFAULT_PRESET } from '../ink/presets';
import { TOOL_SPECS, DEFAULT_TOOL } from '../ink/tools';
import { toPixelRect, markShape } from '../ink/marks';
import { clamp01 } from '../ink/progress';
import { GrainFilter } from './Grain';

export interface InkMarkProps {
  ink: MarkInk;
  width: number;
  height: number;
}

/**
 * Nét đánh dấu (underline, circle, arrow, highlight) bám theo vùng `target`.
 * Highlight quét ngang; các nét khác vẽ dần theo đường đi.
 * Dụng cụ (style.tool) quyết định độ dày và độ đục; marker cho nét dày, bán trong.
 */
export const InkMark: React.FC<InkMarkProps> = ({ ink, width, height }) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const p = progressAt(frame, inkWindow(ink, fps));

  const seed = ink.style?.seed ?? 1;
  const tool = TOOL_SPECS[ink.style?.tool ?? DEFAULT_TOOL];
  const jitterAmp = ink.style?.jitter ?? tool.jitter;
  const color = ink.color ?? PRESET_COLORS[ink.style?.preset ?? DEFAULT_PRESET];
  const { dx: jx, dy: jy } = jitterAt(seed, frame, jitterAmp);
  const rect = toPixelRect(ink.target, width, height);
  const shape = markShape(ink.kind, rect, { seed, jitter: jitterAmp, from: ink.from });
  const strokeWidth = Math.max(3, height * 0.006) * tool.widthFactor;
  const uid = useId().replace(/:/g, '');
  const filterId = `grain-mark-${uid}`;

  return (
    <svg width={width} height={height} viewBox={`0 0 ${width} ${height}`} style={{ position: 'absolute', left: 0, top: 0, overflow: 'visible' }}>
      {tool.grain && <GrainFilter id={filterId} seed={seed} width={width} height={height} />}
      <g transform={`translate(${jx.toFixed(2)} ${jy.toFixed(2)})`} opacity={tool.opacity} filter={tool.grain ? `url(#${filterId})` : undefined}>
        {shape.kind === 'rect' ? (
          <rect x={shape.rect.x} y={shape.rect.y} width={shape.rect.w * p} height={shape.rect.h} fill={color} fillOpacity={0.35} />
        ) : (
          <g fill="none" stroke={color} strokeWidth={strokeWidth} strokeLinecap="round" strokeLinejoin="round">
            {p > 0 && <path d={shape.geometry.d} pathLength={1} strokeDasharray="1 1" strokeDashoffset={1 - p} />}
            {shape.geometry.head && p > 0.8 && (
              <path d={shape.geometry.head} pathLength={1} strokeDasharray="1 1" strokeDashoffset={1 - clamp01((p - 0.8) / 0.2)} />
            )}
          </g>
        )}
      </g>
    </svg>
  );
};
