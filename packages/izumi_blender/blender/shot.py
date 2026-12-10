"""Chạy trong Blender: dựng một shot 2.5D từ spec JSON và render.

Spec (đơn vị khung: x -1..1 từ trái sang phải, y 0..1 từ đáy lên, độ cao theo tỉ lệ khung ở độ sâu của lớp):
{
  "resolution": [1920, 1080], "fps": 24, "duration": 4.0,
  "character_fps": 12,                 # nhân vật cử động "on twos" (12) hoặc "on threes" (8); máy quay vẫn mượt
  "format": "mp4" | "png",             # mp4: một file; png: chuỗi ảnh RGBA trong thư mục --out
  "transparent": false,                # true: bỏ nền thế giới (ghép lớp ở Remotion)
  "background": {"image": "...png", "depth": 12, "cover": 1.25},
  "layers": [{"name": "hana", "image": "...png", "depth": 5, "x": -0.35, "bottom": -0.05, "height": 0.95,
              "breathe": 0.012, "speaking": true}],
  "camera": {"preset": "dutch_tilt", "motion_blur": 0.65,
             "lens": 35, "from": {"x": 0, "y": 0, "dolly": 0}, "to": {"x": 0.04, "y": 0, "dolly": 0.6},
             "dof": {"focus_layer": "hana", "fstop": 2.0}}
}
Presets góc quay (`camera.preset`): dolly_in, low_angle, top_down, dutch_tilt, whip_pan, dolly_zoom.
Motion blur (`camera.motion_blur` hoặc `motion_blur`): bool hoặc shutter 0.1..1.0 (mặc định 0.5).
In `IZUMI_RESULT {json}` (số khung, giây render, giây/khung, file ra).
"""
import argparse
import contextlib
import json
import os
import urllib.error
import urllib.request
import math
import random
import sys
import time
from pathlib import Path

import bpy
from mathutils import Matrix

sys.path.insert(0, str(Path(__file__).resolve().parent))
import framing  # noqa: E402

MARK = "IZUMI_RESULT "

ATMOSPHERE_PRESETS = {
    "morning": {"key_color": (1.0, 0.96, 0.88), "key_energy": 4.0, "rim_color": (0.75, 0.9, 1.0), "rim_energy": 2.2},
    "sunset": {"key_color": (1.0, 0.62, 0.36), "key_energy": 4.8, "rim_color": (0.95, 0.45, 0.65), "rim_energy": 2.8},
    "night": {"key_color": (0.45, 0.62, 1.0), "key_energy": 2.6, "rim_color": (0.95, 0.4, 0.85), "rim_energy": 3.5},
    "warm_studio": {"key_color": (1.0, 0.95, 0.9), "key_energy": 3.5, "rim_color": (0.85, 0.92, 1.0), "rim_energy": 2.0},
    "dramatic": {"key_color": (1.0, 0.85, 0.72), "key_energy": 6.0, "rim_color": (0.35, 0.65, 1.0), "rim_energy": 4.2},
    "cheerful": {"key_color": (1.0, 0.98, 0.85), "key_energy": 4.6, "rim_color": (1.0, 0.78, 0.9), "rim_energy": 2.6},
    "melancholy": {"key_color": (0.62, 0.74, 0.92), "key_energy": 2.4, "rim_color": (0.48, 0.6, 0.82), "rim_energy": 1.8},
    "business": {"key_color": (0.96, 0.98, 1.0), "key_energy": 3.8, "rim_color": (0.78, 0.88, 1.0), "rim_energy": 2.1},
    "winter": {"key_color": (0.82, 0.92, 1.0), "key_energy": 3.6, "rim_color": (0.68, 0.85, 1.0), "rim_energy": 2.8},
}

MOOD_PRESETS = {
    "fresh_morning": {"preset": "morning", "particles": "sakura", "count": 28},
    "nostalgic": {"preset": "sunset", "particles": "dust", "count": 32},
    "sad_rain": {"preset": "melancholy", "particles": "rain", "count": 45},
    "winter_calm": {"preset": "winter", "particles": "snow", "count": 36},
    "celebration": {"preset": "cheerful", "particles": "confetti", "count": 38},
    "eureka": {"preset": "cheerful", "particles": "sparkle", "count": 24},
    "corporate": {"preset": "business", "particles": None, "count": 0},
    "cyber_night": {"preset": "night", "particles": "sparkle", "count": 26},
    "hook_drama": {"preset": "dramatic", "particles": "dust", "count": 22},
}

