"""Tests for the homograph rules and the reviewed suggest/apply flow (standard library only).

The tagger (fugashi) is replaced by None, so these run without MeCab: only the rules are checked."""
from __future__ import annotations

import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import homograph_suggest  # noqa: E402
import homographs  # noqa: E402


class Rules(unittest.TestCase):
    def test_gyo_reads_by_its_okurigana(self):
        self.assertEqual(homographs.annotate("学校に行く")[0], "学校に行{い}く")
        self.assertEqual(homographs.annotate("行う")[0], "行{おこな}う")

    def test_gyo_compound_is_left_alone(self):
        self.assertEqual(homographs.annotate("旅行")[0], "旅行")
        self.assertEqual(homographs.annotate("銀行に行く")[0], "銀行に行{い}く")

    def test_nan_before_counter_and_other(self):
        self.assertEqual(homographs.annotate("何時ですか")[0], "何{なん}時ですか")
        self.assertEqual(homographs.annotate("何を買う")[0], "何{なに}を買う")

    def test_nan_de_is_unresolved_for_a_person(self):
        resolved, unresolved = homographs.resolve("何で来ましたか")
        self.assertEqual(resolved, [])
        self.assertEqual([u["word"] for u in unresolved], ["何"])

    def test_direction_of_comparison_for_hou(self):
        self.assertEqual(homographs.annotate("どっちの方がいい")[0], "どっちの方{ほう}がいい")
        self.assertEqual(homographs.annotate("学生の方")[0], "学生の方{かた}")

    def test_compound_days_take_their_whole_word(self):
        self.assertEqual(homographs.annotate("今日は雨です")[0], "今日{きょう}は雨です")
        self.assertEqual(homographs.annotate("明日行きます")[0], "明日{あした}行{い}きます")

    def test_existing_furigana_is_not_touched(self):
        self.assertEqual(homographs.annotate("行{い}く")[0], "行{い}く")


class SuggestAndApply(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.dir = Path(self.tmp.name)
        self.project = self.dir / "lesson.project.json"
        self.project.write_text(json.dumps({"subtitles": [
            {"text": "学校に行く"},
            {"text": "何で来ましたか"},
            {"text": "今日は雨です"},
        ]}, ensure_ascii=False), encoding="utf-8")
        self._saved = homograph_suggest.tagger_for
        homograph_suggest.tagger_for = lambda: None  # no fugashi: rules only

    def tearDown(self):
        homograph_suggest.tagger_for = self._saved
        self.tmp.cleanup()

    def test_suggest_lists_every_occurrence_undecided(self):
        report = homograph_suggest.suggest(self.project)
        self.assertEqual(report["tagger"], "rules only")
        words = [(e["line"], e["word"], e["rule"], e["accepted"]) for e in report["entries"]]
        self.assertIn((0, "行", "い", None), words)
        self.assertIn((1, "何", None, None), words)
        self.assertIn((2, "今日", "きょう", None), words)

    def test_apply_writes_only_accepted_entries(self):
        review = homograph_suggest.suggest(self.project)
        for e in review["entries"]:
            e["accepted"] = e["line"] != 2  # accept all except today
        review_path = self.dir / "review.json"
        review_path.write_text(json.dumps(review, ensure_ascii=False), encoding="utf-8")
        result = homograph_suggest.apply(review_path, self.project)
        self.assertEqual(result["written"], 1)
        texts = [c["text"] for c in json.loads(self.project.read_text(encoding="utf-8"))["subtitles"]]
        self.assertEqual(texts, ["学校に行{い}く", "何で来ましたか", "今日は雨です"])

    def test_apply_skips_a_line_changed_since_the_suggestion(self):
        review = homograph_suggest.suggest(self.project)
        for e in review["entries"]:
            e["accepted"] = True
        data = json.loads(self.project.read_text(encoding="utf-8"))
        data["subtitles"][0]["text"] = "駅に行く"  # the text moved after the review was made
        self.project.write_text(json.dumps(data, ensure_ascii=False), encoding="utf-8")
        review_path = self.dir / "review.json"
        review_path.write_text(json.dumps(review, ensure_ascii=False), encoding="utf-8")
        homograph_suggest.apply(review_path, self.project)
        texts = [c["text"] for c in json.loads(self.project.read_text(encoding="utf-8"))["subtitles"]]
        self.assertEqual(texts[0], "駅に行く")  # no guessing: 行 is no longer at the reviewed index


if __name__ == "__main__":
    unittest.main()
