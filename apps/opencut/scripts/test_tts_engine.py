"""Đường `--engine rust` của bước tts (Chặng 3 · 3.2): opencut_ptc gọi `izumi pipeline tts` đúng cách.

Dùng binary `izumi` GIẢ (shell script) qua IZUMI_RUST_BIN; không cần Rust build, textts hay Aivis.
Chạy: python -m unittest apps/opencut/scripts/test_tts_engine.py -v
"""
from __future__ import annotations

import json
import os
import stat
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import opencut_ptc as ptc  # noqa: E402

_FAKE_OK = """#!/bin/sh
# Giả lập `izumi pipeline tts --body B --out-dir D --name N --textts-url U`: ghi file, in dòng kết quả.
body=""; out=""; name=""
while [ $# -gt 0 ]; do
  case "$1" in
    --body) body="$2" ;;
    --out-dir) out="$2" ;;
    --name) name="$2" ;;
  esac
  shift
done
mkdir -p "$out"
printf 'mp3' > "$out/$name.mp3"
printf '1' > "$out/$name.srt"
printf '[]' > "$out/$name.timeline.json"
echo "[tts] rendered: $name" >&2
printf 'IZUMI_TTS_RESULT {"ok": true, "files": {"audio": "%s/%s.mp3", "srt": "%s/%s.srt", "timeline_json": "%s/%s.timeline.json"}, "folder": "%s", "filename": "%s", "line_count": 1, "timeline": []}\\n' "$out" "$name" "$out" "$name" "$out" "$name" "$out" "$name"
"""

_FAKE_FAIL = """#!/bin/sh
echo "boom" >&2
exit 3
"""


@unittest.skipIf(os.name == "nt", "binary giả là shell script (Unix)")
class RustDialogueEngine(unittest.TestCase):
    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory()
        self.dir = Path(self._tmp.name)
        self.saved = (ptc.TTS_ENGINE, ptc.TTS_OUT_DIR)

    def tearDown(self) -> None:
        ptc.TTS_ENGINE, ptc.TTS_OUT_DIR = self.saved
        self._tmp.cleanup()

    def _fake(self, text: str) -> str:
        path = self.dir / "izumi-fake"
        path.write_text(text, encoding="utf-8", newline="\n")
        path.chmod(path.stat().st_mode | stat.S_IXUSR)
        return str(path)

    def test_rust_engine_writes_request_and_returns_local_files(self) -> None:
        out = self.dir / "lesson"
        ptc.TTS_OUT_DIR = out
        body = {"title": "hoi_thoai", "filename": "1-02", "script": "[1] こんにちは\n",
                "options": {"srt": True, "format": "mp3"}}
        with mock.patch.dict(os.environ, {"IZUMI_RUST_BIN": self._fake(_FAKE_OK)}):
            result = ptc._rust_dialogue(body, "1-02")
        request = json.loads((out / "1-02.tts-request.json").read_text(encoding="utf-8"))
        self.assertEqual(request, body, "thân yêu cầu gửi sang Rust phải đúng như Python đã dựng")
        self.assertTrue(Path(result["files"]["audio"]).is_file())
        self.assertEqual(result["files"]["audio"], str(out / "1-02.mp3"))
        self.assertEqual(result["line_count"], 1)

    def test_rust_failure_without_result_line_raises(self) -> None:
        ptc.TTS_OUT_DIR = self.dir / "lesson"
        with mock.patch.dict(os.environ, {"IZUMI_RUST_BIN": self._fake(_FAKE_FAIL)}):
            with self.assertRaises(ptc.PtcError) as ctx:
                ptc._rust_dialogue({"title": "t", "filename": "1-02", "script": "x"}, "1-02")
        self.assertIn("exit 3", str(ctx.exception))

    def test_missing_binary_is_reported_with_hint(self) -> None:
        ptc.TTS_OUT_DIR = self.dir / "lesson"
        with mock.patch.dict(os.environ, {"IZUMI_RUST_BIN": str(self.dir / "khong-co")}):
            with self.assertRaises(ptc.PtcError) as ctx:
                ptc._rust_dialogue({"title": "t", "filename": "1-02", "script": "x"}, "1-02")
        self.assertIn("IZUMI_RUST_BIN", str(ctx.exception))

    def test_rust_engine_needs_output_dir(self) -> None:
        ptc.TTS_OUT_DIR = None
        with self.assertRaises(ptc.PtcError):
            ptc._rust_dialogue({"title": "t", "filename": "1-02", "script": "x"}, "1-02")

    def test_rust_engine_falls_back_to_izumi_bin_env(self) -> None:
        out = self.dir / "lesson"
        ptc.TTS_OUT_DIR = out
        body = {"title": "hoi_thoai", "filename": "1-03", "script": "[1] こんにちは\n",
                "options": {"srt": True, "format": "mp3"}}
        with mock.patch.dict(os.environ, {"IZUMI_RUST_BIN": "   ", "IZUMI_BIN": self._fake(_FAKE_OK)}):
            result = ptc._rust_dialogue(body, "1-03")
        self.assertTrue(Path(result["files"]["audio"]).is_file())


class TtsEngineResolution(unittest.TestCase):
    def test_defaults_to_python_without_env(self) -> None:
        with mock.patch.dict(os.environ, {}, clear=False):
            os.environ.pop("IZUMI_TTS_ENGINE", None)
            self.assertEqual(ptc._resolve_tts_engine(None), "python")

    def test_env_rust_activates_and_cli_flag_overrides(self) -> None:
        with mock.patch.dict(os.environ, {"IZUMI_TTS_ENGINE": "rust"}):
            self.assertEqual(ptc._resolve_tts_engine(None), "rust")
            self.assertEqual(ptc._resolve_tts_engine("python"), "python")

    def test_invalid_env_value_fails_closed(self) -> None:
        with mock.patch.dict(os.environ, {"IZUMI_TTS_ENGINE": "unknown"}):
            with self.assertRaises(ptc.PtcError):
                ptc._resolve_tts_engine(None)


if __name__ == "__main__":
    unittest.main()
