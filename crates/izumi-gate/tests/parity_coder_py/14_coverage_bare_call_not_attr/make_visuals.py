from scripts.vislib import *

L = Lesson(__file__, title="case")
scenes = []
scenes.append(vn("a"))
L.save(scenes, check=True, strict=True)