CAMERA_PRESETS = {
    "dolly_in": {
        "lens": 35,
        "from": {"x": 0.0, "y": 0.0, "dolly": 0.0, "pitch": 0.0, "roll": 0.0},
        "to": {"x": 0.0, "y": 0.0, "dolly": 0.75, "pitch": 0.0, "roll": 0.0},
    },
    "low_angle": {
        "lens": 28,
        "from": {"x": 0.0, "y": -0.22, "dolly": 0.25, "pitch": 7.0, "roll": 0.0},
        "to": {"x": 0.0, "y": -0.18, "dolly": 0.85, "pitch": 5.5, "roll": 0.0},
    },
    "top_down": {
        "lens": 32,
        "from": {"x": 0.0, "y": 0.28, "dolly": 0.2, "pitch": -8.0, "roll": 0.0},
        "to": {"x": 0.0, "y": 0.22, "dolly": 0.7, "pitch": -6.5, "roll": 0.0},
    },
    "dutch_tilt": {
        "lens": 32,
        "motion_blur": 0.55,
        "from": {"x": -0.04, "y": 0.0, "dolly": 0.1, "pitch": 1.5, "roll": 5.5},
        "to": {"x": 0.04, "y": 0.0, "dolly": 0.65, "pitch": -1.0, "roll": -2.5},
    },
    "whip_pan": {
        "lens": 40,
        "motion_blur": 0.75,
        "from": {"x": -0.28, "y": 0.0, "dolly": 0.15, "pitch": 0.0, "roll": 2.0},
        "to": {"x": 0.18, "y": 0.0, "dolly": 0.35, "pitch": 0.0, "roll": -1.0},
    },
    "dolly_zoom": {
        "lens": 28,
        "lens_to": 52,
        "motion_blur": 0.45,
        "from": {"x": 0.0, "y": 0.0, "dolly": 0.0, "pitch": 0.0, "roll": 0.0},
        "to": {"x": 0.0, "y": 0.0, "dolly": 1.15, "pitch": 0.0, "roll": 0.0},
    },
}


def parse_args():
    argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
    p = argparse.ArgumentParser(prog="shot.py")
    p.add_argument("--spec", required=True)
    p.add_argument("--out", required=True)
    p.add_argument("--still", type=float, default=None, help="chỉ render một ảnh ở vị trí 0..1 của shot")
    return p.parse_args(argv)


def clear_scene():
    for ob in list(bpy.data.objects):
        bpy.data.objects.remove(ob, do_unlink=True)
    for coll in (bpy.data.meshes, bpy.data.materials, bpy.data.images, bpy.data.cameras, bpy.data.lights):
        for block in list(coll):
            coll.remove(block)


def unlit_image_material(name, image_path):
    """Vật liệu không chịu ánh sáng: màu ảnh giữ nguyên như bản vẽ 2D, alpha của PNG làm trong suốt."""
    img = bpy.data.images.load(str(image_path), check_existing=True)
    mat = bpy.data.materials.new(name)
    mat.use_nodes = True
    nt = mat.node_tree
    nt.nodes.clear()
    tex = nt.nodes.new("ShaderNodeTexImage")
    tex.image = img
    tex.interpolation = "Cubic"
    emit = nt.nodes.new("ShaderNodeEmission")
    transp = nt.nodes.new("ShaderNodeBsdfTransparent")
    mix = nt.nodes.new("ShaderNodeMixShader")
    out = nt.nodes.new("ShaderNodeOutputMaterial")
    nt.links.new(tex.outputs["Color"], emit.inputs["Color"])
    nt.links.new(tex.outputs["Alpha"], mix.inputs["Fac"])
    nt.links.new(transp.outputs["BSDF"], mix.inputs[1])
    nt.links.new(emit.outputs["Emission"], mix.inputs[2])
    nt.links.new(mix.outputs["Shader"], out.inputs["Surface"])
    if hasattr(mat, "surface_render_method"):
        mat.surface_render_method = "BLENDED"
    else:
        mat.blend_method = "BLEND"
    return mat, img


def clean_cutout(img, erode=2):
    """Khử viền tách nền bẩn của sprite: co alpha `erode` px rồi làm mềm 1 px (chỉ trong bộ nhớ).

    Trả bbox (trái, đáy, phải, đỉnh) 0..1 của phần có hình.
    """
    import numpy as np

    w, h = img.size
    px = np.empty(w * h * 4, dtype=np.float32)
    img.pixels.foreach_get(px)
    px = px.reshape(h, w, 4)
    alpha = px[:, :, 3]
    solid = alpha > 0.03
    if not solid.any() or solid.all():
        return (0.0, 0.0, 1.0, 1.0)

    def neighbours(a):
        p = np.pad(a, 1, mode="edge")
        return [p[1 + dy:h + 1 + dy, 1 + dx:w + 1 + dx] for dy in (-1, 0, 1) for dx in (-1, 0, 1)]

    if erode > 0:
        for _ in range(erode):
            alpha = np.minimum.reduce(neighbours(alpha))
        px[:, :, 3] = sum(neighbours(alpha)) / 9.0
        img.pixels.foreach_set(px.ravel())
        img.pack()
    rows = np.flatnonzero(solid.any(axis=1))
    cols = np.flatnonzero(solid.any(axis=0))
    return (cols[0] / w, rows[0] / h, (cols[-1] + 1) / w, (rows[-1] + 1) / h)


