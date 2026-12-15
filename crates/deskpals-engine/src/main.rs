//! DeskPals Windows desktop overlay, state machine, system tray, and audio engine.

mod blitter;
mod taskbar;
mod tray;
mod window;

use blitter::{procedural_fallback_frame, RgbaFrame};
use deskpals_core::{PetId, PetRegistry};
use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;
use taskbar::{centered_resting_position, query_primary_work_area};
use tray::{TrayAction, TrayController};
use window::OverlayWindow;

const DEFAULT_PET: PetId = PetId::Kitten;
const SPRITE_SCALE_FACTOR: u32 = 1;
const IDLE_TICK_MS: u32 = 250;

fn main() {
    if let Err(err) = run() {
        eprintln!("deskpals-engine error: {err}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let pet_id = parse_pet_arg(env::args().skip(1))?;
    let (is_aquatic, hover_height_px, spritesheet_rel) = load_pet_render_meta(pet_id);

    let base_frame = load_initial_frame(pet_id, spritesheet_rel.as_deref());
    let frame = base_frame.scale_nearest(SPRITE_SCALE_FACTOR)?;
    let width = i32::try_from(frame.width).map_err(|_| "sprite width overflow")?;
    let height = i32::try_from(frame.height).map_err(|_| "sprite height overflow")?;

    let work_area = query_primary_work_area()?;
    let (x, y) = centered_resting_position(work_area, width, height, is_aquatic, hover_height_px);

    let ico_path = resolve_repo_asset(Path::new("assets/icons/tray_icon.ico"));
    let mut tray = TrayController::new(ico_path.as_deref())?;

    let overlay = OverlayWindow::create(x, y, width, height)?;
    overlay.set_click_through(true);
    overlay.render_frame(x, y, &frame)?;
    overlay.set_visible(true);

    overlay.run_event_loop(IDLE_TICK_MS, || {
        for action in tray.poll_actions() {
            match action {
                TrayAction::FeedPet => {
                    println!("TrayAction::FeedPet triggered for {pet_id}");
                }
                TrayAction::ToggleMute => {
                    println!("TrayAction::ToggleMute -> muted={}", tray.is_muted());
                }
                TrayAction::SetVolume(_pct) => {
                    println!("TrayAction::SetVolume -> {}%", tray.volume_percent());
                }
                TrayAction::OpenCli => {
                    launch_deskpals_cli();
                }
                TrayAction::ToggleSleep => {
                    overlay.set_visible(!tray.is_sleeping());
                }
                TrayAction::Exit => {
                    return false;
                }
            }
        }
        true
    });

    Ok(())
}

fn parse_pet_arg<I>(mut args: I) -> Result<PetId, String>
where
    I: Iterator<Item = String>,
{
    while let Some(arg) = args.next() {
        if arg == "--pet" {
            let value = args
                .next()
                .ok_or_else(|| "missing pet id after --pet".to_string())?;
            return PetId::from_id(&value).ok_or_else(|| format!("unknown pet id '{value}'"));
        }
    }
    Ok(DEFAULT_PET)
}

fn load_pet_render_meta(pet_id: PetId) -> (bool, u16, Option<PathBuf>) {
    if let Some(reg_path) = resolve_repo_asset(Path::new("config/pets_registry.json")) {
        if let Ok(registry) = PetRegistry::load_from_path(&reg_path) {
            if let Some(meta) = registry.get(pet_id) {
                return (
                    meta.aquatic,
                    meta.hover_height_px,
                    Some(PathBuf::from(&meta.spritesheet)),
                );
            }
        }
    }
    (
        pet_id.is_aquatic(),
        if pet_id.is_aquatic() { 18 } else { 0 },
        None,
    )
}

fn load_initial_frame(pet_id: PetId, spritesheet_rel: Option<&Path>) -> RgbaFrame {
    if let Some(rel) = spritesheet_rel {
        if let Some(full_path) = resolve_repo_asset(rel) {
            if let Ok(frame) = RgbaFrame::load_png_cell(&full_path, 0, 0) {
                return frame;
            }
        }
    }
    procedural_fallback_frame(pet_id)
}

fn resolve_repo_asset(relative: &Path) -> Option<PathBuf> {
    if relative.is_file() {
        return Some(relative.to_path_buf());
    }
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            let candidate = dir.join(relative);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn launch_deskpals_cli() {
    let sibling = env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|dir| dir.join("deskpals.exe")))
        .filter(|p| p.is_file());

    let program = sibling
        .as_deref()
        .unwrap_or_else(|| Path::new("deskpals.exe"));
    if let Err(err) = Command::new(program).spawn() {
        eprintln!("failed to launch {}: {err}", program.display());
    }
}
