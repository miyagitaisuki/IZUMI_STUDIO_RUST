"""Unit tests for 4_build.py hardening (port 8700, 409/http_401, try/finally lease, --from + gate coder, AOI_QC_NUM_CTX)."""
from __future__ import annotations

import importlib.util
import io
import json
import os
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from unittest import mock

REPO = Path(__file__).resolve().parents[1]
BUILD_PY = REPO / "pipeline" / "4_build.py"


def _load_4_build():
    spec = importlib.util.spec_from_file_location("_test_4_build_hardening", BUILD_PY)
    mod = importlib.util.module_from_spec(spec)
    assert spec.loader is not None
    spec.loader.exec_module(mod)
    return mod


class Test4BuildHardening(unittest.TestCase):
    def test_hub_url_defaults_to_8700_even_for_aoi_qc(self):
        b4 = _load_4_build()
        with mock.patch.dict(os.environ, {}, clear=False):
            os.environ.pop("IZUMI_HUB_URL", None)
            self.assertEqual(b4._hub_url(), "http://127.0.0.1:8700")

        with tempfile.TemporaryDirectory() as tmp:
            img = Path(tmp) / "p1.png"
            img.write_bytes(b"png")
            seen_urls: list[str] = []
            seen_bodies: list[dict] = []

            class _Resp:
                def __enter__(self):
                    return self

                def __exit__(self, *a):
                    return False

                def read(self):
                    return json.dumps({"ok": True, "reply": '{"pass": true, "issue": ""}'}).encode("utf-8")

            def _fake_urlopen(req, timeout=0):
                seen_urls.append(req.full_url)
                seen_bodies.append(json.loads(req.data.decode("utf-8")))
                return _Resp()

            with mock.patch.dict(os.environ, {"AOI_QC_NUM_CTX": "8192"}, clear=False):
                os.environ.pop("IZUMI_HUB_URL", None)
                with mock.patch.object(b4.urllib.request, "urlopen", side_effect=_fake_urlopen):
                    ok, note = b4._inspect_preview_image_with_aoi(img)
            self.assertTrue(ok, note)
            self.assertEqual(seen_urls, ["http://127.0.0.1:8700/api/qwen/chat"])
            self.assertEqual(seen_bodies[0]["num_ctx"], 8192)

    def test_aoi_num_ctx_invalid_falls_back_to_4096(self):
        b4 = _load_4_build()
        with tempfile.TemporaryDirectory() as tmp:
            img = Path(tmp) / "p1.png"
            img.write_bytes(b"png")
            seen_bodies: list[dict] = []

            class _Resp:
                def __enter__(self):
                    return self

                def __exit__(self, *a):
                    return False

                def read(self):
                    return json.dumps({"ok": True, "reply": '{"pass": true, "issue": ""}'}).encode("utf-8")

            def _fake_urlopen(req, timeout=0):
                seen_bodies.append(json.loads(req.data.decode("utf-8")))
                return _Resp()

            with mock.patch.dict(os.environ, {"AOI_QC_NUM_CTX": "not-a-number"}, clear=False):
                with mock.patch.object(b4.urllib.request, "urlopen", side_effect=_fake_urlopen):
                    ok, _ = b4._inspect_preview_image_with_aoi(img)
            self.assertTrue(ok)
            self.assertEqual(seen_bodies[0]["num_ctx"], 4096)

    def test_409_gpu_busy_aborts_main_without_running_steps(self):
        b4 = _load_4_build()
        with tempfile.TemporaryDirectory() as tmp:
            lesson = Path(tmp) / "bai-1"
            lesson.mkdir()
            (lesson / "make_visuals.py").write_text("print('ok')\n", encoding="utf-8")

            err = io.StringIO()
            with (
                mock.patch.object(b4, "sync_custom_scenes"),
                mock.patch.object(b4, "_hub_gpu_request", return_value={"ok": False, "error": "gpu_busy", "holder": {"owner": "imeji_v2"}}),
                mock.patch.object(b4, "_run_step_with_timeout") as m_run,
                redirect_stderr(err),
            ):
                rc = b4.main([str(lesson), "--stage", "preview"])
            self.assertEqual(rc, 2)
            self.assertIn("GPU đang bận", err.getvalue())
            m_run.assert_not_called()

    def test_http_401_gives_clear_hub_rejected_message(self):
        b4 = _load_4_build()
        with tempfile.TemporaryDirectory() as tmp:
            lesson = Path(tmp) / "bai-1"
            lesson.mkdir()
            (lesson / "make_visuals.py").write_text("print('ok')\n", encoding="utf-8")

            err = io.StringIO()
            with (
                mock.patch.object(b4, "sync_custom_scenes"),
                mock.patch.object(b4, "_hub_gpu_request", return_value={"ok": False, "error": "http_401"}),
                mock.patch.object(b4, "_run_step_with_timeout") as m_run,
                redirect_stderr(err),
            ):
                rc = b4.main([str(lesson), "--stage", "preview"])
            self.assertEqual(rc, 2)
            self.assertIn("Hub từ chối cấp GPU (http_401)", err.getvalue())
            self.assertNotIn("GPU đang bận", err.getvalue())
            m_run.assert_not_called()

    def test_try_finally_releases_lease_when_step_fails(self):
        b4 = _load_4_build()
        with tempfile.TemporaryDirectory() as tmp:
            lesson = Path(tmp) / "bai-1"
            lesson.mkdir()
            (lesson / "make_visuals.py").write_text("print('ok')\n", encoding="utf-8")

            with (
                mock.patch.object(b4, "sync_custom_scenes"),
                mock.patch.object(b4, "_acquire_gpu_or_fallback", return_value=(True, None)),
                mock.patch.object(b4, "_release_gpu_lease_after_render") as m_rel,
                mock.patch.object(b4, "_run_step_with_timeout", return_value=1),
            ):
                rc = b4.main([str(lesson), "--stage", "preview"])
            self.assertEqual(rc, 1)
            m_rel.assert_called_once_with(True)

    def test_stage_all_releases_lease_early_only_when_no_short_render(self):
        b4 = _load_4_build()
        with tempfile.TemporaryDirectory() as tmp:
            lesson = Path(tmp) / "bai-1"
            lesson.mkdir()
            (lesson / "make_visuals.py").write_text("print('ok')\n", encoding="utf-8")
            events: list[str] = []

            def _fake_run(cmd, *, cwd, env, timeout_s):
                events.append(Path(cmd[1]).name if len(cmd) > 1 else "cmd")
                return 0

            def _fake_release(held):
                events.append(f"release:{held}")

            with (
                mock.patch.object(b4, "sync_custom_scenes"),
                mock.patch.object(b4, "_verify_aoi_preview_gate", return_value=(True, "ok")),
                mock.patch.object(b4, "_acquire_gpu_or_fallback", return_value=(True, None)),
                mock.patch.object(b4, "_release_gpu_lease_after_render", side_effect=_fake_release),
                mock.patch.object(b4, "_run_step_with_timeout", side_effect=_fake_run),
            ):
                rc = b4.main([str(lesson), "--stage", "all", "--from", "render"])
            self.assertEqual(rc, 0)
            # gate coder (step 0) -> render (step 1) -> release lease -> mix -> corner logo -> qc video -> thumbnail
            self.assertEqual(events[0], "3_gate_coder.py")
            self.assertEqual(events[1], "opencut_ptc.py")
            self.assertEqual(events[2], "release:True")
            self.assertEqual(events.count("release:True"), 1)

    def test_from_step_always_runs_gate_coder_first(self):
        b4 = _load_4_build()
        with tempfile.TemporaryDirectory() as tmp:
            lesson = Path(tmp) / "bai-1"
            lesson.mkdir()
            (lesson / "make_visuals.py").write_text("print('ok')\n", encoding="utf-8")
            ran_cmds: list[str] = []

            with (
                mock.patch.object(b4, "sync_custom_scenes"),
                mock.patch.object(b4, "_verify_aoi_preview_gate", return_value=(True, "ok")),
                mock.patch.object(b4, "_acquire_gpu_or_fallback", return_value=(False, None)),
                mock.patch.object(b4, "_run_step_with_timeout", side_effect=lambda cmd, **kw: ran_cmds.append(" ".join(cmd)) or 0),
            ):
                rc = b4.main([str(lesson), "--stage", "all", "--from", "render"])
            self.assertEqual(rc, 0)
            self.assertIn("3_gate_coder.py", ran_cmds[0])
            self.assertIn("--render", ran_cmds[1])
            self.assertEqual(len(ran_cmds), 6)  # gate coder + render + mix + corner logo + qc video + thumbnail

    def test_list_steps_and_from_step_resolution(self):
        b4 = _load_4_build()
        with tempfile.TemporaryDirectory() as tmp:
            lesson = Path(tmp) / "bai-1"
            lesson.mkdir()
            (lesson / "make_visuals.py").write_text("print('ok')\n", encoding="utf-8")

            buf = io.StringIO()
            with redirect_stdout(buf):
                rc = b4.main([str(lesson), "--stage", "all", "--list-steps"])
            self.assertEqual(rc, 0)
            out = buf.getvalue()
            self.assertIn("gate coder", out)
            self.assertIn("corner logo", out)
            self.assertIn("short.visuals.json", out)

            ran_steps: list[str] = []
            with (
                mock.patch.object(b4, "sync_custom_scenes"),
                mock.patch.object(b4, "_verify_aoi_preview_gate", return_value=(True, "ok")),
                mock.patch.object(b4, "_acquire_gpu_or_fallback", return_value=(False, None)),
                mock.patch.object(b4, "_run_step_with_timeout", side_effect=lambda cmd, **kw: ran_steps.append(" ".join(cmd)) or 0),
            ):
                rc2 = b4.main([str(lesson), "--stage", "all", "--from", "corner-logo"])
            self.assertEqual(rc2, 0)
            # gate coder + corner logo + qc video + thumbnail (4 steps)
            self.assertEqual(len(ran_steps), 4)
            self.assertIn("3_gate_coder.py", ran_steps[0])

            rc_bad = b4.main([str(lesson), "--stage", "all", "--from", "nonexistent-step"])
            self.assertEqual(rc_bad, 2)


if __name__ == "__main__":
    unittest.main()
