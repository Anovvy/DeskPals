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

impl PetMetadata {
    /// Returns canonical public metadata for hidden Duo pets when not yet listed in `pets_registry.json`.
    pub fn default_hidden_duo(pet_id: PetId) -> Option<Self> {
        match pet_id {
            PetId::Tepig => Some(Self {
                pet_id: PetId::Tepig,
                display_name: "Tepig".to_string(),
                species: "Fire Pig".to_string(),
                aquatic: false,
                hover_height_px: 0,
                walk_speed_px_per_sec: 102.0,
                favorite_food_name: "Roasted Berry".to_string(),
                favorite_food_sprite: "assets/pets/tepig/food_roasted_berry.png".to_string(),
                spritesheet: "assets/pets/tepig/spritesheet_tepig.png".to_string(),
                anim_manifest: "assets/pets/tepig/anim.json".to_string(),
                audio_dir: "assets/audio/tepig".to_string(),
                expected_rows: 10,
                expected_frames: 58,
            }),
            PetId::Oshawott => Some(Self {
                pet_id: PetId::Oshawott,
                display_name: "Oshawott".to_string(),
                species: "Sea Otter".to_string(),
                aquatic: false,
                hover_height_px: 0,
                walk_speed_px_per_sec: 96.0,
                favorite_food_name: "Poke Puff".to_string(),
                favorite_food_sprite: "assets/pets/oshawott/food_poke_puff.png".to_string(),
                spritesheet: "assets/pets/oshawott/spritesheet_oshawott.png".to_string(),
                anim_manifest: "assets/pets/oshawott/anim.json".to_string(),
                audio_dir: "assets/audio/oshawott".to_string(),
                expected_rows: 10,
                expected_frames: 58,
            }),
            _ => None,
        }
    }
}

/// Public registry of official Squad pets (and optional hidden Duo entries; zero secret codes).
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

        for required in PetId::SQUAD {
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

    /// Finds `pet_id` in the registry, falling back to canonical metadata for hidden Duo pets.
    pub fn get_or_hidden_default(&self, pet_id: PetId) -> Option<PetMetadata> {
        self.get(pet_id)
            .cloned()
            .or_else(|| PetMetadata::default_hidden_duo(pet_id))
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
    fn repo_registry_is_valid_with_508_total_frames() {
        let registry =
            PetRegistry::from_json_str(REPO_REGISTRY_JSON).expect("repo registry must be valid");
        assert_eq!(registry.pets.len(), 8);
        assert_eq!(registry.total_expected_frames(), 508);
        assert!(registry.get(PetId::Nemo).unwrap().aquatic);
        assert!(!registry.get(PetId::Kitten).unwrap().aquatic);
        assert!(!registry.get(PetId::Tepig).unwrap().aquatic);
        assert!(!registry.get(PetId::Oshawott).unwrap().aquatic);
    }

    #[test]
    fn rejects_missing_pet_entry() {
        let mut registry = PetRegistry::from_json_str(REPO_REGISTRY_JSON).unwrap();
        registry.pets.retain(|pet| pet.pet_id != PetId::Kitten);
        assert!(registry.validate().is_err());
    }
}
