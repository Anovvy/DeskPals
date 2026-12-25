"""Unit tests for the DeskPals Python asset pipeline."""

from __future__ import annotations

import json
import struct
import sys
import tempfile
import unittest
import wave
from pathlib import Path

from PIL import Image

REPO_ROOT = Path(__file__).resolve().parents[2]
if str(REPO_ROOT) not in sys.path:
    sys.path.insert(0, str(REPO_ROOT))

from tools import generate_audio, slice_spritesheet, validate_assets

REQUIRED_PRESETS = (
    "woof", "bork", "meow", "purr", "hiss", "ping", "trill", "shell_pop", "crunch",
    "bloop", "whoosh", "chime", "splash", "wobble", "sparkle", "pout", "bump", "chirp", "prank",
)


def _make_sharp_strip(frames: int, frame_w: int, frame_h: int) -> Image.Image:
    strip = Image.new("RGBA", (frames * frame_w, frame_h), (0, 0, 0, 0))
    colors = ((255, 0, 0, 255), (0, 0, 255, 255), (0, 255, 0, 255))
    for f in range(frames):
        ox, color = f * frame_w, colors[f % len(colors)]
        for y in range(16, frame_h - 10):
            for x in range(ox + 20, ox + frame_w - 20):
                strip.putpixel((x, y), color)
    return strip


def _build_valid_manifest(pet_id: str, expected_rows: int, expected_frames: int) -> dict:
    names = [
        "IDLE", "SLEEP", "LEAP", "WALK", "RUN", "SIT", "FEED",
        "DRAG", "HAPPY", "GROOM", "PURR", "POUNCE", "ZOOMIES",
    ]
    base, rem = divmod(expected_frames, expected_rows)
    states: dict[str, dict] = {}
    for row in range(expected_rows):
        frames = base + (1 if row < rem else 0)
        entry: dict[str, object] = {
            "row": row,
            "frames": frames,
            "fps": 6,
            "loop_mode": "one_shot" if names[row] == "LEAP" else "loop",
        }
        if row == 0:
            entry["frame_durations_ms"] = [150] * frames
        states[names[row]] = entry
    return {"pet_id": pet_id, "cell_width": 128, "cell_height": 128, "columns": 8, "rows": expected_rows, "states": states}


def _populate_valid_assets(root: Path, registry_path: Path) -> None:
    registry = json.loads(registry_path.read_text(encoding="utf-8"))
    for pet in registry["pets"]:
        pid, rows, frames = pet["pet_id"], pet["expected_rows"], pet["expected_frames"]
        sheet_path = root / pet["spritesheet"]
        sheet_path.parent.mkdir(parents=True, exist_ok=True)
        Image.new("RGBA", (1024, rows * 128), (10, 20, 30, 255)).save(sheet_path)
        (root / pet["anim_manifest"]).write_text(
            json.dumps(_build_valid_manifest(pid, rows, frames), indent=2), encoding="utf-8"
        )
        Image.new("RGBA", (32, 32), (255, 180, 0, 255)).save(root / pet["favorite_food_sprite"])
        preset = generate_audio.PET_SFX_PRESETS[pid][0]
        generate_audio.generate_preset_wav(preset, root / pet["audio_dir"] / f"{preset}.wav")

    icons_dir = root / "assets" / "icons"
    icons_dir.mkdir(parents=True, exist_ok=True)
    Image.new("RGBA", (16, 16), (255, 64, 128, 255)).save(icons_dir / "fx_heart.png")


def _write_bad_wav(path: Path, channels: int, rate: int, nframes: int = 100) -> None:
    with wave.open(str(path), "wb") as wf:
        wf.setnchannels(channels)
        wf.setsampwidth(2)
        wf.setframerate(rate)
        wf.writeframes(b"\x00\x00" * (nframes * channels))


