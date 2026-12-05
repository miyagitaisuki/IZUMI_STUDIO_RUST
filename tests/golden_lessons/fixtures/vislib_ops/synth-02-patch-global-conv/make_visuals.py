from scripts.vislib import *
from scripts.vislib.presets import CAST

# Biến toàn cục của presets bị sửa trước khi dựng (ghi thành op global_patch).
CAST["ふみ"] = "cast/fumi/fumi_casual/O01_"

L = Lesson(__file__, outfit="izumi_teacher")


def _scene(spec, bg, *, sprite=None, badge=None):
    # Hàm tự viết: sửa dict do builder trả về (ghi thành op patch).
    spec["background"] = bg
    if sprite is not None:
        spec["sprite"] = resolve_sprite(L.outfit, sprite)
    if badge is not None:
        spec["badge"] = badge
    return spec


scenes = []
t = _scene(title_card("第1課", subtitle="テスト"), BG.LOUNGE, sprite="surprised.png", badge="N2")
scenes.append(L.conv(t, 0, 0))
d = {"template": "compare", "title": "比べる",
     "left": {"title": "A", "items": ["x"], "tone": "sky"},
     "right": {"title": "B", "items": ["y"], "tone": "sun"}}
scenes.append(L.conv(d, 1, 2))
v = L.vn(0, 2, BG.CLASS, "smile.png", bubbles={1: ("寒い", "lạnh")})
v["lines"][0]["text"] = "変えた"  # sửa sau khi ghi: phải ra op patch
scenes.append(v)
L.save(scenes, check=True)
