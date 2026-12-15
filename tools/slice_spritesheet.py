#!/usr/bin/env python3
"""Deterministic horizontal sprite strip slicer and spritesheet packer.

Slices horizontal strips into bottom-aligned 128x128 RGBA cells using
`Image.Resampling.NEAREST`, packs 8-column (1024px) spritesheets, and emits
`anim.json` matching `deskpals_core::anim::PetAnimationManifest`.
"""

from __future__ import annotations

import argparse
import json
import re
from dataclasses import dataclass, field
from pathlib import Path
from typing import Sequence

from PIL import Image

CELL_WIDTH, CELL_HEIGHT, COLUMNS = 128, 128, 8
SHEET_WIDTH = CELL_WIDTH * COLUMNS
VALID_LOOP_MODES = frozenset({"loop", "one_shot", "repeat", "hold"})
_STRIP_ARG_RE = re.compile(
    r"^(?P<state>[^:]+):(?P<path>.+?):(?P<frames>\d+)(?::(?P<fps>\d+)(?::(?P<loop>[a-z_]+))?)?$"
)


@dataclass(frozen=True)
class StateStripSpec:
    """Configuration for one animation state row in a packed spritesheet."""

    state: str
    strip_path: Path | None = None
    frames: int = 1
    fps: int = 6
    frame_durations_ms: tuple[int, ...] = field(default_factory=tuple)
    loop_mode: str = "loop"
    row: int | None = None
    image: Image.Image | None = None


