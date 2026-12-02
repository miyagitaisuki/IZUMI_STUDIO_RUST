import { staticFile, useCurrentFrame, useVideoConfig } from "remotion";

export type StrokeData = {
  width: number;
  height: number;
  strokes: { d: string; length: number }[];
};

type Props = {
  data: StrokeData;
  /** Chiều rộng hiển thị (px). */
  size?: number;
  color?: string;
  strokeWidth?: number;
  /** Giây bắt đầu viết. */
  start?: number;
  /** Giây viết xong toàn bộ. */
  duration?: number;
};

/** Vẽ chữ theo từng nét, nét sau bắt đầu khi nét trước xong (thời gian theo độ dài nét). */
export const StrokeText: React.FC<Props> = ({
  data,
  size = 1400,
  color = "#1b1b1b",
  strokeWidth = 14,
  start = 0.3,
  duration = 3,
}) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const total = data.strokes.reduce((a, s) => a + s.length, 0);
  const t = (frame / fps - start) / duration; // 0..1
  let drawn = Math.max(0, Math.min(1, t)) * total; // độ dài đã vẽ
  return (
    <svg width={size} height={(size * data.height) / data.width} viewBox={`0 0 ${data.width} ${data.height}`}>
      {data.strokes.map((s, i) => {
        const p = Math.max(0, Math.min(1, drawn / s.length));
        drawn -= s.length;
        return (
          <path
            key={i}
            d={s.d}
            fill="none"
            stroke={color}
            strokeWidth={strokeWidth}
            strokeLinecap="round"
            strokeLinejoin="round"
            strokeDasharray={s.length}
            strokeDashoffset={s.length * (1 - p)}
            opacity={p > 0 ? 1 : 0}
          />
        );
      })}
    </svg>
  );
};

export const strokeFile = (name: string) => staticFile(`strokes/${name}.json`);
