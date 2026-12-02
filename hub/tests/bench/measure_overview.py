"""Đo chi phí của việc dashboard poll danh sách job (xem docs/SCALING.md, mục 2.1).

Dùng (lesson_jobs đang chạy, đã bơm job bằng seed_jobs.py):
    python tests/bench/measure_overview.py [--tabs 3]
In: thời gian và dung lượng `GET /jobs`, thời gian `izumi` overview, và độ trễ `GET /jobs/<id>`
(một lời gọi đi qua khóa của JobStore) khi rảnh và khi N tab dashboard đang poll cùng lúc.
"""
import argparse
import json
import statistics
import sys
import threading
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
from izumi import pipeline  # noqa: E402
from izumi.health import _OPENER  # noqa: E402
from izumi.registry import Registry  # noqa: E402


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--tabs", type=int, default=3)
    a = ap.parse_args()
    reg = Registry.load()
    base = reg.get("lesson_jobs").url

    def get(path):
        t = time.perf_counter()
        data = _OPENER.open(base + path, timeout=600).read()
        return time.perf_counter() - t, data

    t_jobs, raw = get("/jobs")
    jobs = json.loads(raw)
    if not jobs:
        sys.exit("lesson_jobs chưa có job: chạy seed_jobs.py trước")
    one = f"/jobs/{jobs[0]['id']}"
    t0 = time.perf_counter()
    pipeline.overview(reg)
    t_ov = time.perf_counter() - t0
    idle = statistics.median(get(one)[0] for _ in range(10))

    stop = threading.Event()

    def poll():
        while not stop.is_set():
            get("/jobs")

    threads = [threading.Thread(target=poll, daemon=True) for _ in range(a.tabs)]
    for th in threads:
        th.start()
    time.sleep(0.5)
    busy = statistics.median(get(one)[0] for _ in range(10))
    stop.set()
    for th in threads:
        th.join()
    print(json.dumps({
        "jobs": len(jobs), "get_jobs_ms": round(t_jobs * 1000), "get_jobs_MB": round(len(raw) / 1e6, 1),
        "overview_ms": round(t_ov * 1000), "job_lookup_ms_idle": round(idle * 1000, 1),
        f"job_lookup_ms_while_{a.tabs}_tabs_poll": round(busy * 1000, 1),
    }, ensure_ascii=False))


if __name__ == "__main__":
    main()
