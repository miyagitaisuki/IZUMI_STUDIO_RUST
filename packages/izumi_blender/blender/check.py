"""Chạy trong Blender: in phiên bản, engine có sẵn, add-on VRM, GPU (dòng IZUMI_RESULT)."""
import json

import addon_utils
import bpy

out = {"ok": True, "version": bpy.app.version_string}
engines = [e.identifier for e in bpy.types.RenderSettings.bl_rna.properties["engine"].enum_items]
out["engines"] = engines
mods = {m.__name__ for m in addon_utils.modules()}
enabled = set(bpy.context.preferences.addons.keys())
vrm = sorted(n for n in enabled if "vrm" in n.lower())
out["vrm_addon"] = vrm[0] if vrm else None
out["vrm_available"] = bool(vrm) or any("vrm" in m.lower() for m in mods)
try:
    import gpu

    out["gpu"] = gpu.platform.renderer_get()
    out["gpu_backend"] = gpu.platform.backend_type_get()
except Exception as e:  # nền (-b) có thể chưa có ngữ cảnh GPU
    out["gpu"] = f"không đọc được: {e}"
print("IZUMI_RESULT " + json.dumps(out, ensure_ascii=False), flush=True)
