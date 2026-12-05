from scripts.vislib import *

L = Lesson(__file__, title="case")
scenes = []
# L.vn("comment")
scenes.append(L.vn("a"))
text = 'L.vn("string")'
L.save(scenes, check=True, strict=True)
