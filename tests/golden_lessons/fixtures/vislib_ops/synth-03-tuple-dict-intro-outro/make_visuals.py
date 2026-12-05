from scripts.vislib import *

L = Lesson(__file__, outfit="izumi_teacher")
scenes = [
    L.vn(0, 1, BG.CLASS, "explaining.png",
         danmaku={0: [("寒い", "lạnh"), ("暑い", "nóng")]},
         overlay={"kind": "dust_particles", "opacity": 0.5}),
    L.dialogue(2, 3, title="Hội thoại", layout="bubbles"),
    L.vn(4, 5, BG.DESK, "happy.png", bubbles={4: {"word": "食べる", "meaning": "ăn"}}),
]
L.intro("Mở đầu", "Phụ đề", "こんにちは", "Xin chào", save=True)
L.outro("Kết thúc", "Hẹn gặp", "またね", "Hẹn gặp lại", save=True)
L.save(scenes, check=True)
