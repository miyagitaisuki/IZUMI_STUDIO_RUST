"""Bơm N job giả (kịch bản ~4 KB, 6 chặng, giống job thật) vào jobs.db của lesson_jobs.

Dùng: python tests/bench/seed_jobs.py <OpenCut>/lessons/_jobs/jobs.db 20000 [--force]  (tắt lesson_jobs trước).
CẢNH BÁO: xóa mọi job đang có trong CSDL đó. Chỉ chạy trên bản sao, không chạy trên CSDL thật.
"""
import json, sqlite3, sys, time, uuid, random
if len(sys.argv) < 3:
    sys.exit(__doc__)
db, n = sys.argv[1], int(sys.argv[2])
con = sqlite3.connect(db); con.execute("PRAGMA journal_mode=WAL")
existing = con.execute("SELECT COUNT(*) FROM jobs").fetchone()[0]
if existing and "--force" not in sys.argv:
    sys.exit(f"{db} đang có {existing} job. Script sẽ XÓA hết. Thêm --force nếu đây đúng là bản sao để đo.")
con.execute("DELETE FROM stages"); con.execute("DELETE FROM jobs")
script = ("## Mở bài\n[1] 今日は「〜てもいいです」を勉強します。 // Hôm nay học mẫu câu xin phép.\n" * 40)
statuses = ["done"] * 90 + ["failed"] * 3 + ["quarantine"] * 3 + ["awaiting_approval"] * 3 + ["queued"]
t0 = time.time() - n * 600
for i in range(n):
    jid = uuid.uuid4().hex[:12]
    spec = {"name": f"bai-{i:05d}", "title": f"Bài {i}: 〜てもいいです", "level": "N5", "script": script,
            "publish": {"title": f"Bài {i}", "privacy": "unlisted", "tags": ["N5", "minna"]}}
    outputs = {k: f"D:/AI/OPENCUT/lessons/bai-{i:05d}/bai-{i:05d}.{k}.mp4" for k in ("video", "final", "thumb", "qc_report")}
    st = random.choice(statuses)
    con.execute("INSERT INTO jobs VALUES (?,?,?,?,?,?,?)", (jid, st, json.dumps(spec, ensure_ascii=False),
                json.dumps(outputs), "pron: 3 câu lệch" if st == "quarantine" else None, t0 + i * 600, t0 + i * 600 + 300))
    for s in ("tts", "scenes", "render", "mix", "qc", "publish"):
        con.execute("INSERT INTO stages VALUES (?,?,?,?,?)", (jid, s, "done", uuid.uuid4().hex,
                    json.dumps({"seconds": 42.5, "cached": False, "note": "x" * 200})))
con.commit(); con.execute("PRAGMA wal_checkpoint(TRUNCATE)"); con.close()
