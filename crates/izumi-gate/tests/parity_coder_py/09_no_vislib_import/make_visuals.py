class Lesson:
    def __init__(self, *args, **kwargs):
        pass

    def vn(self, *args, **kwargs):
        return None


L = Lesson(__file__, title="case")
scenes = [L.vn("a")]
L.save(scenes, check=True, strict=True)
