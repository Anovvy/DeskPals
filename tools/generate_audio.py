#!/usr/bin/env python3
"""Deterministic 8-bit/retro foley WAV synthesizer for DeskPals.

Uses Python stdlib (`wave`, `math`, `struct`, `zlib`) to emit deterministic
22050 Hz, mono, 16-bit PCM `.wav` files under 50 KB.
"""

from __future__ import annotations

import argparse
import io
import math
import struct
import wave
import zlib
from dataclasses import dataclass
from pathlib import Path
from typing import Sequence

SAMPLE_RATE, CHANNELS, SAMPLE_WIDTH = 22050, 1, 2
MAX_WAV_BYTES = 50 * 1024
MAX_AMPLITUDE = 28000


@dataclass(frozen=True)
class ToneSegment:
    """Single synthesized tone segment inside an SFX preset."""

    duration_s: float
    waveform: str
    freq_start: float
    freq_end: float | None = None
    gain: float = 0.75
    decay: float = 4.0
    lfo_hz: float = 0.0
    lfo_depth: float = 0.0
    tremolo_hz: float = 0.0
    tremolo_depth: float = 0.0


S = ToneSegment
PRESETS: dict[str, tuple[ToneSegment, ...]] = {
    "woof": (S(0.18, "square", 260, 115, 0.7, 6.0), S(0.05, "triangle", 115, 85, 0.45, 10.0)),
    "bork": (S(0.09, "square", 430, 220, 0.75, 9.0), S(0.04, "silence", 0), S(0.10, "square", 490, 240, 0.8, 8.0)),
    "meow": (S(0.14, "triangle", 500, 790, 0.75, 1.5), S(0.18, "sine", 790, 430, 0.75, 5.0)),
    "purr": (S(0.46, "triangle", 76, 72, 0.6, 1.2, tremolo_hz=24.0, tremolo_depth=0.55),),
    "hiss": (S(0.26, "noise", 0, None, 0.55, 5.0),),
    "ping": (S(0.18, "sine", 1180, 1180, 0.8, 11.0),),
    "trill": (S(0.26, "sine", 720, 860, 0.75, 3.5, lfo_hz=26.0, lfo_depth=140.0),),
    "shell_pop": (S(0.13, "triangle", 185, 490, 0.85, 12.0),),
    "crunch": (S(0.06, "noise", 0, None, 0.7, 14.0), S(0.03, "silence", 0), S(0.06, "noise", 0, None, 0.65, 14.0), S(0.03, "silence", 0), S(0.07, "noise", 0, None, 0.6, 12.0)),
    "bloop": (S(0.17, "sine", 240, 690, 0.85, 7.5),),
    "whoosh": (S(0.26, "noise", 0, None, 0.55, 4.2, tremolo_hz=7.0, tremolo_depth=0.35),),
    "chime": (S(0.14, "sine", 659.25, 659.25, 0.75, 7.0), S(0.22, "sine", 987.77, 987.77, 0.8, 6.5)),
    "splash": (S(0.12, "noise", 0, None, 0.65, 8.0), S(0.18, "sine", 520, 210, 0.6, 8.5)),
    "wobble": (S(0.30, "triangle", 340, 310, 0.75, 3.2, lfo_hz=11.0, lfo_depth=95.0),),
    "sparkle": (S(0.06, "square", 880, 880, 0.55, 12.0), S(0.06, "square", 1108.73, 1108.73, 0.55, 12.0), S(0.06, "square", 1318.51, 1318.51, 0.6, 12.0), S(0.10, "sine", 1760, 1760, 0.7, 9.0)),
    "pout": (S(0.24, "saw", 540, 260, 0.55, 4.5),),
    "bump": (S(0.13, "triangle", 165, 58, 0.9, 13.0),),
    "chirp": (S(0.07, "square", 980, 1340, 0.65, 10.0), S(0.03, "silence", 0), S(0.07, "square", 1100, 1480, 0.65, 10.0)),
    "prank": (S(0.08, "square", 440, 880, 0.65, 6.0), S(0.16, "triangle", 880, 392, 0.7, 6.5)),
}

PET_SFX_PRESETS: dict[str, tuple[str, ...]] = {
    "black_dog": ("woof", "bork", "crunch", "bump"),
    "black_cat": ("meow", "purr", "hiss", "ping"),
    "brazil_turtle": ("shell_pop", "crunch", "trill", "chime"),
    "nemo": ("bloop", "splash", "whoosh", "sparkle"),
    "fat_cat": ("meow", "purr", "wobble", "pout", "crunch"),
    "kitten": ("chirp", "meow", "prank", "sparkle", "bump"),
    "tepig": ("chirp", "crunch", "whoosh", "chime"),
    "oshawott": ("chirp", "bloop", "pout", "crunch"),
}


