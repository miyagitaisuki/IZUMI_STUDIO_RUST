"""Tests for quota refunds, daily publish slots and the publish refund path in lesson_jobs.py (standard library only)."""
from __future__ import annotations

import datetime as dt
import sys
import tempfile
import time
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))

import lesson_jobs  # noqa: E402
from _lesson_jobs import paths  # noqa: E402
import youtube_quota  # noqa: E402

JST = dt.timedelta(hours=9)
UTC = dt.timezone.utc


class RefundAndSlots(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.ledger = youtube_quota.Ledger(Path(self.tmp.name) / "quota.json", limit=3300)
        self.now = dt.datetime(2026, 11, 20, 12, 0, tzinfo=UTC)

    def tearDown(self):
        self.tmp.cleanup()

    def test_refund_gives_units_back_and_frees_the_limit(self):
        self.assertTrue(self.ledger.spend(1600, "a", "upload", now=self.now))
        self.assertTrue(self.ledger.spend(1600, "b", "upload", now=self.now))
        self.assertFalse(self.ledger.spend(1600, "c", "upload", now=self.now))
        self.ledger.refund(1600, "a", "upload", now=self.now)
        day = youtube_quota.pacific_day(self.now)
        self.assertEqual(self.ledger.used(day), 1600)
        self.assertTrue(self.ledger.spend(1600, "c", "upload", now=self.now))

    def test_refund_of_an_unknown_booking_changes_nothing(self):
        self.ledger.spend(1600, "a", "upload", now=self.now)
        self.ledger.refund(1600, "zzz", "upload", now=self.now)
        self.assertEqual(self.ledger.used(youtube_quota.pacific_day(self.now)), 1600)

    def test_next_slot_is_the_next_hour_when_free(self):
        slot = youtube_quota.next_slot([], self.now, 19, JST)  # 12:00 UTC = 21:00 JST, so 19:00 is tomorrow
        self.assertEqual(slot, dt.datetime(2026, 11, 21, 19, tzinfo=dt.timezone(JST)).astimezone(UTC))

    def test_next_slot_skips_a_taken_day(self):
        tomorrow_19 = dt.datetime(2026, 11, 21, 19, tzinfo=dt.timezone(JST)).astimezone(UTC)
        slot = youtube_quota.next_slot([tomorrow_19], self.now, 19, JST)
        self.assertEqual(slot, dt.datetime(2026, 11, 22, 19, tzinfo=dt.timezone(JST)).astimezone(UTC))

    def test_next_slot_is_strictly_after_now(self):
        early = dt.datetime(2026, 11, 21, 18, tzinfo=dt.timezone(JST)).astimezone(UTC)
        slot = youtube_quota.next_slot([], early, 18, JST)  # 18:00 JST exactly now -> not allowed
        self.assertEqual(slot.astimezone(dt.timezone(JST)).hour, 18)
        self.assertGreater(slot, early)


class ChoosePublishAt(unittest.TestCase):
    now = dt.datetime(2026, 11, 20, 12, 0, tzinfo=UTC)

    def job(self, job_id, publish_at=None, status="awaiting_approval"):
        return {"id": job_id, "status": status, "spec": {"publish": {"publish_at": publish_at} if publish_at else {}}}

    def test_picks_the_next_free_slot_and_skips_other_jobs(self):
        taken = "2026-11-21T19:00:00+09:00"
        jobs = [self.job("a", taken), self.job("b")]
        got = lesson_jobs.choose_publish_at(jobs, {"hour": 19, "utc_offset": "+09:00"}, self.now, exclude="b")
        self.assertEqual(dt.datetime.fromisoformat(got), dt.datetime(2026, 11, 22, 19, tzinfo=dt.timezone(JST)))

    def test_cancelled_or_failed_jobs_free_their_slot(self):
        jobs = [self.job("a", "2026-11-21T19:00:00+09:00", status="failed")]
        got = lesson_jobs.choose_publish_at(jobs, {"hour": 19, "utc_offset": "+09:00"}, self.now)
        self.assertEqual(dt.datetime.fromisoformat(got), dt.datetime(2026, 11, 21, 19, tzinfo=dt.timezone(JST)))

    def test_bad_slot_is_refused(self):
        for bad in ({"hour": 24}, {"hour": "19"}, {"hour": 19, "utc_offset": "Tokyo"}, "19:00"):
            with self.assertRaises(lesson_jobs.JobError, msg=str(bad)):
                lesson_jobs.choose_publish_at([], bad, self.now)


class PublishRefund(unittest.TestCase):
    """Runner._publish with a fake upload: a refused upload gives its units back, a finished one keeps them."""

    class FakeRunner(lesson_jobs.Runner):
        def __init__(self, store, ledger, output):
            self.store = store
            self.quota = ledger
            self.current = {}
            self.cancelled = set()
            self.output = output

        def _log(self, job_id, text):
            pass

        def _run(self, job, stage, cmd, key=None):
            error = lesson_jobs.JobError("publish failed (exit 1)")
            error.output = self.output
            raise error

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.store = lesson_jobs.Store(Path(self.tmp.name))
        self.ledger = youtube_quota.Ledger(Path(self.tmp.name) / "quota.json")

    def tearDown(self):
        self.store.db.close()
        self.tmp.cleanup()

    def job(self, name):
        now = time.time()
        job = {"id": name, "status": "queued_publish", "created": now, "updated": now,
               "spec": {"name": name, "title": name, "publish": {}}, "outputs": {"final": "x.mp4"},
               "stages": {s: {"status": "pending"} for s in lesson_jobs.STAGES}, "error": None}
        self.store.save(job)
        return job

    def test_refused_before_the_upload_gives_the_units_back(self):
        runner = self.FakeRunner(self.store, self.ledger, output="QC status is FAILED\n")
        job = self.job("refused")
        with self.assertRaises(lesson_jobs.JobError):
            runner._publish(job)
        self.assertEqual(self.ledger.used(youtube_quota.pacific_day()), 0)

    def test_a_finished_upload_keeps_its_units(self):
        runner = self.FakeRunner(self.store, self.ledger, output="Uploaded: https://youtu.be/x (unlisted)\n")
        job = self.job("half-done")
        with self.assertRaises(lesson_jobs.JobError):
            runner._publish(job)
        self.assertEqual(self.ledger.used(youtube_quota.pacific_day()), youtube_quota.upload_units())


class WeeklyScheduleAndPlan(unittest.TestCase):
    VN = dt.timedelta(hours=7)
    # 2026-11-22 is Sunday 09:00 +07:00
    sunday = dt.datetime(2026, 11, 22, 9, 0, tzinfo=dt.timezone(VN)).astimezone(UTC)

    def test_long_slots_hit_tue_thu_sat(self):
        taken = []
        days = []
        for _ in range(3):
            slot = youtube_quota.next_schedule_slot(
                taken, self.sunday, youtube_quota.LONG_WEEKDAYS, [19], self.VN
            )
            taken.append(slot)
            days.append(slot.astimezone(dt.timezone(self.VN)).weekday())
        self.assertEqual(days, [1, 3, 5])  # Tue, Thu, Sat

    def test_shorts_slots_fill_mon_hours_then_move_to_wed(self):
        taken = []
        got = []
        for _ in range(6):
            slot = youtube_quota.next_schedule_slot(
                taken, self.sunday, youtube_quota.SHORTS_WEEKDAYS, youtube_quota.SHORTS_HOURS, self.VN
            )
            taken.append(slot)
            local = slot.astimezone(dt.timezone(self.VN))
            got.append((local.weekday(), local.hour))
        self.assertEqual(got, [(0, 8), (0, 12), (0, 16), (0, 20), (0, 23), (2, 8)])

    def test_choose_publish_at_presets(self):
        tue = lesson_jobs.choose_publish_at([], {"preset": "long", "hour": 19, "utc_offset": "+07:00"}, self.sunday)
        mon = lesson_jobs.choose_publish_at([], {"preset": "shorts", "utc_offset": "+07:00"}, self.sunday)
        tue_local = dt.datetime.fromisoformat(tue).astimezone(dt.timezone(self.VN))
        mon_local = dt.datetime.fromisoformat(mon).astimezone(dt.timezone(self.VN))
        self.assertEqual((tue_local.weekday(), tue_local.hour), (1, 19))
        self.assertEqual((mon_local.weekday(), mon_local.hour), (0, 8))

    def test_weekly_plan_creates_planned_long_and_shorts_with_unique_slots(self):
        with tempfile.TemporaryDirectory() as tmp:
            store = lesson_jobs.Store(Path(tmp))
            try:
                runner = lesson_jobs.Runner(store)
                res = runner.submit_weekly_plan({
                    "week_label": "2026-W48",
                    "utc_offset": "+07:00",
                    "long_hour": 19,
                    "lessons": [
                        {"name": "bai-15", "setting": "TTTM", "grammar_points": ["GP1", "GP2"]},
                        {"name": "bai-16", "setting": "Di bien", "grammar_points": ["GP3"]},
                        {"name": "bai-17", "setting": "Len nui", "grammar_points": []},
                    ],
                })
                self.assertEqual(res["count"], 6)
                longs = [j for j in res["created"] if j["spec"]["format"] == "long"]
                shorts = [j for j in res["created"] if j["spec"]["format"] == "shorts"]
                self.assertEqual(len(longs), 3)
                self.assertEqual(len(shorts), 3)
                self.assertTrue(all(j["status"] == "planned" for j in res["created"]))
                pub_times = [j["spec"]["publish"]["publish_at"] for j in res["created"]]
                self.assertEqual(len(set(pub_times)), 6)
            finally:
                store.db.close()

    def test_scan_assets_lists_subfolders(self):
        # Real asset folders live outside git: scan a temp repo layout instead.
        with tempfile.TemporaryDirectory() as td:
            pub = Path(td) / "apps" / "intro" / "public"
            for sub in ("izumi-vn/izumi_school", "izumi-vn/izumi_beach", "backgrounds/Office"):
                (pub / sub).mkdir(parents=True)
            with mock.patch.object(paths, "REPO", Path(td)):
                assets = lesson_jobs.scan_assets(sync_md=False)
        self.assertIn("izumi_school", assets["izumi"])
        self.assertIn("izumi_beach", assets["izumi"])
        self.assertGreater(len(assets["backgrounds"]), 0)
        self.assertIn("Office", assets["backgrounds"])

    def test_weekly_plan_dedup_and_delete_planned(self):
        with tempfile.TemporaryDirectory() as tmp:
            store = lesson_jobs.Store(Path(tmp))
            try:
                runner = lesson_jobs.Runner(store)
                payload = {"lessons": [{"name": "minna-15", "setting": "TTTM", "grammar_points": ["GP1"]}]}
                first = runner.submit_weekly_plan(payload)
                second = runner.submit_weekly_plan(payload)
                self.assertEqual(first["count"], 2)
                self.assertEqual(second["count"], 0)
                self.assertEqual(len(second["skipped"]), 2)
                for j in first["created"]:
                    runner.delete(j["id"])
                self.assertEqual(store.all(), [])
            finally:
                store.db.close()


if __name__ == "__main__":
    unittest.main()