def image_plane(name, image_path, width, height, location):
    """Mặt phẳng đứng (mặt phẳng XZ) quay về máy quay ở -Y, gốc ở cạnh đáy giữa."""
    mat, _ = unlit_image_material(name, image_path)
    mesh = bpy.data.meshes.new(name)
    w, h = width / 2, height
    mesh.from_pydata([(-w, 0, 0), (w, 0, 0), (w, 0, h), (-w, 0, h)], [], [(0, 1, 2, 3)])
    mesh.uv_layers.new(name="UV")
    for loop, uv in zip(mesh.uv_layers["UV"].data, [(0, 0), (1, 0), (1, 1), (0, 1)]):
        loop.uv = uv
    mesh.materials.append(mat)
    ob = bpy.data.objects.new(name, mesh)
    ob.location = location
    bpy.context.scene.collection.objects.link(ob)
    return ob


def frustum(cam_data, distance, aspect):
    """Kích thước khung nhìn (rộng, cao) ở khoảng cách `distance` trước máy quay (sensor ngang)."""
    w = 2 * distance * math.tan(cam_data.angle_x / 2)
    return w, w / aspect


def toon_material(name, color, roughness=0.55, emit_strength=0.0):
    """Vật liệu 3D sạch cho props/hạt: màu rõ, không bóng nhựa."""
    mat = bpy.data.materials.new(name)
    mat.use_nodes = True
    nt = mat.node_tree
    bsdf = nt.nodes.get("Principled BSDF")
    if bsdf:
        bsdf.inputs["Base Color"].default_value = (*color[:3], 1.0)
        bsdf.inputs["Roughness"].default_value = roughness
        if "Specular IOR Level" in bsdf.inputs:
            bsdf.inputs["Specular IOR Level"].default_value = 0.2
        if emit_strength > 0 and "Emission Color" in bsdf.inputs:
            bsdf.inputs["Emission Color"].default_value = (*color[:3], 1.0)
            bsdf.inputs["Emission Strength"].default_value = emit_strength
    return mat


def _join_objects(objs, name):
    bpy.ops.object.select_all(action="DESELECT")
    for o in objs:
        o.select_set(True)
    bpy.context.view_layer.objects.active = objs[0]
    if len(objs) > 1:
        bpy.ops.object.join()
    ob = bpy.context.view_layer.objects.active
    ob.name = name
    return ob


_PROPS_DIR = Path(__file__).resolve().parent.parent / "assets" / "props"
PROP_GLBS = {
    "bento": "prop_bento_box.glb",
    "bento_box": "prop_bento_box.glb",
    "ic_card": "prop_ic_card.glb",
    "lantern": "prop_lantern_chochin.glb",
    "lantern_chochin": "prop_lantern_chochin.glb",
    "ramen": "prop_ramen_bowl.glb",
    "ramen_bowl": "prop_ramen_bowl.glb",
    "phone": "prop_smartphone.glb",
    "smartphone": "prop_smartphone.glb",
    "desk": "prop_study_desk.glb",
    "study_desk": "prop_study_desk.glb",
    "torii": "prop_torii_mini.glb",
    "torii_mini": "prop_torii_mini.glb",
}


def _normalize_imported_prop(ob, target_size=0.42):
    """Đưa tâm mesh về gốc và chuẩn hóa kích thước để mọi model .glb khớp tỉ lệ scene."""
    bpy.ops.object.select_all(action="DESELECT")
    ob.select_set(True)
    bpy.context.view_layer.objects.active = ob
    bpy.ops.object.origin_set(type="ORIGIN_GEOMETRY", center="BOUNDS")
    ob.location = (0, 0, 0)
    dims = max(ob.dimensions.x, ob.dimensions.y, ob.dimensions.z, 1e-4)
    factor = target_size / dims
    ob.scale = (ob.scale.x * factor, ob.scale.y * factor, ob.scale.z * factor)
    bpy.ops.object.transform_apply(location=False, rotation=True, scale=True)
    return ob


