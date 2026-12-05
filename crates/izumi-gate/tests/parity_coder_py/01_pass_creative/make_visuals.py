from scripts.vislib import *

L = Lesson(__file__, title="case")
scenes = []
scenes.append(L.vn("a"))
scenes.append(L.conv("b"))
L.save(scenes, check=True, strict=True)
