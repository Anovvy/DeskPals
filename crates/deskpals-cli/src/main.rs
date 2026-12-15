//! DeskPals interactive CLI and launcher binary (`deskpals.exe`).

mod app;
mod cli;
mod preview;
mod ui;

use app::{App, LaunchAction};
use clap::Parser;
use cli::{Cli, Command};
use crossterm::event::{self, Event};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use deskpals_core::{PetRegistry, UserProfile};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;
use std::io::{self, Stdout};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

const EMBEDDED_REGISTRY_JSON: &str = include_str!("../../../config/pets_registry.json");

fn load_registry() -> Result<PetRegistry, String> {
    let local_path = Path::new("config/pets_registry.json");
    if local_path.is_file() {
        PetRegistry::load_from_path(local_path).map_err(|e| e.to_string())
    } else {
        PetRegistry::from_json_str(EMBEDDED_REGISTRY_JSON).map_err(|e| e.to_string())
    }
}

fn load_profile() -> (Option<UserProfile>, Option<PathBuf>) {
    let Ok(path) = UserProfile::default_profile_path() else {
        return (None, None);
    };
    let profile = UserProfile::load_from_path(&path).ok().flatten();
    (profile, Some(path))
}

struct TerminalGuard;

impl TerminalGuard {
    fn enter() -> io::Result<(Self, Terminal<CrosstermBackend<Stdout>>)> {
        enable_raw_mode()?;
        let mut stdout = io::stdout();
        execute!(stdout, EnterAlternateScreen)?;
        let terminal = Terminal::new(CrosstermBackend::new(stdout))?;
        Ok((Self, terminal))
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let mut stdout = io::stdout();
        let _ = execute!(stdout, LeaveAlternateScreen);
    }
}

fn run_tui(app: &mut App) -> io::Result<Option<LaunchAction>> {
    let (_guard, mut terminal) = TerminalGuard::enter()?;

    while !app.should_quit {
        terminal.draw(|frame| ui::render(frame, app))?;

        if event::poll(Duration::from_millis(100))? {
            if let Event::Key(key) = event::read()? {
                app.handle_key(key);
            }
        }
    }

    Ok(app.launch_action)
}

fn launch_tui_mode(
    registry: PetRegistry,
    profile: Option<UserProfile>,
    profile_path: Option<PathBuf>,
    start_squad: bool,
) -> ExitCode {
    let mut app = App::new(registry.clone(), profile, profile_path, start_squad);
    match run_tui(&mut app) {
        Ok(Some(action)) => {
            print_launch_action(action, &registry);
            ExitCode::SUCCESS
        }
        Ok(None) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("TUI error: {err}");
            ExitCode::FAILURE
        }
    }
}

fn print_launch_action(action: LaunchAction, registry: &PetRegistry) {
    match action {
        LaunchAction::RoamSingle(pet_id) => {
            let name = registry
                .get(pet_id)
                .map(|p| p.display_name.as_str())
                .unwrap_or(pet_id.as_str());
            println!("Launching Terminal Leap for {name} ({pet_id})...");
        }
        LaunchAction::RoamSquad => {
            println!("Launching Squad Terminal Leap for all 6 DeskPals...");
        }
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let registry = match load_registry() {
        Ok(reg) => reg,
        Err(err) => {
            eprintln!("Failed to load DeskPals pet registry: {err}");
            return ExitCode::FAILURE;
        }
    };
    let (profile, profile_path) = load_profile();

    match cli.command {
        Some(Command::Roam) => match profile {
            Some(p) => {
                print_launch_action(LaunchAction::RoamSingle(p.active_pet), &registry);
                ExitCode::SUCCESS
            }
            None => {
                eprintln!("No active pet profile found. Run `deskpals` to enter your code first.");
                ExitCode::FAILURE
            }
        },
        Some(Command::Squad { roam: true }) => {
            if profile.as_ref().is_some_and(|p| p.squad_unlocked) {
                print_launch_action(LaunchAction::RoamSquad, &registry);
                ExitCode::SUCCESS
            } else {
                eprintln!("No active pet profile found. Run `deskpals` to unlock Squad mode.");
                ExitCode::FAILURE
            }
        }
        Some(Command::Squad { roam: false }) => {
            launch_tui_mode(registry, profile, profile_path, true)
        }
        None => launch_tui_mode(registry, profile, profile_path, false),
    }
}
