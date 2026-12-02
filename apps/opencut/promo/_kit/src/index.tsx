import "@fontsource/be-vietnam-pro/400.css";
import "@fontsource/be-vietnam-pro/700.css";
import "@fontsource/be-vietnam-pro/800.css";
import { Composition, registerRoot } from "remotion";

import { FPS, Promo, totalSeconds, type Props } from "./Promo";

const empty: Props = { spec: { art: "", people: {}, shots: [{ type: "art", id: "empty", seconds: 1, file: "", camera: [{ t: 0, x: 0.5, y: 0.5, s: 1 }], face: [0.5, 0.5] }] }, voices: {}, leak: "", guides: false };

const Root: React.FC = () => (
  <Composition
    id="Promo"
    component={Promo}
    width={1920}
    height={1080}
    fps={FPS}
    durationInFrames={FPS}
    defaultProps={empty}
    calculateMetadata={({ props }) => ({ durationInFrames: Math.round(totalSeconds(props.spec) * FPS) })}
  />
);

registerRoot(Root);
