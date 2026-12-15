#!/usr/bin/env python3
"""Builds DeskPals organic CC0 micro-SFX `.wav` assets for all 6 pets.

Downloads verified [CC0] audio clips from `karolpiczak/ESC-50` into a temporary
OS cache (`%TEMP%/deskpals_cc0_audio_cache`), extracts peak active bursts,
applies species-authentic pitch/spectral/envelope shaping via NumPy DSP,
normalizes to -1.5 dBFS, and emits 22050 Hz mono 16-bit PCM `.wav` files
under 50 KB along with `assets/audio/ATTRIBUTION_CC0.md`.
"""

from __future__ import annotations

import os
import tempfile
import urllib.request
import wave
from dataclasses import dataclass
from pathlib import Path
from typing import Callable

import numpy as np

TARGET_SR = 22050
TARGET_CHANNELS = 1
TARGET_SAMPLE_WIDTH = 2
MAX_DURATION_SEC = 0.96
MAX_WAV_BYTES = 50 * 1024
PEAK_DBFS = -1.5
ESC50_RAW_BASE = "https://raw.githubusercontent.com/karolpiczak/ESC-50/master/audio"

CC0_CREDITS: dict[str, str] = {
    "1-100032-A-0.wav": "rose_bark.wav by nfrae (Freesound #100032, CC0)",
    "2-118964-A-0.wav": "Dog Bark 4 by esperri (Freesound #118964, CC0)",
    "5-234145-A-28.wav": "Dog Snores by mingusassin (Freesound #234145, CC0)",
    "1-30709-A-23.wav": "breath.wav (A) by UncleSigmund (Freesound #30709, CC0)",
    "1-30709-B-23.wav": "breath.wav (B) by UncleSigmund (Freesound #30709, CC0)",
    "3-166125-A-23.wav": "Breathing_scared.wav by Adam_N (Freesound #166125, CC0)",
    "1-18631-A-23.wav": "deep breathing by Walter_Odington (Freesound #18631, CC0)",
    "3-169907-A-29.wav": "Eating Oatmeal by qubodup (Freesound #169907, CC0)",
    "4-181563-A-12.wav": "Fire Crackling 01 by kingsrow (Freesound #181563, CC0)",
    "2-110011-A-5.wav": "cat meow by tuberatanka (Freesound #110011, CC0)",
    "2-110010-A-5.wav": "cat meow II by tuberatanka (Freesound #110010, CC0)",
    "4-149940-A-5.wav": "Cat wants something (A) by Jeanine2012 (Freesound #149940, CC0)",
    "4-149940-B-5.wav": "Cat wants something (B) by Jeanine2012 (Freesound #149940, CC0)",
    "3-146972-A-5.wav": "catAttack.wav by Zabuhailo (Freesound #146972, CC0)",
    "4-133047-B-5.wav": "MAD CAT ! (B) by temawas (Freesound #133047, CC0)",
    "4-120160-A-5.wav": "Cat Wants Food by Oneirophile (Freesound #120160, CC0)",
    "5-169983-A-5.wav": "Hungry cats by missozzy (Freesound #169983, CC0)",
    "1-48298-A-46.wav": "Bells inside Church by melarancida (Freesound #48298, CC0)",
    "2-56926-A-46.wav": "sorana bells by dADDoiT (Freesound #56926, CC0)",
    "1-56907-A-46.wav": "DentStAndrews Bells by waterpump (Freesound #56907, CC0)",
    "1-103995-A-30.wav": "Bassdrum_Shell_Ticks by RutgerMuller (Freesound #103995, CC0)",
    "1-52290-A-30.wav": "door knock by XxBirdoxX (Freesound #52290, CC0)",
    "2-133889-A-30.wav": "Large wood door Knocking by aroth4 (Freesound #133889, CC0)",
    "3-94342-A-25.wav": "Wet crisp leaves crunch by Ryding (Freesound #94342, CC0)",
    "1-29532-A-16.wav": "wind3.wav by eliasheuninck (Freesound #29532, CC0)",
    "1-223162-A-25.wav": "wooden panel footstep 3 by Yoyodaman234 (Freesound #223162, CC0)",
    "3-156907-A-15.wav": "Water drop by Elfman-Rox (Freesound #156907, CC0)",
    "3-164594-A-15.wav": "Water splash 1 by Adam_N (Freesound #164594, CC0)",
    "2-139748-A-15.wav": "water dripping 1 by hybu (Freesound #139748, CC0)",
    "2-139749-A-15.wav": "water dripping 2 by hybu (Freesound #139749, CC0)",
    "1-50623-A-15.wav": "water_splash_10shots by vibe_crc (Freesound #50623, CC0)",
    "1-50625-A-17.wav": "pouring_water_in_glass2 by vibe_crc (Freesound #50625, CC0)",
    "1-56270-A-29.wav": "Water_Drink by Q.K. (Freesound #56270, CC0)",
    "2-122763-A-29.wav": "gurgles (A) by alienistcog (Freesound #122763, CC0)",
    "2-122763-B-29.wav": "gurgles (B) by alienistcog (Freesound #122763, CC0)",
    "1-87565-A-29.wav": "gulps by SGAK (Freesound #87565, CC0)",
    "1-37226-A-29.wav": "drinking.wav by sagetyrtle (Freesound #37226, CC0)",
    "3-181132-A-14.wav": "bird chirps by keweldog (Freesound #181132, CC0)",
}


