//! DeskPals Windows desktop overlay, Squad choreography, IPC server, tray, and audio engine.

mod audio;
mod blitter;
mod duo;
mod fsm;
mod ipc_server;
mod leap;
mod particles;
mod squad;
mod taskbar;
mod tray;
mod window;

use audio::{AudioEngine, SfxEvent};
use blitter::{procedural_couple_fallback_frame, procedural_fallback_frame, RgbaFrame};
use deskpals_core::ipc::{EngineCommand, TerminalRect};
use deskpals_core::{
    CoupleState, DuoAnimationManifest, PetAnimationManifest, PetId, PetRegistry, PetState,
    COUPLE_CELL_HEIGHT_PX, COUPLE_CELL_WIDTH_PX,
};
use duo::{DuoDirector, DuoTickEvent};
use fsm::{Facing, PetActor, PetTickEvent};
use ipc_server::{IpcServer, SingleInstanceGuard};
use leap::{
    build_duo_leaps, build_single_leap, build_squad_leaps, LeapTrajectory, DUO_LEAP_ORDER,
    SQUAD_LEAP_ORDER,
};
use particles::{procedural_food_frame, ParticleKind, ParticleSystem};
use squad::SquadDirector;
use std::collections::HashMap;
use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;
use taskbar::{query_primary_work_area, query_work_area_for_rect, WorkArea};
use tray::{TrayAction, TrayController};
use window::{query_cursor_pos, MouseEvent, OverlayWindow};

const DEFAULT_PET: PetId = PetId::Kitten;
const TICK_MS: u32 = 33;
const SPRITE_SIZE: i32 = 128;
const FOOD_SIZE: i32 = 32;
const CANVAS_PADDING: i32 = 24;

