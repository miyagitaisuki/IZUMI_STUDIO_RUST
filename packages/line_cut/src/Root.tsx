import { Composition } from "remotion";
import { StrokeDemo } from "./StrokeDemo";

export const Root: React.FC = () => (
  <Composition id="StrokeDemo" component={StrokeDemo} width={1920} height={1080} fps={30} durationInFrames={150} />
);
