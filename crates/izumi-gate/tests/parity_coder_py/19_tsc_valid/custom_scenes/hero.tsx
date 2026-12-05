import React from 'react';
import { useVideoConfig } from 'remotion';
export default function Hero() {
  const { width } = useVideoConfig();
  return <div data-audit-role="hero">{width}</div>;
}
