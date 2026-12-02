"""Targeted regression tests for con-do findings: sd-server schema, audio IPC timeout/noise, presets, batch rollback, structured errors."""

from __future__ import annotations

import base64
import io
import json
import sys
import threading
import time
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path

from fastapi.testclient import TestClient
from PIL import Image

from imeji.v2.api.app import create_v2_app
from imeji.v2.config.presets import PresetStore
from imeji.v2.config.settings import ImejiV2Settings
from imeji.v2.core.audio_dsp import float32_to_wav_bytes
from imeji.v2.core.image_service import compile_image_request
from imeji.v2.plugins.audio_acestep import AceStepVulkanProvider, extract_wav_from_multipart
from imeji.v2.plugins.audio_musicgen import IsolatedAudioWorkerProxy
from imeji.v2.plugins.base import AudioRequest, ImageRequest, ProviderCapabilities
from imeji.v2.plugins.image_sd_cpp import SDCppVulkanProvider


def _make_test_settings(tmp_path: Path) -> ImejiV2Settings:
    repo_root = Path(__file__).resolve().parents[2]
    cfg = ImejiV2Settings(base_dir=repo_root)
    cfg.storage.assets_root = str(tmp_path / "assets")
    cfg.storage.db_path = str(tmp_path / "assets" / "metadata" / "imeji_v2.db")
    cfg.providers.sd_cpp_vulkan.server_binary = str(tmp_path / "missing-sd-server.exe")
    cfg.providers.acestep_vulkan.server_binary = str(tmp_path / "missing-ace-server.exe")
    cfg.providers.default_image = "mock_image"
    cfg.providers.default_sfx = "dsp_synth"
    cfg.providers.default_music = "mock_audio"
    return cfg


def test_sd_server_payload_uses_openai_size_and_extra_args(tmp_path: Path):
    captured: dict[str, object] = {}
    png_buf = io.BytesIO()
    Image.new("RGB", (384, 384), (0, 255, 0)).save(png_buf, format="PNG")
    b64_png = base64.b64encode(png_buf.getvalue()).decode("ascii")

    class FakeSDHandler(BaseHTTPRequestHandler):
        def do_GET(self):
            self.send_response(200)
            self.end_headers()

        def do_POST(self):
            captured["path"] = self.path
            length = int(self.headers.get("Content-Length", "0"))
            captured["body"] = json.loads(self.rfile.read(length).decode("utf-8"))
            resp = json.dumps({"data": [{"b64_json": b64_png}]}).encode("utf-8")
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(resp)))
            self.end_headers()
            self.wfile.write(resp)

        def log_message(self, _fmt, *_args):
            return

    server = HTTPServer(("127.0.0.1", 0), FakeSDHandler)
    port = server.server_address[1]
    th = threading.Thread(target=server.serve_forever, daemon=True)
    th.start()
    try:
        # Pretend server is already running by overriding load() on a real SDCppVulkanProvider instance
        prov = SDCppVulkanProvider(
            server_binary=tmp_path / "sd-server.exe",
            cli_binary=tmp_path / "sd-cli.exe",
            models_dir=tmp_path,
            model_map={"sd15_fp16": "sd15.safetensors"},
            listen_port=port,
        )
        prov.load = lambda model_key="sd15_fp16": None  # type: ignore[method-assign]
        res = prov.generate(
            ImageRequest(
                prompt="iron sword",
                negative_prompt="blurry",
                width=384,
                height=384,
                steps=16,
                cfg_scale=7.0,
                seed=42,
                loras=[{"name": "pixel_sd15", "weight": 0.8}],
            )
        )
        assert len(res.image_bytes) > 50
        assert captured["path"] == "/v1/images/generations"
        body = captured["body"]
        assert isinstance(body, dict)
        assert body["size"] == "384x384"
        assert "width" not in body and "height" not in body
        assert "<lora:pixel_sd15:0.80>" in body["prompt"]
        assert "<sd_cpp_extra_args>" in body["prompt"]
        extra_str = body["prompt"].split("<sd_cpp_extra_args>", 1)[1].split("</sd_cpp_extra_args>", 1)[0]
        extra = json.loads(extra_str)
        assert extra["seed"] == 42
        assert extra["negative_prompt"] == "blurry"
        assert extra["sample_params"]["sample_steps"] == 16
        assert extra["sample_params"]["guidance"]["txt_cfg"] == 7.0
    finally:
        server.shutdown()
        server.server_close()


