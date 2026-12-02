import React, { useId } from 'react';
import { useCurrentFrame, useVideoConfig } from 'remotion';
import type { TextLayout } from '../ink/font';
import { inkWindow, progressAt } from '../ink/timing';
import { jitterAt } from '../ink/rng';
import { PRESET_COLORS, DEFAULT_PRESET } from '../ink/presets';
import { TOOL_SPECS, DEFAULT_TOOL } from '../ink/tools';
import { glyphProgress } from '../ink/progress';
import type { WriteInk } from '../ink/schema';
import { GrainFilter } from './Grain';

export interface InkWriteProps {
  ink: WriteInk;
  /** Kết quả bố cục từ layoutText(), đã tính theo cỡ chữ và vị trí của ink. */
  layout: TextLayout;
  width: number;
  height: number;
}

/**
 * Viết chữ từng ký tự theo kiểu tô dần: mỗi ký tự được lộ ra từ trái sang phải
 * trong khung của chính nó (clipPath), theo thứ tự ký tự. Frame cuối là ruột chữ
 * đầy đủ, khớp chữ tĩnh (R3).
 *
 * Cách vẽ trước đó (viền nét bằng stroke-dasharray + fill) làm ký tự る trong 食べる
 * chỉ hiện một mảnh trong Remotion; đã bỏ. Mất hiệu ứng viết theo từng nét.
 * Dụng cụ (style.tool) quyết định độ đục và hạt. Rung tay lấy từ seed nên render lặp lại y hệt.
 */
export const InkWrite: React.FC<InkWriteProps> = ({ ink, layout, width, height }) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const p = progressAt(frame, inkWindow(ink, fps));
  const uid = useId().replace(/:/g, '');

  const seed = ink.style?.seed ?? 1;
  const tool = TOOL_SPECS[ink.style?.tool ?? DEFAULT_TOOL];
  const jitterAmp = ink.style?.jitter ?? tool.jitter;
  const color = PRESET_COLORS[ink.style?.preset ?? DEFAULT_PRESET];
  const { dx: jx, dy: jy } = jitterAt(seed, frame, jitterAmp);
  const fontPx = (ink.size ?? 0.1) * height;
  const drawn = layout.glyphs.filter((g) => g.d !== '');
  const count = drawn.length;
  const filterId = `grain-${uid}`;

  return (
    <svg width={width} height={height} viewBox={`0 0 ${width} ${height}`} style={{ position: 'absolute', left: 0, top: 0, overflow: 'visible' }}>
      {tool.grain && <GrainFilter id={filterId} seed={seed} width={width} height={height} />}
      <defs>
        {drawn.map((glyph, i) => {
          const g = glyphProgress(p, i, count);
          return (
            <clipPath key={`clip-${i}`} id={`${uid}-c${i}`}>
              <rect x={glyph.x} y={glyph.y - fontPx * 1.1} width={Math.max(0, glyph.advance * g)} height={fontPx * 1.5} />
            </clipPath>
          );
        })}
      </defs>
      <g
        transform={`translate(${jx.toFixed(2)} ${jy.toFixed(2)})`}
        fill={color}
        opacity={tool.opacity}
        filter={tool.grain ? `url(#${filterId})` : undefined}
      >
        {drawn.map((glyph, i) => {
          const g = glyphProgress(p, i, count);
          if (g <= 0) return null; // ký tự chưa bắt đầu: không vẽ
          return <path key={`${glyph.char}-${i}`} d={glyph.d} clipPath={`url(#${uid}-c${i})`} />;
        })}
      </g>
    </svg>
  );
};
