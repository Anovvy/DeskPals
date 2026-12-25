//! Named Pipe IPC protocol shared between `deskpals.exe` and `deskpals-engine.exe`.

use crate::pet::{CoreError, PetId};
use serde::{Deserialize, Serialize};

/// Windows Named Pipe endpoint hosted by `deskpals-engine.exe`.
pub const PIPE_NAME: &str = r"\\.\pipe\deskpals";

/// Windows single-instance mutex name held by `deskpals-engine.exe`.
pub const SINGLE_INSTANCE_MUTEX: &str = r"Local\DeskPalsEngineMutex";

/// Screen-space bounding box of the foreground terminal window in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl TerminalRect {
    /// Returns the non-negative width of the terminal rectangle in pixels.
    pub const fn width(&self) -> i32 {
        let w = self.right - self.left;
        if w > 0 {
            w
        } else {
            0
        }
    }

    /// Returns the non-negative height of the terminal rectangle in pixels.
    pub const fn height(&self) -> i32 {
        let h = self.bottom - self.top;
        if h > 0 {
            h
        } else {
            0
        }
    }

    /// Returns the bottom-center exit point `(x, y)` used for the Terminal Leap portal.
    pub const fn exit_point(&self) -> (i32, i32) {
        (self.left + self.width() / 2, self.bottom)
    }
}

/// Commands sent from `deskpals-cli` to the background `deskpals-engine` process.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EngineCommand {
    /// Spawn a single pet via Terminal Leap from `terminal_rect`.
    SpawnSingle {
        pet_id: PetId,
        terminal_rect: TerminalRect,
    },
    /// Spawn all 6 Squad pets via staggered Squad Terminal Leap from `terminal_rect`.
    SpawnSquad { terminal_rect: TerminalRect },
    /// Spawn the hidden Duo pair (`tepig` + `oshawott`) via Duo Terminal Leap from `terminal_rect`.
    SpawnDuo { terminal_rect: TerminalRect },
    /// Drop favorite food for active pet(s).
    FeedAll,
    /// Toggle sleep state for active pet(s).
    ToggleSleep,
    /// Mute or unmute engine audio.
    SetMuted { muted: bool },
    /// Set engine audio volume percentage (`0..=100`).
    SetVolume { volume_percent: u8 },
    /// Health check ping.
    Ping,
    /// Gracefully exit the background engine.
    Shutdown,
}

impl EngineCommand {
    /// Serializes this command into a single newline-terminated JSON line.
    pub fn to_json_line(&self) -> Result<String, CoreError> {
        let mut line = serde_json::to_string(self)?;
        line.push('\n');
        Ok(line)
    }

    /// Deserializes a command from a JSON line.
    pub fn from_json_line(line: &str) -> Result<Self, CoreError> {
        Ok(serde_json::from_str(line.trim())?)
    }
}

/// Responses returned by `deskpals-engine` over the Named Pipe.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum EngineResponse {
    /// Command accepted.
    Ok,
    /// Response to `EngineCommand::Ping`.
    Pong,
    /// Command rejected or failed.
    Error { message: String },
}

impl EngineResponse {
    /// Serializes this response into a single newline-terminated JSON line.
    pub fn to_json_line(&self) -> Result<String, CoreError> {
        let mut line = serde_json::to_string(self)?;
        line.push('\n');
        Ok(line)
    }

    /// Deserializes a response from a JSON line.
    pub fn from_json_line(line: &str) -> Result<Self, CoreError> {
        Ok(serde_json::from_str(line.trim())?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_rect_exit_point_computes_bottom_center() {
        let rect = TerminalRect {
            left: 100,
            top: 80,
            right: 900,
            bottom: 680,
        };
        assert_eq!(rect.width(), 800);
        assert_eq!(rect.height(), 600);
        assert_eq!(rect.exit_point(), (500, 680));
    }

    #[test]
    fn ipc_command_and_response_round_trip() {
        let cmd = EngineCommand::SpawnSquad {
            terminal_rect: TerminalRect {
                left: 10,
                top: 20,
                right: 410,
                bottom: 320,
            },
        };
        let line = cmd.to_json_line().expect("serialize command");
        assert!(line.ends_with('\n'));
        assert_eq!(EngineCommand::from_json_line(&line).unwrap(), cmd);

        let resp = EngineResponse::Error {
            message: "busy".to_string(),
        };
        let resp_line = resp.to_json_line().expect("serialize response");
        assert_eq!(EngineResponse::from_json_line(&resp_line).unwrap(), resp);

        let duo_cmd = EngineCommand::SpawnDuo {
            terminal_rect: TerminalRect {
                left: 10,
                top: 20,
                right: 410,
                bottom: 320,
            },
        };
        let duo_line = duo_cmd.to_json_line().expect("serialize duo command");
        assert_eq!(EngineCommand::from_json_line(&duo_line).unwrap(), duo_cmd);
    }
}