def test_audio_worker_proxy_handles_noisy_stdout_temp_cleanup_and_timeout(tmp_path: Path):
    # Write a fake audio worker that prints noise before JSON, writes temp WAV, then sleeps on "hang"
    fake_worker = tmp_path / "fake_audio_worker.py"
    fake_worker.write_text(
        """
import json, sys, tempfile, time, wave, os
print("NOISY_HF_LOG_BEFORE_READY", flush=True)
print(json.dumps({"status": "ready", "device": "cpu_test"}), flush=True)
for line in sys.stdin:
    req = json.loads(line)
    if "hang" in req["prompt"]:
        time.sleep(10)
    fd, p = tempfile.mkstemp(suffix=".wav")
    os.close(fd)
    with wave.open(p, "wb") as wf:
        wf.setnchannels(1); wf.setsampwidth(2); wf.setframerate(16000)
        wf.writeframes(b"\\x00\\x00" * 1600)
    print("NOISY_TQDM_LINE", flush=True)
    print(json.dumps({"wav_path": p, "sample_rate": 16000, "channels": 1, "duration_ms": 100}), flush=True)
""",
        encoding="utf-8",
    )
    cap = ProviderCapabilities(
        name="fake_audio_ipc",
        media_kind="audio",
        runtime="pytorch_subprocess",
        supported_tasks=("sfx",),
        vram_estimate_mb=1000,
        ram_estimate_mb=500,
        uses_gpu=True,
    )
    proxy = IsolatedAudioWorkerProxy(
        python_exe=Path(sys.executable),
        worker_script=fake_worker,
        task="sfx",
        model_id="fake",
        cap=cap,
        log_path=tmp_path / "worker.log",
        startup_timeout_sec=10.0,
        request_timeout_sec=0.8,
    )
    try:
        res = proxy.generate(AudioRequest(prompt="short beep", task="sfx", duration_sec=0.1, seed=5))
        assert res.sample_rate == 16000
        assert len(res.wav_bytes) > 44
        assert proxy.is_loaded is True

        # Trigger IPC timeout -> must raise TimeoutError and kill worker cleanly
        try:
            proxy.generate(AudioRequest(prompt="please hang now", task="sfx", duration_sec=0.1, seed=6))
            assert False, "Expected TimeoutError"
        except TimeoutError:
            pass
        assert proxy.is_loaded is False
    finally:
        proxy.unload()


