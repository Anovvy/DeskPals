//! Spritesheet animation manifest (`anim.json`) types and validation.

use crate::pet::{CoreError, CoupleState, PetId, PetState};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

/// Required pixel width and height of every solo spritesheet frame cell.
pub const SPRITE_CELL_PX: u32 = 128;

/// Required pixel width of every combined Couple Spritesheet frame cell (`Tepig` + `Oshawott`).
pub const COUPLE_CELL_WIDTH_PX: u32 = 256;

/// Required pixel height of every combined Couple Spritesheet frame cell.
pub const COUPLE_CELL_HEIGHT_PX: u32 = 128;

/// Playback behavior for an animation state row.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LoopMode {
    #[default]
    Loop,
    OneShot,
    Repeat,
    Hold,
}

/// Frame layout and timing specification for a single animation row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnimationSpec {
    pub row: u32,
    pub frames: u32,
    pub fps: u32,
    #[serde(default)]
    pub frame_durations_ms: Vec<u32>,
    #[serde(default)]
    pub loop_mode: LoopMode,
}

impl AnimationSpec {
    /// Returns the display duration in milliseconds for `frame_index`.
    pub fn duration_ms(&self, frame_index: usize) -> u32 {
        self.frame_durations_ms
            .get(frame_index)
            .copied()
            .unwrap_or_else(|| (1000 / self.fps.max(1)).max(1))
    }
}

/// Per-pet animation manifest deserialized from `assets/pets/<pet_id>/anim.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PetAnimationManifest {
    pub pet_id: PetId,
    pub cell_width: u32,
    pub cell_height: u32,
    pub columns: u32,
    pub rows: u32,
    pub states: BTreeMap<PetState, AnimationSpec>,
}

impl PetAnimationManifest {
    /// Parses and validates an animation manifest from a JSON string.
    pub fn from_json_str(json: &str) -> Result<Self, CoreError> {
        let manifest: Self = serde_json::from_str(json)?;
        manifest.validate()?;
        Ok(manifest)
    }

    /// Loads, parses, and validates an animation manifest file from disk.
    pub fn load_from_path(path: &Path) -> Result<Self, CoreError> {
        let content = fs::read_to_string(path)?;
        Self::from_json_str(&content)
    }

    /// Validates spritesheet dimensions, required core states, and frame timing bounds.
    pub fn validate(&self) -> Result<(), CoreError> {
        if self.cell_width != SPRITE_CELL_PX || self.cell_height != SPRITE_CELL_PX {
            return Err(CoreError::InvalidConfig(format!(
                "{}: expected {SPRITE_CELL_PX}x{SPRITE_CELL_PX} cell size, got {}x{}",
                self.pet_id, self.cell_width, self.cell_height
            )));
        }
        if self.columns == 0 || self.rows == 0 {
            return Err(CoreError::InvalidConfig(format!(
                "{}: columns and rows must be positive",
                self.pet_id
            )));
        }
        for required in [PetState::Idle, PetState::Leap, PetState::Sleep] {
            if !self.states.contains_key(&required) {
                return Err(CoreError::InvalidConfig(format!(
                    "{}: missing required state {:?}",
                    self.pet_id, required
                )));
            }
        }
        for (state, spec) in &self.states {
            if spec.row >= self.rows {
                return Err(CoreError::InvalidConfig(format!(
                    "{}: state {:?} row {} exceeds row count {}",
                    self.pet_id, state, spec.row, self.rows
                )));
            }
            if spec.frames == 0 || spec.frames > self.columns {
                return Err(CoreError::InvalidConfig(format!(
                    "{}: state {:?} frame count {} out of bounds (1..={})",
                    self.pet_id, state, spec.frames, self.columns
                )));
            }
            if spec.fps == 0 {
                return Err(CoreError::InvalidConfig(format!(
                    "{}: state {:?} fps must be positive",
                    self.pet_id, state
                )));
            }
            if !spec.frame_durations_ms.is_empty()
                && (spec.frame_durations_ms.len() != spec.frames as usize
                    || spec.frame_durations_ms.contains(&0))
            {
                return Err(CoreError::InvalidConfig(format!(
                    "{}: state {:?} frame_durations_ms length/values invalid",
                    self.pet_id, state
                )));
            }
        }
        Ok(())
    }

    /// Returns the total frame count across all states in this manifest.
    pub fn total_frames(&self) -> u32 {
        self.states.values().map(|s| s.frames).sum()
    }
}

/// Combined Duo Couple Spritesheet manifest deserialized from `assets/duo/anim.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DuoAnimationManifest {
    pub duo_id: String,
    pub cell_width: u32,
    pub cell_height: u32,
    pub columns: u32,
    pub rows: u32,
    pub states: BTreeMap<CoupleState, AnimationSpec>,
}

impl DuoAnimationManifest {
    /// Parses and validates a couple animation manifest from a JSON string.
    pub fn from_json_str(json: &str) -> Result<Self, CoreError> {
        let manifest: Self = serde_json::from_str(json)?;
        manifest.validate()?;
        Ok(manifest)
    }

    /// Loads, parses, and validates a couple animation manifest file from disk.
    pub fn load_from_path(path: &Path) -> Result<Self, CoreError> {
        let content = fs::read_to_string(path)?;
        Self::from_json_str(&content)
    }

