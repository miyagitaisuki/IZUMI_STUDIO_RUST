"""Kiểm thử các cải tiến Chặng 1: Ruby 2 chiều, JLPT Quality Gate, auto_qc và MCP tools."""
from __future__ import annotations

from pathlib import Path
from unittest.mock import patch

from fastapi.testclient import TestClient

from core.lint import lint_jlpt_lines
from core.parser import normalize_ruby, parse_script, to_plain, to_tts_text
from core.worksheet import ruby_html


def test_qbank_ruby_syntax_supported_end_to_end():
    text = "[1] {駅|えき}の{近|ちか}くで{待|ま}っています。"
    assert normalize_ruby(text) == "[1] 駅{えき}の近{ちか}くで待{ま}っています。"

    items = parse_script(text)
    line = items[0]
    assert line["display"] == "駅{えき}の近{ちか}くで待{ま}っています。"
    assert line["tts_text"] == "えきのちかくでまっています。"
    assert line["plain"] == "駅の近くで待っています。"

    # to_tts_text / to_plain / ruby_html trực tiếp với {漢字|かな}
    raw = "{日本語|にほんご}の{勉強|べんきょう}"
    assert to_tts_text(raw) == "にほんごのべんきょう"
    assert to_plain(raw) == "日本語の勉強"
    html_out = ruby_html(raw)
    assert "<ruby>日本語<rt>にほんご</rt></ruby>" in html_out
    assert "<ruby>勉強<rt>べんきょう</rt></ruby>" in html_out


def test_jlpt_quality_gate_catches_forbidden_terms_inconsistency_and_length():
    lines = [
        {"id": "L001", "display": "この文の主語は何ですか。"},
        {"id": "L002", "display": "{日本|にほん}と{日本|にっぽん}について話します。"},
        {"id": "L003", "display": "あ" * 50},
        {"id": "L004", "display": "{abc|あ}テスト"},
    ]
    issues = lint_jlpt_lines(lines, level="N5")
    codes = {(it["id"], it["code"], it["level"]) for it in issues}
    assert ("L001", "forbidden_term", "error") in codes
    assert ("GLOBAL", "inconsistent_reading", "warning") in codes
    assert ("L003", "line_too_long", "warning") in codes
    assert ("L004", "malformed_ruby", "warning") in codes


def test_preview_script_returns_jlpt_issues():
    import server

    client = TestClient(server.app)
    res = client.post(
        "/api/v1/preview-script",
        json={"script": "[1] この文の主語は何ですか。", "level": "N5"},
    )
    assert res.status_code == 200
    data = res.json()
    assert data["ok"] is True
    assert data["lint_ok"] is False
    assert any(i["code"] == "forbidden_term" for i in data["issues"])


def test_dialogue_auto_qc_reports_suspicious_and_handles_unavailable(tmp_path: Path, monkeypatch):
    import server
    from pydub.generators import Sine
    import core.qc as qc

    monkeypatch.setattr(server, "output_dir", tmp_path)
    wav = tmp_path / "dummy.wav"
    Sine(440).to_audio_segment(300, volume=-6).export(wav, format="wav")

    async def fake_prepare(req):
        from core.models import LineItem, Project, Role

        proj = Project(
            engine="aivis",
            roles={"1": Role(voice="v1")},
            items=[
                LineItem(
                    id="L001",
                    src_line=1,
                    role="1",
                    display="駅{えき}です。",
                    tts_text="えきです。",
                    plain="駅です。",
                    audio=str(wav),
                )
            ],
        )
        return proj, proj.items

    def fake_render(*args, **kwargs):
        return Sine(440).to_audio_segment(300, volume=-6), [
            {"id": "L001", "role": "1", "start_ms": 0, "end_ms": 300, "plain": "駅です。"}
        ], []

    monkeypatch.setattr(server, "_prepare", fake_prepare)
    monkeypatch.setattr(server, "_render", fake_render)

    client = TestClient(server.app)

    # Trường hợp 1: Whisper phát hiện đọc sai
    monkeypatch.setattr(
        qc,
        "check_lines",
        lambda lines, threshold=0.9: [
            {"id": "L001", "display": "駅{えき}です。", "heard": "敵です", "score": 0.5, "ok": False}
        ],
    )
    res1 = client.post(
        "/api/v1/dialogue",
        json={"title": "qc_test", "script": "[1] 駅{えき}です。", "options": {"auto_qc": True, "slow": False, "srt": False, "worksheet": False}},
    )
    assert res1.status_code == 200
    qc1 = res1.json()["qc"]
    assert qc1["available"] is True
    assert qc1["ok"] is False
    assert len(qc1["suspicious"]) == 1

    # Trường hợp 2: thiếu faster-whisper -> không crash tạo audio
    def raise_unavailable(*args, **kwargs):
        raise qc.QCUnavailable("chưa cài faster-whisper")

    monkeypatch.setattr(qc, "check_lines", raise_unavailable)
    res2 = client.post(
        "/api/v1/dialogue",
        json={"title": "qc_test2", "script": "[1] 駅{えき}です。", "options": {"auto_qc": True, "slow": False, "srt": False, "worksheet": False}},
    )
    assert res2.status_code == 200
    qc2 = res2.json()["qc"]
    assert qc2["available"] is False


def test_mcp_server_has_21_tools_and_ch1_params():
    import ai_tools.mcp_server as m

    names = [t["name"] for t in m.TOOLS]
    assert len(names) == 21
    assert "textts_create_exam" in names
    assert "textts_add_reading" in names

    check_tool = next(t for t in m.TOOLS if t["name"] == "textts_check_script")
    assert "level" in check_tool["inputSchema"]["properties"]

    audio_tool = next(t for t in m.TOOLS if t["name"] == "textts_create_audio")
    assert "auto_qc" in audio_tool["inputSchema"]["properties"]

    exam_tool = next(t for t in m.TOOLS if t["name"] == "textts_create_exam")
    assert "auto_qc" in exam_tool["inputSchema"]["properties"]

    with patch.object(
        m,
        "call_api",
        return_value={
            "annotated_script": "[1] 駅{えき}です。",
            "issues": [{"id": "L001", "level": "error", "message": "thuật ngữ cấm"}],
        },
    ):
        out = m.tool_check_script({"script": "[1] 駅です。", "level": "N5"})
        assert "JLPT Quality Gate" in out
        assert "[LỖI] L001" in out
