from scripts.vislib import *

L = Lesson(__file__, outfit="izumi_teacher")
span = L.audio.span(0, 1)
pt = L.audio.at(2)
scenes = [
    L.vn(anchor=span, bg=BG.CLASS, sprite="explaining.png"),
    L.custom_scene("cs1", "DemoCard", span=(2, 3), props={"title": "Demo"}),
    L.conv({"template": "title", "title": "Phần 2"}, 4, 5, accent_at=pt),
]
grammar_scene = {"cue": 4, "title": "Mẫu câu", "parts": [("A", "a", "sky")], "result": ("AB", "kết quả")}
examples = [("これは本です", "đây là sách", 4), ("それは何ですか", "cái đó là gì", 5)]
short(L, (0, 1), grammar_scene, examples)
L.save(scenes, check=True)
