//! Lightweight `rodio` 8-bit WAV audio engine with per-event cooldowns and polyphony guard.

use deskpals_core::{CoupleState, PetId};
use rodio::{Decoder, OutputStream, OutputStreamHandle, Sink};
use std::collections::HashMap;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

const DEFAULT_COOLDOWN_MS: u64 = 1200;
const DEFAULT_MAX_POLYPHONY: usize = 3;

/// High-level sound effect triggers emitted by pet interactions and lifecycle events.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SfxEvent {
    Spawn,
    Happy,
    Feed,
    Sleep,
    Special,
    Wake,
}

/// Maps `(pet_id, event)` to the planned 8-bit `.wav` filename inside `assets/audio/<pet_id>/`.
pub const fn sfx_filename(pet_id: PetId, event: SfxEvent) -> &'static str {
    match (pet_id, event) {
        (PetId::BlackDog, SfxEvent::Spawn) => "woof_spawn.wav",
        (PetId::BlackDog, SfxEvent::Happy) => "happy_pant.wav",
        (PetId::BlackDog, SfxEvent::Feed) => "eat_crunch.wav",
        (PetId::BlackDog, SfxEvent::Sleep) => "sleep_snore.wav",
        (PetId::BlackDog, SfxEvent::Special) => "goofy_bork.wav",
        (PetId::BlackDog, SfxEvent::Wake) => "woof_spawn.wav",

        (PetId::BlackCat, SfxEvent::Spawn) => "meow_spawn.wav",
        (PetId::BlackCat, SfxEvent::Happy) => "purr_happy.wav",
        (PetId::BlackCat, SfxEvent::Feed) => "eat_fish.wav",
        (PetId::BlackCat, SfxEvent::Sleep) => "mrrp_wake.wav",
        (PetId::BlackCat, SfxEvent::Special) => "hiss_tsundere.wav",
        (PetId::BlackCat, SfxEvent::Wake) => "mrrp_wake.wav",

        (PetId::BrazilTurtle, SfxEvent::Spawn) => "shell_pop.wav",
        (PetId::BrazilTurtle, SfxEvent::Happy) => "warm_chime.wav",
        (PetId::BrazilTurtle, SfxEvent::Feed) => "crunch_lettuce.wav",
        (PetId::BrazilTurtle, SfxEvent::Sleep) => "bubble_bloop.wav",
        (PetId::BrazilTurtle, SfxEvent::Special) => "slide_whoosh.wav",
        (PetId::BrazilTurtle, SfxEvent::Wake) => "bubble_bloop.wav",

        (PetId::Nemo, SfxEvent::Spawn) => "splash_spawn.wav",
        (PetId::Nemo, SfxEvent::Happy) => "happy_bloop.wav",
        (PetId::Nemo, SfxEvent::Feed) => "nibble_food.wav",
        (PetId::Nemo, SfxEvent::Sleep) => "bubble_pop.wav",
        (PetId::Nemo, SfxEvent::Special) => "kepo_ping.wav",
        (PetId::Nemo, SfxEvent::Wake) => "relief_sparkle.wav",

        (PetId::FatCat, SfxEvent::Spawn) => "meow_lazy.wav",
        (PetId::FatCat, SfxEvent::Happy) => "purr_chonky.wav",
        (PetId::FatCat, SfxEvent::Feed) => "eat_nomnom.wav",
        (PetId::FatCat, SfxEvent::Sleep) => "thud_flop.wav",
        (PetId::FatCat, SfxEvent::Special) => "pout_hmph.wav",
        (PetId::FatCat, SfxEvent::Wake) => "meow_lazy.wav",

        (PetId::Kitten, SfxEvent::Spawn) => "mew_tiny.wav",
        (PetId::Kitten, SfxEvent::Happy) => "purr_tiny.wav",
        (PetId::Kitten, SfxEvent::Feed) => "lap_milk.wav",
        (PetId::Kitten, SfxEvent::Sleep) => "purr_tiny.wav",
        (PetId::Kitten, SfxEvent::Special) => "play_chirp.wav",
        (PetId::Kitten, SfxEvent::Wake) => "mew_tiny.wav",

        (PetId::Tepig, SfxEvent::Spawn) => "oink_leap.wav",
        (PetId::Tepig, SfxEvent::Happy) => "snort_happy.wav",
        (PetId::Tepig, SfxEvent::Feed) => "munch_berry.wav",
        (PetId::Tepig, SfxEvent::Sleep) => "sleep_snore.wav",
        (PetId::Tepig, SfxEvent::Special) => "ember_puff.wav",
        (PetId::Tepig, SfxEvent::Wake) => "wake_chirp.wav",

        (PetId::Oshawott, SfxEvent::Spawn) => "otter_chirp_leap.wav",
        (PetId::Oshawott, SfxEvent::Happy) => "happy_squeak.wav",
        (PetId::Oshawott, SfxEvent::Feed) => "nibble_puff.wav",
        (PetId::Oshawott, SfxEvent::Sleep) => "sleep_sigh.wav",
        (PetId::Oshawott, SfxEvent::Special) => "pout_hmph.wav",
        (PetId::Oshawott, SfxEvent::Wake) => "otter_chirp_leap.wav",
    }
}

