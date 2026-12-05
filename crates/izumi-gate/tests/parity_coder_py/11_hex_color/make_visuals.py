from scripts.vislib import *

L = Lesson(__file__, title="case")
scenes = []
scenes.append(L.vn("a", color='#FF0000'))
L.save(scenes, check=True, strict=True)