def default_cache_dir() -> Path:
    """Returns the OS temporary cache directory for downloaded CC0 clips."""
    base = os.environ.get("TEMP") or tempfile.gettempdir()
    path = Path(base) / "deskpals_cc0_audio_cache"
    path.mkdir(parents=True, exist_ok=True)
    return path


def fetch_cc0_clip(filename: str, cache_dir: Path) -> Path:
    """Downloads a verified CC0 clip from ESC-50 into `cache_dir` if absent."""
    dest = cache_dir / filename
    if dest.is_file() and dest.stat().st_size > 1000:
        return dest
    url = f"{ESC50_RAW_BASE}/{filename}"
    req = urllib.request.Request(url, headers={"User-Agent": "DeskPalsAudioPipeline/1.0"})
    with urllib.request.urlopen(req, timeout=30) as resp:
        dest.write_bytes(resp.read())
    return dest


def read_wav_mono_f32(path: Path) -> tuple[np.ndarray, int]:
    """Reads a PCM `.wav` file and returns mono `float32` samples in `[-1.0, 1.0]`."""
    with wave.open(str(path), "rb") as wf:
        channels = wf.getnchannels()
        sampwidth = wf.getsampwidth()
        sr = wf.getframerate()
        raw = wf.readframes(wf.getnframes())

    if sampwidth == 2:
        data = np.frombuffer(raw, dtype=np.int16).astype(np.float32) / 32768.0
    elif sampwidth == 1:
        data = (np.frombuffer(raw, dtype=np.uint8).astype(np.float32) - 128.0) / 128.0
    elif sampwidth == 4:
        data = np.frombuffer(raw, dtype=np.int32).astype(np.float32) / 2147483648.0
    else:
        raise ValueError(f"Unsupported WAV sample width {sampwidth} in {path}")

    if channels > 1:
        data = data.reshape(-1, channels).mean(axis=1)
    return data, sr


def resample_pitch(samples: np.ndarray, src_sr: int, dst_sr: int = TARGET_SR, pitch_factor: float = 1.0) -> np.ndarray:
    """Resamples `samples` from `src_sr` to `dst_sr` while scaling pitch/speed by `pitch_factor`."""
    effective_src_sr = src_sr * max(0.25, pitch_factor)
    out_len = max(1, int(round(len(samples) * (dst_sr / effective_src_sr))))
    x_old = np.linspace(0.0, 1.0, len(samples), endpoint=False)
    x_new = np.linspace(0.0, 1.0, out_len, endpoint=False)
    return np.interp(x_new, x_old, samples).astype(np.float32)


