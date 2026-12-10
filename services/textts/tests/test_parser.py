import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from core.parser import ScriptError, parse_attrs, parse_script, to_plain, to_tts_text  # noqa: E402


def test_basic_lines_and_ids():
    items = parse_script("[1] こんにちは。\n[2] はい。")
    assert [it["id"] for it in items] == ["L001", "L002"]
    assert [it["role"] for it in items] == ["1", "2"]
    assert items[0]["text"] == "こんにちは。"


def test_comments_and_blank_lines_skipped():
    items = parse_script("# ghi chú\n\n[1] こんにちは。\n   # vẫn là ghi chú\n")
    assert len(items) == 1


def test_attrs_override_are_parsed():
    items = parse_script("[2]{emotion=happy, speed=slow} はい。")
    assert items[0]["attrs"] == {"emotion": "happy", "speed": "slow"}


def test_ruby_furigana_split_into_display_tts_and_plain():
    items = parse_script("[1] すみません、駅{えき}はどこですか。")
    it = items[0]
    assert it["display"] == "すみません、駅{えき}はどこですか。"
    assert it["tts_text"] == "すみません、えきはどこですか。"
    assert it["plain"] == "すみません、駅はどこですか。"


def test_ruby_with_kanji_compound():
    items = parse_script("[1] 田中{たなか}さん")
    assert items[0]["tts_text"] == "たなかさん"


def test_pause_item():
    items = parse_script("[1] はい。\n[pause=1500]\n[2] いいえ。")
    assert items[1] == {"type": "pause", "ms": 1500, "src_line": 2, "id": "L002"}
    assert items[2]["type"] == "line"


def test_pause_tolerates_spaces():
    items = parse_script("[1] はい。\n[ pause = 800 ]")
    assert items[1]["ms"] == 800


def test_continuation_line_appended():
    items = parse_script("[3] えっ、田中さん！\n    久しぶりですね。")
    assert items[0]["text"] == "えっ、田中さん！久しぶりですね。"


def test_line_without_role_is_error_with_line_number():
    with pytest.raises(ScriptError, match="Dòng 1"):
        parse_script("こんにちは。")


def test_empty_script_is_error():
    with pytest.raises(ScriptError):
        parse_script("# chỉ có ghi chú\n")


def test_parse_attrs_ignores_malformed_pairs():
    assert parse_attrs("emotion=sad, junk, speed = fast") == {
        "emotion": "sad",
        "speed": "fast",
    }
    assert parse_attrs(None) == {}


def test_malformed_tag_is_error_not_merged_into_speech():
    with pytest.raises(ScriptError, match="Dòng 2"):
        parse_script("[1] はい。\n[pause=abc]")


@pytest.mark.parametrize(
    ("display", "spoken"),
    [
        # Chú âm đã gồm số: bỏ chữ số (và 第).
        ("3問{さんもん}", "さんもん"),
        ("1人{ひとり}につき1枚{いちまい}", "ひとりにつきいちまい"),
        ("11時{じゅういちじ}", "じゅういちじ"),
        ("第1課{だいいっか}", "だいいっか"),
        ("第2課{だいにか}", "だいにか"),
        ("第1問{だいいちもん}", "だいいちもん"),
        ("3日間{みっかかん}", "みっかかん"),
        ("10分前{じゅっぷんまえ}", "じゅっぷんまえ"),
        ("10個{じゅっこ}", "じゅっこ"),
        ("1文{いちぶん}", "いちぶん"),
        ("2番{にばん}と4番{よんばん}", "にばんとよんばん"),
        ("20日{はつか}", "はつか"),
        ("１番{いちばん}", "いちばん"),
        # Chú âm chỉ đọc hậu tố: giữ số.
        ("1番{ばん}", "1ばん"),
        ("2人{にん}", "2にん"),
        ("2日{にち}", "2にち"),
        ("第1課{か}", "第1か"),
        ("50名様{めいさま}", "50めいさま"),
        ("4試合{しあい}", "4しあい"),
        ("1,000円{えん}", "1,000えん"),
        # Chú âm gắn thẳng sau chữ số.
        ("第1{だいいち}会議室{かいぎしつ}", "だいいちかいぎしつ"),
        ("第1{いち}会議室{かいぎしつ}", "第いちかいぎしつ"),
    ],
)
def test_number_before_ruby_is_spoken_once(display, spoken):
    assert to_tts_text(display) == spoken


def test_ruby_on_a_bare_number_is_not_shown():
    assert to_plain("第1{だいいち}会議室{かいぎしつ}") == "第1会議室"
