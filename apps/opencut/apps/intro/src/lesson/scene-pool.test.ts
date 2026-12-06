import { describe, expect, test } from "bun:test";

import {
  RAM_BACKPRESSURE_BYTES,
  SCENE_CONCURRENCY_MAX,
  runScenePool,
  sceneLimit,
} from "./scene-pool.ts";

const GB = 1024 ** 3;
const sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

describe("sceneLimit", () => {
  test("RAM trống đủ 12 GB: song song tối đa 2 cảnh", () => {
    expect(sceneLimit({ freeBytes: 13 * GB })).toEqual({ limit: SCENE_CONCURRENCY_MAX, reason: "default" });
    expect(sceneLimit({ freeBytes: RAM_BACKPRESSURE_BYTES })).toEqual({ limit: 2, reason: "default" });
  });

  test("RAM trống dưới 12 GB: backpressure về 1 cảnh", () => {
    expect(sceneLimit({ freeBytes: 12 * GB - 1 })).toEqual({ limit: 1, reason: "ram-backpressure" });
  });

  test("override ghi đè cả giới hạn và kiểm RAM", () => {
    expect(sceneLimit({ override: 1, freeBytes: 30 * GB })).toEqual({ limit: 1, reason: "override" });
    expect(sceneLimit({ override: 4, freeBytes: 2 * GB })).toEqual({ limit: 4, reason: "override" });
  });

  test("override không hợp lệ thì ném lỗi", () => {
    expect(() => sceneLimit({ override: 0, freeBytes: GB })).toThrow();
    expect(() => sceneLimit({ override: 5, freeBytes: GB })).toThrow();
    expect(() => sceneLimit({ override: 1.5, freeBytes: GB })).toThrow();
  });
});

describe("runScenePool", () => {
  test("không bao giờ vượt giới hạn và chạy đủ mọi việc", async () => {
    let running = 0;
    let peak = 0;
    const done: number[] = [];
    await runScenePool([1, 2, 3, 4, 5], () => 2, async (item) => {
      running++;
      peak = Math.max(peak, running);
      await sleep(5);
      done.push(item);
      running--;
    });
    expect(peak).toBe(2);
    expect(done.sort()).toEqual([1, 2, 3, 4, 5]);
  });

  test("giới hạn đổi giữa chừng (backpressure) được tôn trọng", async () => {
    // Hai cảnh đầu chạy song song (giới hạn 2). Từ cảnh thứ 3 giới hạn là 1: chỉ mở khi không còn cảnh nào đang chạy.
    let running = 0;
    let startIndex = 0;
    let violation = false;
    let dropped = false;
    await runScenePool([0, 1, 2, 3, 4, 5], () => (dropped ? 1 : 2), async () => {
      startIndex++;
      if (startIndex >= 3 && running > 0) violation = true;
      if (startIndex === 2) dropped = true;
      running++;
      await sleep(5);
      running--;
    });
    expect(startIndex).toBe(6);
    expect(violation).toBe(false);
  });

  test("giới hạn 1 thì chạy tuần tự theo thứ tự", async () => {
    const order: number[] = [];
    await runScenePool([0, 1, 2], () => 1, async (item) => {
      await sleep(2);
      order.push(item);
    });
    expect(order).toEqual([0, 1, 2]);
  });

  test("một việc lỗi: không khởi động việc mới và ném lỗi sau khi việc đang chạy xong", async () => {
    const started: number[] = [];
    let finishedRunning = false;
    const run = runScenePool([0, 1, 2, 3], () => 2, async (item) => {
      started.push(item);
      if (item === 0) throw new Error("boom");
      await sleep(10);
      finishedRunning = true;
    });
    await expect(run).rejects.toThrow("boom");
    expect(started).toEqual([0, 1]);
    expect(finishedRunning).toBe(true);
  });
});