def test_presets_precedence_cfg_zero_batch_atomicity_and_structured_errors(tmp_path: Path):
    # 1) Verify cfg_scale=0.0 is preserved (not turned into 7.0)
    presets = PresetStore(Path("config/presets"))
    req_zero, _ = compile_image_request({"prompt": "test", "cfg_scale": 0.0, "style_preset": "ui_flat"}, presets)
    assert req_zero.cfg_scale == 0.0

    app = create_v2_app(settings=_make_test_settings(tmp_path))
    with TestClient(app) as client:
        # 2) Preset ui_flat -> 256x256 when width/height omitted
        r_img = client.post("/image/generate", json={"prompt": "crystal gem", "style_preset": "ui_flat", "seed": 9})
        assert r_img.status_code == 200
        assert r_img.json()["width"] == 256 and r_img.json()["height"] == 256

        # 3) Preset sfx_ambient -> 4.5s (4500ms) when duration_sec omitted
        r_sfx = client.post(
            "/audio/sfx",
            json={"prompt": "soft rain", "style_preset": "sfx_ambient", "provider": "mock_audio", "seed": 9},
        )
        assert r_sfx.status_code == 200
        assert 4300 <= r_sfx.json()["duration_ms"] <= 4700

        # 4) Wrong provider task (dsp_synth on /audio/music) -> 422
        r_bad_task = client.post("/audio/music", json={"prompt": "battle theme", "provider": "dsp_synth"})
        assert r_bad_task.status_code == 422

        # 5) Missing binary (sd_cpp_vulkan) returns structured JSON 503 PROVIDER_NOT_READY (not raw 500)
        r_503 = client.post(
            "/image/generate",
            json={"prompt": "sword", "provider": "sd_cpp_vulkan", "wait": True},
        )
        assert r_503.status_code == 503
        assert r_503.json()["error_code"] == "PROVIDER_NOT_READY"

        # 6) POST /image/batch All-or-Nothing rollback on bad item -> 0 leaked batch_jobs rows
        r_bad_batch = client.post(
            "/image/batch",
            json={
                "items": [
                    {"key": "ok", "prompt": "iron shield"},
                    {"key": "bad", "prompt": "broken", "style_preset": "nonexistent_preset"},
                ]
            },
        )
        assert r_bad_batch.status_code == 422
        conn = app.state.engine.db.connect()
        try:
            assert conn.execute("SELECT COUNT(*) FROM batch_jobs").fetchone()[0] == 0
        finally:
            conn.close()

        # 7) POST /image/batch containing a cache_hit converges to completed == total
        r_batch = client.post(
            "/image/batch",
            json={
                "defaults": {"style_preset": "ui_flat", "seed": 9},
                "items": [
                    {"key": "cached_gem", "prompt": "crystal gem"},
                    {"key": "new_ruby", "prompt": "red ruby"},
                ],
            },
        )
        assert r_batch.status_code == 202
        bdata = r_batch.json()
        assert bdata["cache_hits"] == 1 and bdata["queued"] == 1
        bid = bdata["batch_id"]
        for _ in range(30):
            bs = client.get(f"/jobs/batch/{bid}").json()
            if bs["completed"] == bs["total"]:
                break
            time.sleep(0.05)
        assert bs["completed"] == 2 and bs["total"] == 2

        # 8) Missing binary (acestep_vulkan) returns structured JSON 503 PROVIDER_NOT_READY
        r_ace_503 = client.post(
            "/audio/music",
            json={"prompt": "tavern loop", "provider": "acestep_vulkan", "duration_sec": 10.0, "wait": True},
        )
        assert r_ace_503.status_code == 503
        assert r_ace_503.json()["error_code"] == "PROVIDER_NOT_READY"


