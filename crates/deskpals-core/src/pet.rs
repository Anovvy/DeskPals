//! Core pet identifiers, animation state identifiers, and shared errors.

use serde::{Deserialize, Serialize};
use std::fmt;
use thiserror::Error;

/// Official DeskPals pet identifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PetId {
    /// Great Dane with glowing red eyes.
    BlackDog,
    /// Sleek black shorthair with vivid ice-blue eyes.
    BlackCat,
    /// Large red-eared slider with a light-blue ribbon bow.
    BrazilTurtle,
    /// Expressive clownfish with a lucky fin and aquatic hover.
    Nemo,
    /// Chonky ginger and white domestic shorthair.
    FatCat,
    /// Energetic tuxedo-cow kitten with a black mustache mark.
    Kitten,
}

impl PetId {
    /// Ordered list of all 6 official DeskPals pets.
    pub const ALL: [Self; 6] = [
        Self::BlackDog,
        Self::BlackCat,
        Self::BrazilTurtle,
        Self::Nemo,
        Self::FatCat,
        Self::Kitten,
    ];

    /// Returns the canonical `snake_case` pet identifier string.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::BlackDog => "black_dog",
            Self::BlackCat => "black_cat",
            Self::BrazilTurtle => "brazil_turtle",
            Self::Nemo => "nemo",
            Self::FatCat => "fat_cat",
            Self::Kitten => "kitten",
        }
    }

    /// Parses a canonical `snake_case` pet identifier string.
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "black_dog" => Some(Self::BlackDog),
            "black_cat" => Some(Self::BlackCat),
            "brazil_turtle" => Some(Self::BrazilTurtle),
            "nemo" => Some(Self::Nemo),
            "fat_cat" => Some(Self::FatCat),
            "kitten" => Some(Self::Kitten),
            _ => None,
        }
    }

    /// Returns `true` if the pet floats above the taskbar in the aquatic layer.
    pub const fn is_aquatic(self) -> bool {
        matches!(self, Self::Nemo)
    }
}

impl fmt::Display for PetId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// All animation states across the 6 official DeskPals spritesheets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PetState {
    Idle,
    Walk,
    Run,
    Sit,
    Sleep,
    BellyRub,
    Feed,
    Leap,
    Drag,
    GoofyLaugh,
    Pounce,
    Groom,
    Purr,
    Tsundere,
    AlertSense,
    ReliableSide,
    WarmChat,
    Bask,
    ShellHide,
    ShellSlide,
    WiseComfort,
    QuietSigh,
    Swim,
    Dart,
    Bubble,
    Happy,
    Overthink,
    KepoPeek,
    Loaf,
    Roll,
    LoveStruck,
    ChildishPout,
    BroChill,
    Zoomies,
    PlayBat,
    PrankPoke,
    BroVibe,
    ComfortTalk,
}

/// Errors returned by `deskpals-core` configuration, persistence, and IPC helpers.
#[derive(Debug, Error)]
pub enum CoreError {
    /// Underlying filesystem or IPC I/O error.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    /// JSON serialization or deserialization failure.
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    /// Invalid registry or animation manifest invariants.
    #[error("Invalid configuration: {0}")]
    InvalidConfig(String),
    /// Missing required Windows environment variable.
    #[error("Missing environment variable: {0}")]
    MissingEnv(&'static str),
}
