import React from 'react';
import { interpolate, spring, useCurrentFrame, useVideoConfig } from 'remotion';

export interface NextStopHudOverlayProps {
  label?: string;
  sublabel?: string;
  opacity?: number;
  isShort?: boolean;
}

export const NextStopHudOverlay: React.FC<NextStopHudOverlayProps> = ({
  label = 'Next lesson',
  sublabel = 'izumi • next stop',
  opacity = 0.96,
  isShort = false,
}) => {
  const frame = useCurrentFrame();
  const fullText = `next: ${label}`;
  const visibleChars = Math.min(fullText.length, Math.floor(frame / 2));
  const cursorVisible = Math.floor(frame / 18) % 2 === 0;
  const enterOpacity = interpolate(frame, [0, 10], [0, opacity], {
    extrapolateRight: 'clamp',
  });

  return (
    <div
      style={{
        position: 'absolute',
        right: isShort ? 216 : 56,
        top: isShort ? 208 : 22,
        zIndex: 6,
        opacity: enterOpacity,
        backgroundColor: 'rgba(20, 22, 25, 0.92)',
        border: '2px solid #2C3038',
        borderRadius: 12,
        padding: isShort ? '8px 14px' : '10px 18px',
        boxShadow: '0 10px 24px rgba(0,0,0,0.22)',
        fontFamily: '"JetBrains Mono", "Fira Code", monospace',
        pointerEvents: 'none',
      }}
    >
      <div style={{ fontSize: isShort ? 12 : 13, color: '#A3A8B2', marginBottom: 3 }}>
        • {sublabel}
      </div>
      <div
        style={{
          fontSize: isShort ? 18 : 21,
          fontWeight: 700,
          color: '#F5C451',
          letterSpacing: 0.3,
        }}
      >
        {fullText.slice(0, visibleChars)}
        <span style={{ opacity: cursorVisible ? 1 : 0 }}>█</span>
      </div>
    </div>
  );
};

export interface LineBadgeOverlayProps {
  label?: string;
  color?: string;
  opacity?: number;
  isShort?: boolean;
}

export const LineBadgeOverlay: React.FC<LineBadgeOverlayProps> = ({
  label = '文法',
  color = '#D63329',
  opacity = 1,
  isShort = false,
}) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();

  const scale = spring({
    frame,
    fps,
    config: { damping: 13, stiffness: 180, mass: 0.9, overshootClamping: false },
    durationInFrames: 26,
  });

  const pingProgress = (frame % 48) / 48;
  const pingScale = interpolate(pingProgress, [0, 1], [0.75, 1.9]);
  const pingOpacity = interpolate(pingProgress, [0, 1], [0.55, 0]);
  const size = isShort ? 74 : 84;

  return (
    <div
      style={{
        position: 'absolute',
        right: isShort ? 216 : 56,
        top: isShort ? 208 : 22,
        zIndex: 6,
        width: size,
        height: size,
        opacity,
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'center',
        pointerEvents: 'none',
      }}
    >
      <div
        style={{
          position: 'absolute',
          width: size,
          height: size,
          borderRadius: '50%',
          border: `3px solid ${color}`,
          transform: `scale(${pingScale})`,
          opacity: pingOpacity,
        }}
      />
      <div
        style={{
          width: size,
          height: size,
          borderRadius: '50%',
          backgroundColor: color,
          border: '4px solid #FFFFFF',
          boxShadow: '0 10px 24px rgba(0,0,0,0.22)',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
          fontFamily: '"Be Vietnam Pro", "Noto Sans JP", sans-serif',
          fontSize: label.length > 2 ? (isShort ? 22 : 24) : (isShort ? 28 : 32),
          fontWeight: 800,
          color: '#FFFFFF',
          transform: `scale(${scale})`,
        }}
      >
        {label}
      </div>
    </div>
  );
};