def find_best_window(
    samples: np.ndarray,
    sr: int,
    duration_sec: float,
    pre_roll_sec: float = 0.025,
) -> np.ndarray:
    """Extracts the highest-energy `duration_sec` active burst starting cleanly near attack."""
    win_len = max(1, min(len(samples), int(round(duration_sec * sr))))
    if len(samples) <= win_len:
        return samples.copy()

    sq = samples.astype(np.float64) ** 2
    csum = np.concatenate([[0.0], np.cumsum(sq)])
    energies = csum[win_len:] - csum[:-win_len]
    best_start = int(np.argmax(energies))

    # Snap start slightly backward/forward to catch the onset rather than mid-decay.
    segment = samples[best_start : best_start + win_len]
    abs_seg = np.abs(segment)
    thresh = max(1e-4, float(abs_seg.max()) * 0.14)
    hits = np.flatnonzero(abs_seg >= thresh)
    if len(hits) > 0:
        onset = max(0, best_start + int(hits[0]) - int(round(pre_roll_sec * sr)))
        if onset + win_len <= len(samples):
            return samples[onset : onset + win_len].copy()
    return segment.copy()


def fft_band_shape(
    samples: np.ndarray,
    sr: int,
    low_hz: float | None = None,
    high_hz: float | None = None,
    warm_tilt: float = 0.0,
) -> np.ndarray:
    """Applies smooth zero-phase FFT bandpass and optional spectral tilt."""
    n = len(samples)
    if n < 8:
        return samples
    freqs = np.fft.rfftfreq(n, d=1.0 / sr)
    spec = np.fft.rfft(samples)
    gain = np.ones_like(freqs, dtype=np.float64)

    if low_hz is not None and low_hz > 0.0:
        gain *= 1.0 / np.sqrt(1.0 + (low_hz / np.maximum(freqs, 1.0)) ** 4)
        gain[freqs < 25.0] = 0.0
    if high_hz is not None and high_hz > 0.0:
        gain *= 1.0 / np.sqrt(1.0 + (freqs / high_hz) ** 4)
    if warm_tilt != 0.0:
        norm_f = np.clip(freqs / 4000.0, 0.0, 2.0)
        gain *= np.clip(1.0 + warm_tilt * norm_f, 0.25, 2.5)

    out = np.fft.irfft(spec * gain, n=n)
    return out.astype(np.float32)


