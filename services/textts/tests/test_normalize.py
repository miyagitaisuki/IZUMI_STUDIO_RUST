import json
import os
import subprocess
import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))

pytest.importorskip("pyopenjtalk")

from core.normalize import annotate, reading, to_hiragana, _long_vowels  # noqa: E402


def test_reading_uses_kanji_readings_and_keeps_particle_wa():
    assert reading("すみません、駅はどこですか。") == "すみません、えきはどこですか。"


def test_reading_respects_existing_ruby():
    assert reading("駅{えき}はどこですか。") == "えきはどこですか。"


def test_reading_keeps_kana_only_text():
    assert reading("ありがとうございます。") == "ありがとうございます。"


def test_long_vowels_follow_standard_rules():
    assert _long_vowels("とーきょーえき") == "とうきょうえき"
    assert _long_vowels("ほんとーに") == "ほんとうに"
    assert _long_vowels("せんせー") == "せんせい"
    assert _long_vowels("おーさか") == "おうさか"


def test_to_hiragana_converts_katakana():
    assert to_hiragana("エキ") == "えき"


def test_annotate_adds_ruby_for_pure_kanji_words():
    assert annotate("駅はどこですか。") == "駅{えき}はどこですか。"
    assert annotate("田中さん") == "田中{たなか}さん"


def test_annotate_leaves_existing_ruby_alone():
    assert annotate("駅{えき}です") == "駅{えき}です"


def test_annotate_handles_okurigana_words():
    assert annotate("本当に久しぶり") == "本当{ほんとう}に久{ひさ}しぶり"
    assert annotate("ご飯を食べます") == "ご飯{はん}を食{た}べます"
    assert annotate("学校へ行きます") == "学校{がっこう}へ行{い}きます"


def test_cli_roundtrip_json():
    proc = subprocess.run(
        [sys.executable, "-m", "core.normalize"],
        input=json.dumps(["駅はどこ"], ensure_ascii=False),
        capture_output=True, text=True, encoding="utf-8", cwd=ROOT, check=True,
        env={**os.environ, "PYTHONIOENCODING": "utf-8"},
    )
    out = json.loads(proc.stdout)
    assert out == [{"reading": "えきはどこ", "annotated": "駅{えき}はどこ"}]


def test_cli_is_utf8_even_on_a_non_utf8_console():
    """Windows pipes default to cp1252/cp932; the GUI spawns the CLI without PYTHONUTF8. Simulate that locale."""
    env = {k: v for k, v in os.environ.items() if k not in ("PYTHONUTF8", "PYTHONIOENCODING")}
    env.update({"PYTHONIOENCODING": "cp1252", "PYTHONUTF8": "0"})
    proc = subprocess.run(
        [sys.executable, "-m", "core.normalize"],
        input=json.dumps(["駅はどこ"], ensure_ascii=False).encode("utf-8"),
        capture_output=True, cwd=ROOT, env=env, check=True,
    )
    assert json.loads(proc.stdout.decode("utf-8")) == [{"reading": "えきはどこ", "annotated": "駅{えき}はどこ"}]
