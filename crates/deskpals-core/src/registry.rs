//! Public pet metadata registry (`config/pets_registry.json`).

use crate::pet::{CoreError, PetId};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

/// Public behavioral and asset path metadata for a single DeskPals pet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PetMetadata {
    pub pet_id: PetId,
    pub display_name: String,
    pub species: String,
    pub aquatic: bool,
    pub hover_height_px: u16,
    pub walk_speed_px_per_sec: f32,
    pub favorite_food_name: String,
    pub favorite_food_sprite: String,
    pub spritesheet: String,
    pub anim_manifest: String,
    pub audio_dir: String,
    pub expected_rows: u32,
    pub expected_frames: u32,
}

/// Public registry of all 6 official DeskPals pets (contains zero friend codes).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PetRegistry {
    pub schema_version: u32,
    pub pets: Vec<PetMetadata>,
}

impl PetRegistry {
    /// Parses and validates a pet registry from a JSON string.
    pub fn from_json_str(json: &str) -> Result<Self, CoreError> {
        let registry: Self = serde_json::from_str(json)?;
        registry.validate()?;
        Ok(registry)
    }

    /// Loads, parses, and validates a pet registry file from disk.
    pub fn load_from_path(path: &Path) -> Result<Self, CoreError> {
        let content = fs::read_to_string(path)?;
        Self::from_json_str(&content)
    }

    /// Validates that all 6 official pets exist exactly once with valid parameters.
    pub fn validate(&self) -> Result<(), CoreError> {
        if self.schema_version != 1 {
            return Err(CoreError::InvalidConfig(format!(
                "Unsupported registry schema_version {}",
                self.schema_version
            )));
        }

        let mut seen = BTreeSet::new();
        for pet in &self.pets {
            if !seen.insert(pet.pet_id) {
                return Err(CoreError::InvalidConfig(format!(
                    "Duplicate registry entry for {}",
                    pet.pet_id
                )));
            }
            if pet.aquatic != pet.pet_id.is_aquatic() {
                return Err(CoreError::InvalidConfig(format!(
                    "Aquatic flag mismatch for {}",
                    pet.pet_id
                )));
            }
            if pet.walk_speed_px_per_sec <= 0.0
                || pet.expected_rows == 0
                || pet.expected_frames == 0
            {
                return Err(CoreError::InvalidConfig(format!(
                    "Invalid speed or frame counts for {}",
                    pet.pet_id
                )));
            }
            for field in [
                &pet.display_name,
                &pet.species,
                &pet.favorite_food_name,
                &pet.favorite_food_sprite,
                &pet.spritesheet,
                &pet.anim_manifest,
                &pet.audio_dir,
            ] {
                if field.trim().is_empty() {
                    return Err(CoreError::InvalidConfig(format!(
                        "Empty metadata field in registry entry for {}",
                        pet.pet_id
                    )));
                }
            }
        }

        for required in PetId::ALL {
            if !seen.contains(&required) {
                return Err(CoreError::InvalidConfig(format!(
                    "Missing registry entry for {required}"
                )));
            }
        }
        Ok(())
    }

    /// Finds the metadata record for `pet_id`.
    pub fn get(&self, pet_id: PetId) -> Option<&PetMetadata> {
        self.pets.iter().find(|pet| pet.pet_id == pet_id)
    }

    /// Returns the total expected spritesheet frames across all pets.
    pub fn total_expected_frames(&self) -> u32 {
        self.pets.iter().map(|pet| pet.expected_frames).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPO_REGISTRY_JSON: &str = include_str!("../../../config/pets_registry.json");

    #[test]
    fn repo_registry_is_valid_with_392_total_frames() {
        let registry =
            PetRegistry::from_json_str(REPO_REGISTRY_JSON).expect("repo registry must be valid");
        assert_eq!(registry.pets.len(), 6);
        assert_eq!(registry.total_expected_frames(), 392);
        assert!(registry.get(PetId::Nemo).unwrap().aquatic);
        assert!(!registry.get(PetId::Kitten).unwrap().aquatic);
    }

    #[test]
    fn rejects_missing_pet_entry() {
        let mut registry = PetRegistry::from_json_str(REPO_REGISTRY_JSON).unwrap();
        registry.pets.pop();
        assert!(registry.validate().is_err());
    }
}
