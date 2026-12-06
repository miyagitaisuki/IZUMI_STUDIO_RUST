"""Hồi quy: khi Rust đã dựng mp4 (IZUMI_NATIVE_RENDERED_MP4) và có <name>.project.json,
opencut_ptc không chạy lại stage_scenes; project được gắn vào state."""
from __future__ import annotations

import argparse
import importlib.util
import json
import os
import tempfile
import unittest
from pathlib import Path
from unittest import mock

SCRIPTS = Path(__file__).resolve().parent
# Nạp theo đường dẫn: CI chạy từ gốc repo nên `import opencut_ptc` không thấy thư mục này.
_spec = importlib.util.spec_from_file_location("opencut_ptc", SCRIPTS / "opencut_ptc.py")
opencut_ptc = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(opencut_ptc)


def _args(out: Path, stage: str) -> argparse.Namespace:
    return argparse.Namespace(out=str(out), name="bai", stage=stage)


def _write_tts_state(out: Path) -> None:
    (out / "bai.tts.json").write_text(json.dumps({"qc": {}, "retry": False}), encoding="utf-8")


class NativeRenderedSkipScenesTest(unittest.TestCase):
    def _run(self, stage: str, env: dict, with_project: bool):
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "bai"
            out.mkdir()
            _write_tts_state(out)
            if with_project:
                (out / "bai.project.json").write_text("{}", encoding="utf-8")

            scenes = mock.Mock(
                side_effect=lambda a, o, n, st: {**st, "project": str(o / f"{n}.project.json"),
                                                 "qc": {}, "retry": False}
            )
            render = mock.Mock(return_value={"video": None})
            with mock.patch.dict(os.environ, env, clear=False), \
                 mock.patch.object(opencut_ptc, "_resolve_scenes_arg"), \
                 mock.patch.object(opencut_ptc, "_factory_track"), \
                 mock.patch.object(opencut_ptc, "stage_scenes", scenes), \
                 mock.patch.object(opencut_ptc, "stage_render", render):
                if not env.get("IZUMI_NATIVE_RENDERED_MP4"):
                    os.environ.pop("IZUMI_NATIVE_RENDERED_MP4", None)
                result = opencut_ptc._build_once(_args(out, stage))
            return result, scenes, render, out

    def test_native_rendered_with_project_skips_scenes_and_sets_project(self):
        result, scenes, render, out = self._run(
            "render", {"IZUMI_NATIVE_RENDERED_MP4": "x.mp4"}, with_project=True
        )
        scenes.assert_not_called()
        render.assert_called_once()
        passed_state = render.call_args.args[3]
        self.assertEqual(passed_state["project"], str(out / "bai.project.json"))
        self.assertFalse(result["_retry"])

    def test_native_rendered_without_project_still_runs_scenes(self):
        _, scenes, _, _ = self._run(
            "scenes", {"IZUMI_NATIVE_RENDERED_MP4": "x.mp4"}, with_project=False
        )
        scenes.assert_called_once()

    def test_project_without_native_env_still_runs_scenes(self):
        _, scenes, _, _ = self._run("scenes", {}, with_project=True)
        scenes.assert_called_once()


if __name__ == "__main__":
    unittest.main()