def build_prop(name, prop_spec, resolve_fn):
    """Tạo đồ vật 3D minh họa (mug, book, clock, sign, box, preset .glb hoặc đường dẫn file .glb/.obj)."""
    kind = prop_spec.get("kind", "box")
    color = tuple(prop_spec.get("color", (0.92, 0.42, 0.55)))
    accent = tuple(prop_spec.get("accent", (0.98, 0.96, 0.92)))

    file_ref = prop_spec.get("file") or PROP_GLBS.get(kind)
    if file_ref:
        fp = resolve_fn(file_ref)
        if not Path(fp).exists() and (_PROPS_DIR / file_ref).exists():
            fp = str(_PROPS_DIR / file_ref)
        before = set(bpy.data.objects)
        if fp.lower().endswith((".glb", ".gltf")):
            bpy.ops.import_scene.gltf(filepath=fp)
        elif fp.lower().endswith(".obj"):
            bpy.ops.wm.obj_import(filepath=fp)
        else:
            raise ValueError(f"Unsupported 3D file format: {fp}")
        imported = [o for o in bpy.data.objects if o not in before and o.type == "MESH"]
        if not imported:
            raise ValueError(f"No mesh found in {fp}")
        return _normalize_imported_prop(_join_objects(imported, name))

    parts = []
    if kind == "mug":
        bpy.ops.mesh.primitive_cylinder_add(vertices=24, radius=0.14, depth=0.28)
        cup = bpy.context.active_object
        cup.data.materials.append(toon_material(f"{name}_cup", color))
        parts.append(cup)
        bpy.ops.mesh.primitive_torus_add(major_radius=0.09, minor_radius=0.022, location=(0.14, 0, 0), rotation=(math.radians(90), 0, 0))
        handle = bpy.context.active_object
        handle.data.materials.append(toon_material(f"{name}_handle", color))
        parts.append(handle)
    elif kind == "book":
        bpy.ops.mesh.primitive_cube_add(size=1.0, scale=(0.24, 0.05, 0.34))
        cover = bpy.context.active_object
        cover.data.materials.append(toon_material(f"{name}_cover", color))
        parts.append(cover)
        bpy.ops.mesh.primitive_cube_add(size=1.0, scale=(0.21, 0.055, 0.31), location=(0.01, 0.0, 0.0))
        pages = bpy.context.active_object
        pages.data.materials.append(toon_material(f"{name}_pages", accent))
        parts.append(pages)
    elif kind == "clock":
        bpy.ops.mesh.primitive_cylinder_add(vertices=28, radius=0.2, depth=0.05, rotation=(math.radians(90), 0, 0))
        body = bpy.context.active_object
        body.data.materials.append(toon_material(f"{name}_body", color))
        parts.append(body)
        bpy.ops.mesh.primitive_cylinder_add(vertices=28, radius=0.17, depth=0.055, rotation=(math.radians(90), 0, 0))
        face = bpy.context.active_object
        face.data.materials.append(toon_material(f"{name}_face", accent))
        parts.append(face)
        bpy.ops.mesh.primitive_cube_add(size=1.0, scale=(0.015, 0.02, 0.11), location=(0, -0.028, 0.04))
        h1 = bpy.context.active_object
        h1.data.materials.append(toon_material(f"{name}_hand1", (0.15, 0.15, 0.2)))
        parts.append(h1)
        bpy.ops.mesh.primitive_cube_add(size=1.0, scale=(0.08, 0.02, 0.015), location=(0.03, -0.028, 0.0))
        h2 = bpy.context.active_object
        h2.data.materials.append(toon_material(f"{name}_hand2", (0.85, 0.2, 0.25)))
        parts.append(h2)
    elif kind == "sign":
        bpy.ops.mesh.primitive_cylinder_add(vertices=12, radius=0.018, depth=0.55, location=(0, 0, -0.1))
        pole = bpy.context.active_object
        pole.data.materials.append(toon_material(f"{name}_pole", (0.35, 0.38, 0.44)))
        parts.append(pole)
        bpy.ops.mesh.primitive_cube_add(size=1.0, scale=(0.36, 0.03, 0.2), location=(0, 0, 0.12))
        board = bpy.context.active_object
        board.data.materials.append(toon_material(f"{name}_board", color))
        parts.append(board)
    else:  # box / bento
        bpy.ops.mesh.primitive_cube_add(size=1.0, scale=(0.28, 0.22, 0.16))
        box = bpy.context.active_object
        box.data.materials.append(toon_material(f"{name}_box", color))
        parts.append(box)
        bpy.ops.mesh.primitive_cube_add(size=1.0, scale=(0.3, 0.24, 0.03), location=(0, 0, 0.08))
        lid = bpy.context.active_object
        lid.data.materials.append(toon_material(f"{name}_lid", accent))
        parts.append(lid)

    return _join_objects(parts, name)


