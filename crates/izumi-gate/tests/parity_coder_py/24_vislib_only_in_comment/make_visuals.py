# from scripts.vislib import *


class Lesson:  # lớp giả để ruff không báo F821 (ca này cố ý thiếu import scripts.vislib)
    def __init__(self, *args, **kwargs):
        pass


L = Lesson(__file__, title="case")
scenes = []
scenes.append(L.vn("a"))
L.save(scenes, check=True, strict=True)
