"""izumi_client.call_or: through the Izumi catalog when it can, straight HTTP (the script's old path) when it cannot.

Standard library only. No service runs: the catalog is a stand-in, HTTP is mocked.
"""
from __future__ import annotations

import io
import json
import os
import sys
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import izumi_client  # noqa: E402

sys.path.insert(0, str(izumi_client.hub_dir()))
from izumi.commands import CommandError  # noqa: E402


class FakeCatalog:
    """Knows `commands`; `fail` makes call raise like a service error (HTTP 500)."""

    def __init__(self, commands=(), denied=(), fail=None):
        self.commands = set(commands)
        self.denied = set(denied)
        self.fail = fail
        self.calls: list[tuple[str, dict]] = []
        self.loads: list[list[str] | None] = []
        svc = mock.Mock(commands={"openapi": "/openapi.json"})
        self.reg = mock.Mock(services={"textts": svc})
        self.reg.mcp_denied = lambda s, func: f"textts.{func}" in self.denied

    def get(self, name):
        if name not in self.commands:
            raise CommandError(f"không có lệnh '{name}'")
        return name

    def load(self, *, refresh=True, only=None):
        self.loads.append(only)
        return self

    def call(self, name, args, *, autostart=True, timeout=600.0):
        self.calls.append((name, dict(args)))
        if self.fail:
            raise CommandError(self.fail)
        return {"via": "izumi", "name": name}


class CallOr(unittest.TestCase):
    def setUp(self):
        self._saved = izumi_client._catalog
        izumi_client._no_route.clear()
        env = mock.patch.dict(os.environ, {}, clear=False)
        env.start()
        self.addCleanup(env.stop)
        os.environ.pop(izumi_client.OFF_ENV, None)

    def tearDown(self):
        izumi_client._catalog = self._saved
        izumi_client._no_route.clear()

    def use(self, cat):
        izumi_client._catalog = cat
        return cat

    def test_routable_command_goes_through_catalog(self):
        cat = self.use(FakeCatalog({"textts.get_readings"}))
        fallback = mock.Mock(return_value="http")
        self.assertEqual(izumi_client.call_or("textts.get_readings", {}, fallback)["via"], "izumi")
        fallback.assert_not_called()

    def test_off_switch_uses_fallback_and_defaults(self):
        cat = self.use(FakeCatalog({"textts.get_readings"}))
        os.environ[izumi_client.OFF_ENV] = "off"
        self.assertFalse(izumi_client.available())
        self.assertEqual(izumi_client.call_or("textts.get_readings", {}, lambda: "http"), "http")
        self.assertEqual(izumi_client.env("TEXTTS_URL_UNSET_FOR_TEST", "dflt"), "dflt")
        self.assertEqual(cat.calls, [])

    def test_no_hub_uses_fallback(self):
        with mock.patch.object(izumi_client, "_get_catalog", side_effect=izumi_client.IzumiUnavailable("no hub")):
            self.assertEqual(izumi_client.call_or("textts.get_readings", {}, lambda: "http"), "http")

    def test_command_missing_from_catalog_falls_back_and_reloads_once(self):
        """Fresh machine / CI: textts never ran, so the catalog has no textts commands."""
        cat = self.use(FakeCatalog())
        for _ in range(3):
            self.assertEqual(izumi_client.call_or("textts.add_reading", {"word": "a"}, lambda: "http"), "http")
        self.assertEqual(cat.loads, [["textts"]])  # only that service, and only the first time
        self.assertEqual(cat.calls, [])

    def test_service_error_is_not_retried_over_http(self):
        self.use(FakeCatalog({"textts.generate_dialogue"}, fail="textts.generate_dialogue: HTTP 500: boom"))
        fallback = mock.Mock()
        with self.assertRaisesRegex(izumi_client.IzumiError, "HTTP 500"):
            izumi_client.call_or("textts.generate_dialogue", {"script": "x"}, fallback)
        fallback.assert_not_called()

    def test_blocked_command_does_not_slip_through_http(self):
        self.use(FakeCatalog(denied={"textts.add_reading"}))
        self.assertTrue(izumi_client.routable("textts.add_reading"))


class ScriptsUseIt(unittest.TestCase):
    """The three scripts that call textts: same results via Izumi and via HTTP."""

    def setUp(self):
        self._saved = izumi_client._catalog
        izumi_client._no_route.clear()
        env = mock.patch.dict(os.environ, {}, clear=False)
        env.start()
        self.addCleanup(env.stop)
        os.environ.pop(izumi_client.OFF_ENV, None)

    def tearDown(self):
        izumi_client._catalog = self._saved
        izumi_client._no_route.clear()

    def test_pron_review_teach(self):
        import pron_review

        cat = FakeCatalog({"textts.add_reading"})
        izumi_client._catalog = cat
        pron_review.teach("日本", "にほん")
        self.assertEqual(cat.calls, [("textts.add_reading", {"word": "日本", "reading": "にほん"})])

        izumi_client._catalog = FakeCatalog()  # no command: old HTTP path
        resp = mock.MagicMock()
        resp.__enter__.return_value = io.BytesIO(json.dumps({"ok": True}).encode())
        with mock.patch("urllib.request.urlopen", return_value=resp) as opened:
            self.assertEqual(pron_review.teach("日本", "にほん"), {"ok": True})
        self.assertTrue(opened.call_args.args[0].full_url.endswith("/api/v1/readings"))

    def test_lesson_qc_readings(self):
        import lesson_qc

        izumi_client._catalog = FakeCatalog({"textts.get_readings", "textts.add_reading"})
        with mock.patch.object(izumi_client._catalog, "call", return_value={"readings": {"日本": "にほん"}}):
            self.assertEqual(lesson_qc.textts_readings("http://x"), {"日本": "にほん"})
        self.assertEqual(lesson_qc.add_readings([("日本", "にほん")], "http://x"), ["日本=にほん"])

        izumi_client._catalog = FakeCatalog()
        with mock.patch("urllib.request.urlopen", return_value=io.BytesIO(b'{"readings": {"a": "b"}}')) as opened:
            self.assertEqual(lesson_qc.textts_readings("http://x"), {"a": "b"})
        self.assertEqual(opened.call_args.args[0], "http://x/api/v1/readings")

    def test_opencut_ptc_keeps_http_500_hint(self):
        import opencut_ptc

        izumi_client._catalog = FakeCatalog({"textts.generate_dialogue"},
                                            fail="textts.generate_dialogue: HTTP 500: ffmpeg")
        with self.assertRaisesRegex(opencut_ptc.PtcError, "HTTP 500"):
            opencut_ptc.textts_call("textts.generate_dialogue", "POST", "/api/v1/dialogue", {"script": "x"})

        izumi_client._catalog = FakeCatalog()
        with mock.patch.object(opencut_ptc, "http_json", return_value={"items": [1]}) as direct:
            self.assertEqual(opencut_ptc.textts_preview("x"), [1])
        direct.assert_called_once_with("POST", f"{opencut_ptc.TEXTTS_URL}/api/v1/preview-script", {"script": "x"}, 120)


if __name__ == "__main__":
    unittest.main()