def add_atmosphere(scene, cam_data, aspect, atm_spec, frames, fps):
    """Thêm ánh sáng 3D (Key + Rim) và hạt môi trường nhẹ theo preset hoặc mood bài giảng."""
    mood_name = atm_spec.get("mood")
    if mood_name:
        if mood_name not in MOOD_PRESETS:
            raise ValueError(f"Unknown atmosphere.mood {mood_name!r}; expected {', '.join(MOOD_PRESETS)}")
        atm_spec = {**MOOD_PRESETS[mood_name], **atm_spec}

    preset_name = atm_spec.get("preset", "warm_studio")
    cfg = ATMOSPHERE_PRESETS.get(preset_name)
    if not cfg:
        raise ValueError(f"Unknown atmosphere.preset {preset_name!r}; expected {', '.join(ATMOSPHERE_PRESETS)}")

    def add_sun(name, energy, color, rot_deg):
        ld = bpy.data.lights.new(name, type="SUN")
        ld.energy = energy
        ld.color = color
        lo = bpy.data.objects.new(name, ld)
        lo.rotation_euler = tuple(math.radians(a) for a in rot_deg)
        scene.collection.objects.link(lo)

    add_sun("KeySun", cfg["key_energy"], cfg["key_color"], (50, 15, -35))
    add_sun("RimSun", cfg["rim_energy"], cfg["rim_color"], (35, -20, 145))

    p_kind = atm_spec.get("particles")
    if not p_kind:
        return
    count = max(5, min(120, int(atm_spec.get("count", 30))))
    rng = random.Random(int(atm_spec.get("seed", 42)))

    confetti_mats = []
    if p_kind == "sakura":
        mat = toon_material("SakuraMat", (1.0, 0.72, 0.84), roughness=0.4, emit_strength=0.35)
    elif p_kind == "rain":
        mat = toon_material("RainMat", (0.75, 0.88, 1.0), roughness=0.1, emit_strength=0.5)
    elif p_kind == "snow":
        mat = toon_material("SnowMat", (0.95, 0.98, 1.0), roughness=0.3, emit_strength=0.65)
    elif p_kind == "sparkle":
        mat = toon_material("SparkleMat", (1.0, 0.92, 0.55), roughness=0.1, emit_strength=1.4)
    elif p_kind == "confetti":
        palette = [(0.96, 0.35, 0.55), (0.35, 0.78, 0.98), (0.98, 0.82, 0.28), (0.45, 0.88, 0.58)]
        confetti_mats = [toon_material(f"ConfettiMat_{idx}", c, roughness=0.3, emit_strength=0.45) for idx, c in enumerate(palette)]
        mat = confetti_mats[0]
    else:  # dust
        mat = toon_material("DustMat", (1.0, 0.94, 0.75), roughness=0.2, emit_strength=0.9)

    for i in range(count):
        d = rng.uniform(2.5, 9.0)
        fw, fh = frustum(cam_data, d, aspect)
        x0 = rng.uniform(-fw * 0.55, fw * 0.55)
        z0 = rng.uniform(-fh * 0.55, fh * 0.55)
        if p_kind == "rain":
            bpy.ops.mesh.primitive_cube_add(size=1.0, scale=(0.006, 0.006, 0.16))
        elif p_kind in ("sakura", "confetti"):
            bpy.ops.mesh.primitive_plane_add(size=0.045)
        elif p_kind == "sparkle":
            bpy.ops.mesh.primitive_ico_sphere_add(subdivisions=1, radius=0.018)
        elif p_kind == "snow":
            bpy.ops.mesh.primitive_ico_sphere_add(subdivisions=1, radius=0.022)
        else:
            bpy.ops.mesh.primitive_ico_sphere_add(subdivisions=1, radius=0.014)
        p = bpy.context.active_object
        p.name = f"pt_{p_kind}_{i}"
        p.data.materials.append(confetti_mats[i % len(confetti_mats)] if confetti_mats else mat)
        drift_x = rng.uniform(-0.25, 0.35) if p_kind != "rain" else -0.35
        if p_kind in ("dust", "sparkle"):
            fall_z = rng.uniform(-0.15, 0.25)
        else:
            fall_z = -fh * rng.uniform(0.35, 0.8)
        p.location = (x0, d, z0)
        spin_able = p_kind in ("sakura", "confetti")
        p.rotation_euler = (rng.uniform(0, 3), rng.uniform(0, 3), rng.uniform(0, 3)) if spin_able else (0, 0.15, 0)
        p.keyframe_insert("location", frame=1)
        p.keyframe_insert("rotation_euler", frame=1)
        p.location = (x0 + drift_x, d, z0 + fall_z)
        if spin_able:
            p.rotation_euler = (p.rotation_euler.x + 2.5, p.rotation_euler.y + 1.8, p.rotation_euler.z + 2.2)
        p.keyframe_insert("location", frame=frames)
        p.keyframe_insert("rotation_euler", frame=frames)