def fit_frame_bottom_aligned(
    frame: Image.Image,
    cell_width: int = CELL_WIDTH,
    cell_height: int = CELL_HEIGHT,
    trim_alpha: bool = True,
    upscale: bool = False,
) -> Image.Image:
    """Normalizes a frame into a bottom-aligned RGBA cell via `NEAREST`."""
    rgba = frame.convert("RGBA")
    if trim_alpha:
        bbox = rgba.getbbox()
        if bbox is None:
            return Image.new("RGBA", (cell_width, cell_height), (0, 0, 0, 0))
        rgba = rgba.crop(bbox)

    src_w, src_h = rgba.size
    if src_w == 0 or src_h == 0:
        return Image.new("RGBA", (cell_width, cell_height), (0, 0, 0, 0))

    scale = min(cell_width / src_w, cell_height / src_h)
    if scale < 1.0 or (upscale and scale > 1.0):
        dst_w = max(1, min(cell_width, round(src_w * scale)))
        dst_h = max(1, min(cell_height, round(src_h * scale)))
        if (dst_w, dst_h) != (src_w, src_h):
            rgba = rgba.resize((dst_w, dst_h), resample=Image.Resampling.NEAREST)
    else:
        dst_w, dst_h = src_w, src_h

    cell = Image.new("RGBA", (cell_width, cell_height), (0, 0, 0, 0))
    cell.paste(rgba, ((cell_width - dst_w) // 2, cell_height - dst_h), rgba)
    return cell


def slice_strip(
    strip_image: Image.Image,
    frame_count: int,
    cell_width: int = CELL_WIDTH,
    cell_height: int = CELL_HEIGHT,
    trim_alpha: bool = True,
    upscale: bool = False,
) -> list[Image.Image]:
    """Slices a horizontal strip into `frame_count` bottom-aligned 64x64 cells."""
    if not 1 <= frame_count <= COLUMNS:
        raise ValueError(f"frame_count must be in 1..={COLUMNS}, got {frame_count}")
    rgba = strip_image.convert("RGBA")
    width, height = rgba.size
    if width < frame_count or height <= 0:
        raise ValueError(f"Strip {width}x{height} too small for {frame_count} frames")

    return [
        fit_frame_bottom_aligned(
            rgba.crop((round(i * width / frame_count), 0, round((i + 1) * width / frame_count), height)),
            cell_width=cell_width,
            cell_height=cell_height,
            trim_alpha=trim_alpha,
            upscale=upscale,
        )
        for i in range(frame_count)
    ]


def pack_spritesheet(
    pet_id: str,
    specs: Sequence[StateStripSpec],
    trim_alpha: bool = True,
    upscale: bool = False,
) -> tuple[Image.Image, dict]:
    """Packs state strips into a 512px RGBA spritesheet and `anim.json` dict."""
    if not pet_id.strip() or not specs:
        raise ValueError("pet_id and at least one StateStripSpec are required")

    resolved: list[tuple[int, str, StateStripSpec]] = []
    seen_states: set[str] = set()
    seen_rows: set[int] = set()
    next_row = 0

    for spec in specs:
        state_name = spec.state.strip().upper()
        if not state_name or state_name in seen_states:
            raise ValueError(f"Invalid or duplicate animation state: {spec.state!r}")
        seen_states.add(state_name)

        row_idx = spec.row if spec.row is not None else next_row
        next_row = max(next_row, row_idx + 1)
        if row_idx < 0 or row_idx in seen_rows:
            raise ValueError(f"Invalid or duplicate row {row_idx} for {state_name}")
        seen_rows.add(row_idx)

        if spec.fps <= 0 or spec.loop_mode not in VALID_LOOP_MODES:
            raise ValueError(f"Invalid fps/loop_mode for {state_name}")
        if spec.frame_durations_ms and (
            len(spec.frame_durations_ms) != spec.frames or any(d <= 0 for d in spec.frame_durations_ms)
        ):
            raise ValueError(f"Invalid frame_durations_ms for {state_name}")
        resolved.append((row_idx, state_name, spec))

    total_rows = max(r for r, _, _ in resolved) + 1
    sheet = Image.new("RGBA", (SHEET_WIDTH, total_rows * CELL_HEIGHT), (0, 0, 0, 0))
    states_manifest: dict[str, dict] = {}

    for row_idx, state_name, spec in sorted(resolved, key=lambda item: item[0]):
        if spec.image is not None:
            strip_img = spec.image
        elif spec.strip_path is not None:
            with Image.open(spec.strip_path) as opened:
                strip_img = opened.copy()
        else:
            raise ValueError(f"State {state_name} requires strip_path or image")

        for col_idx, cell in enumerate(
            slice_strip(strip_img, spec.frames, trim_alpha=trim_alpha, upscale=upscale)
        ):
            sheet.paste(cell, (col_idx * CELL_WIDTH, row_idx * CELL_HEIGHT), cell)

        entry: dict[str, object] = {
            "row": row_idx,
            "frames": spec.frames,
            "fps": spec.fps,
            "loop_mode": spec.loop_mode,
        }
        if spec.frame_durations_ms:
            entry["frame_durations_ms"] = list(spec.frame_durations_ms)
        states_manifest[state_name] = entry

    return sheet, {
        "pet_id": pet_id,
        "cell_width": CELL_WIDTH,
        "cell_height": CELL_HEIGHT,
        "columns": COLUMNS,
        "rows": total_rows,
        "states": states_manifest,
    }


def load_pack_config(config_path: Path) -> tuple[str, list[StateStripSpec]]:
    """Loads a JSON pack configuration (`pet_id` and `states`) from disk."""
    raw = json.loads(config_path.read_text(encoding="utf-8"))
    base_dir = config_path.parent
    specs = []
    for entry in raw["states"]:
        p = Path(entry["strip"])
        specs.append(
            StateStripSpec(
                state=entry["state"],
                strip_path=p if p.is_absolute() else base_dir / p,
                frames=int(entry["frames"]),
                fps=int(entry.get("fps", 6)),
                frame_durations_ms=tuple(int(d) for d in entry.get("frame_durations_ms", [])),
                loop_mode=str(entry.get("loop_mode", "loop")),
                row=int(entry["row"]) if "row" in entry else None,
            )
        )
    return str(raw["pet_id"]), specs


def _parse_strip_arg(raw: str) -> StateStripSpec:
    match = _STRIP_ARG_RE.match(raw)
    if not match:
        raise argparse.ArgumentTypeError("Expected STATE:PATH:FRAMES[:FPS[:LOOP_MODE]]")
    return StateStripSpec(
        state=match.group("state"),
        strip_path=Path(match.group("path")),
        frames=int(match.group("frames")),
        fps=int(match.group("fps")) if match.group("fps") else 6,
        loop_mode=match.group("loop") or "loop",
    )


def main(argv: Sequence[str] | None = None) -> int:
    """CLI entrypoint for slicing and packing DeskPals spritesheets."""
    parser = argparse.ArgumentParser(description="Slice strips into 64x64 RGBA spritesheets.")
    parser.add_argument("--config", type=Path, help="JSON pack configuration path.")
    parser.add_argument("--pet-id", help="Pet ID when using --strip.")
    parser.add_argument("--strip", action="append", default=[], type=_parse_strip_arg)
    parser.add_argument("--out-sheet", type=Path, required=True)
    parser.add_argument("--out-manifest", type=Path, required=True)
    parser.add_argument("--no-trim", action="store_true")
    parser.add_argument("--upscale", action="store_true")
    args = parser.parse_args(argv)

    if args.config is not None:
        pet_id, specs = load_pack_config(args.config)
    elif args.pet_id and args.strip:
        pet_id, specs = args.pet_id, args.strip
    else:
        parser.error("Provide --config or both --pet-id and --strip.")

    sheet, manifest = pack_spritesheet(pet_id, specs, trim_alpha=not args.no_trim, upscale=args.upscale)
    args.out_sheet.parent.mkdir(parents=True, exist_ok=True)
    args.out_manifest.parent.mkdir(parents=True, exist_ok=True)
    sheet.save(args.out_sheet, format="PNG")
    args.out_manifest.write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
