//! Interactive TUI application state, input handling, and launch actions.

use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use deskpals_core::{verify_personal_code, PetId, PetMetadata, PetRegistry, UserProfile};
use std::path::PathBuf;

/// Typed launch outcome returned by the CLI when desktop roaming is triggered.
///
/// Ready for PR #7 Named Pipe IPC wiring (`EngineCommand::SpawnSingle` / `SpawnSquad`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaunchAction {
    /// Release the unlocked active pet onto the desktop via Terminal Leap.
    RoamSingle(PetId),
    /// Release all 6 official pets via staggered Squad Terminal Leap.
    RoamSquad,
}

/// Active screen rendered by the DeskPals TUI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    /// Exact case-sensitive personal pet code entry screen.
    CodeEntry,
    /// Unlocked single-pet showcase with `deskpals roam` & `deskpals squad` prompt.
    SingleShowcase,
    /// 6-pet Squad Showcase displaying all official DeskPals together.
    SquadShowcase,
}

/// Pure TUI state machine decoupled from terminal I/O for deterministic testing.
#[derive(Debug, Clone)]
pub struct App {
    pub registry: PetRegistry,
    pub screen: Screen,
    pub active_pet: Option<PetId>,
    pub code_input: String,
    pub command_input: String,
    pub status_message: Option<String>,
    pub error_message: Option<String>,
    pub launch_action: Option<LaunchAction>,
    pub should_quit: bool,
    profile_path: Option<PathBuf>,
}

impl App {
    /// Initializes TUI state from an optional saved profile and launch mode.
    pub fn new(
        registry: PetRegistry,
        profile: Option<UserProfile>,
        profile_path: Option<PathBuf>,
        start_squad: bool,
    ) -> Self {
        let active_pet = profile.map(|p| p.active_pet);
        let screen = if start_squad {
            Screen::SquadShowcase
        } else if active_pet.is_some() {
            Screen::SingleShowcase
        } else {
            Screen::CodeEntry
        };

        Self {
            registry,
            screen,
            active_pet,
            code_input: String::new(),
            command_input: String::new(),
            status_message: None,
            error_message: None,
            launch_action: None,
            should_quit: false,
            profile_path,
        }
    }

    /// Returns metadata for the currently unlocked active pet, if any.
    pub fn active_pet_metadata(&self) -> Option<&PetMetadata> {
        self.active_pet.and_then(|id| self.registry.get(id))
    }

    /// Processes a terminal key event and updates state accordingly.
    pub fn handle_key(&mut self, key: KeyEvent) {
        if key.kind != KeyEventKind::Press {
            return;
        }

        if key.code == KeyCode::Esc
            || (key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL))
        {
            self.should_quit = true;
            return;
        }