fn main() {
    if let Err(err) = run() {
        eprintln!("deskpals-engine error: {err}");
        std::process::exit(1);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RuntimeMode {
    Single,
    Squad,
    Duo,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct EngineArgs {
    pet_id: PetId,
    squad: bool,
    duo: bool,
    ipc_mode: bool,
}

struct PetBundle {
    walk_speed: f32,
    aquatic: bool,
    hover_height_px: u16,
    sheet: Option<RgbaFrame>,
    manifest: Option<PetAnimationManifest>,
    food: RgbaFrame,
}

struct AssetCache {
    registry: Option<PetRegistry>,
    audio_root: Option<PathBuf>,
    bundles: HashMap<PetId, PetBundle>,
    duo_sheet: Option<RgbaFrame>,
    duo_manifest: Option<DuoAnimationManifest>,
}

impl AssetCache {
    fn load() -> Self {
        let registry = resolve_repo_asset(Path::new("config/pets_registry.json"))
            .and_then(|p| PetRegistry::load_from_path(&p).ok());
        let audio_root = resolve_repo_dir(Path::new("assets/audio"));
        let duo_sheet = resolve_repo_asset(Path::new("assets/duo/spritesheet_tepig_oshawott.png"))
            .and_then(|p| image::open(p).ok())
            .and_then(|img| {
                let rgba = img.to_rgba8();
                let (w, h) = rgba.dimensions();
                RgbaFrame::new(w, h, rgba.into_raw()).ok()
            });
        let duo_manifest = resolve_repo_asset(Path::new("assets/duo/anim.json"))
            .and_then(|p| DuoAnimationManifest::load_from_path(&p).ok());
        Self {
            registry,
            audio_root,
            bundles: HashMap::new(),
            duo_sheet,
            duo_manifest,
        }
    }

    fn couple_sprite_for(&self, state: CoupleState, frame_idx: usize) -> RgbaFrame {
        if let (Some(sheet), Some(manifest)) = (&self.duo_sheet, &self.duo_manifest) {
            if let Some(spec) = manifest.states.get(&state) {
                let col = (frame_idx as u32) % spec.frames.max(1);
                if let Ok(cell) = RgbaFrame::from_spritesheet_cell(
                    &sheet.pixels,
                    sheet.width,
                    sheet.height,
                    COUPLE_CELL_WIDTH_PX,
                    COUPLE_CELL_HEIGHT_PX,
                    col,
                    spec.row,
                ) {
                    return cell;
                }
            }
        }
        procedural_couple_fallback_frame(state)
    }

    fn bundle(&mut self, pet_id: PetId) -> &PetBundle {
        if !self.bundles.contains_key(&pet_id) {
            let loaded = load_pet_bundle_with_registry(pet_id, self.registry.as_ref());
            self.bundles.insert(pet_id, loaded);
        }
        self.bundles
            .get(&pet_id)
            .expect("bundle was just inserted into cache")
    }

    fn sprite_for_actor(&self, actor: &PetActor) -> RgbaFrame {
        let (row, col) = actor.current_sheet_cell();
        let mut sprite = self
            .bundles
            .get(&actor.pet_id)
            .and_then(|b| b.sheet.as_ref())
            .and_then(|sheet| {
                RgbaFrame::from_spritesheet_rgba(&sheet.pixels, sheet.width, sheet.height, col, row)
                    .ok()
            })
            .unwrap_or_else(|| procedural_fallback_frame(actor.pet_id));

        if actor.facing == Facing::Left {
            sprite = sprite.flip_horizontal();
        }
        sprite
    }
}

struct DragSession {
    pet_id: PetId,
    start_cursor_x: i32,
    start_cursor_y: i32,
    start_actor_x: f32,
    start_actor_y: f32,
    moved: bool,
}

struct EngineRuntime {
    work_area: WorkArea,
    actors: Vec<PetActor>,
    leaps: Vec<LeapTrajectory>,
    squad: SquadDirector,
    duo: DuoDirector,
    mode: RuntimeMode,
    particles: ParticleSystem,
    audio: AudioEngine,
    cache: AssetCache,
    drag: Option<DragSession>,
}

impl EngineRuntime {
    fn new(work_area: WorkArea) -> Self {
        Self {
            work_area,
            actors: Vec::new(),
            leaps: Vec::new(),
            squad: SquadDirector::new(2026),
            duo: DuoDirector::new(2026),
            mode: RuntimeMode::Single,
            particles: ParticleSystem::new(),
            audio: AudioEngine::new(),
            cache: AssetCache::load(),
            drag: None,
        }
    }

    fn make_actor(&mut self, pet_id: PetId) -> PetActor {
        let bundle = self.cache.bundle(pet_id);
        PetActor::new(
            pet_id,
            self.work_area,
            bundle.walk_speed,
            bundle.aquatic,
            bundle.hover_height_px,
            bundle.manifest.clone(),
        )
    }

    fn spawn_immediate_single(&mut self, pet_id: PetId) {
        self.squad.abort_all();
        self.duo.abort_for_user_action(&mut self.actors);
        self.leaps.clear();
        self.drag = None;
        self.mode = RuntimeMode::Single;
        let actor = self.make_actor(pet_id);
        self.actors = vec![actor];
    }

    fn spawn_immediate_squad(&mut self) {
        self.squad = SquadDirector::new(2026);
        self.duo.abort_for_user_action(&mut self.actors);
        self.leaps.clear();
        self.drag = None;
        self.mode = RuntimeMode::Squad;
        self.actors = SQUAD_LEAP_ORDER
            .iter()
            .enumerate()
            .map(|(idx, &pid)| {
                let mut actor = self.make_actor(pid);
                let slot_x = self.work_area.left as f32 + 160.0 + (idx as f32) * 140.0;
                actor.set_position(slot_x, actor.resting_y);
                actor
            })
            .collect();
    }

    fn spawn_immediate_duo(&mut self) {
        self.squad.abort_all();
        self.duo = DuoDirector::new(2026);
        self.leaps.clear();
        self.drag = None;
        self.mode = RuntimeMode::Duo;
        let center_x =
            self.work_area.left as f32 + (self.work_area.width() - SPRITE_SIZE) as f32 * 0.5;
        let mut tepig = self.make_actor(PetId::Tepig);
        let mut oshawott = self.make_actor(PetId::Oshawott);
        tepig.set_position(center_x - 72.0, tepig.resting_y);
        oshawott.set_position(center_x + 72.0, oshawott.resting_y);
        oshawott.set_scripted_state(PetState::Idle, Facing::Left);
        self.actors = vec![tepig, oshawott];
    }

    fn spawn_leap_single(&mut self, pet_id: PetId, terminal: TerminalRect) {
        self.spawn_leap_single_on(pet_id, terminal, query_work_area_for_rect(terminal));
    }

    fn spawn_leap_single_on(&mut self, pet_id: PetId, terminal: TerminalRect, work_area: WorkArea) {
        self.work_area = work_area;
        self.squad.abort_all();
        self.duo.abort_for_user_action(&mut self.actors);
        self.drag = None;
        self.mode = RuntimeMode::Single;
        let hover_px = self.cache.bundle(pet_id).hover_height_px;
        let leap = build_single_leap(pet_id, self.work_area, terminal, SPRITE_SIZE, hover_px);
        let mut actor = self.make_actor(pet_id);
        actor.set_position(leap.start_x, leap.start_y);
        actor.set_scripted_state(PetState::Leap, Facing::Right);
        self.actors = vec![actor];
        self.particles.spawn(
            ParticleKind::Portal,
            leap.start_x + 64.0,
            leap.start_y + 64.0,
        );
        let _ = self
            .audio
            .play_sfx(pet_id, SfxEvent::Spawn, self.cache.audio_root.as_deref(), 0);
        self.leaps = vec![leap];
    }

    fn spawn_leap_squad(&mut self, terminal: TerminalRect) {
        self.spawn_leap_squad_on(terminal, query_work_area_for_rect(terminal));
    }

    fn spawn_leap_squad_on(&mut self, terminal: TerminalRect, work_area: WorkArea) {
        self.work_area = work_area;
        self.squad = SquadDirector::new(2026);
        self.duo.abort_for_user_action(&mut self.actors);
        self.drag = None;
        self.mode = RuntimeMode::Squad;

        for &pid in &SQUAD_LEAP_ORDER {
            let _ = self.cache.bundle(pid);
        }
        let hover_map: HashMap<PetId, u16> = self
            .cache
            .bundles
            .iter()
            .map(|(&pid, bundle)| (pid, bundle.hover_height_px))
            .collect();

        let leaps = build_squad_leaps(self.work_area, terminal, SPRITE_SIZE, |pid| {
            hover_map.get(&pid).copied().unwrap_or(0)
        });

        let mut actors = Vec::with_capacity(SQUAD_LEAP_ORDER.len());
        for leap in &leaps {
            let mut actor = self.make_actor(leap.pet_id);
            actor.set_position(leap.start_x, leap.start_y);
            let facing = if leap.end_x >= leap.start_x {
                Facing::Right
            } else {
                Facing::Left
            };
            actor.set_scripted_state(PetState::Leap, facing);
            actors.push(actor);
        }

        if let Some(first) = leaps.first() {
            self.particles.spawn(
                ParticleKind::Portal,
                first.start_x + 64.0,
                first.start_y + 64.0,
            );
            let _ = self.audio.play_sfx(
                first.pet_id,
                SfxEvent::Spawn,
                self.cache.audio_root.as_deref(),
                0,
            );
        }

        self.actors = actors;
        self.leaps = leaps;
    }

    fn spawn_leap_duo(&mut self, terminal: TerminalRect) {
        self.spawn_leap_duo_on(terminal, query_work_area_for_rect(terminal));
    }

    fn spawn_leap_duo_on(&mut self, terminal: TerminalRect, work_area: WorkArea) {
        self.work_area = work_area;
        self.squad.abort_all();
        self.duo = DuoDirector::new(2026);
        self.drag = None;
        self.mode = RuntimeMode::Duo;

        for &pid in &DUO_LEAP_ORDER {
            let _ = self.cache.bundle(pid);
        }
        let leaps = build_duo_leaps(self.work_area, terminal, SPRITE_SIZE);
        let mut actors = Vec::with_capacity(DUO_LEAP_ORDER.len());
        for leap in &leaps {
            let mut actor = self.make_actor(leap.pet_id);
            actor.set_position(leap.start_x, leap.start_y);
            let facing = if leap.end_x >= leap.start_x {
                Facing::Right
            } else {
                Facing::Left
            };
            actor.set_scripted_state(PetState::Leap, facing);
            actors.push(actor);
        }
        if let Some(first) = leaps.first() {
            self.particles.spawn(
                ParticleKind::Portal,
                first.start_x + 64.0,
                first.start_y + 64.0,
            );
            let _ = self.audio.play_sfx(
                first.pet_id,
                SfxEvent::Spawn,
                self.cache.audio_root.as_deref(),
                0,
            );
        }
        self.actors = actors;
        self.leaps = leaps;
    }

    fn handle_ipc_command(&mut self, cmd: EngineCommand, now_ms: u64) -> bool {
        match cmd {
            EngineCommand::SpawnSingle {
                pet_id,
                terminal_rect,
            } => {
                self.spawn_leap_single(pet_id, terminal_rect);
            }
            EngineCommand::SpawnSquad { terminal_rect } => {
                self.spawn_leap_squad(terminal_rect);
            }
            EngineCommand::SpawnDuo { terminal_rect } => {
                self.spawn_leap_duo(terminal_rect);
            }
            EngineCommand::FeedAll => self.trigger_feed(),
            EngineCommand::ToggleSleep => self.trigger_sleep(now_ms),
            EngineCommand::SetMuted { muted } => self.audio.set_muted(muted),
            EngineCommand::SetVolume { volume_percent } => {
                self.audio.set_volume_percent(volume_percent);
            }
            EngineCommand::Ping => {}
            EngineCommand::Shutdown => return false,
        }
        true
    }

    fn trigger_feed(&mut self) {
        match self.mode {
            RuntimeMode::Squad if self.actors.len() > 1 => {
                self.squad
                    .trigger_squad_feed(&mut self.actors, self.work_area);
            }
            RuntimeMode::Duo if self.actors.len() == 2 => {
                self.duo.trigger_duo_feed(&mut self.actors, self.work_area);
            }
            _ => {
                for actor in &mut self.actors {
                    actor.drop_food();
                }
            }
        }
    }

    fn trigger_sleep(&mut self, now_ms: u64) {
        match self.mode {
            RuntimeMode::Squad if self.actors.len() > 1 => {
                let events = self
                    .squad
                    .toggle_squad_sleep(&mut self.actors, self.work_area);
                if let Some(lead) = self.actors.first().map(|a| a.pet_id) {
                    self.dispatch_events(events, lead, now_ms);
                }
            }
            RuntimeMode::Duo if self.actors.len() == 2 => {
                let events = self.duo.toggle_duo_sleep(&mut self.actors, self.work_area);
                self.dispatch_duo_events(events, now_ms);
            }
            _ => {
                let mut ev = Vec::new();
                for actor in &mut self.actors {
                    ev.extend(actor.toggle_sleep());
                }
                if let Some(lead) = self.actors.first().map(|a| a.pet_id) {
                    self.dispatch_events(ev, lead, now_ms);
                }
            }
        }
    }

    fn dispatch_duo_events(&mut self, events: Vec<DuoTickEvent>, now_ms: u64) {
        for ev in events {
            match ev {
                DuoTickEvent::EmitParticle(kind, x, y) => self.particles.spawn(kind, x, y),
                DuoTickEvent::PlayPetSfx(pet_id, sfx) => {
                    let _ =
                        self.audio
                            .play_sfx(pet_id, sfx, self.cache.audio_root.as_deref(), now_ms);
                }
                DuoTickEvent::PlayCoupleSfx(state) => {
                    let _ =
                        self.audio
                            .play_couple_sfx(state, self.cache.audio_root.as_deref(), now_ms);
                }
            }
        }
    }

    fn dispatch_events(&mut self, events: Vec<PetTickEvent>, pet_id: PetId, now_ms: u64) {
        for event in events {
            match event {
                PetTickEvent::EmitParticle(kind, x, y) => self.particles.spawn(kind, x, y),
                PetTickEvent::PlaySfx(sfx) => {
                    let _ =
                        self.audio
                            .play_sfx(pet_id, sfx, self.cache.audio_root.as_deref(), now_ms);
                }
            }
        }
    }

    fn sorted_draw_indices(&self) -> Vec<usize> {
        let mut indices: Vec<usize> = (0..self.actors.len()).collect();
        indices.sort_by_key(|&idx| {
            let actor = &self.actors[idx];
            if actor.state == PetState::Drag {
                3u8
            } else if self.squad.is_locked(actor.pet_id) || actor.aquatic {
                2u8
            } else {
                1u8
            }
        });
        indices
    }

    fn hit_test_actor(&self, screen_x: i32, screen_y: i32) -> Option<PetId> {
        if self.mode == RuntimeMode::Duo {
            if let Some((state, cx, cy, frame_idx)) = self.duo.active_couple_render(self.work_area)
            {
                let lx = screen_x - cx;
                let ly = screen_y - cy;
                if (0..COUPLE_CELL_WIDTH_PX as i32).contains(&lx)
                    && (0..COUPLE_CELL_HEIGHT_PX as i32).contains(&ly)
                {
                    let sprite = self.cache.couple_sprite_for(state, frame_idx);
                    if sprite.hit_test(lx, ly, 32) {
                        return Some(if lx < (COUPLE_CELL_WIDTH_PX / 2) as i32 {
                            PetId::Tepig
                        } else {
                            PetId::Oshawott
                        });
                    }
                }
            }
        }

        let order = self.sorted_draw_indices();
        for &idx in order.iter().rev() {
            let actor = &self.actors[idx];
            if !self.actor_is_visible(actor.pet_id) {
                continue;
            }
            let (ax, ay) = actor.render_position();
            let lx = screen_x - ax;
            let ly = screen_y - ay;
            if !(0..SPRITE_SIZE).contains(&lx) || !(0..SPRITE_SIZE).contains(&ly) {
                continue;
            }
            let sprite = self.cache.sprite_for_actor(actor);
            if sprite.hit_test(lx, ly, 32) {
                return Some(actor.pet_id);
            }
        }
        None
    }

    fn actor_is_visible(&self, pet_id: PetId) -> bool {
        match self.leaps.iter().find(|l| l.pet_id == pet_id) {
            Some(leap) => leap.started,
            None => true,
        }
    }

    fn step_leaps(&mut self, dt_ms: u32, now_ms: u64) {
        if self.leaps.is_empty() {
            return;
        }
        let mut sfx_events = Vec::new();
        for leap in &mut self.leaps {
            let (just_started, just_landed) = leap.advance(dt_ms);
            if just_started {
                self.particles.spawn(
                    ParticleKind::Portal,
                    leap.start_x + 64.0,
                    leap.start_y + 64.0,
                );
                sfx_events.push((leap.pet_id, SfxEvent::Spawn));
            }
            if let Some(actor) = self.actors.iter_mut().find(|a| a.pet_id == leap.pet_id) {
                if leap.is_in_flight() {
                    let (px, py) = leap.position();
                    actor.set_position(px as f32, py as f32);
                    let facing = if leap.end_x >= leap.start_x {
                        Facing::Right
                    } else {
                        Facing::Left
                    };
                    actor.set_scripted_state(PetState::Leap, facing);
                    actor.advance_visuals_only(dt_ms);
                } else if just_landed {
                    actor.set_position(leap.end_x, leap.end_y);
                    actor.set_scripted_state(PetState::Idle, actor.facing);
                    let land_particle = if actor.aquatic {
                        ParticleKind::Bubble
                    } else {
                        ParticleKind::Dust
                    };
                    self.particles
                        .spawn(land_particle, leap.end_x + 64.0, leap.end_y + 116.0);
                }
            }
        }

        for (pid, sfx) in sfx_events {
            let _ = self
                .audio
                .play_sfx(pid, sfx, self.cache.audio_root.as_deref(), now_ms);
        }

        self.leaps.retain(|l| !l.landed);
    }

    fn step_tick(&mut self, dt_ms: u32, now_ms: u64) {
        self.step_leaps(dt_ms, now_ms);

        let in_flight: Vec<PetId> = self.leaps.iter().map(|l| l.pet_id).collect();

        if let Some((cx, cy)) = query_cursor_pos() {
            let skip_hover = self.mode == RuntimeMode::Duo && self.duo.active.is_some();
            if !skip_hover {
                let mut hover_events = Vec::new();
                for actor in &mut self.actors {
                    if !in_flight.contains(&actor.pet_id) && !self.squad.is_locked(actor.pet_id) {
                        for ev in actor.on_cursor_hover(cx, cy, now_ms) {
                            hover_events.push((actor.pet_id, ev));
                        }
                    }
                }
                for (pid, ev) in hover_events {
                    self.dispatch_events(vec![ev], pid, now_ms);
                }
            }
        }

        match self.mode {
            RuntimeMode::Squad if self.actors.len() >= 2 => {
                let squad_events = self
                    .squad
                    .update(&mut self.actors, &in_flight, dt_ms, now_ms);
                let owner = self
                    .squad
                    .active
                    .as_ref()
                    .and_then(|s| s.scene.participants().first().copied())
                    .unwrap_or(PetId::Kitten);
                self.dispatch_events(squad_events, owner, now_ms);
            }
            RuntimeMode::Duo if self.actors.len() == 2 => {
                let duo_events = self.duo.update(
                    &mut self.actors,
                    &in_flight,
                    self.cache.duo_manifest.as_ref(),
                    self.work_area,
                    dt_ms,
                    now_ms,
                );
                self.dispatch_duo_events(duo_events, now_ms);
            }
            _ => {
                if let Some(actor) = self.actors.first_mut() {
                    if !in_flight.contains(&actor.pet_id) {
                        let pet_id = actor.pet_id;
                        let events = actor.update(dt_ms, now_ms);
                        self.dispatch_events(events, pet_id, now_ms);
                    }
                }
            }
        }

        // Apply -6 dB audio ducking during multi-pet Leap or simultaneous feeding.
        let simultaneous_feeders = self
            .actors
            .iter()
            .filter(|a| a.food.is_some() || a.state == PetState::Feed)
            .count();
        let should_duck = (self.mode != RuntimeMode::Single && !self.leaps.is_empty())
            || simultaneous_feeders >= 2;
        self.audio.set_ducked(should_duck);

        self.particles.update(dt_ms);
    }

    fn compose_bounding_frame(&self) -> Result<Option<(i32, i32, RgbaFrame)>, String> {
        let mut min_x: Option<i32> = None;
        let mut min_y: Option<i32> = None;
        let mut max_x: Option<i32> = None;
        let mut max_y: Option<i32> = None;

        let mut include_rect = |rx: i32, ry: i32, rw: i32, rh: i32| {
            min_x = Some(min_x.map_or(rx, |v| v.min(rx)));
            min_y = Some(min_y.map_or(ry, |v| v.min(ry)));
            max_x = Some(max_x.map_or(rx + rw, |v| v.max(rx + rw)));
            max_y = Some(max_y.map_or(ry + rh, |v| v.max(ry + rh)));
        };

        let duo_render = if self.mode == RuntimeMode::Duo {
            self.duo.active_couple_render(self.work_area)
        } else {
            None
        };

        if let Some((_, cx, cy, _)) = duo_render {
            include_rect(
                cx,
                cy,
                COUPLE_CELL_WIDTH_PX as i32,
                COUPLE_CELL_HEIGHT_PX as i32,
            );
        } else {
            for actor in &self.actors {
                if !self.actor_is_visible(actor.pet_id) {
                    continue;
                }
                let (px, py) = actor.render_position();
                include_rect(px, py, SPRITE_SIZE, SPRITE_SIZE);
                if let Some(food) = &actor.food {
                    include_rect(
                        food.x.round() as i32,
                        food.y.round() as i32,
                        FOOD_SIZE,
                        FOOD_SIZE,
                    );
                }
            }
        }

        if let Some(shared) = self.duo.shared_food() {
            include_rect(
                shared.x.round() as i32,
                shared.y.round() as i32,
                FOOD_SIZE,
                FOOD_SIZE,
            );
        }

        if let Some((px0, py0, px1, py1)) = self.particles.bounding_rect() {
            include_rect(px0, py0, (px1 - px0).max(1), (py1 - py0).max(1));
        }

        let (Some(x0), Some(y0), Some(x1), Some(y1)) = (min_x, min_y, max_x, max_y) else {
            return Ok(None);
        };

        let origin_x = x0 - CANVAS_PADDING;
        let origin_y = y0 - CANVAS_PADDING;
        let width = ((x1 + CANVAS_PADDING) - origin_x).max(1) as u32;
        let height = ((y1 + CANVAS_PADDING) - origin_y).max(1) as u32;
        let mut canvas = RgbaFrame::new_transparent(width, height)?;

        if let Some(shared) = self.duo.shared_food() {
            if let Some(bundle) = self.cache.bundles.get(&PetId::Tepig) {
                canvas.blit_over(
                    &bundle.food,
                    shared.x.round() as i32 - origin_x,
                    shared.y.round() as i32 - origin_y,
                );
            }
        }

        if let Some((state, cx, cy, frame_idx)) = duo_render {
            let couple = self.cache.couple_sprite_for(state, frame_idx);
            canvas.blit_over(&couple, cx - origin_x, cy - origin_y);
        } else {
            let draw_order = self.sorted_draw_indices();
            for idx in draw_order {
                let actor = &self.actors[idx];
                if !self.actor_is_visible(actor.pet_id) {
                    continue;
                }
                if let Some(food) = &actor.food {
                    if let Some(bundle) = self.cache.bundles.get(&actor.pet_id) {
                        canvas.blit_over(
                            &bundle.food,
                            food.x.round() as i32 - origin_x,
                            food.y.round() as i32 - origin_y,
                        );
                    }
                }
                let sprite = self.cache.sprite_for_actor(actor);
                let (px, py) = actor.render_position();
                canvas.blit_over(&sprite, px - origin_x, py - origin_y);
            }
        }

        self.particles
            .composite_onto(&mut canvas, origin_x, origin_y);
        Ok(Some((origin_x, origin_y, canvas)))
    }
}

fn run() -> Result<(), String> {
    let args = parse_args(env::args().skip(1))?;

    let _instance_guard = match SingleInstanceGuard::acquire()? {
        Some(guard) => guard,
        None => return Ok(()),
    };
    let ipc = IpcServer::start()?;
    let work_area = query_primary_work_area()?;

    let mut runtime = EngineRuntime::new(work_area);
    if !args.ipc_mode {
        if args.duo {
            runtime.spawn_immediate_duo();
        } else if args.squad {
            runtime.spawn_immediate_squad();
        } else {
            runtime.spawn_immediate_single(args.pet_id);
        }
    }

    let ico_path = resolve_repo_asset(Path::new("assets/icons/tray_icon.ico"));
    let mut tray = TrayController::new(ico_path.as_deref())?;

    let overlay = OverlayWindow::create(work_area.left, work_area.top, 64, 64)?;
    overlay.set_click_through(false);

    if let Some((ox, oy, initial)) = runtime.compose_bounding_frame()? {
        overlay.render_frame(ox, oy, &initial)?;
        overlay.set_visible(true);
    }

    let start = Instant::now();
    let mut last_tick = start;
    let mut is_visible = !runtime.actors.is_empty();

    overlay.run_event_loop(TICK_MS, || {
        let now = Instant::now();
        let dt_ms = now.duration_since(last_tick).as_millis().clamp(1, 100) as u32;
        let now_ms = now.duration_since(start).as_millis() as u64;
        last_tick = now;

        for cmd in ipc.poll_commands() {
            if !runtime.handle_ipc_command(cmd, now_ms) {
                return false;
            }
        }

        for action in tray.poll_actions() {
            match action {
                TrayAction::FeedPet => runtime.trigger_feed(),
                TrayAction::ToggleMute => runtime.audio.set_muted(tray.is_muted()),
                TrayAction::SetVolume(pct) => runtime.audio.set_volume_percent(pct),
                TrayAction::OpenCli => launch_deskpals_cli(),
                TrayAction::ToggleSleep => runtime.trigger_sleep(now_ms),
                TrayAction::Exit => return false,
            }
        }

        for mouse in overlay.poll_mouse_events() {
            match mouse {
                MouseEvent::LeftDown { screen_x, screen_y } => {
                    if let Some(pid) = runtime.hit_test_actor(screen_x, screen_y) {
                        if let Some(actor) = runtime.actors.iter().find(|a| a.pet_id == pid) {
                            runtime.drag = Some(DragSession {
                                pet_id: pid,
                                start_cursor_x: screen_x,
                                start_cursor_y: screen_y,
                                start_actor_x: actor.x,
                                start_actor_y: actor.y,
                                moved: false,
                            });
                        }
                    }
                }
                MouseEvent::DragMove { screen_x, screen_y } => {
                    if let Some(drag) = &mut runtime.drag {
                        let dx = screen_x - drag.start_cursor_x;
                        let dy = screen_y - drag.start_cursor_y;
                        let pid = drag.pet_id;
                        if !drag.moved && (dx * dx + dy * dy) >= 25 {
                            drag.moved = true;
                            runtime.squad.abort_for_user_action(pid);
                            if runtime.mode == RuntimeMode::Duo {
                                runtime.duo.note_user_activity();
                                runtime.duo.abort_for_user_action(&mut runtime.actors);
                            }
                            if let Some(actor) = runtime.actors.iter_mut().find(|a| a.pet_id == pid)
                            {
                                actor.on_drag_start();
                            }
                        }
                        if drag.moved {
                            let target_x = drag.start_actor_x + dx as f32;
                            let target_y = drag.start_actor_y + dy as f32;
                            if let Some(actor) = runtime.actors.iter_mut().find(|a| a.pet_id == pid)
                            {
                                actor.on_drag_move(target_x, target_y);
                            }
                        }
                    }
                }
                MouseEvent::LeftUp { .. } => {
                    if let Some(drag) = runtime.drag.take() {
                        let pid = drag.pet_id;
                        runtime.squad.abort_for_user_action(pid);
                        if runtime.mode == RuntimeMode::Duo {
                            runtime.duo.note_user_activity();
                            if !drag.moved {
                                runtime.duo.abort_for_user_action(&mut runtime.actors);
                            }
                        }
                        if drag.moved {
                            if let Some(actor) = runtime.actors.iter_mut().find(|a| a.pet_id == pid)
                            {
                                actor.on_drag_end();
                            }
                            if runtime.mode == RuntimeMode::Duo {
                                let _ = runtime
                                    .duo
                                    .on_drag_released(&mut runtime.actors, runtime.work_area);
                            }
                        } else {
                            let (click_events, oshawott_pouted) = runtime
                                .actors
                                .iter_mut()
                                .find(|a| a.pet_id == pid)
                                .map(|a| {
                                    let ev = a.on_click(now_ms);
                                    let pouted =
                                        pid == PetId::Oshawott && a.state == PetState::ScalchopPout;
                                    (ev, pouted)
                                })
                                .unwrap_or_default();
                            runtime.dispatch_events(click_events, pid, now_ms);
                            if runtime.mode == RuntimeMode::Duo && oshawott_pouted {
                                runtime
                                    .duo
                                    .on_oshawott_pout(&mut runtime.actors, runtime.work_area);
                            }
                        }
                    }
                }
            }
        }

        runtime.step_tick(dt_ms, now_ms);

        match runtime.compose_bounding_frame() {
            Ok(Some((ox, oy, frame))) => {
                if !is_visible {
                    overlay.set_visible(true);
                    is_visible = true;
                }
                let _ = overlay.render_frame(ox, oy, &frame);
            }
            Ok(None) if is_visible => {
                overlay.set_visible(false);
                is_visible = false;
            }
            _ => {}
        }

        true
    });

    Ok(())
}

fn parse_args<I>(mut args: I) -> Result<EngineArgs, String>
where
    I: Iterator<Item = String>,
{
    let mut pet_id = DEFAULT_PET;
    let mut squad = false;
    let mut duo = false;
    let mut ipc_mode = false;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--pet" => {
                let value = args
                    .next()
                    .ok_or_else(|| "missing pet id after --pet".to_string())?;
                pet_id =
                    PetId::from_id(&value).ok_or_else(|| format!("unknown pet id '{value}'"))?;
            }
            "--squad" => squad = true,
            "--duo" => duo = true,
            "--ipc" => ipc_mode = true,
            other => return Err(format!("unknown engine argument '{other}'")),
        }
    }

    Ok(EngineArgs {
        pet_id,
        squad,
        duo,
        ipc_mode,
    })
}

