#!/usr/bin/env python3
"""Asset validation tool for DeskPals spritesheets, manifests, icons, and audio."""

from __future__ import annotations

import argparse
import json
import wave
from pathlib import Path
from typing import Sequence

from PIL import Image

CELL_PX, SHEET_COLUMNS, FOOD_PX, FX_ICON_PX = 128, 8, 32, 16
COUPLE_CELL_W, COUPLE_CELL_H = 256, 128
SHEET_WIDTH = CELL_PX * SHEET_COLUMNS
WAV_CHANNELS, WAV_RATE_HZ, WAV_SAMPLE_WIDTH = 1, 22050, 2
MAX_WAV_BYTES = 50 * 1024

REQUIRED_STATES = frozenset({"IDLE", "SLEEP", "LEAP"})
VALID_LOOP_MODES = frozenset({"loop", "one_shot", "repeat", "hold"})
SQUAD_PET_IDS = frozenset({"black_dog", "black_cat", "brazil_turtle", "nemo", "fat_cat", "kitten"})
DUO_PET_IDS = frozenset({"tepig", "oshawott"})
VALID_PET_IDS = SQUAD_PET_IDS | DUO_PET_IDS
VALID_PET_STATES = frozenset({
    "IDLE", "WALK", "RUN", "SIT", "SLEEP", "BELLY_RUB", "FEED", "LEAP", "DRAG",
    "GOOFY_LAUGH", "POUNCE", "GROOM", "PURR", "TSUNDERE", "ALERT_SENSE", "RELIABLE_SIDE",
    "WARM_CHAT", "BASK", "SHELL_HIDE", "SHELL_SLIDE", "WISE_COMFORT", "QUIET_SIGH",
    "SWIM", "DART", "BUBBLE", "HAPPY", "OVERTHINK", "KEPO_PEEK", "LOAF", "ROLL",
    "LOVE_STRUCK", "CHILDISH_POUT", "BRO_CHILL", "ZOOMIES", "PLAY_BAT", "PRANK_POKE",
    "BRO_VIBE", "COMFORT_TALK", "EMBER_PUFF", "SCALCHOP_POUT",
})
VALID_COUPLE_STATES = frozenset({
    "COUPLE_HUG",
    "COUPLE_NUZZLE",
    "COUPLE_CUDDLE_SLEEP",
    "COUPLE_POUT_COMFORT",
    "COUPLE_SHARE_SNACK",
    "COUPLE_LEAN_TOGETHER",
})


def _resolve_asset_path(root: Path, rel_path: str) -> Path:
    candidate = root / rel_path
    if not candidate.exists() and rel_path.startswith("assets/"):
        stripped = root / rel_path.removeprefix("assets/")
        if stripped.exists():
            return stripped
    return candidate


def validate_png(path: Path, expected_size: tuple[int, int], label: str) -> list[str]:
    """Validates that `path` exists as an RGBA PNG of exact pixel dimensions."""
    if not path.is_file():
        return [f"{label}: missing PNG file {path}"]
    try:
        with Image.open(path) as img:
            if img.format != "PNG" or img.mode != "RGBA" or img.size != expected_size:
                return [
                    f"{label}: expected PNG RGBA {expected_size[0]}x{expected_size[1]}, "
                    f"got {img.format} {img.mode} {img.size[0]}x{img.size[1]} ({path})"
                ]
    except OSError as exc:
        return [f"{label}: unreadable image {path}: {exc}"]
    return []


def validate_wav(path: Path, label: str) -> list[str]:
    """Validates a mono 22050 Hz 16-bit PCM `.wav` file under 50 KB."""
    if not path.is_file():
        return [f"{label}: missing WAV file {path}"]
    size = path.stat().st_size
    if size >= MAX_WAV_BYTES:
        return [f"{label}: WAV exceeds {MAX_WAV_BYTES} bytes ({size}): {path}"]
    try:
        with wave.open(str(path), "rb") as wf:
            errs: list[str] = []
            if wf.getnchannels() != WAV_CHANNELS:
                errs.append(f"{label}: expected {WAV_CHANNELS} ch, got {wf.getnchannels()} ({path})")
            if wf.getframerate() != WAV_RATE_HZ:
                errs.append(f"{label}: expected {WAV_RATE_HZ} Hz, got {wf.getframerate()} ({path})")
            if wf.getsampwidth() != WAV_SAMPLE_WIDTH:
                errs.append(f"{label}: expected 16-bit PCM, got {wf.getsampwidth() * 8}-bit ({path})")
            if wf.getcomptype() != "NONE" or wf.getnframes() <= 0:
                errs.append(f"{label}: invalid PCM compression/frames ({path})")
            return errs
    except (wave.Error, OSError, EOFError) as exc:
        return [f"{label}: invalid WAV {path}: {exc}"]


