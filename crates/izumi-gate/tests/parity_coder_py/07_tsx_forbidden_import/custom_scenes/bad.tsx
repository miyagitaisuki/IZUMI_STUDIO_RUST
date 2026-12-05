import { readFileSync } from 'fs';
import React from 'react';
export default function Bad() { const c = useVideoConfig(); readFileSync('x'); return <div data-audit-role="bad" />; }
