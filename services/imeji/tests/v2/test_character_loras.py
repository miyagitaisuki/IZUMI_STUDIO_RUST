"""LoRA nhân vật (Izumi, Nagi, Hana): preset char_*, khóa cache theo nội dung file LoRA, báo lỗi khi thiếu file."""

from __future__ import annotations

from pathlib import Path

import pytest
import yaml

from imeji.v2.config.presets import PresetStore
from imeji.v2.core.image_service import compile_image_request
from imeji.v2.plugins.image_sd_cpp import SDCppVulkanProvider
from imeji.v2.storage.cache_manager import lora_fingerprints

PRESETS = Path("config/presets")
CHARACTERS = {
    "char_izumi": ("izumi_char", "izumi_illustrious_v1-000004"),
    "char_nagi": ("nagi_char", "nagi_illustrious_v1-000004"),
    "char_hana": ("hana_char", "hana_illustrious_v1"),
}


@pytest.mark.parametrize("preset,trigger_and_lora", CHARACTERS.items())
def test_character_preset_matches_training_notebook(preset, trigger_and_lora):
    trigger, lora = trigger_and_lora
    req, _ = compile_image_request({"prompt": "waving, classroom", "style_preset": preset}, PresetStore(PRESETS))
    assert req.prompt.startswith(f"{trigger}, 1girl, solo,")
    assert "waving, classroom" in req.prompt
    assert req.model == "illustrious_xl"
    assert req.loras == [{"name": lora, "weight": 0.85}]
    assert (req.width, req.height, req.steps, req.cfg_scale) == (1024, 1024, 28, 6.5)


def test_character_model_is_registered_for_sd_cpp():
    cfg = yaml.safe_load(Path("config/imeji.yaml").read_text(encoding="utf-8"))
    sd = cfg["providers"]["sd_cpp_vulkan"]
    assert sd["models"]["illustrious_xl"] == "Illustrious-XL-v1.1.safetensors"
    assert "illustrious_xl" in sd["model_vram_mb"]


def test_cache_key_follows_lora_file_content(tmp_path: Path):
    """Train lại cùng tên file thì khóa cache đổi, không trả hình của bản LoRA cũ."""
    loras = [{"name": "hana_illustrious_v1", "weight": 0.85}]
    assert lora_fingerprints(loras, tmp_path)[0]["sha256"] is None

    f = tmp_path / "hana_illustrious_v1.safetensors"
    f.write_bytes(b"epoch-8")
    first = lora_fingerprints(loras, tmp_path)[0]
    assert first["sha256"] and first["name"] == "hana_illustrious_v1" and first["weight"] == 0.85

    f.write_bytes(b"epoch-8 retrained")
    assert lora_fingerprints(loras, tmp_path)[0]["sha256"] != first["sha256"]
    assert loras == [{"name": "hana_illustrious_v1", "weight": 0.85}]  # không sửa list gốc


def test_missing_lora_file_is_an_error_not_a_stranger(tmp_path: Path):
    loras_dir = tmp_path / "loras"
    loras_dir.mkdir()
    prov = SDCppVulkanProvider(
        server_binary=tmp_path / "sd-server.exe",
        cli_binary=tmp_path / "sd-cli.exe",
        models_dir=tmp_path,
        model_map={"illustrious_xl": "Illustrious-XL-v1.1.safetensors"},
        loras_dir=loras_dir,
    )
    with pytest.raises(FileNotFoundError, match="izumi_illustrious_v1-000004"):
        prov._require_loras([{"name": "izumi_illustrious_v1-000004", "weight": 0.85}])
    (loras_dir / "izumi_illustrious_v1-000004.safetensors").write_bytes(b"x")
    prov._require_loras([{"name": "izumi_illustrious_v1-000004", "weight": 0.85}])
