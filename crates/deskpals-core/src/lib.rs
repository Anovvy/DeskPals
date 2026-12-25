//! Shared domain models, registry, compile-time code verification, profiles, and IPC for DeskPals.

pub mod anim;
pub mod auth;
pub mod ipc;
pub mod pet;
pub mod profile;
pub mod registry;

pub use anim::{
    AnimationSpec, DuoAnimationManifest, LoopMode, PetAnimationManifest, COUPLE_CELL_HEIGHT_PX,
    COUPLE_CELL_WIDTH_PX, SPRITE_CELL_PX,
};
pub use auth::{derive_code_hash, is_using_demo_codes, verify_personal_code};
pub use ipc::{EngineCommand, EngineResponse, TerminalRect, PIPE_NAME, SINGLE_INSTANCE_MUTEX};
pub use pet::{CoreError, CoupleState, PetId, PetState};
pub use profile::UserProfile;
pub use registry::{PetMetadata, PetRegistry};

/// Returns the current workspace package version.
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_is_non_empty() {
        assert!(!version().is_empty());
    }
}
