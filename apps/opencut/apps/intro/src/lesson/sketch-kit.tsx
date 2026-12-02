import React, { useId } from "react";
import { interpolate } from "remotion";
import { IZUMI_MOTION, buildSketchLinePath } from "./custom-kit";

/** Sinh ID an toàn, duy nhất cho mỗi scene (tránh trùng ID khi 2 <Sequence> overlap) */
export function useSketchFilterId(prefix = "izumi-chalk"): string {
  const rawId = useId().replace(/[^a-zA-Z0-9_-]/g, "");
  return `${prefix}-${rawId}`;
}

/** Bộ lọc chất phấn bảng / mực trên giấy washi (chỉ gắn khi muốn hiệu ứng sần) */
export const SketchDefs: React.FC<{ id: string; scale?: number }> = ({ id, scale = 1.6 }) => (
  <defs>
    <filter id={id} x="-10%" y="-10%" width="120%" height="120%">
      <feTurbulence type="fractalNoise" baseFrequency="0.04" numOctaves={2} seed={42} result="noise" />
      <feDisplacementMap in="SourceGraphic" in2="noise" scale={scale} xChannelSelector="R" yChannelSelector="G" />
    </filter>
  </defs>
);

/** Mũi tên vẽ tay tự mọc nét — ẩn hoàn toàn trước startFrame & chặn duration <= 1 */
export const SketchArrow: React.FC<{
  x1: number;
  y1: number;
  x2: number;
  y2: number;
  frame: number;
  startFrame: number;
  duration?: number;
  color?: string;
  strokeWidth?: number;
  seed?: number;
  chalkFilterId?: string;
}> = ({
  x1,
  y1,
  x2,
  y2,
  frame,
  startFrame,
  duration = IZUMI_MOTION.dur.draw,
  color = "#FDE68A",
  strokeWidth = 4,
  seed = 101,
  chalkFilterId,
}) => {
  const main = buildSketchLinePath(x1, y1, x2, y2, seed, 2.2, 7);
  if (main.length === 0) return null;

  const safeDur = Math.max(2, duration);
  const lineEnd = startFrame + Math.max(1, Math.round(safeDur * 0.78));
  const headStart = Math.min(startFrame + safeDur - 1, startFrame + Math.round(safeDur * 0.72));

  const angle = Math.atan2(y2 - y1, x2 - x1);
  const headLen = 16;
  const h1x = x2 - headLen * Math.cos(angle - Math.PI / 6);
  const h1y = y2 - headLen * Math.sin(angle - Math.PI / 6);
  const h2x = x2 - headLen * Math.cos(angle + Math.PI / 6);
  const h2y = y2 - headLen * Math.sin(angle + Math.PI / 6);
  const headPath = `M ${h1x.toFixed(1)} ${h1y.toFixed(1)} L ${x2.toFixed(1)} ${y2.toFixed(1)} L ${h2x.toFixed(1)} ${h2y.toFixed(1)}`;
  const exactHeadLen = headLen * 2;

  const lineProg = interpolate(frame, [startFrame, lineEnd], [0, 1], {
    easing: IZUMI_MOTION.easeEmphasized,
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });
  const headProg = interpolate(frame, [headStart, startFrame + safeDur], [0, 1], {
    easing: IZUMI_MOTION.easePlayful,
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });

  return (
    <g
      filter={chalkFilterId ? `url(#${chalkFilterId})` : undefined}
      stroke={color}
      strokeWidth={strokeWidth}
      fill="none"
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      <path
        d={main.d}
        opacity={lineProg > 0 ? 1 : 0}
        strokeDasharray={main.length}
        strokeDashoffset={main.length * (1 - lineProg)}
      />
      <path
        d={headPath}
        opacity={headProg > 0 ? 1 : 0}
        strokeDasharray={exactHeadLen}
        strokeDashoffset={exactHeadLen * (1 - headProg)}
      />
    </g>
  );
};

/** Khung viền vẽ tay tự chạy quanh hộp chữ — đồng bộ chalkFilterId & chặn kích thước/duration biên */
export const SketchBox: React.FC<{
  x: number;
  y: number;
  width: number;
  height: number;
  frame: number;
  startFrame: number;
  duration?: number;
  color?: string;
  fill?: string;
  strokeWidth?: number;
  seed?: number;
  chalkFilterId?: string;
}> = ({
  x,
  y,
  width,
  height,
  frame,
  startFrame,
  duration = IZUMI_MOTION.dur.draw,
  color = "#FFFFFF",
  fill = "rgba(255, 255, 255, 0.06)",
  strokeWidth = 3,
  seed = 202,
  chalkFilterId,
}) => {
  if (width <= 4 || height <= 4) return null;

  const top = buildSketchLinePath(x, y, x + width, y, seed + 1, 1.8, 5);
  const right = buildSketchLinePath(x + width, y, x + width, y + height, seed + 2, 1.8, 4);
  const bottom = buildSketchLinePath(x + width, y + height, x, y + height, seed + 3, 1.8, 5);
  const left = buildSketchLinePath(x, y + height, x, y, seed + 4, 1.8, 4);

  const totalLen = top.length + right.length + bottom.length + left.length;
  if (totalLen === 0) return null;

  const safeDur = Math.max(2, duration);
  const fillStart = Math.min(startFrame + safeDur - 1, startFrame + Math.round(safeDur * 0.65));

  const prog = interpolate(frame, [startFrame, startFrame + safeDur], [0, 1], {
    easing: IZUMI_MOTION.easeStandard,
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });
  const fillOpacity = interpolate(frame, [fillStart, startFrame + safeDur], [0, 1], {
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });

  const combined = `${top.d} ${right.d} ${bottom.d} ${left.d}`;

  return (
    <g>
      <rect x={x + 2} y={y + 2} width={width - 4} height={height - 4} rx={6} fill={fill} opacity={fillOpacity} />
      <path
        d={combined}
        filter={chalkFilterId ? `url(#${chalkFilterId})` : undefined}
        fill="none"
        stroke={color}
        strokeWidth={strokeWidth}
        strokeLinecap="round"
        strokeLinejoin="round"
        opacity={prog > 0 ? 1 : 0}
        strokeDasharray={totalLen}
        strokeDashoffset={totalLen * (1 - prog)}
      />
    </g>
  );
};