class AssetPipelineTests(unittest.TestCase):
    def test_nearest_neighbor_slicing_and_bottom_alignment(self) -> None:
        cells = slice_spritesheet.slice_strip(_make_sharp_strip(3, 128, 128), frame_count=3)
        self.assertEqual(len(cells), 3)
        allowed = {(0, 0, 0, 0), (255, 0, 0, 255), (0, 0, 255, 255), (0, 255, 0, 255)}
        for idx, cell in enumerate(cells):
            self.assertEqual((cell.mode, cell.size), ("RGBA", (128, 128)))
            pixels = set(cell.get_flattened_data() if hasattr(cell, "get_flattened_data") else cell.getdata())
            self.assertTrue(pixels.issubset(allowed), f"Anti-aliased pixel in cell {idx}")
            self.assertIn(255, [cell.getpixel((x, 127))[3] for x in range(128)])

    def test_pack_spritesheet_and_anim_json_cli(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tmp_dir = Path(tmp)
            _make_sharp_strip(4, 128, 128).save(tmp_dir / "idle.png")
            _make_sharp_strip(2, 160, 160).save(tmp_dir / "sleep.png")
            _make_sharp_strip(6, 96, 96).save(tmp_dir / "leap.png")
            cfg_path = tmp_dir / "pack.json"
            cfg_path.write_text(json.dumps({
                "pet_id": "kitten",
                "states": [
                    {"state": "IDLE", "strip": "idle.png", "frames": 4, "fps": 6, "frame_durations_ms": [200, 200, 120, 200], "loop_mode": "loop"},
                    {"state": "SLEEP", "strip": "sleep.png", "frames": 2, "fps": 3},
                    {"state": "LEAP", "strip": "leap.png", "frames": 6, "fps": 12, "loop_mode": "one_shot"},
                ],
            }), encoding="utf-8")
            out_sheet, out_manifest = tmp_dir / "spritesheet_kitten.png", tmp_dir / "anim.json"
            rc = slice_spritesheet.main(["--config", str(cfg_path), "--out-sheet", str(out_sheet), "--out-manifest", str(out_manifest)])
            self.assertEqual(rc, 0)
            with Image.open(out_sheet) as sheet:
                self.assertEqual((sheet.mode, sheet.size), ("RGBA", (1024, 3 * 128)))
            manifest = json.loads(out_manifest.read_text(encoding="utf-8"))
            self.assertEqual((manifest["pet_id"], manifest["cell_width"], manifest["cell_height"], manifest["columns"], manifest["rows"]), ("kitten", 128, 128, 8, 3))
            self.assertEqual(manifest["states"]["LEAP"]["loop_mode"], "one_shot")

    def test_generate_audio_all_presets_and_determinism(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tmp_dir = Path(tmp)
            for preset in REQUIRED_PRESETS:
                first, second = tmp_dir / f"{preset}_a.wav", tmp_dir / f"{preset}_b.wav"
                size = generate_audio.generate_preset_wav(preset, first)
                generate_audio.generate_preset_wav(preset, second)
                self.assertEqual(first.read_bytes(), second.read_bytes())
                self.assertLess(size, 50 * 1024)
                with wave.open(str(first), "rb") as wf:
                    self.assertEqual((wf.getnchannels(), wf.getframerate(), wf.getsampwidth(), wf.getcomptype()), (1, 22050, 2, "NONE"))
                    self.assertGreater(wf.getnframes(), 0)
                    samples = struct.unpack(f"<{wf.getnframes()}h", wf.readframes(wf.getnframes()))
                    self.assertTrue(any(s != 0 for s in samples), f"Preset {preset} is silent")
            self.assertEqual(generate_audio.main(["--all-pets", "--out-dir", str(tmp_dir / "batch")]), 0)
            self.assertTrue((tmp_dir / "batch" / "black_dog" / "woof.wav").is_file())

    def test_validate_assets_pass_and_fail_paths(self) -> None:
        registry_path = REPO_ROOT / "config" / "pets_registry.json"
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            _populate_valid_assets(root, registry_path)
            self.assertEqual(validate_assets.validate_registry_assets(registry_path, root, require_fx=True), [])
            self.assertEqual(validate_assets.main(["--registry", str(registry_path), "--root", str(root), "--require-fx"]), 0)
            self.assertEqual(validate_assets.validate_single_pet_dir(root / "assets" / "pets" / "kitten", audio_dir=root / "assets" / "audio" / "kitten"), [])

        mutations = (
            ("wrong_sheet_size", lambda r: Image.new("RGBA", (1024, 128)).save(r / "assets" / "pets" / "black_dog" / "spritesheet_black_dog.png")),
            ("rgb_not_rgba", lambda r: Image.new("RGB", (1024, 1280)).save(r / "assets" / "pets" / "black_dog" / "spritesheet_black_dog.png")),
            ("missing_leap", lambda r: (r / "assets" / "pets" / "kitten" / "anim.json").write_text(json.dumps({"pet_id": "kitten", "cell_width": 128, "cell_height": 128, "columns": 8, "rows": 12, "states": {"IDLE": {"row": 0, "frames": 8, "fps": 6}, "SLEEP": {"row": 1, "frames": 8, "fps": 3}}}), encoding="utf-8")),
            ("frame_count_mismatch", lambda r: (r / "assets" / "pets" / "black_dog" / "anim.json").write_text(json.dumps(_build_valid_manifest("black_dog", 10, 50)), encoding="utf-8")),
            ("wrong_food_size", lambda r: Image.new("RGBA", (16, 16)).save(r / "assets" / "pets" / "nemo" / "food_pellets.png")),
            ("wrong_fx_size", lambda r: Image.new("RGBA", (32, 32)).save(r / "assets" / "icons" / "fx_heart.png")),
            ("bad_wav_stereo_rate", lambda r: _write_bad_wav(r / "assets" / "audio" / "black_dog" / "woof.wav", 2, 44100)),
            ("oversized_wav", lambda r: _write_bad_wav(r / "assets" / "audio" / "black_dog" / "woof.wav", 1, 22050, 30000)),
        )
        for label, mutate in mutations:
            with self.subTest(case=label), tempfile.TemporaryDirectory() as tmp:
                root = Path(tmp)
                _populate_valid_assets(root, registry_path)
                mutate(root)
                self.assertGreater(len(validate_assets.validate_registry_assets(registry_path, root, require_fx=True)), 0, label)

    def test_validate_duo_assets_pass_and_fail_paths(self) -> None:
        couple_states = {
            "COUPLE_HUG": {"row": 0, "frames": 8, "fps": 8, "loop_mode": "one_shot"},
            "COUPLE_NUZZLE": {"row": 1, "frames": 8, "fps": 8, "loop_mode": "one_shot"},
            "COUPLE_CUDDLE_SLEEP": {"row": 2, "frames": 6, "fps": 3, "loop_mode": "loop"},
            "COUPLE_POUT_COMFORT": {"row": 3, "frames": 8, "fps": 7, "loop_mode": "one_shot"},
            "COUPLE_SHARE_SNACK": {"row": 4, "frames": 8, "fps": 8, "loop_mode": "one_shot"},
            "COUPLE_LEAN_TOGETHER": {"row": 5, "frames": 6, "fps": 4, "loop_mode": "loop"},
        }
        valid_manifest = {
            "duo_id": "tepig_oshawott",
            "cell_width": 256,
            "cell_height": 128,
            "columns": 8,
            "rows": 6,
            "states": couple_states,
        }
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            # Optional by default when absent.
            self.assertEqual(validate_assets.validate_duo_assets(root, require_duo=False), [])
            self.assertGreater(len(validate_assets.validate_duo_assets(root, require_duo=True)), 0)

            duo_dir = root / "assets" / "duo"
            duo_dir.mkdir(parents=True, exist_ok=True)
            (duo_dir / "anim.json").write_text(json.dumps(valid_manifest), encoding="utf-8")
            Image.new("RGBA", (2048, 768), (10, 20, 30, 255)).save(duo_dir / "spritesheet_tepig_oshawott.png")
            generate_audio.generate_preset_wav("chime", root / "assets" / "audio" / "duo" / "hug_warm.wav")
            self.assertEqual(validate_assets.validate_duo_assets(root, require_duo=True), [])

            # Wrong spritesheet dimensions must fail.
            Image.new("RGBA", (1024, 768), (10, 20, 30, 255)).save(duo_dir / "spritesheet_tepig_oshawott.png")
            self.assertGreater(len(validate_assets.validate_duo_assets(root, require_duo=True)), 0)

            # Missing required couple state must fail.
            Image.new("RGBA", (2048, 768), (10, 20, 30, 255)).save(duo_dir / "spritesheet_tepig_oshawott.png")
            bad_manifest = dict(valid_manifest)
            bad_manifest["states"] = {k: v for k, v in couple_states.items() if k != "COUPLE_HUG"}
            (duo_dir / "anim.json").write_text(json.dumps(bad_manifest), encoding="utf-8")
            self.assertGreater(len(validate_assets.validate_duo_assets(root, require_duo=True)), 0)


if __name__ == "__main__":
    unittest.main()
