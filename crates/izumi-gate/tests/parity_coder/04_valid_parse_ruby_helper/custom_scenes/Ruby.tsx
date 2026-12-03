import React from "react";
import { parseRuby } from "./custom-kit";

const DATA = [{ jp: "勉強{べんきょう}" }];
export const Ruby: React.FC = () => <div>{parseRuby(DATA[0].jp)}</div>;