/// Maps a romantic [`CoupleState`] to its planned organic `.wav` filename inside `assets/audio/duo/`.
pub const fn couple_sfx_filename(state: CoupleState) -> &'static str {
    match state {
        CoupleState::CoupleHug => "hug_warm.wav",
        CoupleState::CoupleNuzzle => "nuzzle_kiss.wav",
        CoupleState::CoupleCuddleSleep => "cuddle_purr.wav",
        CoupleState::CouplePoutComfort => "pout_comfort.wav",
        CoupleState::CoupleShareSnack => "snack_share.wav",
        CoupleState::CoupleLeanTogether => "hug_warm.wav",
    }
}

/// Manages non-blocking 8-bit `.wav` playback with mute, volume, ducking, and cooldown controls.
pub struct AudioEngine {
    output: Option<(OutputStream, OutputStreamHandle)>,
    sinks: Vec<Sink>,
    muted: bool,
    volume_percent: u8,
    ducked: bool,
    cooldown_ms: u64,
    max_polyphony: usize,
    last_played_ms: HashMap<(PetId, SfxEvent), u64>,
    last_couple_played_ms: HashMap<CoupleState, u64>,
}

impl AudioEngine {
    /// Initializes the audio output stream, degrading silently if no audio device is present.
    pub fn new() -> Self {
        let output = OutputStream::try_default().ok();
        Self::with_output(output)
    }

    fn with_output(output: Option<(OutputStream, OutputStreamHandle)>) -> Self {
        Self {
            output,
            sinks: Vec::new(),
            muted: false,
            volume_percent: 100,
            ducked: false,
            cooldown_ms: DEFAULT_COOLDOWN_MS,
            max_polyphony: DEFAULT_MAX_POLYPHONY,
            last_played_ms: HashMap::new(),
            last_couple_played_ms: HashMap::new(),
        }
    }

    /// Creates a silent audio engine without touching hardware (useful in headless tests).
    #[cfg(test)]
    pub fn silent_for_tests() -> Self {
        Self::with_output(None)
    }

    /// Sets mute state and immediately updates active playback sinks.
    pub fn set_muted(&mut self, muted: bool) {
        self.muted = muted;
        self.refresh_active_sink_volumes();
    }

    /// Sets master playback volume (`0..=100`) and updates active sinks.
    pub fn set_volume_percent(&mut self, volume_percent: u8) {
        self.volume_percent = volume_percent.min(100);
        self.refresh_active_sink_volumes();
    }

    /// Enables or disables `-6 dB` (0.5x) ducking for overlapping group events.
    #[allow(dead_code)]
    pub fn set_ducked(&mut self, ducked: bool) {
        self.ducked = ducked;
        self.refresh_active_sink_volumes();
    }

    /// Computes linear gain in `0.0..=1.0`.
    pub fn effective_gain(&self) -> f32 {
        if self.muted {
            return 0.0;
        }
        let base = f32::from(self.volume_percent) / 100.0;
        if self.ducked {
            base * 0.5
        } else {
            base
        }
    }

    /// Returns `true` if `(pet_id, event)` is outside its cooldown window at `now_ms`.
    pub fn can_play_at(&self, pet_id: PetId, event: SfxEvent, now_ms: u64) -> bool {
        match self.last_played_ms.get(&(pet_id, event)) {
            Some(&prev) => now_ms.saturating_sub(prev) >= self.cooldown_ms,
            None => true,
        }
    }