def validate_anim_manifest(
    path: Path,
    expected_pet_id: str | None = None,
    expected_rows: int | None = None,
    expected_frames: int | None = None,
) -> tuple[list[str], dict | None]:
    """Validates an `anim.json` file against `PetAnimationManifest` invariants."""
    if not path.is_file():
        return [f"anim.json: missing manifest {path}"], None
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as exc:
        return [f"anim.json: failed to parse {path}: {exc}"], None
    if not isinstance(data, dict):
        return [f"anim.json: root must be JSON object ({path})"], None

    errors: list[str] = []
    pet_id = data.get("pet_id")
    if pet_id not in VALID_PET_IDS or (expected_pet_id is not None and pet_id != expected_pet_id):
        errors.append(f"anim.json: unexpected pet_id {pet_id!r} (expected {expected_pet_id!r})")
    if data.get("cell_width") != CELL_PX or data.get("cell_height") != CELL_PX:
        errors.append(f"anim.json: expected {CELL_PX}x{CELL_PX} cells")

    columns, rows = data.get("columns"), data.get("rows")
    if not isinstance(columns, int) or columns != SHEET_COLUMNS:
        errors.append(f"anim.json: expected columns={SHEET_COLUMNS}, got {columns!r}")
    if not isinstance(rows, int) or rows <= 0 or (expected_rows is not None and rows != expected_rows):
        errors.append(f"anim.json: invalid rows={rows!r} (expected {expected_rows!r})")

    states = data.get("states")
    if not isinstance(states, dict):
        return errors + ["anim.json: 'states' must be an object"], data

    for req in sorted(REQUIRED_STATES - set(states)):
        errors.append(f"anim.json: missing required state {req}")

    total_frames = 0
    for state_name, spec in states.items():
        if state_name not in VALID_PET_STATES:
            errors.append(f"anim.json: unknown PetState {state_name!r}")
        if not isinstance(spec, dict):
            errors.append(f"anim.json: state {state_name} must be an object")
            continue
        row, frames, fps = spec.get("row"), spec.get("frames"), spec.get("fps")
        loop_mode = spec.get("loop_mode", "loop")
        durations = spec.get("frame_durations_ms", [])
        if not isinstance(row, int) or row < 0 or (isinstance(rows, int) and row >= rows):
            errors.append(f"anim.json: state {state_name} row {row!r} out of bounds")
        if not isinstance(frames, int) or frames <= 0 or (isinstance(columns, int) and frames > columns):
            errors.append(f"anim.json: state {state_name} frames {frames!r} out of bounds")
        else:
            total_frames += frames
        if not isinstance(fps, int) or fps <= 0 or loop_mode not in VALID_LOOP_MODES:
            errors.append(f"anim.json: state {state_name} invalid fps/loop_mode")
        if not isinstance(durations, list) or (
            durations
            and ((isinstance(frames, int) and len(durations) != frames) or any(not isinstance(d, int) or d <= 0 for d in durations))
        ):
            errors.append(f"anim.json: state {state_name} invalid frame_durations_ms")

    if expected_frames is not None and total_frames != expected_frames:
        errors.append(f"anim.json: total frames {total_frames} != expected_frames={expected_frames}")
    return errors, data


def validate_fx_icons(icons_dir: Path, require_fx: bool = False) -> list[str]:
    """Validates `fx_*.png` icons as 16x16 RGBA PNGs."""
    if not icons_dir.is_dir():
        return [f"icons: missing directory {icons_dir}"] if require_fx else []
    fx_files = sorted(icons_dir.glob("fx_*.png"))
    if require_fx and not fx_files:
        return [f"icons: no fx_*.png found in {icons_dir}"]
    return [e for p in fx_files for e in validate_png(p, (FX_ICON_PX, FX_ICON_PX), f"fx:{p.name}")]


def validate_audio_dir(audio_dir: Path, pet_id: str) -> list[str]:
    """Validates all `.wav` files in `audio_dir`, requiring at least one file."""
    if not audio_dir.is_dir():
        return [f"{pet_id}: missing audio directory {audio_dir}"]
    wavs = sorted(audio_dir.glob("*.wav"))
    if not wavs:
        return [f"{pet_id}: no .wav files in {audio_dir}"]
    return [e for p in wavs for e in validate_wav(p, f"{pet_id}:{p.name}")]


