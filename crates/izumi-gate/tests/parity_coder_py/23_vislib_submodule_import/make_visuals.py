from scripts.vislib.core import *
import scripts.vislib.theme

L = Lesson(__file__, title="case")
scenes = []
scenes.append(L.vn("a"))
L.save(scenes, check=True, strict=True)
