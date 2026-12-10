import { describe, expect, test } from "bun:test";
import { encoderOptions, sceneProgress } from "./render-options.ts";

describe("encoderOptions", () => {
  test("nvenc đặt bitrate, bản cuối cao hơn bản xem trước", () => {
    expect(encoderOptions({ nvenc: true, preview: false })).toEqual({ hardwareAcceleration: "if-possible", videoBitrate: "12M" });
    expect(encoderOptions({ nvenc: true, preview: true }).videoBitrate).toBe("6M");
  });
  test("không có nvenc: bản cuối giữ x264 mặc định", () => {
    expect(encoderOptions({ nvenc: false, preview: false })).toEqual({});
    expect(encoderOptions({ nvenc: false, preview: true })).toEqual({ x264Preset: "veryfast" });
  });
});

describe("sceneProgress", () => {
  test("cảnh chứa khung vừa render", () => {
    const segments = [{ start: 0 }, { start: 10 }, { start: 20 }, { start: 30 }];
    expect(sceneProgress(segments, 600, 1200, 30).label).toBe("[Scene 3/4 - 50%]");
    expect(sceneProgress(segments, 0, 1200, 30).label).toBe("[Scene 1/4 - 0%]");
  });
});