@contextlib.contextmanager
def _hub_gpu_lease():
    """Xin GPU lease từ Izumi Hub khi chạy độc lập; bỏ qua nếu tiến trình cha đã giữ lease."""
    if os.environ.get("IZUMI_GPU_LEASE_OWNER"):
        yield
        return
    hub_url = os.environ.get("IZUMI_HUB_URL", "http://127.0.0.1:7777").rstrip("/")
    headers = {"Content-Type": "application/json", "X-Izumi": "1"}
    token = os.environ.get("IZUMI_TOKEN")
    if token:
        headers["Authorization"] = f"Bearer {token}"
    acquired = False
    try:
        payload = json.dumps({
            "owner": "blender", "pid": os.getpid(), "ttl_s": 1800, "wait_s": 120,
        }).encode("utf-8")
        req = urllib.request.Request(
            f"{hub_url}/api/gpu/acquire",
            data=payload,
            headers=headers,
            method="POST",
        )
        with urllib.request.urlopen(req, timeout=125.0) as resp:
            data = json.loads(resp.read().decode("utf-8"))
            acquired = bool(data.get("ok"))
    except urllib.error.HTTPError as exc:
        if exc.code == 409:
            raise RuntimeError(f"GPU đang bận hoặc không đủ VRAM: {exc.read().decode('utf-8', 'replace')}") from exc
    except (urllib.error.URLError, TimeoutError, OSError):
        pass  # Hub offline: vẫn cho phép chạy cục bộ
    try:
        yield
    finally:
        if acquired:
            try:
                rel = json.dumps({"owner": "blender"}).encode("utf-8")
                req = urllib.request.Request(
                    f"{hub_url}/api/gpu/release",
                    data=rel,
                    headers=headers,
                    method="POST",
                )
                with urllib.request.urlopen(req, timeout=5.0):
                    pass
            except (urllib.error.URLError, TimeoutError, OSError):
                pass