        match self.screen {
            Screen::CodeEntry => self.handle_code_entry_key(key.code),
            Screen::SingleShowcase | Screen::SquadShowcase => self.handle_prompt_key(key.code),
        }
    }

    fn handle_code_entry_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Enter => self.submit_code(),
            KeyCode::Backspace => {
                self.code_input.pop();
            }
            KeyCode::Char(ch) => {
                self.code_input.push(ch);
                self.error_message = None;
            }
            _ => {}
        }
    }

    fn handle_prompt_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Enter => self.submit_command(),
            KeyCode::Backspace => {
                self.command_input.pop();
            }
            KeyCode::Char(ch) => {
                self.command_input.push(ch);
                self.error_message = None;
            }
            _ => {}
        }
    }

    /// Verifies `code_input` using exact case-sensitive matching and saves `UserProfile`.
    pub fn submit_code(&mut self) {
        let Some(pet_id) = verify_personal_code(&self.code_input) else {
            self.status_message = None;
            self.error_message = Some(
                "Invalid personal code (codes are exact case-sensitive). Please try again."
                    .to_string(),
            );
            return;
        };

        self.active_pet = Some(pet_id);
        self.code_input.clear();
        self.error_message = None;
        self.screen = Screen::SingleShowcase;

        let display_name = self
            .registry
            .get(pet_id)
            .map(|pet| pet.display_name.as_str())
            .unwrap_or(pet_id.as_str());

        if let Some(path) = &self.profile_path {
            let profile = UserProfile::new(pet_id);
            match profile.save_to_path(path) {
                Ok(()) => {
                    self.status_message = Some(format!("Unlocked {display_name}! Profile saved."));
                }
                Err(err) => {
                    self.status_message = Some(format!(
                        "Unlocked {display_name} (profile save failed: {err})."
                    ));
                }
            }
        } else {
            self.status_message = Some(format!("Unlocked {display_name}!"));
        }
    }

    /// Executes a command entered in the Single-Pet or Squad Showcase prompt.
    pub fn submit_command(&mut self) {
        let cmd = self.command_input.trim().to_string();
        self.command_input.clear();
        self.error_message = None;

        if cmd.is_empty() {
            return;
        }

        match (self.screen, cmd.as_str()) {
            (Screen::SingleShowcase, "deskpals roam" | "roam") => {
                if let Some(pet_id) = self.active_pet {
                    self.launch_action = Some(LaunchAction::RoamSingle(pet_id));
                    self.should_quit = true;
                } else {
                    self.screen = Screen::CodeEntry;
                }
            }
            (Screen::SingleShowcase, "deskpals squad" | "squad") => {
                self.screen = Screen::SquadShowcase;
                self.status_message = None;
            }
            (Screen::SquadShowcase, "deskpals roam" | "roam") => {
                self.launch_action = Some(LaunchAction::RoamSquad);
                self.should_quit = true;
            }
            (Screen::SquadShowcase, "back" | "single") => {
                if self.active_pet.is_some() {
                    self.screen = Screen::SingleShowcase;
                    self.status_message = None;
                } else {
                    self.screen = Screen::CodeEntry;
                }
            }
            (_, "code" | "unlock") => {
                self.screen = Screen::CodeEntry;
                self.status_message = None;
            }
            (_, "quit" | "exit") => {
                self.should_quit = true;
            }
            (_, _) => {
                self.error_message = Some("Unknown command.".to_string());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use deskpals_core::is_using_demo_codes;
    use std::fs;

    fn test_registry() -> PetRegistry {
        PetRegistry::from_json_str(include_str!("../../../config/pets_registry.json"))
            .expect("repo registry must parse")
    }

    fn type_text(app: &mut App, text: &str) {
        for ch in text.chars() {
            app.handle_key(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE));
        }
    }

    #[test]
    fn code_entry_enforces_exact_case_and_saves_profile() {
        if !is_using_demo_codes() {
            return;
        }

        let dir = std::env::temp_dir().join(format!("deskpals_cli_test_{}", std::process::id()));
        let profile_path = dir.join("profile.json");
        let _ = fs::remove_dir_all(&dir);

        let mut app = App::new(test_registry(), None, Some(profile_path.clone()), false);
        assert_eq!(app.screen, Screen::CodeEntry);

        // Wrong casing must be rejected even though the letters match.
        type_text(&mut app, "DEMO_KITTEN");
        app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert_eq!(app.screen, Screen::CodeEntry);
        assert!(app.error_message.is_some());
        assert_eq!(app.active_pet, None);

        // Clear and enter exact-case personal code.
        app.code_input.clear();
        type_text(&mut app, "demo_kitten");
        app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));

        assert_eq!(app.screen, Screen::SingleShowcase);
        assert_eq!(app.active_pet, Some(PetId::Kitten));
        assert!(app.error_message.is_none());

        let saved = UserProfile::load_from_path(&profile_path)
            .expect("profile read")
            .expect("profile should be saved on valid code");
        assert_eq!(saved.active_pet, PetId::Kitten);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn single_showcase_transitions_to_squad_and_triggers_roam() {
        let profile = UserProfile::new(PetId::Nemo);
        let mut app = App::new(test_registry(), Some(profile), None, false);
        assert_eq!(app.screen, Screen::SingleShowcase);

        // Trigger single-pet roam.
        type_text(&mut app, "deskpals roam");
        app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert_eq!(
            app.launch_action,
            Some(LaunchAction::RoamSingle(PetId::Nemo))
        );
        assert!(app.should_quit);

        // Reset and transition to Squad Showcase, then trigger squad roam.
        app.launch_action = None;
        app.should_quit = false;
        type_text(&mut app, "deskpals squad");
        app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert_eq!(app.screen, Screen::SquadShowcase);

        type_text(&mut app, "deskpals roam");
        app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert_eq!(app.launch_action, Some(LaunchAction::RoamSquad));
        assert!(app.should_quit);
    }

    #[test]
    fn unknown_command_error_does_not_leak_command_hints() {
        let profile = UserProfile::new(PetId::Kitten);
        let mut app = App::new(test_registry(), Some(profile), None, false);

        type_text(&mut app, "foobar");
        app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert_eq!(app.error_message.as_deref(), Some("Unknown command."));
    }
}