def validate_pet_entry(entry: dict, root: Path) -> list[str]:
    """Validates one registry entry against files under `root`."""
    pid = str(entry["pet_id"])
    rows, frames = int(entry["expected_rows"]), int(entry["expected_frames"])
    errors, _ = validate_anim_manifest(
        _resolve_asset_path(root, entry["anim_manifest"]),
        expected_pet_id=pid,
        expected_rows=rows,
        expected_frames=frames,
    )
    errors.extend(validate_png(_resolve_asset_path(root, entry["spritesheet"]), (SHEET_WIDTH, rows * CELL_PX), f"{pid}:spritesheet"))
    errors.extend(validate_png(_resolve_asset_path(root, entry["favorite_food_sprite"]), (FOOD_PX, FOOD_PX), f"{pid}:food"))
    errors.extend(validate_audio_dir(_resolve_asset_path(root, entry["audio_dir"]), pid))
    return errors


def validate_registry_assets(
    registry_path: Path,
    root: Path,
    pet_filter: str | None = None,
    icons_dir: Path | None = None,
    require_fx: bool = False,
) -> list[str]:
    """Validates `pets_registry.json` and all referenced media assets under `root`."""
    try:
        registry = json.loads(registry_path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as exc:
        return [f"registry: failed to load {registry_path}: {exc}"]
    if registry.get("schema_version") != 1 or not isinstance(registry.get("pets"), list):
        return [f"registry: invalid schema_version or pets list in {registry_path}"]

    errors: list[str] = []
    seen: set[str] = set()
    for entry in registry["pets"]:
        pid = entry.get("pet_id")
        if pid not in VALID_PET_IDS or pid in seen:
            errors.append(f"registry: invalid or duplicate pet_id {pid!r}")
            continue
        seen.add(pid)
        if pet_filter is None or pid == pet_filter:
            errors.extend(validate_pet_entry(entry, root))

    if pet_filter is None and not SQUAD_PET_IDS.issubset(seen):
        errors.append(f"registry: missing squad pets {sorted(SQUAD_PET_IDS - seen)}")
    elif pet_filter is not None and pet_filter not in seen:
        errors.append(f"registry: pet {pet_filter!r} not found")

    fx_dir = icons_dir if icons_dir is not None else _resolve_asset_path(root, "assets/icons")
    errors.extend(validate_fx_icons(fx_dir, require_fx=require_fx))
    return errors


def validate_single_pet_dir(pet_dir: Path, audio_dir: Path | None = None) -> list[str]:
    """Validates a standalone single pet directory (`anim.json`, spritesheet, `food_*.png`)."""
    errors, manifest = validate_anim_manifest(pet_dir / "anim.json")
    if manifest is None:
        return errors
    pid = str(manifest.get("pet_id", pet_dir.name))
    rows = manifest.get("rows")
    if isinstance(rows, int) and rows > 0:
        sheets = [pet_dir / f"spritesheet_{pid}.png"]
        if not sheets[0].exists():
            sheets = sorted(pet_dir.glob("spritesheet*.png")) or sheets
        errors.extend(validate_png(sheets[0], (SHEET_WIDTH, rows * CELL_PX), f"{pid}:spritesheet"))

    foods = sorted(pet_dir.glob("food_*.png"))
    if not foods:
        errors.append(f"{pid}: missing food_*.png in {pet_dir}")
    for food in foods:
        errors.extend(validate_png(food, (FOOD_PX, FOOD_PX), f"{pid}:{food.name}"))
    if audio_dir is not None:
        errors.extend(validate_audio_dir(audio_dir, pid))
    return errors


def validate_duo_manifest(path: Path) -> tuple[list[str], dict | None]:
    """Validates `assets/duo/anim.json` for the `256x128` Couple Spritesheet."""
    if not path.is_file():
        return [f"duo/anim.json: missing manifest {path}"], None
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as exc:
        return [f"duo/anim.json: failed to parse {path}: {exc}"], None
    if not isinstance(data, dict):
        return [f"duo/anim.json: root must be JSON object ({path})"], None

    errors: list[str] = []
    if not isinstance(data.get("duo_id"), str) or not data["duo_id"].strip():
        errors.append("duo/anim.json: duo_id must be a non-empty string")
    if data.get("cell_width") != COUPLE_CELL_W or data.get("cell_height") != COUPLE_CELL_H:
        errors.append(f"duo/anim.json: expected {COUPLE_CELL_W}x{COUPLE_CELL_H} cells")

    columns, rows = data.get("columns"), data.get("rows")
    if not isinstance(columns, int) or columns != SHEET_COLUMNS:
        errors.append(f"duo/anim.json: expected columns={SHEET_COLUMNS}, got {columns!r}")
    if not isinstance(rows, int) or rows != len(VALID_COUPLE_STATES):
        errors.append(f"duo/anim.json: expected rows={len(VALID_COUPLE_STATES)}, got {rows!r}")

    states = data.get("states")
    if not isinstance(states, dict):
        return errors + ["duo/anim.json: 'states' must be an object"], data

    missing = sorted(VALID_COUPLE_STATES - set(states))
    if missing:
        errors.append(f"duo/anim.json: missing required couple states {missing}")

    for state_name, spec in states.items():
        if state_name not in VALID_COUPLE_STATES:
            errors.append(f"duo/anim.json: unknown couple state {state_name!r}")
        if not isinstance(spec, dict):
            errors.append(f"duo/anim.json: state {state_name} must be an object")
            continue
        row, frames, fps = spec.get("row"), spec.get("frames"), spec.get("fps")
        loop_mode = spec.get("loop_mode", "loop")
        durations = spec.get("frame_durations_ms", [])
        if not isinstance(row, int) or row < 0 or (isinstance(rows, int) and row >= rows):
            errors.append(f"duo/anim.json: state {state_name} row {row!r} out of bounds")
        if not isinstance(frames, int) or frames <= 0 or (isinstance(columns, int) and frames > columns):
            errors.append(f"duo/anim.json: state {state_name} frames {frames!r} out of bounds")
        if not isinstance(fps, int) or fps <= 0 or loop_mode not in VALID_LOOP_MODES:
            errors.append(f"duo/anim.json: state {state_name} invalid fps/loop_mode")
        if not isinstance(durations, list) or (
            durations
            and ((isinstance(frames, int) and len(durations) != frames) or any(not isinstance(d, int) or d <= 0 for d in durations))
        ):
            errors.append(f"duo/anim.json: state {state_name} invalid frame_durations_ms")
    return errors, data


def validate_duo_assets(root: Path, require_duo: bool = False) -> list[str]:
    """Validates optional `assets/duo/` couple spritesheet, manifest, and `assets/audio/duo/`."""
    manifest_path = _resolve_asset_path(root, "assets/duo/anim.json")
    if not require_duo and not manifest_path.is_file():
        return []
    errors, manifest = validate_duo_manifest(manifest_path)
    if manifest is not None and isinstance(manifest.get("rows"), int) and manifest["rows"] > 0:
        expected_size = (SHEET_COLUMNS * COUPLE_CELL_W, manifest["rows"] * COUPLE_CELL_H)
        errors.extend(
            validate_png(
                _resolve_asset_path(root, "assets/duo/spritesheet_tepig_oshawott.png"),
                expected_size,
                "duo:spritesheet",
            )
        )
    errors.extend(validate_audio_dir(_resolve_asset_path(root, "assets/audio/duo"), "duo"))
    return errors


def main(argv: Sequence[str] | None = None) -> int:
    """CLI entrypoint for DeskPals asset validation."""
    parser = argparse.ArgumentParser(description="Validate DeskPals assets.")
    parser.add_argument("--registry", type=Path, default=Path("config/pets_registry.json"))
    parser.add_argument("--root", type=Path, default=Path("."))
    parser.add_argument("--pet", choices=sorted(VALID_PET_IDS))
    parser.add_argument("--pet-dir", type=Path)
    parser.add_argument("--audio-dir", type=Path)
    parser.add_argument("--icons-dir", type=Path)
    parser.add_argument("--require-fx", action="store_true")
    parser.add_argument("--require-duo", action="store_true")
    args = parser.parse_args(argv)

    if args.pet_dir is not None:
        errors = validate_single_pet_dir(args.pet_dir, audio_dir=args.audio_dir)
    else:
        errors = validate_registry_assets(
            args.registry, args.root, pet_filter=args.pet, icons_dir=args.icons_dir, require_fx=args.require_fx
        )
        errors.extend(validate_duo_assets(args.root, require_duo=args.require_duo))
    if errors:
        for err in errors:
            print(f"ERROR: {err}")
        return 1
    print("OK: all checked DeskPals assets passed validation.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
