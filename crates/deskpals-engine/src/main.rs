//! DeskPals Windows desktop overlay, state machine, system tray, and audio engine.

mod audio;
mod blitter;
mod fsm;
mod particles;
mod taskbar;
mod tray;
mod window;

use audio::AudioEngine;
use blitter::{procedural_fallback_frame, RgbaFrame};
use deskpals_core::{PetAnimationManifest, PetId, PetRegistry};
use fsm::{Facing, PetActor, PetTickEvent};
use particles::{procedural_food_frame, ParticleSystem};
use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;
use taskbar::query_primary_work_area;
use tray::{TrayAction, TrayController};
use window::{query_cursor_pos, MouseEvent, OverlayWindow};

const DEFAULT_PET: PetId = PetId::Kitten;
const TICK_MS: u32 = 33;
const CANVAS_W: u32 = 128;
const CANVAS_H: u32 = 128;
const SPRITE_OFFSET_X: i32 = 32;
const SPRITE_OFFSET_Y: i32 = 48;

fn main() {
    if let Err(err) = run() {
        eprintln!("deskpals-engine error: {err}");
        std::process::exit(1);
    }
}

struct PetAssets {
    sheet: Option<RgbaFrame>,
    manifest: Option<PetAnimationManifest>,
    food: RgbaFrame,
    audio_root: Option<PathBuf>,
}

fn run() -> Result<(), String> {
    let pet_id = parse_pet_arg(env::args().skip(1))?;
    let (walk_speed, is_aquatic, hover_height_px, assets) = load_pet_bundle(pet_id);

    let work_area = query_primary_work_area()?;
    let mut actor = PetActor::new(
        pet_id,
        work_area,
        walk_speed,
        is_aquatic,
        hover_height_px,
        assets.manifest.clone(),
    );
    let mut particles = ParticleSystem::new();
    let mut audio = AudioEngine::new();

    let ico_path = resolve_repo_asset(Path::new("assets/icons/tray_icon.ico"));
    let mut tray = TrayController::new(ico_path.as_deref())?;

    let (rx, ry) = actor.render_position();
    let overlay = OverlayWindow::create(
        rx - SPRITE_OFFSET_X,
        ry - SPRITE_OFFSET_Y,
        CANVAS_W as i32,
        CANVAS_H as i32,
    )?;
    overlay.set_click_through(false);

    let initial = compose_canvas(&actor, &particles, &assets)?;
    overlay.render_frame(rx - SPRITE_OFFSET_X, ry - SPRITE_OFFSET_Y, &initial)?;
    overlay.set_visible(true);

    let start = Instant::now();
    let mut last_tick = start;
    let mut drag_anchor: Option<(i32, i32, f32, f32)> = None;
    let mut drag_moved = false;

    overlay.run_event_loop(TICK_MS, || {
        let now = Instant::now();
        let dt_ms = now.duration_since(last_tick).as_millis().clamp(1, 100) as u32;
        let now_ms = now.duration_since(start).as_millis() as u64;
        last_tick = now;

        for action in tray.poll_actions() {
            match action {
                TrayAction::FeedPet => actor.drop_food(),
                TrayAction::ToggleMute => audio.set_muted(tray.is_muted()),
                TrayAction::SetVolume(pct) => audio.set_volume_percent(pct),
                TrayAction::OpenCli => launch_deskpals_cli(),
                TrayAction::ToggleSleep => {
                    let sleep_events = actor.toggle_sleep();
                    dispatch_events(
                        sleep_events,
                        pet_id,
                        &mut particles,
                        &mut audio,
                        assets.audio_root.as_deref(),
                        now_ms,
                    );
                }
                TrayAction::Exit => return false,
            }
        }

        for mouse in overlay.poll_mouse_events() {
            match mouse {
                MouseEvent::LeftDown { screen_x, screen_y } => {
                    drag_anchor = Some((screen_x, screen_y, actor.x, actor.y));
                    drag_moved = false;
                }
                MouseEvent::DragMove { screen_x, screen_y } => {
                    if let Some((sx, sy, ax, ay)) = drag_anchor {
                        let dx = screen_x - sx;
                        let dy = screen_y - sy;
                        if !drag_moved && (dx * dx + dy * dy) >= 25 {
                            drag_moved = true;
                            actor.on_drag_start();
                        }
                        if drag_moved {
                            actor.on_drag_move(ax + dx as f32, ay + dy as f32);
                        }
                    }
                }
                MouseEvent::LeftUp { .. } => {
                    if drag_moved {
                        actor.on_drag_end();
                    } else if drag_anchor.is_some() {
                        let click_events = actor.on_click(now_ms);
                        dispatch_events(
                            click_events,
                            pet_id,
                            &mut particles,
                            &mut audio,
                            assets.audio_root.as_deref(),
                            now_ms,
                        );
                    }
                    drag_anchor = None;
                    drag_moved = false;
                }
            }
        }

        if let Some((cx, cy)) = query_cursor_pos() {
            let hover_events = actor.on_cursor_hover(cx, cy, now_ms);
            dispatch_events(
                hover_events,
                pet_id,
                &mut particles,
                &mut audio,
                assets.audio_root.as_deref(),
                now_ms,
            );
        }

        let tick_events = actor.update(dt_ms, now_ms);
        dispatch_events(
            tick_events,
            pet_id,
            &mut particles,
            &mut audio,
            assets.audio_root.as_deref(),
            now_ms,
        );
        particles.update(dt_ms);

        if let Ok(frame) = compose_canvas(&actor, &particles, &assets) {
            let (px, py) = actor.render_position();
            let _ = overlay.render_frame(px - SPRITE_OFFSET_X, py - SPRITE_OFFSET_Y, &frame);
        }
        true
    });

    Ok(())
}

