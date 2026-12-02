// line_cut (node_modules) imports opentype.js, which ships no type declarations.
// Minimal typing: enough for line_cut's font loader (parse) and layout (glyphs, paths).
declare module "opentype.js" {
  export interface PathCommand {
    type: "M" | "L" | "C" | "Q" | "Z";
    x?: number;
    y?: number;
    x1?: number;
    y1?: number;
    x2?: number;
    y2?: number;
  }
  export interface Path {
    commands: PathCommand[];
    toPathData(decimalPlaces?: number): string;
  }
  export interface Font {
    [key: string]: any;
  }
  const opentype: {
    parse(buffer: ArrayBuffer): Font;
  };
  export default opentype;
}
