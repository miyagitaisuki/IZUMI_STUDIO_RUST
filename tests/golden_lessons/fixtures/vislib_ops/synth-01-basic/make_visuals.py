from scripts.vislib import *

L = Lesson(__file__, outfit="izumi_teacher")
scenes = []
scenes.append(L.vn(0, 2, BG.OFFICE, "explaining.png", danmaku={1: ("寒{さむ}い", "lạnh")}))
scenes.append(L.vn(3, 5, BG.CLASS, "pointing.png", board=cards("今日の言葉", [("寒{さむ}い", "lạnh", "🥶", 3), ("食{た}べる", "ăn", None, 4)])))
scenes.append(L.practice(0, 1, "「寒い」は？", ["lạnh", "nóng"], 0, "Đúng."))
L.save(scenes, check=True)
