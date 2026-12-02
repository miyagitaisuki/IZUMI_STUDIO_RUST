"""Đo tác động của dashboard Izumi lên dây chuyền, giống cách dùng thật (docs/SCALING.md).

N tab trình duyệt, mỗi tab gọi `GET /api/overview` của hub mỗi `interval` giây (như setInterval: không
chờ lần trước xong). Trong lúc đó, cứ 0,2 giây lấy một job từ lesson_jobs (`GET /jobs/<id>`, đi qua khóa
của JobStore, đại diện cho thao tác của chính dây chuyền) và ghi độ trễ.

Dùng (hub `izumi serve` và lesson_jobs đang chạy, đã bơm job bằng seed_jobs.py):
    python tests/bench/measure_hub_polling.py --tabs 3 --seconds 40
"""
import argparse
import json
import statistics
import sys
import threading
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
from izumi.health import _OPENER  # noqa: E402
from izumi.registry import Registry  # noqa: E402


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--tabs", type=int, default=3)
    ap.add_argument("--seconds", type=float, default=40)
    ap.add_argument("--interval", type=float, default=5)
    a = ap.parse_args()
    reg = Registry.load()
    hub = f"http://127.0.0.1:{reg.hub_port}"
    jobs_url = reg.get("lesson_jobs").url

    first = json.loads(_OPENER.open(jobs_url + "/jobs", timeout=600).read())
    job_id = (first[0] if isinstance(first, list) else first["recent"][0])["id"]

    overview_ms: list[float] = []
    lock = threading.Lock()

    def one_poll():
        t = time.perf_counter()
        _OPENER.open(hub + "/api/overview", timeout=600).read()
        with lock:
            overview_ms.append((time.perf_counter() - t) * 1000)

    stop = threading.Event()
    workers: list[threading.Thread] = []

    def tab(offset: float):
        time.sleep(offset)
        while not stop.is_set():
            th = threading.Thread(target=one_poll, daemon=True)
            th.start()
            workers.append(th)
            stop.wait(a.interval)

    tabs = [threading.Thread(target=tab, args=(i * a.interval / a.tabs,), daemon=True) for i in range(a.tabs)]
    for t in tabs:
        t.start()
    lat: list[float] = []
    end = time.monotonic() + a.seconds
    while time.monotonic() < end:
        t = time.perf_counter()
        _OPENER.open(f"{jobs_url}/jobs/{job_id}", timeout=600).read()
        lat.append((time.perf_counter() - t) * 1000)
        time.sleep(0.2)
    stop.set()
    for t in workers:
        t.join(timeout=120)
    lat.sort()
    print(json.dumps({
        "tabs": a.tabs, "seconds": a.seconds,
        "hub_overview_calls": len(overview_ms),
        "hub_overview_ms_median": round(statistics.median(overview_ms)) if overview_ms else None,
        "job_lookup_ms_p50": round(lat[len(lat) // 2], 1),
        "job_lookup_ms_p95": round(lat[int(len(lat) * 0.95)], 1),
        "job_lookup_ms_max": round(lat[-1], 1),
        "job_lookup_over_100ms_pct": round(100 * sum(x > 100 for x in lat) / len(lat), 1),
    }, ensure_ascii=False))


if __name__ == "__main__":
    main()
