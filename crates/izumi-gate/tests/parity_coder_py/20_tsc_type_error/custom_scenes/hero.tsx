import React from 'react';
import { useVideoConfig } from 'remotion';
export default function Bad() {
  const n: number = 'not a number';
  const { width } = useVideoConfig();
  return <div data-audit-role="bad">{n}{width}</div>;
}
