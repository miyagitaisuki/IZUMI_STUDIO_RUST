from scripts.vislib import *

L = Lesson(__file__, title="case")
scenes = []
scenes.append(L.vn("a"))
scenes.append(L.vn("b"))
L.save(scenes, check=True, strict=True)