fn load_pet_bundle_with_registry(pet_id: PetId, registry: Option<&PetRegistry>) -> PetBundle {
    let mut walk_speed = 90.0;
    let mut aquatic = pet_id.is_aquatic();
    let mut hover_height_px = if aquatic { 18 } else { 0 };
    let mut sheet = None;
    let mut manifest = None;
    let mut food = None;

    if let Some(meta) = registry.and_then(|reg| reg.get_or_hidden_default(pet_id)) {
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

    PetBundle {
        walk_speed,
        aquatic,
        hover_height_px,
        sheet,
        manifest,
        food: food.unwrap_or_else(|| procedural_food_frame(pet_id)),
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_single_squad_duo_and_ipc_flags() {
        let args = parse_args(["--ipc", "--squad"].into_iter().map(String::from)).unwrap();
        assert_eq!(
            args,
            EngineArgs {
                pet_id: DEFAULT_PET,
                squad: true,
                duo: false,
                ipc_mode: true,
            }
        );

        let duo_args = parse_args(["--ipc", "--duo"].into_iter().map(String::from)).unwrap();
        assert_eq!(
            duo_args,
            EngineArgs {
                pet_id: DEFAULT_PET,
                squad: false,
                duo: true,
                ipc_mode: true,
            }
        );

        let pet_args =
            parse_args(["--pet", "brazil_turtle"].into_iter().map(String::from)).unwrap();
        assert_eq!(
            pet_args,
            EngineArgs {
                pet_id: PetId::BrazilTurtle,
                squad: false,
                duo: false,
                ipc_mode: false,
            }
        );
    }

    #[test]
    fn bounding_frame_composites_all_six_squad_pets() {
        let wa = WorkArea {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1032,
        };
        let mut runtime = EngineRuntime::new(wa);
        runtime.spawn_immediate_squad();
        let (_, _, frame) = runtime.compose_bounding_frame().unwrap().unwrap();
        assert!(frame.width > 600);
        assert!(frame.pixels.as_chunks::<4>().0.iter().any(|px| px[3] > 0));
    }

    #[test]
    fn bounding_frame_renders_256x128_couple_sprite_during_duo_perform() {
        let wa = WorkArea {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1032,
        };
        let mut runtime = EngineRuntime::new(wa);
        runtime.spawn_immediate_duo();
        // Simulate dragging Tepig within 96px of Oshawott.
        let oshawott_x = runtime.actors[1].x;
        let tepig_y = runtime.actors[0].resting_y;
        runtime.actors[0].set_position(oshawott_x - 60.0, tepig_y);
        assert!(runtime
            .duo
            .on_drag_released(&mut runtime.actors, runtime.work_area));
        for step in 0..80 {
            runtime.step_tick(50, step * 50);
            if runtime.duo.is_performing_couple() {
                break;
            }
        }
        assert!(runtime.duo.is_performing_couple());
        let (_, _, frame) = runtime.compose_bounding_frame().unwrap().unwrap();
        assert_eq!(
            frame.width,
            COUPLE_CELL_WIDTH_PX + (CANVAS_PADDING as u32) * 2
        );
        assert_eq!(
            frame.height,
            COUPLE_CELL_HEIGHT_PX + (CANVAS_PADDING as u32) * 2
        );
        assert!(frame.pixels.as_chunks::<4>().0.iter().any(|px| px[3] > 0));
    }

    #[test]
    fn secondary_monitor_leap_and_bounding_frame_stay_on_target_display() {
        let primary = WorkArea {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1040,
        };
        let secondary = WorkArea {
            left: 1920,
            top: 0,
            right: 3840,
            bottom: 1040,
        };
        let term = TerminalRect {
            left: 2300,
            top: 180,
            right: 3100,
            bottom: 740,
        };

        let mut runtime = EngineRuntime::new(primary);
        runtime.spawn_leap_duo_on(term, secondary);
        assert_eq!(runtime.work_area, secondary);
        for leap in &runtime.leaps {
            assert!(leap.start_x >= secondary.left as f32);
            assert!(leap.end_x >= secondary.left as f32);
            assert!(leap.end_x + SPRITE_SIZE as f32 <= secondary.right as f32);
        }
        let (ox, _, frame) = runtime.compose_bounding_frame().unwrap().unwrap();
        assert!(ox >= secondary.left - CANVAS_PADDING);
        assert!(ox + frame.width as i32 <= secondary.right + CANVAS_PADDING);
    }
}
