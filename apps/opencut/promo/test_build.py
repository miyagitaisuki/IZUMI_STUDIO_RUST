import unittest

import build


class PromoSpecTest(unittest.TestCase):
    def setUp(self):
        self.spec = build.load_spec("trailer-kenh")

    def test_trailer_is_90_seconds_with_three_voice_lines(self):
        self.assertEqual(build.total_seconds(self.spec), 90)
        self.assertEqual(sum(1 for s in self.spec["shots"] if s["type"] == "quote"), 3)

    def test_one_transition_sound_per_change_of_shot(self):
        events = build.sfx_events(self.spec)
        self.assertEqual(len(events), len(self.spec["shots"]) - 1)
        self.assertEqual(events[0], {"kind": "whoosh", "atSec": 7.85})

    def test_spoken_text_drops_the_quote_marks(self):
        self.assertEqual(build.spoken_text("「分{わ}かる！」"), "分{わ}かる！")

    def test_validate_reports_unknown_person_and_bad_ids(self):
        spec = {"art": "x", "people": {}, "shots": [
            {"type": "quote", "id": "A b", "seconds": 0, "who": "izumi", "back": "no.jpg", "cutout": "no.png", "jp": "", "vi": ""},
        ]}
        errors = "\n".join(build.validate(spec, build.PUBLIC))
        for word in ("`id`", "`seconds`", "không có người", "`jp`", "thiếu ảnh"):
            self.assertIn(word, errors)


if __name__ == "__main__":
    unittest.main()