def _oscillator(waveform: str, phase: float, rng_state: int) -> tuple[float, int]:
    if waveform == "silence":
        return 0.0, rng_state
    if waveform == "noise":
        rng_state = (1664525 * rng_state + 1013904223) & 0xFFFFFFFF
        return (rng_state / 0x7FFFFFFF) - 1.0, rng_state
    frac = phase % 1.0
    if waveform == "sine":
        return math.sin(2.0 * math.pi * frac), rng_state
    if waveform == "square":
        return (1.0 if frac < 0.5 else -1.0), rng_state
    if waveform == "triangle":
        return (4.0 * frac - 1.0) if frac < 0.5 else (3.0 - 4.0 * frac), rng_state
    if waveform == "saw":
        return 2.0 * frac - 1.0, rng_state
    raise ValueError(f"Unsupported waveform: {waveform}")


def synthesize_samples(preset_name: str, sample_rate: int = SAMPLE_RATE) -> list[int]:
    """Synthesizes deterministic 16-bit mono PCM samples for `preset_name`."""
    if preset_name not in PRESETS:
        raise KeyError(f"Unknown preset {preset_name!r}")

    rng_state = zlib.crc32(preset_name.encode("utf-8")) or 1
    samples: list[int] = []
    attack_n, release_n = max(1, int(0.005 * sample_rate)), max(1, int(0.008 * sample_rate))

    for seg in PRESETS[preset_name]:
        count = max(1, int(round(seg.duration_s * sample_rate)))
        f_end = seg.freq_start if seg.freq_end is None else seg.freq_end
        phase = 0.0
        for idx in range(count):
            progress, t = idx / max(1, count - 1), idx / sample_rate
            freq = seg.freq_start + (f_end - seg.freq_start) * progress
            if seg.lfo_hz > 0.0:
                freq += seg.lfo_depth * math.sin(2.0 * math.pi * seg.lfo_hz * t)
            freq = max(20.0, freq) if seg.waveform != "silence" else 0.0

            phase += freq / sample_rate
            raw, rng_state = _oscillator(seg.waveform, phase, rng_state)
            env = math.exp(-seg.decay * progress)
            if idx < attack_n:
                env *= (idx + 1) / attack_n
            if count - idx <= release_n:
                env *= max(0.0, (count - idx) / release_n)
            if seg.tremolo_hz > 0.0:
                mod = 0.5 * (1.0 + math.sin(2.0 * math.pi * seg.tremolo_hz * t))
                env *= (1.0 - seg.tremolo_depth) + seg.tremolo_depth * mod

            val = int(round(raw * env * seg.gain * MAX_AMPLITUDE))
            samples.append(max(-32767, min(32767, val)))
    return samples


def encode_wav_bytes(samples: Sequence[int], sample_rate: int = SAMPLE_RATE) -> bytes:
    """Encodes mono 16-bit PCM samples into RIFF/WAVE bytes."""
    buf = io.BytesIO()
    with wave.open(buf, "wb") as wf:
        wf.setnchannels(CHANNELS)
        wf.setsampwidth(SAMPLE_WIDTH)
        wf.setframerate(sample_rate)
        wf.writeframes(struct.pack(f"<{len(samples)}h", *samples))
    return buf.getvalue()


def generate_preset_wav(preset_name: str, out_path: Path) -> int:
    """Generates and writes a deterministic `.wav` file; returns byte size."""
    wav_bytes = encode_wav_bytes(synthesize_samples(preset_name))
    if len(wav_bytes) >= MAX_WAV_BYTES:
        raise ValueError(f"Preset {preset_name} exceeded {MAX_WAV_BYTES} bytes ({len(wav_bytes)})")
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_bytes(wav_bytes)
    return len(wav_bytes)


def main(argv: Sequence[str] | None = None) -> int:
    """CLI entrypoint for generating DeskPals 8-bit `.wav` sound effects."""
    parser = argparse.ArgumentParser(description="Synthesize 22050 Hz mono 16-bit PCM .wav SFX.")
    parser.add_argument("--list", action="store_true")
    parser.add_argument("--preset", choices=sorted(PRESETS))
    parser.add_argument("--out", type=Path)
    parser.add_argument("--pet", choices=sorted(PET_SFX_PRESETS))
    parser.add_argument("--all-pets", action="store_true")
    parser.add_argument("--out-dir", type=Path)
    args = parser.parse_args(argv)

    if args.list:
        print("\n".join(sorted(PRESETS)))
        return 0
    if args.preset:
        if args.out is None:
            parser.error("--out is required with --preset")
        size = generate_preset_wav(args.preset, args.out)
        print(f"wrote {args.out} ({size} bytes)")
        return 0
    if args.pet or args.all_pets:
        if args.out_dir is None:
            parser.error("--out-dir is required with --pet or --all-pets")
        pets = [args.pet] if args.pet else sorted(PET_SFX_PRESETS)
        for pet_id in pets:
            for preset in PET_SFX_PRESETS[pet_id]:
                dest = args.out_dir / pet_id / f"{preset}.wav"
                print(f"wrote {dest} ({generate_preset_wav(preset, dest)} bytes)")
        return 0
    parser.error("Specify --list, --preset, --pet, or --all-pets")


if __name__ == "__main__":
    raise SystemExit(main())
