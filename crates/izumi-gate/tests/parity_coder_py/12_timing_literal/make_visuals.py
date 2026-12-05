from scripts.vislib import *

L = Lesson(__file__, title="case")
scenes = []
scenes.append(L.vn("a", start=3.2))
L.save(scenes, check=True, strict=True)
