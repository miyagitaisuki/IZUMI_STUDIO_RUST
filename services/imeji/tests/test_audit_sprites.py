"""Unit tests for IMEJI sprite despeckle/decontamination and imeji.audit_sprites."""

from __future__ import annotations

import json
import sys
import tempfile
import unittest
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

IMEJI_ROOT = Path(__file__).resolve().parents[1]
if str(IMEJI_ROOT) not in sys.path:
    sys.path.insert(0, str(IMEJI_ROOT))

from imeji import audit_sprites  # noqa: E402
from imeji.postprocess import (  # noqa: E402
    auto_qc_image,
    decontaminate_edges,
    despeckle_alpha,
    measure_sprite_artifacts,
    slice_sprite_sheet,
)


def _make_clean_sprite(size: tuple[int, int] = (600, 600)) -> Image.Image:
    """Create a crisp RGBA chibi silhouette with an interior white eye highlight."""
    img = Image.new("RGBA", size, (0, 0, 0, 0))
    draw = ImageDraw.Draw(img)
    w, h = size
    draw.ellipse([w // 4, h // 8, 3 * w // 4, 5 * h // 8], fill=(90, 60, 45, 255))
    draw.rectangle([w // 3, h // 2, 2 * w // 3, h - 20], fill=(40, 55, 110, 255))
    draw.ellipse([w // 2 - 45, h // 3 - 15, w // 2 - 15, h // 3 + 15], fill=(255, 255, 255, 255))
    draw.ellipse([w // 2 + 15, h // 3 - 15, w // 2 + 45, h // 3 + 15], fill=(255, 255, 255, 255))
    return img


class TestPostprocessAndAuditSprites(unittest.TestCase):
    def test_despeckle_removes_specks_and_ghost_ring_but_keeps_large_prop(self) -> None:
        img = _make_clean_sprite((1432, 2000))
        arr = np.asarray(img, dtype=np.uint8).copy()
        # 1. Small speck (4x4 = 16px) with alpha=10 ghost border
        arr[20:26, 20:26] = [200, 200, 200, 10]
        arr[21:25, 21:25] = [240, 240, 240, 220]
        # 2. Legitimate detached prop (30x30 = 900px > max_cutoff_pixels=512)
        arr[100:130, 100:130] = [220, 60, 60, 255]
        dirty = Image.fromarray(arr, mode="RGBA")

        before = measure_sprite_artifacts(dirty)
        self.assertEqual(before["stray_islands"], 1)

        cleaned = despeckle_alpha(dirty)
        c_arr = np.asarray(cleaned)
        # Small speck + its ghost ring are completely gone
        self.assertEqual(int(np.sum(c_arr[20:26, 20:26, 3])), 0)
        # Legitimate detached prop is preserved
        self.assertEqual(int(np.sum(c_arr[100:130, 100:130, 3] > 200)), 900)

    def test_decontaminate_edges_removes_white_halo_but_keeps_white_shirt_aa_and_interior_white(self) -> None:
        img = _make_clean_sprite((600, 600))
        arr = np.asarray(img, dtype=np.uint8).copy()
        a = arr[:, :, 3]
        trans = a == 0
        padded = np.pad(trans, 1, mode="constant", constant_values=True)
        adj_solid = (~padded[:-2, 1:-1]) | (~padded[2:, 1:-1]) | (~padded[1:-1, :-2]) | (~padded[1:-1, 2:])
        arr[trans & adj_solid] = [245, 245, 245, 160]
        haloed = Image.fromarray(arr, mode="RGBA")

        before = measure_sprite_artifacts(haloed)
        self.assertGreater(before["white_fringe_pixels"], 500)

        cleaned = decontaminate_edges(haloed, trim_halo_px=1)
        after = measure_sprite_artifacts(cleaned)
        self.assertEqual(after["white_fringe_pixels"], 0)
        self.assertEqual(tuple(int(x) for x in np.asarray(cleaned)[200, 270]), (255, 255, 255, 255))

        # White clothing with smooth AA edge must NOT be eroded
        white_shirt = Image.new("RGBA", (120, 120), (0, 0, 0, 0))
        ws_arr = np.asarray(white_shirt, dtype=np.uint8).copy()
        ws_arr[20:100, 20:100] = [250, 250, 250, 255]
        ws_arr[19, 20:100] = [250, 250, 250, 180]
        ws_cleaned = decontaminate_edges(Image.fromarray(ws_arr, mode="RGBA"), trim_halo_px=1)
        self.assertGreater(int(np.sum(np.asarray(ws_cleaned)[19, 20:100, 3] > 100)), 70)

    def test_auto_qc_image_flags_opaque_bg_and_low_res_when_sprite_quality_enabled(self) -> None:
        clean = _make_clean_sprite((600, 600))
        ok, rep = auto_qc_image(clean, check_sprite_quality=True)
        self.assertTrue(ok, f"Expected clean sprite to pass, got {rep['reasons']}")

        low_res = clean.resize((256, 256), Image.Resampling.LANCZOS)
        ok_low, rep_low = auto_qc_image(low_res, check_sprite_quality=True)
        self.assertFalse(ok_low)
        self.assertTrue(any("resolution_too_low" in r for r in rep_low["reasons"]))

        opaque_rgb = Image.new("RGB", (600, 600), (0, 255, 0))
        ok_op, rep_op = auto_qc_image(opaque_rgb, check_sprite_quality=True)
        self.assertFalse(ok_op)
        self.assertTrue(any("opaque_too_high_bg_not_removed" in r for r in rep_op["reasons"]))

    def test_slice_sprite_sheet_backward_compatibility(self) -> None:
        sheet = Image.new("RGBA", (800, 1200), (0, 255, 0, 255))
        draw = ImageDraw.Draw(sheet)
        for cx, cy in [(200, 300), (600, 300), (200, 900)]:
            draw.rectangle([cx - 80, cy - 200, cx + 80, cy + 220], fill=(240, 180, 190, 255))
            draw.ellipse([cx - 60, cy - 260, cx + 60, cy - 160], fill=(50, 70, 140, 255))
        frames = slice_sprite_sheet(sheet, rows=2, cols=2, bg_mode="chroma_green")
        self.assertEqual(len(frames), 4)
        passed = 0
        for frame, meta in frames:
            ok, _rep = auto_qc_image(frame, expected_size=(1432, 2000), check_foot_anchor=True)
            if ok:
                passed += 1
                self.assertEqual(meta["foot_y"], 1980)
        self.assertEqual(passed, 3)

    def test_avatar_icon_profile_and_reference_guard(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            chars = root / "avatars" / "chars"
            izumi = root / "avatars" / "izumi"
            chars.mkdir(parents=True)
            izumi.mkdir(parents=True)

            # 256x256 clean circular icon under chars/ must PASS under avatar_icon profile
            fumi_icon = chars / "fumi.png"
            Image.new("RGBA", (256, 256), (240, 235, 225, 255)).save(fumi_icon)
            rec_icon = audit_sprites.classify_sprite(fumi_icon, repo_root=root)
            self.assertEqual(rec_icon["profile"], "avatar_icon")
            self.assertEqual(rec_icon["bucket"], "PASS")

            # Referenced low-res pose in avatar.json must be skipped by quarantine unless force_referenced=True
            bad_pose = izumi / "pose_a01.png"
            _make_clean_sprite((200, 200)).save(bad_pose)
            (izumi / "avatar.json").write_text(
                json.dumps({"name": "Izumi", "poses": {"think_chin": "pose_a01.png"}}),
                encoding="utf-8",
            )
            out_dir = root / "out"
            res = audit_sprites.run_audit([izumi], mode="quarantine", apply=True, out_dir=out_dir, repo_root=root)
            self.assertTrue(bad_pose.exists())
            self.assertEqual(len(res["quarantine_result"]["skipped_referenced"]), 1)

    def test_external_roots_no_collision_manifest_merge_and_restore_no_overwrite(self) -> None:
        with tempfile.TemporaryDirectory() as repo_tmp, tempfile.TemporaryDirectory() as ext_tmp:
            repo_root = Path(repo_tmp)
            ext_root = Path(ext_tmp) / "sprites với dấu cách"
            (ext_root / "izumi").mkdir(parents=True)
            (ext_root / "fumi").mkdir(parents=True)

            # Two external files with the SAME basename "idle.png"
            p1 = ext_root / "izumi" / "idle.png"
            p2 = ext_root / "fumi" / "idle.png"
            _make_clean_sprite((200, 200)).save(p1)
            _make_clean_sprite((220, 220)).save(p2)

            out_dir = repo_root / ".local" / "sprite_audit"

            # Run 1: quarantine izumi/idle.png
            r1 = audit_sprites.run_audit([ext_root / "izumi"], mode="quarantine", apply=True, out_dir=out_dir, repo_root=repo_root)
            self.assertFalse(p1.exists())
            # Run 2: quarantine fumi/idle.png -> must MERGE manifest, not overwrite Run 1!
            r2 = audit_sprites.run_audit([ext_root / "fumi"], mode="quarantine", apply=True, out_dir=out_dir, repo_root=repo_root)
            self.assertFalse(p2.exists())

            manifest_path = Path(r2["quarantine_result"]["manifest_path"])
            manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
            self.assertEqual(manifest["count"], 2)
            self.assertNotEqual(manifest["items"][0]["dst"], manifest["items"][1]["dst"])

            # Put a brand new 600x600 file at p1 before restore -> default restore must NOT overwrite it
            _make_clean_sprite((600, 600)).save(p1)
            rest = audit_sprites.restore_from_manifest(manifest_path, apply=True, overwrite=False)
            self.assertEqual(rest["skipped_existing"], 1)
            self.assertEqual(rest["restored"], 1)
            with Image.open(p1) as im1:
                self.assertEqual(im1.size, (600, 600))
            with Image.open(p2) as im2:
                self.assertEqual(im2.size, (220, 220))
            self.assertEqual(r1["summary"]["replace"], 1)

    def test_clean_backup_and_unicode_paths(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp) / "thư mục sprite"
            root.mkdir()
            fix_path = root / "specked.png"
            arr = np.asarray(_make_clean_sprite((600, 600)), dtype=np.uint8).copy()
            arr[10:15, 10:15] = [255, 255, 255, 220]
            Image.fromarray(arr, mode="RGBA").save(fix_path)

            out_dir = Path(tmp) / "out"
            res = audit_sprites.run_audit([root], mode="clean", apply=True, out_dir=out_dir, repo_root=Path(tmp))
            self.assertEqual(len(res["clean_results"]), 1)
            self.assertTrue(res["clean_results"][0]["applied"])
            self.assertEqual(res["clean_results"][0]["after"]["stray_islands"], 0)
            self.assertTrue(Path(res["clean_results"][0]["backup_path"]).exists())

    def test_imeji_v2_utils_local_despeckle_and_zero_transparent_rgb(self) -> None:
        from imeji.v2.utils_local import remove_background_v2

        # Chroma-green image with main subject + 1 small stray non-green speck
        img = Image.new("RGBA", (384, 384), (0, 255, 0, 255))
        draw = ImageDraw.Draw(img)
        draw.rectangle([100, 80, 280, 320], fill=(80, 60, 140, 255))
        draw.rectangle([10, 10, 14, 14], fill=(240, 240, 240, 255))  # 5x5=25px stray speck

        cleaned = remove_background_v2(img, mode="chroma_green")
        metrics = measure_sprite_artifacts(cleaned)
        self.assertEqual(metrics["stray_islands"], 0)
        self.assertGreater(metrics["opaque_pixels"], 30_000)

        arr = np.asarray(cleaned)
        # Transparent pixels must have RGB=(0,0,0) for v2 palette quantization
        trans = arr[:, :, 3] == 0
        self.assertTrue(np.all(arr[trans, :3] == 0))

    def test_clean_does_not_false_trigger_regression_when_opaque_shrinks(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp) / "sprites"
            root.mkdir()
            # Build sprite with white-shirt fringe (kept) + moderate low-alpha dust (removed).
            # Removing dust shrinks opaque_pixels without changing white_fringe_pixels.
            img = Image.new("RGBA", (600, 600), (0, 0, 0, 0))
            arr = np.asarray(img, dtype=np.uint8).copy()
            arr[100:500, 150:450] = [245, 245, 245, 255]  # white outfit core
            arr[99:501, 149:150] = [240, 240, 240, 200]  # white fringe next to core
            arr[50:70, 50:120] = [120, 120, 120, 35]  # low-alpha dust patch (~1400 px)
            arr[20:24, 20:24] = [100, 100, 100, 220]  # stray speck (16 px)
            p = root / "doctor_like.png"
            Image.fromarray(arr, mode="RGBA").save(p)

            out_dir = Path(tmp) / "out"
            res = audit_sprites.run_audit([root], mode="clean", apply=True, out_dir=out_dir, repo_root=Path(tmp))
            self.assertEqual(len(res["clean_results"]), 1)
            self.assertEqual(res["clean_results"][0]["action"], "cleaned")
            self.assertTrue(res["clean_results"][0]["applied"])
            self.assertEqual(res["clean_results"][0]["after"]["stray_islands"], 0)

    def test_utils_local_empty_image_no_crash(self) -> None:
        from imeji.v2.utils_local import remove_bg_chroma_green

        empty = Image.new("RGBA", (0, 0), (0, 0, 0, 0))
        out = remove_bg_chroma_green(empty)
        self.assertEqual(out.size, (0, 0))


if __name__ == "__main__":
    unittest.main()
