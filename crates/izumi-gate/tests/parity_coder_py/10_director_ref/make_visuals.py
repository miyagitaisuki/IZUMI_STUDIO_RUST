from scripts.vislib import *

L = Lesson(__file__, title="case")
scenes = []
# theo y-tuong.md
scenes.append(L.vn("a"))
L.save(scenes, check=True, strict=True)
