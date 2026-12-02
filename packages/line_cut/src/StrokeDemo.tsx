import { AbsoluteFill } from "remotion";
import { StrokeText, type StrokeData } from "./StrokeText";
import xinChao from "../public/strokes/xin-chao.json";

export const StrokeDemo: React.FC = () => (
  <AbsoluteFill style={{ background: "#fbf6ea", alignItems: "center", justifyContent: "center" }}>
    <StrokeText data={xinChao as StrokeData} />
  </AbsoluteFill>
);