def test_acestep_vulkan_provider_lm_synth_multipart_48khz_stereo(tmp_path: Path):
    import numpy as np

    sr = 48000
    t = np.linspace(0.0, 0.2, int(sr * 0.2), endpoint=False, dtype=np.float32)
    stereo = np.stack([0.2 * np.sin(2.0 * np.pi * 440.0 * t), 0.2 * np.cos(2.0 * np.pi * 440.0 * t)], axis=1)
    wav_48k = float32_to_wav_bytes(stereo, sr)

    boundary = "aceboundary12345"
    multipart_body = (
        f"--{boundary}\r\n"
        f"Content-Type: audio/wav\r\n"
        f"Content-Disposition: attachment; filename=\"track0.wav\"\r\n\r\n"
    ).encode("ascii") + wav_48k + (
        f"\r\n--{boundary}\r\n"
        f"Content-Type: application/octet-stream\r\n\r\n"
        f"FAKE_LATENT_BYTES\r\n"
        f"--{boundary}--\r\n"
    ).encode("ascii")

    # Verify multipart extractor directly
    extracted = extract_wav_from_multipart(f"multipart/mixed; boundary={boundary}", multipart_body)
    assert extracted == wav_48k

    captured: dict[str, object] = {}

    class FakeAceHandler(BaseHTTPRequestHandler):
        def do_GET(self):
            if self.path == "/health":
                payload = json.dumps({"status": "ok"}).encode("utf-8")
                self.send_response(200)
                self.send_header("Content-Type", "application/json")
                self.end_headers()
                self.wfile.write(payload)
                return
            if self.path == "/job?id=1":
                payload = json.dumps({"status": "done"}).encode("utf-8")
                self.send_response(200)
                self.send_header("Content-Type", "application/json")
                self.end_headers()
                self.wfile.write(payload)
                return
            if self.path == "/job?id=1&result=1":
                lm_req = dict(captured["lm_body"])  # type: ignore[arg-type]
                lm_req["audio_codes"] = "<|audio_code_1|>"
                lm_req["bpm"] = 124
                lm_req["keyscale"] = "D minor"
                payload = json.dumps([lm_req]).encode("utf-8")
                self.send_response(200)
                self.send_header("Content-Type", "application/json")
                self.end_headers()
                self.wfile.write(payload)
                return
            if self.path == "/job?id=2":
                payload = json.dumps({"status": "done"}).encode("utf-8")
                self.send_response(200)
                self.send_header("Content-Type", "application/json")
                self.end_headers()
                self.wfile.write(payload)
                return
            if self.path == "/job?id=2&result=1":
                self.send_response(200)
                self.send_header("Content-Type", f"multipart/mixed; boundary={boundary}")
                self.send_header("Content-Length", str(len(multipart_body)))
                self.end_headers()
                self.wfile.write(multipart_body)
                return
            self.send_response(404)
            self.end_headers()

        def do_POST(self):
            length = int(self.headers.get("Content-Length", "0"))
            body = json.loads(self.rfile.read(length).decode("utf-8"))
            if self.path == "/lm":
                captured["lm_body"] = body
                resp = json.dumps({"id": "1"}).encode("utf-8")
            elif self.path == "/synth":
                captured["synth_body"] = body
                resp = json.dumps({"id": "2"}).encode("utf-8")
            else:
                self.send_response(404)
                self.end_headers()
                return
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(resp)))
            self.end_headers()
            self.wfile.write(resp)

        def log_message(self, _fmt, *_args):
            return

    server = HTTPServer(("127.0.0.1", 0), FakeAceHandler)
    port = server.server_address[1]
    th = threading.Thread(target=server.serve_forever, daemon=True)
    th.start()
    try:
        prov = AceStepVulkanProvider(
            server_binary=tmp_path / "ace-server.exe",
            models_dir=tmp_path,
            listen_port=port,
            lm_model="acestep-5Hz-lm-1.7B-Q8_0.gguf",
            synth_model="acestep-v15-turbo-Q8_0.gguf",
        )
        prov.load = lambda: None  # type: ignore[method-assign]
        res = prov.generate(
            AudioRequest(
                prompt="upbeat fantasy tavern lute loop",
                task="music",
                duration_sec=11.5,
                seed=777,
                extra={"lyrics": "[Instrumental]", "bpm": 124},
            )
        )
        assert res.sample_rate == 48000
        assert res.channels == 2
        assert res.seed_used == 777
        assert res.provider_meta["bpm"] == 124
        assert res.provider_meta["keyscale"] == "D minor"
        assert res.provider_meta["model_id"] == "acestep-v15-turbo-Q8_0.gguf"

        lm_body = captured["lm_body"]
        synth_body = captured["synth_body"]
        assert isinstance(lm_body, dict) and isinstance(synth_body, dict)
        assert lm_body["lyrics"] == "[Instrumental]"
        assert lm_body["lm_model"] == "acestep-5Hz-lm-1.7B-Q8_0.gguf"
        assert synth_body["output_format"] == "wav16"
        assert synth_body["synth_model"] == "acestep-v15-turbo-Q8_0.gguf"
        assert synth_body["inference_steps"] == 8
    finally:
        server.shutdown()
        server.server_close()