def apply_fades_and_normalize(
    samples: np.ndarray,
    sr: int = TARGET_SR,
    fade_in_ms: float = 8.0,
    fade_out_ms: float = 28.0,
    peak_dbfs: float = PEAK_DBFS,
) -> np.ndarray:
    """Removes DC offset, applies smooth fades, caps duration, and peak-normalizes."""
    max_len = int(round(MAX_DURATION_SEC * sr))
    out = samples[:max_len].astype(np.float32).copy()
    if len(out) == 0:
        return out
    out -= float(np.mean(out))

    fi = min(len(out) // 3, int(round(fade_in_ms * 0.001 * sr)))
    fo = min(len(out) // 2, int(round(fade_out_ms * 0.001 * sr)))
    if fi > 1:
        out[:fi] *= np.linspace(0.0, 1.0, fi, dtype=np.float32)
    if fo > 1:
        out[-fo:] *= np.linspace(1.0, 0.0, fo, dtype=np.float32)

    peak = float(np.max(np.abs(out)))
    if peak > 1e-6:
        target_amp = 10.0 ** (peak_dbfs / 20.0)
        out *= target_amp / peak
    return np.clip(out, -0.99, 0.99)


def write_deskpals_wav(path: Path, samples: np.ndarray, sr: int = TARGET_SR) -> int:
    """Writes mono 22050 Hz 16-bit PCM WAV and verifies size < 50 KB."""
    path.parent.mkdir(parents=True, exist_ok=True)
    pcm = np.round(np.clip(samples, -1.0, 1.0) * 32767.0).astype("<i2")
    with wave.open(str(path), "wb") as wf:
        wf.setnchannels(TARGET_CHANNELS)
        wf.setsampwidth(TARGET_SAMPLE_WIDTH)
        wf.setframerate(sr)
        wf.writeframes(pcm.tobytes())
    size = path.stat().st_size
    if size >= MAX_WAV_BYTES:
        raise ValueError(f"{path} exceeded 50 KB limit ({size} bytes)")
    return size


def load_burst(
    cache: Path,
    filename: str,
    duration_sec: float,
    pitch: float = 1.0,
    low_hz: float | None = None,
    high_hz: float | None = None,
    warm_tilt: float = 0.0,
) -> np.ndarray:
    """Loads a CC0 source clip, extracts peak burst, pitches, and shapes spectrum."""
    wav_path = fetch_cc0_clip(filename, cache)
    raw, src_sr = read_wav_mono_f32(wav_path)
    shifted = resample_pitch(raw, src_sr, TARGET_SR, pitch_factor=pitch)
    burst = find_best_window(shifted, TARGET_SR, duration_sec=duration_sec)
    if low_hz is not None or high_hz is not None or warm_tilt != 0.0:
        burst = fft_band_shape(burst, TARGET_SR, low_hz=low_hz, high_hz=high_hz, warm_tilt=warm_tilt)
    return burst


def make_feline_purr(
    cache: Path,
    breath_clip: str,
    purr_hz: float,
    body_hz: float,
    duration_sec: float,
    pitch: float = 1.0,
) -> np.ndarray:
    """Builds an organic feline purr from real CC0 breath noise plus warm vocal tract resonance."""
    air = load_burst(cache, breath_clip, duration_sec=duration_sec, pitch=pitch, low_hz=70.0, high_hz=body_hz * 2.2)
    t = np.arange(len(air), dtype=np.float32) / TARGET_SR
    breath_cycle = 0.55 + 0.45 * np.sin(2.0 * np.pi * 1.45 * t - 0.6)
    glottal = 0.5 + 0.5 * np.sin(2.0 * np.pi * purr_hz * t)
    chest_rumble = (
        0.48 * np.sin(2.0 * np.pi * purr_hz * t)
        + 0.28 * np.sin(2.0 * np.pi * (purr_hz * 2.0) * t + 0.4)
        + 0.14 * np.sin(2.0 * np.pi * (purr_hz * 3.0) * t + 0.8)
    )
    chest_rumble *= 0.65 + 0.35 * np.sin(2.0 * np.pi * body_hz * 0.05 * t)
    mixed = (air * (0.45 + 0.95 * glottal) + 0.22 * chest_rumble) * breath_cycle
    return fft_band_shape(mixed.astype(np.float32), TARGET_SR, low_hz=45.0, high_hz=body_hz * 2.0, warm_tilt=-0.35)


def make_rhythmic_pants(cache: Path, duration_sec: float = 0.76) -> np.ndarray:
    """Shapes real CC0 breath air into 3 rapid happy Great Dane pant bursts."""
    unit = load_burst(cache, "3-166125-A-23.wav", duration_sec=0.22, pitch=0.92, low_hz=110.0, high_hz=2600.0)
    unit = apply_fades_and_normalize(unit, fade_in_ms=10.0, fade_out_ms=35.0, peak_dbfs=-2.0)
    gap = np.zeros(int(0.03 * TARGET_SR), dtype=np.float32)
    combined = np.concatenate([unit, gap, unit * 0.92, gap, unit * 0.85])
    return combined[: int(round(duration_sec * TARGET_SR))]


def make_crunchy_bites(cache: Path, base_clip: str, crisp_clip: str, pitch: float, duration_sec: float) -> np.ndarray:
    """Combines organic chewing audio with crisp natural bite transients."""
    base = load_burst(cache, base_clip, duration_sec=duration_sec, pitch=pitch, low_hz=140.0, high_hz=5200.0)
    crisp = load_burst(cache, crisp_clip, duration_sec=duration_sec, pitch=pitch * 1.1, low_hz=600.0, high_hz=6200.0)
    t = np.arange(len(base), dtype=np.float32) / TARGET_SR
    bite_env = np.clip(np.sin(2.0 * np.pi * 4.2 * t), 0.15, 1.0)
    return ((0.68 * base) + (0.32 * crisp)) * bite_env


def make_chime_blend(cache: Path, bell_clip: str, overlay_clip: str | None, pitch: float, duration_sec: float) -> np.ndarray:
    """Creates a warm acoustic bell accent blended with soft species-specific texture."""
    bell = load_burst(cache, bell_clip, duration_sec=duration_sec, pitch=pitch, low_hz=260.0, high_hz=5500.0)
    t = np.arange(len(bell), dtype=np.float32) / TARGET_SR
    bell *= np.exp(-3.4 * t)
    if overlay_clip:
        tex = load_burst(cache, overlay_clip, duration_sec=duration_sec, pitch=pitch, low_hz=200.0, high_hz=4500.0)
        return 0.62 * bell + 0.38 * tex
    return bell


@dataclass(frozen=True)
class AudioRecipe:
    pet_id: str
    filename: str
    sources: tuple[str, ...]
    render: Callable[[Path], np.ndarray]


RECIPES: tuple[AudioRecipe, ...] = (
    # black_dog — Fierce, deep, bulky Great Dane
    AudioRecipe(
        "black_dog",
        "woof_spawn.wav",
        ("2-118964-A-0.wav",),
        lambda c: load_burst(c, "2-118964-A-0.wav", 0.58, pitch=0.80, low_hz=75.0, high_hz=1850.0, warm_tilt=-0.4),
    ),
    AudioRecipe(
        "black_dog",
        "goofy_bork.wav",
        ("1-100032-A-0.wav",),
        lambda c: load_burst(c, "1-100032-A-0.wav", 0.64, pitch=0.96, low_hz=90.0, high_hz=2600.0),
    ),
    AudioRecipe(
        "black_dog",
        "sleep_snore.wav",
        ("5-234145-A-28.wav",),
        lambda c: load_burst(c, "5-234145-A-28.wav", 0.92, pitch=0.92, low_hz=60.0, high_hz=1500.0, warm_tilt=-0.3),
    ),
    AudioRecipe(
        "black_dog",
        "happy_pant.wav",
        ("3-166125-A-23.wav",),
        lambda c: make_rhythmic_pants(c, 0.76),
    ),
    AudioRecipe(
        "black_dog",
        "eat_crunch.wav",
        ("3-169907-A-29.wav", "4-181563-A-12.wav"),
        lambda c: make_crunchy_bites(c, "3-169907-A-29.wav", "4-181563-A-12.wav", pitch=0.88, duration_sec=0.72),
    ),
    # black_cat — Graceful adult sleek cat
    AudioRecipe(
        "black_cat",
        "meow_spawn.wav",
        ("2-110011-A-5.wav",),
        lambda c: load_burst(c, "2-110011-A-5.wav", 0.66, pitch=1.00, low_hz=220.0, high_hz=4200.0),
    ),
    AudioRecipe(
        "black_cat",
        "mrrp_wake.wav",
        ("4-149940-A-5.wav",),
        lambda c: load_burst(c, "4-149940-A-5.wav", 0.48, pitch=1.06, low_hz=260.0, high_hz=4400.0),
    ),
    AudioRecipe(
        "black_cat",
        "hiss_tsundere.wav",
        ("3-146972-A-5.wav",),
        lambda c: load_burst(c, "3-146972-A-5.wav", 0.48, pitch=1.05, low_hz=900.0, high_hz=7200.0),
    ),
    AudioRecipe(
        "black_cat",
        "purr_happy.wav",
        ("1-30709-B-23.wav",),
        lambda c: make_feline_purr(c, "1-30709-B-23.wav", purr_hz=26.0, body_hz=420.0, duration_sec=0.92, pitch=1.0),
    ),
    AudioRecipe(
        "black_cat",
        "eat_fish.wav",
        ("3-169907-A-29.wav", "4-181563-A-12.wav"),
        lambda c: make_crunchy_bites(c, "3-169907-A-29.wav", "4-181563-A-12.wav", pitch=1.18, duration_sec=0.62),
    ),
    AudioRecipe(
        "black_cat",
        "sense_ping.wav",
        ("1-48298-A-46.wav", "4-149940-A-5.wav"),
        lambda c: make_chime_blend(c, "1-48298-A-46.wav", "4-149940-A-5.wav", pitch=1.35, duration_sec=0.55),
    ),
    AudioRecipe(
        "black_cat",
        "warm_trill.wav",
        ("2-110010-A-5.wav",),
        lambda c: load_burst(c, "2-110010-A-5.wav", 0.72, pitch=0.96, low_hz=200.0, high_hz=3200.0, warm_tilt=-0.25),
    ),
    # brazil_turtle — Wise calm red-eared slider
    AudioRecipe(
        "brazil_turtle",
        "shell_pop.wav",
        ("1-103995-A-30.wav",),
        lambda c: load_burst(c, "1-103995-A-30.wav", 0.36, pitch=1.12, low_hz=120.0, high_hz=2800.0),
    ),
    AudioRecipe(
        "brazil_turtle",
        "crunch_lettuce.wav",
        ("3-94342-A-25.wav", "4-181563-A-12.wav"),
        lambda c: make_crunchy_bites(c, "3-94342-A-25.wav", "4-181563-A-12.wav", pitch=1.15, duration_sec=0.68),
    ),
    AudioRecipe(
        "brazil_turtle",
        "bubble_bloop.wav",
        ("3-156907-A-15.wav",),
        lambda c: load_burst(c, "3-156907-A-15.wav", 0.40, pitch=0.90, low_hz=180.0, high_hz=2900.0),
    ),
    AudioRecipe(
        "brazil_turtle",
        "slide_whoosh.wav",
        ("1-29532-A-16.wav", "1-223162-A-25.wav"),
        lambda c: (
            0.55 * load_burst(c, "1-29532-A-16.wav", 0.58, pitch=1.0, low_hz=180.0, high_hz=2400.0)
            + 0.45 * load_burst(c, "1-223162-A-25.wav", 0.58, pitch=0.85, low_hz=120.0, high_hz=1800.0)
        ),
    ),
    AudioRecipe(
        "brazil_turtle",
        "warm_chime.wav",
        ("2-56926-A-46.wav",),
        lambda c: make_chime_blend(c, "2-56926-A-46.wav", None, pitch=0.92, duration_sec=0.92),
    ),
    # nemo — Aquatic clownfish
    AudioRecipe(
        "nemo",
        "splash_spawn.wav",
        ("3-164594-A-15.wav",),
        lambda c: load_burst(c, "3-164594-A-15.wav", 0.64, pitch=1.08, low_hz=220.0, high_hz=6800.0),
    ),
    AudioRecipe(
        "nemo",
        "bubble_pop.wav",
        ("2-139748-A-15.wav", "2-122763-A-29.wav"),
        lambda c: (
            0.60 * load_burst(c, "2-139748-A-15.wav", 0.52, pitch=1.18, low_hz=260.0, high_hz=5200.0)
            + 0.40 * load_burst(c, "2-122763-A-29.wav", 0.52, pitch=1.15, low_hz=240.0, high_hz=3600.0)
        ),
    ),
    AudioRecipe(
        "nemo",
        "happy_bloop.wav",
        ("1-50623-A-15.wav",),
        lambda c: load_burst(c, "1-50623-A-15.wav", 0.52, pitch=1.22, low_hz=260.0, high_hz=5800.0),
    ),
    AudioRecipe(
        "nemo",
        "nibble_food.wav",
        ("1-56270-A-29.wav",),
        lambda c: load_burst(c, "1-56270-A-29.wav", 0.46, pitch=1.28, low_hz=300.0, high_hz=4800.0),
    ),
    AudioRecipe(
        "nemo",
        "overthink_wobble.wav",
        ("2-122763-B-29.wav",),
        lambda c: load_burst(c, "2-122763-B-29.wav", 0.72, pitch=1.14, low_hz=220.0, high_hz=3800.0),
    ),
    AudioRecipe(
        "nemo",
        "kepo_ping.wav",
        ("2-139749-A-15.wav",),
        lambda c: load_burst(c, "2-139749-A-15.wav", 0.38, pitch=1.35, low_hz=350.0, high_hz=6000.0),
    ),
    AudioRecipe(
        "nemo",
        "relief_sparkle.wav",
        ("1-50625-A-17.wav", "1-56907-A-46.wav"),
        lambda c: make_chime_blend(c, "1-56907-A-46.wav", "1-50625-A-17.wav", pitch=1.42, duration_sec=0.82),
    ),
    # fat_cat — Lazy, slow, chonky ginger tabby
    AudioRecipe(
        "fat_cat",
        "meow_lazy.wav",
        ("4-120160-A-5.wav",),
        lambda c: load_burst(c, "4-120160-A-5.wav", 0.84, pitch=0.76, low_hz=130.0, high_hz=2400.0, warm_tilt=-0.35),
    ),
    AudioRecipe(
        "fat_cat",
        "purr_chonky.wav",
        ("1-18631-A-23.wav",),
        lambda c: make_feline_purr(c, "1-18631-A-23.wav", purr_hz=21.0, body_hz=290.0, duration_sec=0.94, pitch=0.85),
    ),
    AudioRecipe(
        "fat_cat",
        "eat_nomnom.wav",
        ("1-87565-A-29.wav", "3-169907-A-29.wav"),
        lambda c: make_crunchy_bites(c, "1-87565-A-29.wav", "3-169907-A-29.wav", pitch=0.82, duration_sec=0.76),
    ),
    AudioRecipe(
        "fat_cat",
        "thud_flop.wav",
        ("2-133889-A-30.wav",),
        lambda c: load_burst(c, "2-133889-A-30.wav", 0.46, pitch=0.72, low_hz=45.0, high_hz=850.0, warm_tilt=-0.5),
    ),
    AudioRecipe(
        "fat_cat",
        "pout_hmph.wav",
        ("4-133047-B-5.wav",),
        lambda c: load_burst(c, "4-133047-B-5.wav", 0.56, pitch=0.80, low_hz=150.0, high_hz=2300.0),
    ),
    AudioRecipe(
        "fat_cat",
        "bro_bump.wav",
        ("1-52290-A-30.wav",),
        lambda c: load_burst(c, "1-52290-A-30.wav", 0.40, pitch=0.84, low_hz=70.0, high_hz=1200.0),
    ),
    AudioRecipe(
        "fat_cat",
        "crush_sparkle.wav",
        ("1-56907-A-46.wav",),
        lambda c: make_chime_blend(c, "1-56907-A-46.wav", None, pitch=1.18, duration_sec=0.80),
    ),
    # kitten — Tiny, playful, high-pitched baby mustache kitten
    AudioRecipe(
        "kitten",
        "mew_tiny.wav",
        ("5-169983-A-5.wav",),
        lambda c: load_burst(c, "5-169983-A-5.wav", 0.50, pitch=1.45, low_hz=420.0, high_hz=6800.0),
    ),
    AudioRecipe(
        "kitten",
        "purr_tiny.wav",
        ("1-30709-A-23.wav",),
        lambda c: make_feline_purr(c, "1-30709-A-23.wav", purr_hz=31.0, body_hz=640.0, duration_sec=0.84, pitch=1.22),
    ),
    AudioRecipe(
        "kitten",
        "play_chirp.wav",
        ("4-149940-B-5.wav", "3-181132-A-14.wav"),
        lambda c: (
            0.70 * load_burst(c, "4-149940-B-5.wav", 0.48, pitch=1.42, low_hz=450.0, high_hz=6800.0)
            + 0.30 * load_burst(c, "3-181132-A-14.wav", 0.48, pitch=1.12, low_hz=1200.0, high_hz=7200.0)
        ),
    ),
    AudioRecipe(
        "kitten",
        "lap_milk.wav",
        ("1-37226-A-29.wav",),
        lambda c: load_burst(c, "1-37226-A-29.wav", 0.60, pitch=1.22, low_hz=280.0, high_hz=5600.0),
    ),
    AudioRecipe(
        "kitten",
        "prank_boop.wav",
        ("3-156907-A-15.wav",),
        lambda c: load_burst(c, "3-156907-A-15.wav", 0.36, pitch=1.38, low_hz=340.0, high_hz=5600.0),
    ),
)


def spectral_centroid_hz(samples: np.ndarray, sr: int = TARGET_SR) -> float:
    """Computes amplitude-weighted spectral centroid in Hz for acoustic verification."""
    spec = np.abs(np.fft.rfft(samples))
    freqs = np.fft.rfftfreq(len(samples), d=1.0 / sr)
    denom = float(np.sum(spec))
    if denom <= 1e-9:
        return 0.0
    return float(np.sum(freqs * spec) / denom)


def write_attribution(audio_root: Path) -> None:
    """Writes `ATTRIBUTION_CC0.md` documenting every CC0 Freesound/ESC-50 clip used."""
    lines = [
        "# DeskPals Audio Attribution (CC0 Public Domain)",
        "",
        "All micro-SFX `.wav` assets under `assets/audio/` were crafted from verified `[CC0]`",
        "Freesound recordings cataloged in [karolpiczak/ESC-50](https://github.com/karolpiczak/ESC-50),",
        "trimmed to peak bursts, pitch/timbre-shaped per species, and normalized to 22050 Hz mono 16-bit PCM.",
        "",
        "## Source Clips Used (`[CC0]`)",
        "",
    ]
    used_sources = sorted({src for recipe in RECIPES for src in recipe.sources})
    for src in used_sources:
        lines.append(f"- `{src}` — {CC0_CREDITS[src]}")
    lines.append("")
    (audio_root / "ATTRIBUTION_CC0.md").write_text("\n".join(lines), encoding="utf-8")


def build_all(audio_root: Path, cache_dir: Path) -> list[tuple[str, str, int, int, float]]:
    """Generates all 36 organic WAV files and returns metrics `(pet_id, file, bytes, ms, centroid_hz)`."""
    results: list[tuple[str, str, int, int, float]] = []
    for recipe in RECIPES:
        raw = recipe.render(cache_dir)
        shaped = apply_fades_and_normalize(raw, TARGET_SR)
        out_path = audio_root / recipe.pet_id / recipe.filename
        byte_size = write_deskpals_wav(out_path, shaped, TARGET_SR)
        dur_ms = int(round(len(shaped) * 1000.0 / TARGET_SR))
        centroid = spectral_centroid_hz(shaped, TARGET_SR)
        results.append((recipe.pet_id, recipe.filename, byte_size, dur_ms, centroid))
    write_attribution(audio_root)
    return results


def main() -> int:
    audio_root = Path("assets/audio")
    cache_dir = default_cache_dir()
    metrics = build_all(audio_root, cache_dir)
    print(f"Generated {len(metrics)} organic CC0 WAV assets under {audio_root}:")
    for pet_id, fname, bsize, dur_ms, centroid in metrics:
        print(f"  {pet_id:13s} | {fname:20s} | {bsize/1024:5.1f} KB | {dur_ms:3d} ms | {centroid:6.0f} Hz")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
