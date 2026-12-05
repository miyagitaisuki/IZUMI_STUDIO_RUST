from scripts.vislib import *

L = Lesson(__file__, title="case")
scenes = []
scenes.append(L.custom_scene("hero"))
L.save(scenes, check=True, strict=True)
