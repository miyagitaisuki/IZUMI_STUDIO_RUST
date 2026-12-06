import { describe, expect, test } from "bun:test";

import {
  SCENE_CONCURRENCY_MAX,
  runScenePool,
  sceneLimit,
} from "./scene-pool.ts";

const GB = 1024 ** 3;
const sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

describe("sceneLimit", () => {
  const TOTAL_16GB = 16 * GB;

  test("máy 16 GB, còn 9 GB trống (dùng 7 GB): chạy 2 cảnh", () => {
    expect(sceneLimit({ totalBytes: TOTAL_16GB, freeBytes: 9 * GB })).toEqual({ limit: 2, reason: "default" });
  });

  test("máy 16 GB, còn 3.5 GB trống (dùng 12.5 GB): hạ về 1 cảnh", () => {
    expect(sceneLimit({ totalBytes: TOTAL_16GB, freeBytes: 3.5 * GB })).toEqual({
      limit: 1,
      reason: "ram-backpressure",
    });
  });

  test("đúng mốc 12 GB đang dùng (còn 4 GB trống): hạ về 1 cảnh; dưới mốc (còn 4.01 GB): vẫn 2", () => {
    expect(sceneLimit({ totalBytes: TOTAL_16GB, freeBytes: 4 * GB })).toEqual({ limit: 1, reason: "ram-backpressure" });
    expect(sceneLimit({ totalBytes: TOTAL_16GB, freeBytes: 4.01 * GB })).toEqual({ limit: 2, reason: "default" });
  });

  test("RAM trống ít nhưng dùng dưới 12 GB (máy 32 GB, còn 5 GB trống, dùng 27 GB): hạ về 1", () => {
    expect(sceneLimit({ totalBytes: 32 * GB, freeBytes: 5 * GB })).toEqual({ limit: 1, reason: "ram-backpressure" });
  });

  test("override ghi đè cả giới hạn và kiểm RAM", () => {
    expect(sceneLimit({ override: 1, totalBytes: TOTAL_16GB, freeBytes: 15 * GB })).toEqual({
      limit: 1,
      reason: "override",
    });
    expect(sceneLimit({ override: 4, totalBytes: TOTAL_16GB, freeBytes: 1 * GB })).toEqual({
      limit: 4,
      reason: "override",
    });
  });

  test("override không hợp lệ thì ném lỗi", () => {
    const base = { totalBytes: TOTAL_16GB, freeBytes: 8 * GB };
    expect(() => sceneLimit({ ...base, override: 0 })).toThrow();
    expect(() => sceneLimit({ ...base, override: 5 })).toThrow();
    expect(() => sceneLimit({ ...base, override: 1.5 })).toThrow();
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
