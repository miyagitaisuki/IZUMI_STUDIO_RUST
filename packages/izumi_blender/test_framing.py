import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent / "blender"))
import framing  # noqa: E402

ASPECT = 16 / 9
FULL = (0.0, 0.0, 1.0, 1.0)


def placed(x, height, bottom, depth, lens=35.0):
    fw, fh = framing.frame_size(lens, depth, ASPECT)
    h = fh * height
    return fw / 2 * x, -fh / 2 + fh * bottom, h * 0.716, h, fh


class FitCharacterTest(unittest.TestCase):
    def check(self, x, height, bottom, depth, poses):
        px, pz, w, h, _ = placed(x, height, bottom, depth)
        scale, shift, lift = framing.fit_character(px, pz, w, h, depth, FULL, poses, ASPECT)
        for pose in poses:
            for edge_x, edge_z in ((-0.5, 1.0), (0.5, 1.0)):
                sx, sy = framing.project(px + shift + edge_x * w * scale, pz + lift + edge_z * h * scale, depth, pose, ASPECT)
                self.assertLessEqual(sy, framing.MAX_TOP + 1e-6)
                self.assertLessEqual(abs(sx), framing.MAX_SIDE + 1e-6)
        return scale, shift, lift

    def test_oversized_character_is_shrunk_after_the_dolly(self):
        poses = [(0.0, 0.0, 0.0, 35.0), (0.0, 0.75, 0.0, 35.0)]
        scale, _, lift = self.check(0.44, 0.96, -0.12, 6.5, poses)
        self.assertLess(scale, 0.85)
        self.assertLessEqual(lift, 0.5)  # chân vẫn chìm dưới mép đáy, không lơ lửng

    def test_character_near_the_edge_is_pulled_in(self):
        _, shift, _ = self.check(0.95, 0.6, 0.0, 5.0, [(0.0, 0.0, 0.0, 35.0)])
        self.assertLess(shift, 0.0)

    def test_character_already_inside_is_untouched(self):
        scale, shift, lift = self.check(0.3, 0.6, 0.0, 5.0, [(0.0, 0.0, 0.0, 35.0)])
        self.assertEqual((scale, shift), (1.0, 0.0))
        self.assertAlmostEqual(lift, 0.0)


if __name__ == "__main__":
    unittest.main()
