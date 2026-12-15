//! Local user profile persistence (`%LOCALAPPDATA%\DeskPals\profile.json`).

use crate::pet::{CoreError, PetId};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// Locally persisted DeskPals user preferences and active pet selection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserProfile {
    pub active_pet: PetId,
    pub muted: bool,
    pub volume_percent: u8,
    pub squad_unlocked: bool,
}

impl UserProfile {
    /// Creates a new profile with default audio settings (`volume = 100`, unmuted).
    pub const fn new(active_pet: PetId) -> Self {
        Self {
            active_pet,
            muted: false,
            volume_percent: 100,
            squad_unlocked: true,
        }
    }

    /// Sets the playback volume percentage clamped to `0..=100`.
    pub fn set_volume(&mut self, volume: u8) {
        self.volume_percent = volume.min(100);
    }

    /// Returns `%LOCALAPPDATA%\DeskPals\profile.json`.
    pub fn default_profile_path() -> Result<PathBuf, CoreError> {
        let local_app_data =
            std::env::var_os("LOCALAPPDATA").ok_or(CoreError::MissingEnv("LOCALAPPDATA"))?;
        Ok(PathBuf::from(local_app_data)
            .join("DeskPals")
            .join("profile.json"))
    }

    /// Loads a profile from `path`, returning `Ok(None)` when no profile exists yet.
    pub fn load_from_path(path: &Path) -> Result<Option<Self>, CoreError> {
        match fs::read_to_string(path) {
            Ok(content) => {
                let mut profile: Self = serde_json::from_str(&content)?;
                profile.volume_percent = profile.volume_percent.min(100);
                Ok(Some(profile))
            }
            Err(err) if err.kind() == ErrorKind::NotFound => Ok(None),
            Err(err) => Err(CoreError::Io(err)),
        }
    }

    /// Saves this profile as pretty JSON to `path`, creating parent directories if needed.
    pub fn save_to_path(&self, path: &Path) -> Result<(), CoreError> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        let json = serde_json::to_string_pretty(self)?;
        fs::write(path, json)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_profile_returns_none() {
        let missing = std::env::temp_dir().join("deskpals_missing_profile_test.json");
        let _ = fs::remove_file(&missing);
        let loaded = UserProfile::load_from_path(&missing).expect("missing file should not error");
        assert!(loaded.is_none());
    }

    #[test]
    fn save_and_load_round_trip_with_clamped_volume() {
        let dir =
            std::env::temp_dir().join(format!("deskpals_profile_test_{}", std::process::id()));
        let file = dir.join("profile.json");

        let mut profile = UserProfile::new(PetId::BlackCat);
        profile.set_volume(150);
        assert_eq!(profile.volume_percent, 100);
        profile.muted = true;

        profile.save_to_path(&file).expect("save should succeed");
        let loaded = UserProfile::load_from_path(&file)
            .expect("load should succeed")
            .expect("saved profile should exist");
        assert_eq!(loaded, profile);

        let _ = fs::remove_dir_all(&dir);
    }
}