    /// Validates `256x128` cell dimensions, all 6 required couple states, and frame bounds.
    pub fn validate(&self) -> Result<(), CoreError> {
        if self.duo_id.trim().is_empty() {
            return Err(CoreError::InvalidConfig(
                "duo manifest: duo_id must not be empty".to_string(),
            ));
        }
        if self.cell_width != COUPLE_CELL_WIDTH_PX || self.cell_height != COUPLE_CELL_HEIGHT_PX {
            return Err(CoreError::InvalidConfig(format!(
                "{}: expected {COUPLE_CELL_WIDTH_PX}x{COUPLE_CELL_HEIGHT_PX} cell size, got {}x{}",
                self.duo_id, self.cell_width, self.cell_height
            )));
        }
        if self.columns == 0 || self.rows == 0 {
            return Err(CoreError::InvalidConfig(format!(
                "{}: columns and rows must be positive",
                self.duo_id
            )));
        }
        for required in CoupleState::ALL {
            if !self.states.contains_key(&required) {
                return Err(CoreError::InvalidConfig(format!(
                    "{}: missing required couple state {:?}",
                    self.duo_id, required
                )));
            }
        }
        for (state, spec) in &self.states {
            if spec.row >= self.rows {
                return Err(CoreError::InvalidConfig(format!(
                    "{}: state {:?} row {} exceeds row count {}",
                    self.duo_id, state, spec.row, self.rows
                )));
            }
            if spec.frames == 0 || spec.frames > self.columns {
                return Err(CoreError::InvalidConfig(format!(
                    "{}: state {:?} frame count {} out of bounds (1..={})",
                    self.duo_id, state, spec.frames, self.columns
                )));
            }
            if spec.fps == 0 {
                return Err(CoreError::InvalidConfig(format!(
                    "{}: state {:?} fps must be positive",
                    self.duo_id, state
                )));
            }
            if !spec.frame_durations_ms.is_empty()
                && (spec.frame_durations_ms.len() != spec.frames as usize
                    || spec.frame_durations_ms.contains(&0))
            {
                return Err(CoreError::InvalidConfig(format!(
                    "{}: state {:?} frame_durations_ms length/values invalid",
                    self.duo_id, state
                )));
            }
        }
        Ok(())
    }

    /// Returns the total frame count across all couple states.
    pub fn total_frames(&self) -> u32 {
        self.states.values().map(|s| s.frames).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_manifest_json() -> &'static str {
        r#"{
            "pet_id": "kitten",
            "cell_width": 128,
            "cell_height": 128,
            "columns": 8,
            "rows": 3,
            "states": {
                "IDLE": { "row": 0, "frames": 6, "fps": 6, "frame_durations_ms": [600, 600, 110, 600, 600, 110], "loop_mode": "loop" },
                "SLEEP": { "row": 1, "frames": 4, "fps": 3 },
                "LEAP": { "row": 2, "frames": 8, "fps": 13, "loop_mode": "one_shot" }
            }
        }"#
    }

    #[test]
    fn parses_valid_manifest_and_durations() {
        let manifest = PetAnimationManifest::from_json_str(sample_manifest_json())
            .expect("sample manifest should be valid");
        assert_eq!(manifest.total_frames(), 18);
        let idle = &manifest.states[&PetState::Idle];
        assert_eq!(idle.duration_ms(2), 110);
        let sleep = &manifest.states[&PetState::Sleep];
        assert_eq!(sleep.loop_mode, LoopMode::Loop);
        assert_eq!(sleep.duration_ms(0), 333);
    }

    #[test]
    fn rejects_non_128px_cells() {
        let bad = sample_manifest_json().replace("\"cell_width\": 128", "\"cell_width\": 64");
        assert!(PetAnimationManifest::from_json_str(&bad).is_err());
    }

    #[test]
    fn rejects_missing_required_leap_state() {
        let mut manifest = PetAnimationManifest::from_json_str(sample_manifest_json()).unwrap();
        manifest.states.remove(&PetState::Leap);
        assert!(manifest.validate().is_err());
    }

    fn sample_duo_manifest_json() -> &'static str {
        r#"{
            "duo_id": "tepig_oshawott",
            "cell_width": 256,
            "cell_height": 128,
            "columns": 8,
            "rows": 6,
            "states": {
                "COUPLE_HUG": { "row": 0, "frames": 8, "fps": 8, "loop_mode": "one_shot" },
                "COUPLE_NUZZLE": { "row": 1, "frames": 8, "fps": 8, "loop_mode": "one_shot" },
                "COUPLE_CUDDLE_SLEEP": { "row": 2, "frames": 6, "fps": 3, "loop_mode": "loop" },
                "COUPLE_POUT_COMFORT": { "row": 3, "frames": 8, "fps": 7, "loop_mode": "one_shot" },
                "COUPLE_SHARE_SNACK": { "row": 4, "frames": 8, "fps": 8, "loop_mode": "one_shot" },
                "COUPLE_LEAN_TOGETHER": { "row": 5, "frames": 6, "fps": 4, "loop_mode": "loop" }
            }
        }"#
    }

    #[test]
    fn validates_duo_manifest_dimensions_and_required_states() {
        let duo = DuoAnimationManifest::from_json_str(sample_duo_manifest_json())
            .expect("sample duo manifest should parse");
        assert_eq!(duo.total_frames(), 44);

        let wrong_size =
            sample_duo_manifest_json().replace("\"cell_width\": 256", "\"cell_width\": 128");
        assert!(DuoAnimationManifest::from_json_str(&wrong_size).is_err());

        let mut missing = duo.clone();
        missing.states.remove(&CoupleState::CoupleHug);
        assert!(missing.validate().is_err());
    }
}