    /// Attempts to play `<audio_root>/<pet_id>/<filename>` respecting cooldowns and polyphony.
    pub fn play_sfx(
        &mut self,
        pet_id: PetId,
        event: SfxEvent,
        audio_root: Option<&Path>,
        now_ms: u64,
    ) -> bool {
        self.sinks.retain(|sink| !sink.empty());
        if self.muted || !self.can_play_at(pet_id, event, now_ms) {
            return false;
        }
        if self.sinks.len() >= self.max_polyphony {
            return false;
        }

        let Some(root) = audio_root else {
            return false;
        };
        let path = root.join(pet_id.as_str()).join(sfx_filename(pet_id, event));
        if !path.is_file() {
            return false;
        }

        let Some((_, handle)) = &self.output else {
            self.last_played_ms.insert((pet_id, event), now_ms);
            return false;
        };

        let Ok(file) = File::open(&path) else {
            return false;
        };
        let Ok(source) = Decoder::new(BufReader::new(file)) else {
            return false;
        };
        let Ok(sink) = Sink::try_new(handle) else {
            return false;
        };

        sink.set_volume(self.effective_gain());
        sink.append(source);
        self.sinks.push(sink);
        self.last_played_ms.insert((pet_id, event), now_ms);
        true
    }

    /// Attempts to play `<audio_root>/duo/<filename>` respecting cooldowns and polyphony.
    pub fn play_couple_sfx(
        &mut self,
        state: CoupleState,
        audio_root: Option<&Path>,
        now_ms: u64,
    ) -> bool {
        self.sinks.retain(|sink| !sink.empty());
        let allowed = match self.last_couple_played_ms.get(&state) {
            Some(&prev) => now_ms.saturating_sub(prev) >= self.cooldown_ms,
            None => true,
        };
        if self.muted || !allowed || self.sinks.len() >= self.max_polyphony {
            return false;
        }
        let Some(root) = audio_root else {
            return false;
        };
        let path = root.join("duo").join(couple_sfx_filename(state));
        if !path.is_file() {
            return false;
        }
        let Some((_, handle)) = &self.output else {
            self.last_couple_played_ms.insert(state, now_ms);
            return false;
        };
        let Ok(file) = File::open(&path) else {
            return false;
        };
        let Ok(source) = Decoder::new(BufReader::new(file)) else {
            return false;
        };
        let Ok(sink) = Sink::try_new(handle) else {
            return false;
        };
        sink.set_volume(self.effective_gain());
        sink.append(source);
        self.sinks.push(sink);
        self.last_couple_played_ms.insert(state, now_ms);
        true
    }

    fn refresh_active_sink_volumes(&mut self) {
        self.sinks.retain(|sink| !sink.empty());
        let gain = self.effective_gain();
        for sink in &self.sinks {
            sink.set_volume(gain);
        }
    }
}

impl Default for AudioEngine {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sfx_filenames_cover_all_pets_and_events() {
        let events = [
            SfxEvent::Spawn,
            SfxEvent::Happy,
            SfxEvent::Feed,
            SfxEvent::Sleep,
            SfxEvent::Special,
            SfxEvent::Wake,
        ];
        for pet in PetId::ALL {
            for event in events {
                let name = sfx_filename(pet, event);
                assert!(name.ends_with(".wav"));
            }
        }
        for state in CoupleState::ALL {
            assert!(couple_sfx_filename(state).ends_with(".wav"));
        }
    }

    #[test]
    fn volume_mute_and_ducking_compute_expected_gain() {
        let mut engine = AudioEngine::silent_for_tests();
        assert!((engine.effective_gain() - 1.0).abs() < f32::EPSILON);

        engine.set_volume_percent(50);
        assert!((engine.effective_gain() - 0.5).abs() < f32::EPSILON);

        engine.set_ducked(true);
        assert!((engine.effective_gain() - 0.25).abs() < f32::EPSILON);

        engine.set_muted(true);
        assert!((engine.effective_gain() - 0.0).abs() < f32::EPSILON);
    }

    #[test]
    fn cooldown_gates_repeated_events_and_missing_files_fail_gracefully() {
        let mut engine = AudioEngine::silent_for_tests();
        assert!(engine.can_play_at(PetId::Kitten, SfxEvent::Happy, 1000));
        engine
            .last_played_ms
            .insert((PetId::Kitten, SfxEvent::Happy), 1000);
        assert!(!engine.can_play_at(PetId::Kitten, SfxEvent::Happy, 1500));
        assert!(engine.can_play_at(PetId::Kitten, SfxEvent::Happy, 2200));
        assert!(!engine.play_sfx(PetId::Kitten, SfxEvent::Happy, None, 2500));
    }
}
