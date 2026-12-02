import React from 'react';

/**
 * Bộ lọc hạt phấn: đục lỗ nét theo nhiễu fractal có seed cố định (cùng seed, cùng kết quả).
 * Dùng cho dụng cụ chalk.
 */
export const GrainFilter: React.FC<{ id: string; seed: number; width: number; height: number }> = ({ id, seed, width, height }) => (
  <defs>
    <filter id={id} filterUnits="userSpaceOnUse" x={0} y={0} width={width} height={height}>
      <feTurbulence type="fractalNoise" baseFrequency="0.9" numOctaves={2} seed={seed} result="noise" />
      <feColorMatrix
        in="noise"
        type="matrix"
        values="0 0 0 0 0  0 0 0 0 0  0 0 0 0 0  0 0 0 -1.8 1.5"
        result="mask"
      />
      <feComposite in="SourceGraphic" in2="mask" operator="in" />
    </filter>
  </defs>
);