fn dispatch_events(
    events: Vec<PetTickEvent>,
    pet_id: PetId,
    particles: &mut ParticleSystem,
    audio: &mut AudioEngine,
    audio_root: Option<&Path>,
    now_ms: u64,
) {
    for event in events {
        match event {
            PetTickEvent::EmitParticle(kind, x, y) => particles.spawn(kind, x, y),
            PetTickEvent::PlaySfx(sfx) => {
                let _ = audio.play_sfx(pet_id, sfx, audio_root, now_ms);
            }
        }
    }
}

fn compose_canvas(
    actor: &PetActor,
    particles: &ParticleSystem,
    assets: &PetAssets,
) -> Result<RgbaFrame, String> {
    let mut canvas = RgbaFrame::new_transparent(CANVAS_W, CANVAS_H)?;
    let (pet_x, pet_y) = actor.render_position();
    let origin_x = pet_x - SPRITE_OFFSET_X;
    let origin_y = pet_y - SPRITE_OFFSET_Y;

    if let Some(food) = &actor.food {
        let fx = food.x.round() as i32 - origin_x;
        let fy = food.y.round() as i32 - origin_y;
        canvas.blit_over(&assets.food, fx, fy);
    }

    let (row, col) = actor.current_sheet_cell();
    let mut sprite = assets
        .sheet
        .as_ref()
        .and_then(|sheet| {
            RgbaFrame::from_spritesheet_rgba(&sheet.pixels, sheet.width, sheet.height, col, row)
                .ok()
        })
        .unwrap_or_else(|| procedural_fallback_frame(actor.pet_id));

    if actor.facing == Facing::Left {
        sprite = sprite.flip_horizontal();
    }
    canvas.blit_over(&sprite, SPRITE_OFFSET_X, SPRITE_OFFSET_Y);
    particles.composite_onto(&mut canvas, origin_x, origin_y);
    Ok(canvas)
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

fn load_pet_bundle(pet_id: PetId) -> (f32, bool, u16, PetAssets) {
    let mut walk_speed = 90.0;
    let mut aquatic = pet_id.is_aquatic();
    let mut hover_height_px = if aquatic { 18 } else { 0 };
    let mut sheet = None;
    let mut manifest = None;
    let mut food = None;

    if let Some(reg_path) = resolve_repo_asset(Path::new("config/pets_registry.json")) {
        if let Ok(registry) = PetRegistry::load_from_path(&reg_path) {
            if let Some(meta) = registry.get(pet_id) {
                walk_speed = meta.walk_speed_px_per_sec;
                aquatic = meta.aquatic;
                hover_height_px = meta.hover_height_px;

                if let Some(sheet_path) = resolve_repo_asset(Path::new(&meta.spritesheet)) {
                    if let Ok(img) = image::open(&sheet_path) {
                        let rgba = img.to_rgba8();
                        let (w, h) = rgba.dimensions();
                        sheet = RgbaFrame::new(w, h, rgba.into_raw()).ok();
                    }
                }
                if let Some(anim_path) = resolve_repo_asset(Path::new(&meta.anim_manifest)) {
                    manifest = PetAnimationManifest::load_from_path(&anim_path).ok();
                }
                if let Some(food_path) = resolve_repo_asset(Path::new(&meta.favorite_food_sprite)) {
                    if let Ok(img) = image::open(&food_path) {
                        let rgba = img.to_rgba8();
                        let (w, h) = rgba.dimensions();
                        food = RgbaFrame::new(w, h, rgba.into_raw()).ok();
                    }
                }
            }
        }
    }

    let audio_root = resolve_repo_dir(Path::new("assets/audio"));
    let assets = PetAssets {
        sheet,
        manifest,
        food: food.unwrap_or_else(|| procedural_food_frame(pet_id)),
        audio_root,
    };
    (walk_speed, aquatic, hover_height_px, assets)
}

fn resolve_repo_asset(relative: &Path) -> Option<PathBuf> {
    if relative.is_file() {
        return Some(relative.to_path_buf());
    }
    env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|dir| dir.join(relative)))
        .filter(|p| p.is_file())
}

fn resolve_repo_dir(relative: &Path) -> Option<PathBuf> {
    if relative.is_dir() {
        return Some(relative.to_path_buf());
    }
    env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|dir| dir.join(relative)))
        .filter(|p| p.is_dir())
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