def main():
    a = parse_args()
    spec = json.loads(Path(a.spec).read_text(encoding="utf-8"))
    base = Path(a.spec).parent
    resolve = lambda p: str(Path(p) if Path(p).is_absolute() else (base / p).resolve())  # noqa: E731

    clear_scene()
    scene = bpy.context.scene
    rw, rh = spec.get("resolution", [1920, 1080])
    aspect = rw / rh
    fps = int(spec.get("fps", 24))
    frames = max(1, round(float(spec.get("duration", 4.0)) * fps))
    char_step = max(1, round(fps / float(spec.get("character_fps", fps))))
    scene.render.resolution_x, scene.render.resolution_y, scene.render.resolution_percentage = rw, rh, 100
    scene.render.fps = fps
    scene.frame_start, scene.frame_end = 1, frames
    scene.render.engine = "BLENDER_EEVEE_NEXT" if "BLENDER_EEVEE_NEXT" in {
        e.identifier for e in bpy.types.RenderSettings.bl_rna.properties["engine"].enum_items} else "BLENDER_EEVEE"
    scene.view_settings.view_transform = "Standard"  # giữ đúng màu bản vẽ (AgX/Filmic làm nhạt màu)
    scene.view_settings.look = "None"
    scene.render.film_transparent = bool(spec.get("transparent", False))
    if hasattr(scene, "eevee"):
        ev = scene.eevee
        for attr, val in (("taa_render_samples", 16), ("use_shadows", False), ("use_raytracing", False)):
            if hasattr(ev, attr):
                setattr(ev, attr, val)

    # Máy quay ở gốc, nhìn theo +Y. Hỗ trợ preset góc quay + motion blur cho Hook/Drama.
    raw_cam = spec.get("camera") or {}
    preset_name = raw_cam.get("preset")
    cam_spec = dict(CAMERA_PRESETS.get(preset_name, {})) if preset_name else {}
    if preset_name and preset_name not in CAMERA_PRESETS:
        raise ValueError(f"Unknown camera.preset {preset_name!r}; expected {', '.join(CAMERA_PRESETS)}")
    for k, v in raw_cam.items():
        if k in ("from", "to") and isinstance(v, dict) and isinstance(cam_spec.get(k), dict):
            cam_spec[k] = {**cam_spec[k], **v}
        else:
            cam_spec[k] = v

    mb_cfg = raw_cam.get("motion_blur", spec.get("motion_blur", cam_spec.get("motion_blur")))
    if mb_cfg:
        shutter = 0.5 if mb_cfg is True else max(0.05, min(1.0, float(mb_cfg)))
        scene.render.use_motion_blur = True
        scene.render.motion_blur_shutter = shutter
        if hasattr(scene, "eevee") and hasattr(scene.eevee, "motion_blur_steps"):
            scene.eevee.motion_blur_steps = 4

    cam_data = bpy.data.cameras.new("cam")
    lens_from = float(cam_spec.get("lens", 35))
    lens_to = float(cam_spec.get("lens_to", lens_from))
    cam_data.lens = lens_from
    cam_data.sensor_fit = "HORIZONTAL"
    cam = bpy.data.objects.new("cam", cam_data)
    cam.rotation_euler = (math.radians(90), 0, 0)
    scene.collection.objects.link(cam)
    scene.camera = cam

    # Lớp theo độ sâu; kích thước tính ở vị trí máy quay ban đầu để bố cục đúng như spec ở khung đầu.
    eye_z = 0.0
    placed = {}
    bg = spec.get("background")
    if bg:
        d = float(bg.get("depth", 12))
        fw, fh = frustum(cam_data, d, aspect)
        cover = float(bg.get("cover", 1.25))
        img = bpy.data.images.load(resolve(bg["image"]), check_existing=True)
        iw, ih = img.size
        scale = max(fw * cover / iw, fh * cover / ih)
        w, h = iw * scale, ih * scale
        placed["background"] = image_plane("background", resolve(bg["image"]), w, h, (0, d, eye_z - h / 2))

    char_objs = []
    boxes = []
    for i, layer in enumerate(spec.get("layers") or []):
        d = float(layer.get("depth", 5))
        fw, fh = frustum(cam_data, d, aspect)
        img = bpy.data.images.load(resolve(layer["image"]), check_existing=True)
        iw, ih = img.size
        h = fh * float(layer.get("height", 0.9))
        w = h * iw / ih
        x = fw / 2 * float(layer.get("x", 0))
        z = eye_z - fh / 2 + fh * float(layer.get("bottom", 0))
        ob = image_plane(layer.get("name") or f"layer{i}", resolve(layer["image"]), w, h, (x, d - i * 0.001, z))
        # `image_plane` dùng lại đúng datablock `img` (check_existing), nên sửa pixel ở đây là đủ.
        boxes.append((ob, layer, w, h, clean_cutout(img, int(layer.get("defringe", 2)))))
        placed[ob.name] = ob
        char_objs.append((ob, layer))

    props_spec = spec.get("props") or []
    atm_spec = spec.get("atmosphere")
    if atm_spec or props_spec:
        add_atmosphere(scene, cam_data, aspect, atm_spec or {"preset": "warm_studio"}, frames, fps)

    for i, prop in enumerate(props_spec):
        d = float(prop.get("depth", 3.5))
        fw, fh = frustum(cam_data, d, aspect)
        ob = build_prop(prop.get("name") or f"prop{i}", prop, resolve)
        s = float(prop.get("scale", 1.0)) * (fh * 0.65)
        ob.scale = (s, s, s)
        x = fw / 2 * float(prop.get("x", 0.0))
        z = eye_z + fh / 2 * float(prop.get("y", 0.0))
        ob.location = (x, d, z)
        rot_deg = prop.get("rotation") or [12, 0, -25]
        r0 = tuple(math.radians(float(a)) for a in rot_deg)
        ob.rotation_euler = r0
        placed[ob.name] = ob
        spin = float(prop.get("spin", 0.0))
        bob = float(prop.get("bob", 0.0))
        if spin or bob:
            ob.keyframe_insert("location", frame=1)
            ob.keyframe_insert("rotation_euler", frame=1)
            if bob:
                ob.location = (x, d, z + fh * bob)
                ob.keyframe_insert("location", frame=max(2, frames // 2))
                ob.location = (x, d, z)
                ob.keyframe_insert("location", frame=frames)
            if spin:
                ob.rotation_euler = (r0[0], r0[1], r0[2] + math.radians(spin))
                ob.keyframe_insert("rotation_euler", frame=frames)

    # Máy quay: khung đầu/cuối, nội suy Bezier (chậm-nhanh-chậm), mượt ở fps đầy đủ.
    def cam_pose(p):
        p = p or {}
        fw0, fh0 = frustum(cam_data, 5.0, aspect)
        return (fw0 / 2 * float(p.get("x", 0)), float(p.get("dolly", 0)), fh0 / 2 * float(p.get("y", 0)))

    def cam_rot(p):
        p = p or {}
        return (
            math.radians(90.0 + float(p.get("pitch", 0.0))),
            math.radians(float(p.get("roll", 0.0))),
            0.0,
        )

    pose_from = cam_spec.get("from")
    pose_to = cam_spec.get("to") or pose_from

    # Khoá trần kích thước/vị trí nhân vật theo cả hai đầu cú máy; ghi lại vùng nhân vật cho DOM audit.
    poses = []
    for pose, lens in ((pose_from, lens_from), (pose_to, lens_to)):
        cx, cy, cz = cam_pose(pose)
        poses.append((cx, cy, cz, lens))
    regions = []
    for ob, layer, w, h, bbox in boxes:
        x, y, z = ob.location
        scale, shift, lift = (1.0, 0.0, 0.0)
        if layer.get("safe_frame", True):
            scale, shift, lift = framing.fit_character(x, z, w, h, y, bbox, poses, aspect)
        if scale != 1.0 or shift or lift:
            z += lift
            ob.location.x, ob.location.z = x + shift, z
            ob.data.transform(Matrix.Scale(scale, 4))
            print(f"safe_frame {ob.name}: scale {scale:.2f}, dx {shift:.2f}, dz {lift:.2f}", flush=True)
        left, bottom, right, top = bbox
        corners = [
            framing.project(x + shift + (u - 0.5) * w * scale, z + v * h * scale, y, pose, aspect)
            for pose in poses for u in (left, right) for v in (bottom, top)
        ]
        xs = [min(1.0, max(0.0, (cx + 1) / 2)) for cx, _ in corners]
        ys = [min(1.0, max(0.0, 1 - cy)) for _, cy in corners]
        regions.append({
            "name": ob.name,
            "x": round(min(xs), 4), "y": round(min(ys), 4),
            "w": round(max(xs) - min(xs), 4), "h": round(max(ys) - min(ys), 4),
        })
    cam.location = cam_pose(pose_from)
    cam.rotation_euler = cam_rot(pose_from)
    cam_data.lens = lens_from
    cam.keyframe_insert("location", frame=1)
    cam.keyframe_insert("rotation_euler", frame=1)
    cam_data.keyframe_insert("lens", frame=1)

    cam.location = cam_pose(pose_to)
    cam.rotation_euler = cam_rot(pose_to)
    cam_data.lens = lens_to
    cam.keyframe_insert("location", frame=frames)
    cam.keyframe_insert("rotation_euler", frame=frames)
    cam_data.keyframe_insert("lens", frame=frames)

    dof = cam_spec.get("dof")
    if dof:
        target = placed.get(dof.get("focus_layer", ""))
        cam_data.dof.use_dof = True
        cam_data.dof.aperture_fstop = float(dof.get("fstop", 2.8))
        if target is not None:
            # Lấy nét theo độ sâu (trục Y) của lớp, không theo gốc vật (gốc ở đáy ảnh, xa hơn mặt nhân vật).
            for f, pose in ((1, cam_spec.get("from")), (frames, cam_spec.get("to") or cam_spec.get("from"))):
                cam_data.dof.focus_distance = max(0.1, target.location.y - cam_pose(pose)[1])
                cam_data.keyframe_insert("dof.focus_distance", frame=f)

    # Nhân vật: thở nhẹ / nhún khi nói, khóa theo bước `char_step` (nội suy CONSTANT = hình giữ như anime vẽ tay).
    for ob, layer in char_objs:
        amp = float(layer.get("breathe", 0.0))
        bob = 0.025 if layer.get("speaking") else 0.0
        if not amp and not bob:
            continue
        period = 2.4 * fps
        for f in range(1, frames + 1, char_step):
            t = (f - 1) / period * 2 * math.pi
            nod = bob * abs(math.sin(t * 3))  # nhún khi nói, gốc ở đáy nên chỉ giãn lên trên
            ob.scale = (1.0 - nod * 0.3, 1.0, 1.0 + amp * math.sin(t) + nod)
            ob.keyframe_insert("scale", frame=f)
        if ob.animation_data and ob.animation_data.action:
            for fc in ob.animation_data.action.fcurves:
                for kp in fc.keyframe_points:
                    kp.interpolation = "CONSTANT"

    out = Path(a.out)
    t0 = time.time()
    if a.still is not None:
        f = 1 + round(max(0.0, min(1.0, a.still)) * (frames - 1))
        scene.frame_set(f)
        scene.render.image_settings.file_format = "PNG"
        scene.render.image_settings.color_mode = "RGBA" if scene.render.film_transparent else "RGB"
        out.parent.mkdir(parents=True, exist_ok=True)
        scene.render.filepath = str(out)
        bpy.ops.render.render(write_still=True)
        rendered, outputs = 1, [str(out)]
    else:
        fmt = spec.get("format", "mp4")
        if fmt == "png":
            out.mkdir(parents=True, exist_ok=True)
            scene.render.image_settings.file_format = "PNG"
            scene.render.image_settings.color_mode = "RGBA"
            scene.render.filepath = str(out / "f_####")
        else:
            out.parent.mkdir(parents=True, exist_ok=True)
            scene.render.image_settings.file_format = "FFMPEG"
            scene.render.ffmpeg.format = "MPEG4"
            scene.render.ffmpeg.codec = "H264"
            scene.render.ffmpeg.constant_rate_factor = "PERC_LOSSLESS"
            scene.render.filepath = str(out)
        bpy.ops.render.render(animation=True)
        rendered, outputs = frames, [str(out)]
        if fmt != "png":
            # Toạ độ 0..1 từ góc trên trái; Remotion DOM audit đọc để chữ không đè lên nhân vật.
            out.with_suffix(".layout.json").write_text(json.dumps({"characters": regions}), encoding="utf-8")
    secs = time.time() - t0
    print(MARK + json.dumps({
        "ok": True, "engine": scene.render.engine, "frames": rendered, "fps": fps, "character_step": char_step,
        "render_seconds": round(secs, 2), "seconds_per_frame": round(secs / rendered, 3), "outputs": outputs,
    }, ensure_ascii=False), flush=True)


with _hub_gpu_lease():
    main()
