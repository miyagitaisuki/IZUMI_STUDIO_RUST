import React, { useId } from 'react';
import { useCurrentFrame, useVideoConfig } from 'remotion';
import type { KanjiInk, WriteInk } from '../ink/schema';
import type { TextLayout } from '../ink/font';
import { KANJIVG_VIEWBOX } from '../ink/kanjivg';
import { kanjiStrokeWindow, strokeProgress, furiganaOpacity } from '../ink/kanji-timing';
import { jitterAt } from '../ink/rng';
import { PRESET_COLORS, DEFAULT_PRESET } from '../ink/presets';
import { TOOL_SPECS, DEFAULT_TOOL } from '../ink/tools';
import { InkWrite } from './InkWrite';
import { GrainFilter } from './Grain';

export interface InkKanjiProps {
  ink: KanjiInk;
  /** Nét KanjiVG theo thứ tự viết; null nếu dùng mask. */
  strokes: string[] | null;
  /** Glyph dự phòng khi không có nét (mask). */
  fallback: TextLayout | null;
  /** Ô vuông chứa ký tự, px. */
  box: { x: number; y: number; size: number };
  furigana: TextLayout | null;
  width: number;
  height: number;
  /** Số khung hình để furigana hiện hết (mặc định 0.5 giây). */
  furiganaFadeSeconds?: number;
}

/**
 * Vẽ kanji/kana đúng thứ tự nét theo KanjiVG (R8). Furigana hiện dần sau nét cuối (R9).
 * Không có dữ liệu nét thì vẽ mask glyph bằng InkWrite.
 */
export const InkKanji: React.FC<InkKanjiProps> = ({ ink, strokes, fallback, box, furigana, width, height, furiganaFadeSeconds = 0.5 }) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const seed = ink.style?.seed ?? 1;
  const tool = TOOL_SPECS[ink.style?.tool ?? DEFAULT_TOOL];
  const jitterAmp = ink.style?.jitter ?? tool.jitter;
  const color = PRESET_COLORS[ink.style?.preset ?? DEFAULT_PRESET];
  const { dx: jx, dy: jy } = jitterAt(seed, frame, jitterAmp);

  if (!strokes) {
    if (!fallback) return null;
    const asWrite: WriteInk = { type: 'write', text: ink.text, cue: ink.cue, duration: ink.duration, x: ink.x, y: ink.y, size: ink.size, style: ink.style };
    return <InkWrite ink={asWrite} layout={fallback} width={width} height={height} />;
  }

  const count = strokes.length;
  const window = kanjiStrokeWindow(ink, fps, count);
  const p = (frame - window.startFrame) / window.durationFrames;
  const scale = box.size / KANJIVG_VIEWBOX;
  const strokeWidth = KANJIVG_VIEWBOX * 0.03 * tool.widthFactor;
  const uid = useId().replace(/:/g, '');
  const filterId = `grain-kanji-${uid}`;
  const fade = furiganaOpacity(frame, window, furiganaFadeSeconds * fps);

  return (
    <svg width={width} height={height} viewBox={`0 0 ${width} ${height}`} style={{ position: 'absolute', left: 0, top: 0, overflow: 'visible' }}>
      {tool.grain && <GrainFilter id={filterId} seed={seed} width={width} height={height} />}
      <g transform={`translate(${(box.x + jx).toFixed(2)} ${(box.y + jy).toFixed(2)}) scale(${scale.toFixed(5)})`} fill="none" stroke={color} strokeLinecap="round" strokeLinejoin="round" strokeWidth={strokeWidth} opacity={tool.opacity} filter={tool.grain ? `url(#${filterId})` : undefined}>
        {strokes.map((d, i) => {
          const g = strokeProgress(Math.min(1, Math.max(0, p)), i, count);
          // Nét chưa bắt đầu không render: nếu không, lineCap tròn vẽ thành chấm.
          if (g <= 0) return null;
          return <path key={i} d={d} pathLength={1} strokeDasharray="1 1" strokeDashoffset={1 - g} />;
        })}
      </g>
      {furigana && (
        <g fill={color} opacity={fade * tool.opacity}>
          {furigana.glyphs.filter((g) => g.d !== '').map((g, i) => (
            <path key={i} d={g.d} />
          ))}
        </g>
      )}
    </svg>
  );
};
