import { describe, expect, it } from 'vitest';
import { TOOL_SPECS, DEFAULT_TOOL } from '../src/ink/tools';

describe('drawing tools', () => {
  it('chalk is the default and has grain', () => {
    expect(DEFAULT_TOOL).toBe('chalk');
    expect(TOOL_SPECS.chalk.grain).toBe(true);
  });

  it('marker is thickest and semi-transparent; pen is thinnest and opaque', () => {
    expect(TOOL_SPECS.marker.widthFactor).toBeGreaterThan(TOOL_SPECS.chalk.widthFactor);
    expect(TOOL_SPECS.pen.widthFactor).toBeLessThan(TOOL_SPECS.chalk.widthFactor);
    expect(TOOL_SPECS.marker.opacity).toBeLessThan(1);
    expect(TOOL_SPECS.pen.opacity).toBe(1);
    expect(TOOL_SPECS.marker.grain).toBe(false);
    expect(TOOL_SPECS.pen.grain).toBe(false);
  });
});
