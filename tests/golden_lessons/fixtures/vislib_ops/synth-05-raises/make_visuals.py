from scripts.vislib import *

L = Lesson(__file__, outfit="izumi_teacher")
scenes = [L.vn(0, 1, BG.CLASS, "explaining.png")]
# Ngoài tầm: `E(99)` ném KeyError ngay trong op; bản ghi phải ghi lỗi và phát lại phải ném đúng lỗi đó.
scenes.append(L.vn(0, 99, BG.CLASS, "explaining.png"))
L.save(scenes, check=True)
