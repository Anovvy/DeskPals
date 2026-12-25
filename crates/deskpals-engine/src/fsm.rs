//! Single-pet behavior state machine, physics, mouse interactions, and animation stepping.

use crate::audio::SfxEvent;
use crate::particles::ParticleKind;
use crate::taskbar::{pet_resting_y, WorkArea};
use deskpals_core::{PetAnimationManifest, PetId, PetState};

const SPRITE_SIZE: i32 = 128;
const FOOD_SIZE: i32 = 32;
const FEED_MOUTH_OFFSET_RIGHT_PX: f32 = 92.0;
const FEED_ARRIVAL_TOLERANCE_PX: f32 = 6.0;
const GRAVITY_LAND: f32 = 420.0;
const GRAVITY_AQUATIC: f32 = 140.0;
const FEED_DURATION_MS: u32 = 2500;
const REACTION_DURATION_MS: u32 = 1800;
const TSUNDERE_DURATION_MS: u32 = 2200;
const SLIDE_DURATION_MS: u32 = 900;
const HOVER_COOLDOWN_MS: u64 = 4500;
const SLEEP_PARTICLE_INTERVAL_MS: u32 = 1200;

/// Horizontal facing direction (`Left` triggers horizontal sprite flip during render).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Facing {
    Right,
    Left,
}

/// Active falling favorite-food item on the desktop.
#[derive(Debug, Clone, PartialEq)]
pub struct FoodDrop {
    pub x: f32,
    pub y: f32,
    pub target_y: f32,
    pub vy: f32,
    pub landed: bool,
}

/// Side-effect events emitted by [`PetActor::update`] and interaction handlers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PetTickEvent {
    EmitParticle(ParticleKind, f32, f32),
    PlaySfx(SfxEvent),
}

/// Autonomous and user-driven state machine for a single active desktop pet.
#[derive(Debug)]
pub struct PetActor {
    pub pet_id: PetId,
    pub state: PetState,
    pub facing: Facing,
    pub x: f32,
    pub y: f32,
    pub resting_y: f32,
    pub aquatic: bool,
    pub walk_speed: f32,
    pub work_area: WorkArea,
    pub food: Option<FoodDrop>,
    manifest: Option<PetAnimationManifest>,
    frame_index: usize,
    frame_elapsed_ms: u32,
    phase_timer_ms: u32,
    bob_phase_rad: f32,
    vy: f32,
    falling_from_drag: bool,
    going_to_sleep: bool,
    sleep_target_x: f32,
    sleep_particle_acc_ms: u32,
    feed_remaining_ms: u32,
    reaction_remaining_ms: u32,
    walk_dir: f32,
    click_timestamps_ms: Vec<u64>,
    last_hover_trigger_ms: u64,
    rng_state: u32,
}

impl PetActor {
    /// Creates a new pet actor anchored near the bottom center of `work_area`.
    pub fn new(
        pet_id: PetId,
        work_area: WorkArea,
        walk_speed: f32,
        aquatic: bool,
        hover_height_px: u16,
        manifest: Option<PetAnimationManifest>,
    ) -> Self {
        let resting_y = pet_resting_y(work_area, SPRITE_SIZE, aquatic, hover_height_px) as f32;
        let start_x = work_area.clamp_x(
            work_area.left + (work_area.width() - SPRITE_SIZE) / 2,
            SPRITE_SIZE,
        ) as f32;

        Self {
            pet_id,
            state: PetState::Idle,
            facing: Facing::Right,
            x: start_x,
            y: resting_y,
            resting_y,
            aquatic,
            walk_speed: walk_speed.max(12.0),
            work_area,
            food: None,
            manifest,
            frame_index: 0,
            frame_elapsed_ms: 0,
            phase_timer_ms: 2400,
            bob_phase_rad: 0.0,
            vy: 0.0,
            falling_from_drag: false,
            going_to_sleep: false,
            sleep_target_x: start_x,
            sleep_particle_acc_ms: 0,
            feed_remaining_ms: 0,
            reaction_remaining_ms: 0,
            walk_dir: 1.0,
            click_timestamps_ms: Vec::new(),
            last_hover_trigger_ms: 0,
            rng_state: (pet_id as u32).wrapping_add(1337),
        }
    }

    /// Returns the visual `(x, y)` coordinates including `nemo`'s sinusoidal float bobbing.
    pub fn render_position(&self) -> (i32, i32) {
        let bob_offset = if self.aquatic && self.state != PetState::Drag {
            (self.bob_phase_rad.sin() * 5.0).round() as i32
        } else {
            0
        };
        (self.x.round() as i32, self.y.round() as i32 + bob_offset)
    }

    /// Returns `(row, col)` in the spritesheet for the current state and frame index.
    pub fn current_sheet_cell(&self) -> (u32, u32) {
        if let Some(manifest) = &self.manifest {
            if let Some(spec) = manifest
                .states
                .get(&self.state)
                .or_else(|| manifest.states.get(&PetState::Idle))
            {
                let col = (self.frame_index as u32) % spec.frames.max(1);
                return (spec.row, col);
            }
        }
        (0, 0)
    }

    /// Returns `true` while the pet is falling back to its resting plane after a drag release.
    pub const fn is_falling_from_drag(&self) -> bool {
        self.falling_from_drag
    }

    /// Returns `true` while the pet is actively held by the mouse cursor (`Drag` and not falling).
    pub const fn is_actively_dragged(&self) -> bool {
        matches!(self.state, PetState::Drag) && !self.falling_from_drag
    }

    /// Returns true when user input or urgent self-state prevents SquadDirector hijacking.
    pub fn is_user_busy(&self) -> bool {
        self.state == PetState::Drag
            || self.falling_from_drag
            || self.food.is_some()
            || self.going_to_sleep
            || self.state == PetState::Sleep
            || self.feed_remaining_ms > 0
    }

    /// Sets horizontal and vertical coordinates explicitly (used during Terminal Leap flights).
    pub fn set_position(&mut self, x: f32, y: f32) {
        self.x = self.work_area.clamp_x(x.round() as i32, SPRITE_SIZE) as f32;
        self.y = y;
    }

    /// Applies a choreographed state and facing direction while resetting animation timing if changed.
    pub fn set_scripted_state(&mut self, state: PetState, facing: Facing) {
        self.facing = facing;
        self.set_state(state);
        self.phase_timer_ms = 2200;
    }

    /// Advances only spritesheet animation and aquatic hover bobbing for externally driven scenes.
    pub fn advance_visuals_only(&mut self, dt_ms: u32) {
        let dt_sec = dt_ms as f32 / 1000.0;
        self.advance_animation(dt_ms);
        if self.aquatic {
            self.bob_phase_rad = (self.bob_phase_rad + dt_sec * 2.8) % std::f32::consts::TAU;
        }
    }

    /// Steps horizontally toward `target_x`, returning true when within 4 pixels.
    pub fn step_scripted_walk_toward(
        &mut self,
        target_x: f32,
        speed_mult: f32,
        dt_ms: u32,
        fast: bool,
    ) -> bool {
        let clamped_target = self.work_area.clamp_x(target_x.round() as i32, SPRITE_SIZE) as f32;
        let dx = clamped_target - self.x;
        let dt_sec = dt_ms as f32 / 1000.0;
        if dx.abs() <= 4.0 {
            self.x = clamped_target;
            self.advance_visuals_only(dt_ms);
            return true;
        }
        self.move_horizontally(dx, speed_mult, dt_sec, fast);
        self.advance_visuals_only(dt_ms);
        (clamped_target - self.x).abs() <= 4.0
    }

    /// Drops favorite food at an explicit horizontal screen coordinate.
    pub fn drop_food_at(&mut self, world_x: f32) {
        self.going_to_sleep = false;
        self.reaction_remaining_ms = 0;
        let food_x = self.work_area.clamp_x(world_x.round() as i32, FOOD_SIZE) as f32;
        let target_y = if self.aquatic {
            self.resting_y + 24.0
        } else {
            (self.work_area.taskbar_top() - FOOD_SIZE).max(self.work_area.top) as f32
        };
        let start_y = (target_y - 96.0).max(self.work_area.top as f32);

        self.food = Some(FoodDrop {
            x: food_x,
            y: start_y,
            target_y,
            vy: 0.0,
            landed: false,
        });
    }

    /// Walks to `target_x` and falls asleep once reached.
    pub fn begin_sleep_at(&mut self, target_x: f32) {
        if self.state == PetState::Sleep {
            return;
        }
        self.food = None;
        self.feed_remaining_ms = 0;
        self.reaction_remaining_ms = 0;
        self.going_to_sleep = true;
        self.sleep_target_x = self.work_area.clamp_x(target_x.round() as i32, SPRITE_SIZE) as f32;
        self.set_state(self.move_state(false));
    }

    /// Wakes the pet immediately if sleeping or walking to sleep.
    pub fn wake_up(&mut self) -> Vec<PetTickEvent> {
        let mut events = Vec::new();
        if self.state == PetState::Sleep || self.going_to_sleep {
            self.going_to_sleep = false;
            self.set_state(PetState::Idle);
            self.phase_timer_ms = 2200;
            events.push(PetTickEvent::PlaySfx(SfxEvent::Wake));
        }
        events
    }

    /// Toggles smooth Go-to-Sleep (walks gently to nearest taskbar corner) or wakes up.
    pub fn toggle_sleep(&mut self) -> Vec<PetTickEvent> {
        let mut events = Vec::new();
        if self.state == PetState::Sleep || self.going_to_sleep {
            self.going_to_sleep = false;
            self.set_state(PetState::Idle);
            self.phase_timer_ms = 2200;
            events.push(PetTickEvent::PlaySfx(SfxEvent::Wake));
            return events;
        }

        self.food = None;
        self.feed_remaining_ms = 0;
        self.reaction_remaining_ms = 0;
        self.going_to_sleep = true;

        let left_corner = (self.work_area.left + 24) as f32;
        let right_corner =
            (self.work_area.right - SPRITE_SIZE - 24).max(self.work_area.left) as f32;
        self.sleep_target_x = if (self.x - left_corner).abs() <= (self.x - right_corner).abs() {
            left_corner
        } else {
            right_corner
        };
        self.set_state(self.move_state(false));
        events
    }

    /// Computes the clamped horizontal stop coordinate and facing direction so the pet's
    /// 128x128 mouth/snout aligns with the center of the landed 32x32 food sprite.
    fn mouth_stop_x(&self, food_x: f32) -> (f32, Facing) {
        let food_center_x = food_x + (FOOD_SIZE as f32) * 0.5;
        let pet_center_x = self.x + (SPRITE_SIZE as f32) * 0.5;
        let facing = if food_center_x >= pet_center_x {
            Facing::Right
        } else {
            Facing::Left
        };
        let mouth_offset = match facing {
            Facing::Right => FEED_MOUTH_OFFSET_RIGHT_PX,
            Facing::Left => (SPRITE_SIZE as f32) - FEED_MOUTH_OFFSET_RIGHT_PX,
        };
        let target_x = (food_center_x - mouth_offset).clamp(
            self.work_area.left as f32,
            (self.work_area.right - SPRITE_SIZE).max(self.work_area.left) as f32,
        );
        (target_x, facing)
    }

    /// Spawns falling favorite food above the desktop near the pet.
    pub fn drop_food(&mut self) {
        self.going_to_sleep = false;
        self.reaction_remaining_ms = 0;
        let offset_x = match self.facing {
            Facing::Right => 112.0,
            Facing::Left => -16.0,
        };
        let food_x = self
            .work_area
            .clamp_x((self.x + offset_x).round() as i32, FOOD_SIZE) as f32;
        let target_y = if self.aquatic {
            self.resting_y + 24.0
        } else {
            (self.work_area.taskbar_top() - FOOD_SIZE).max(self.work_area.top) as f32
        };
        let start_y = (target_y - 96.0).max(self.work_area.top as f32);

        self.food = Some(FoodDrop {
            x: food_x,
            y: start_y,
            target_y,
            vy: 0.0,
            landed: false,
        });
    }

    /// Handles a mouse click (petting) on the sprite.
    pub fn on_click(&mut self, now_ms: u64) -> Vec<PetTickEvent> {
        let mut events = Vec::new();
        if self.state == PetState::Sleep || self.going_to_sleep {
            self.going_to_sleep = false;
            self.set_state(PetState::Idle);
            self.phase_timer_ms = 2200;
            events.push(PetTickEvent::PlaySfx(SfxEvent::Wake));
            return events;
        }

        self.click_timestamps_ms.push(now_ms);
        self.click_timestamps_ms
            .retain(|&ts| now_ms.saturating_sub(ts) <= 3000);

        if self.pet_id == PetId::BlackCat && self.click_timestamps_ms.len() > 5 {
            self.click_timestamps_ms.clear();
            self.set_state(PetState::Tsundere);
            self.reaction_remaining_ms = TSUNDERE_DURATION_MS;
            self.walk_dir = if self.facing == Facing::Right {
                -1.0
            } else {
                1.0
            };
            events.push(PetTickEvent::PlaySfx(SfxEvent::Special));
            return events;
        }

        if self.pet_id == PetId::Oshawott && self.click_timestamps_ms.len() > 3 {
            self.click_timestamps_ms.clear();
            self.set_state(PetState::ScalchopPout);
            self.reaction_remaining_ms = 2400;
            events.push(PetTickEvent::EmitParticle(
                ParticleKind::FxPoutPuff,
                self.x + 64.0,
                self.y + 18.0,
            ));
            events.push(PetTickEvent::PlaySfx(SfxEvent::Special));
            return events;
        }

        let reaction_state = match self.pet_id {
            PetId::BlackDog => PetState::BellyRub,
            PetId::BrazilTurtle => PetState::ShellHide,
            PetId::Nemo => PetState::Happy,
            PetId::BlackCat | PetId::FatCat | PetId::Kitten | PetId::Tepig | PetId::Oshawott => {
                PetState::Purr
            }
        };
        self.set_state(reaction_state);
        self.reaction_remaining_ms = REACTION_DURATION_MS;

        let particle = if self.pet_id == PetId::BrazilTurtle {
            ParticleKind::Dust
        } else if self.aquatic {
            ParticleKind::Bubble
        } else {
            ParticleKind::Heart
        };
        events.push(PetTickEvent::EmitParticle(
            particle,
            self.x + 64.0,
            self.y + 16.0,
        ));
        events.push(PetTickEvent::PlaySfx(
            if self.pet_id == PetId::BrazilTurtle {
                SfxEvent::Spawn
            } else {
                SfxEvent::Happy
            },
        ));
        events
    }

    /// Begins dragging the pet with the mouse cursor.
    pub fn on_drag_start(&mut self) {
        self.going_to_sleep = false;
        self.falling_from_drag = false;
        self.feed_remaining_ms = 0;
        self.reaction_remaining_ms = 0;
        self.vy = 0.0;
        self.set_state(PetState::Drag);
    }

    /// Updates pet screen position during mouse drag.
    pub fn on_drag_move(&mut self, screen_x: f32, screen_y: f32) {
        if self.state != PetState::Drag {
            return;
        }
        self.x = self.work_area.clamp_x(screen_x.round() as i32, SPRITE_SIZE) as f32;
        let max_y = (self.work_area.taskbar_top() - SPRITE_SIZE).max(self.work_area.top) as f32;
        self.y = screen_y.clamp(self.work_area.top as f32, max_y);
    }

    /// Releases the pet from drag, letting it fall back to its resting plane.
    pub fn on_drag_end(&mut self) {
        if self.state != PetState::Drag {
            return;
        }
        self.vy = 0.0;
        self.falling_from_drag = true;
    }

    /// Checks cursor proximity for playful hover reactions.
    pub fn on_cursor_hover(
        &mut self,
        cursor_x: i32,
        cursor_y: i32,
        now_ms: u64,
    ) -> Vec<PetTickEvent> {
        let mut events = Vec::new();
        if self.state == PetState::Drag
            || self.state == PetState::Sleep
            || self.going_to_sleep
            || self.food.is_some()
            || self.feed_remaining_ms > 0
            || self.reaction_remaining_ms > 0
            || now_ms.saturating_sub(self.last_hover_trigger_ms) < HOVER_COOLDOWN_MS
        {
            return events;
        }

        let center_x = self.x + 64.0;
        let center_y = self.y + 64.0;
        let dx = cursor_x as f32 - center_x;
        let dy = cursor_y as f32 - center_y;
        let dist_sq = dx * dx + dy * dy;

        if (60.0 * 60.0..=132.0 * 132.0).contains(&dist_sq) {
            self.last_hover_trigger_ms = now_ms;
            self.facing = if dx >= 0.0 {
                Facing::Right
            } else {
                Facing::Left
            };
            match self.pet_id {
                PetId::Kitten => {
                    self.set_state(PetState::PlayBat);
                    self.reaction_remaining_ms = 1400;
                    events.push(PetTickEvent::PlaySfx(SfxEvent::Special));
                }
                PetId::BlackCat => {
                    self.set_state(PetState::Pounce);
                    self.reaction_remaining_ms = 1100;
                }
                PetId::Nemo => {
                    self.set_state(PetState::Bubble);
                    self.reaction_remaining_ms = 1200;
                    events.push(PetTickEvent::EmitParticle(
                        ParticleKind::Bubble,
                        self.x + 72.0,
                        self.y + 32.0,
                    ));
                    events.push(PetTickEvent::PlaySfx(SfxEvent::Sleep));
                }
                PetId::FatCat => {
                    self.set_state(PetState::Roll);
                    self.reaction_remaining_ms = 1300;
                    events.push(PetTickEvent::PlaySfx(SfxEvent::Sleep));
                }
                PetId::Tepig => {
                    self.set_state(PetState::EmberPuff);
                    self.reaction_remaining_ms = 1100;
                    events.push(PetTickEvent::EmitParticle(
                        ParticleKind::FxWarmGlow,
                        self.x + 84.0,
                        self.y + 42.0,
                    ));
                    events.push(PetTickEvent::PlaySfx(SfxEvent::Special));
                }
                PetId::Oshawott => {
                    self.set_state(PetState::Purr);
                    self.reaction_remaining_ms = 1200;
                    events.push(PetTickEvent::EmitParticle(
                        ParticleKind::Bubble,
                        self.x + 64.0,
                        self.y + 28.0,
                    ));
                    events.push(PetTickEvent::PlaySfx(SfxEvent::Happy));
                }
                PetId::BlackDog | PetId::BrazilTurtle => {}
            }
        }
        events
    }

    /// Advances physics, behavior transitions, and sprite animation frames by `dt_ms`.
    pub fn update(&mut self, dt_ms: u32, _now_ms: u64) -> Vec<PetTickEvent> {
        let mut events = Vec::new();
        let dt_sec = dt_ms as f32 / 1000.0;

        if self.aquatic {
            self.bob_phase_rad = (self.bob_phase_rad + dt_sec * 2.4) % std::f32::consts::TAU;
        }

        self.step_food_physics(dt_sec);

        if self.falling_from_drag {
            self.step_drag_fall(dt_sec, &mut events);
            self.advance_animation(dt_ms);
            return events;
        }

        if self.state == PetState::Drag {
            self.advance_animation(dt_ms);
            return events;
        }

        if self.feed_remaining_ms > 0 {
            self.feed_remaining_ms = self.feed_remaining_ms.saturating_sub(dt_ms);
            if self.feed_remaining_ms == 0 {
                self.food = None;
                self.set_state(PetState::Idle);
                self.phase_timer_ms = 1800;
            }
            self.advance_animation(dt_ms);
            return events;
        }

        if let Some(food) = &self.food {
            let food_x = food.x;
            let food_landed = food.landed;
            let (target_x, approach_facing) = self.mouth_stop_x(food_x);
            let dx = target_x - self.x;
            if dx.abs() <= FEED_ARRIVAL_TOLERANCE_PX && food_landed {
                self.x = target_x;
                self.facing = approach_facing;
                // Instant handoff: clear the falling FoodDrop immediately so the food drawn
                // inside the FEED animation never overlaps as a duplicate object.
                self.food = None;
                self.set_state(PetState::Feed);
                self.feed_remaining_ms = FEED_DURATION_MS;
                events.push(PetTickEvent::PlaySfx(SfxEvent::Feed));
                events.push(PetTickEvent::EmitParticle(
                    ParticleKind::Heart,
                    self.x + 64.0,
                    self.y + 16.0,
                ));
            } else {
                self.move_horizontally(dx, 1.45, dt_sec, true);
            }
            self.advance_animation(dt_ms);
            return events;
        }

        if self.going_to_sleep {
            let dx = self.sleep_target_x - self.x;
            if dx.abs() <= 4.0 {
                self.x = self.sleep_target_x;
                self.going_to_sleep = false;
                self.set_state(PetState::Sleep);
                self.sleep_particle_acc_ms = 0;
                events.push(PetTickEvent::EmitParticle(
                    ParticleKind::Zzz,
                    self.x + 72.0,
                    self.y + 20.0,
                ));
                events.push(PetTickEvent::PlaySfx(SfxEvent::Sleep));
            } else {
                self.move_horizontally(dx, 0.6, dt_sec, false);
            }
            self.advance_animation(dt_ms);
            return events;
        }

        if self.state == PetState::Sleep {
            self.sleep_particle_acc_ms = self.sleep_particle_acc_ms.saturating_add(dt_ms);
            if self.sleep_particle_acc_ms >= SLEEP_PARTICLE_INTERVAL_MS {
                self.sleep_particle_acc_ms = 0;
                events.push(PetTickEvent::EmitParticle(
                    ParticleKind::Zzz,
                    self.x + 72.0,
                    self.y + 20.0,
                ));
            }
            self.advance_animation(dt_ms);
            return events;
        }

        if self.reaction_remaining_ms > 0 {
            let was_tsundere = self.state == PetState::Tsundere;
            if self.state == PetState::ShellSlide {
                self.move_horizontally(self.walk_dir * 40.0, 1.1, dt_sec, false);
            }
            self.reaction_remaining_ms = self.reaction_remaining_ms.saturating_sub(dt_ms);
            if self.reaction_remaining_ms == 0 {
                self.set_state(if was_tsundere {
                    self.move_state(false)
                } else {
                    PetState::Idle
                });
                self.phase_timer_ms = 2000;
            }
            self.advance_animation(dt_ms);
            return events;
        }

        self.step_autonomous_roam(dt_ms, dt_sec, &mut events);
        self.advance_animation(dt_ms);
        events
    }

    fn step_food_physics(&mut self, dt_sec: f32) {
        if let Some(food) = &mut self.food {
            if !food.landed {
                let gravity = if self.aquatic {
                    GRAVITY_AQUATIC
                } else {
                    GRAVITY_LAND
                };
                food.vy += gravity * dt_sec;
                food.y += food.vy * dt_sec;
                if food.y >= food.target_y {
                    food.y = food.target_y;
                    food.vy = 0.0;
                    food.landed = true;
                }
            }
        }
    }

    fn step_drag_fall(&mut self, dt_sec: f32, events: &mut Vec<PetTickEvent>) {
        let gravity = if self.aquatic {
            GRAVITY_AQUATIC
        } else {
            GRAVITY_LAND
        };
        self.vy += gravity * dt_sec;
        self.y += self.vy * dt_sec;
        if self.y >= self.resting_y {
            self.y = self.resting_y;
            self.vy = 0.0;
            self.falling_from_drag = false;
            events.push(PetTickEvent::EmitParticle(
                ParticleKind::Dust,
                self.x + 64.0,
                self.y + 116.0,
            ));
            if self.pet_id == PetId::BrazilTurtle {
                self.set_state(PetState::ShellSlide);
                self.reaction_remaining_ms = SLIDE_DURATION_MS;
                events.push(PetTickEvent::PlaySfx(SfxEvent::Special));
            } else {
                self.set_state(PetState::Idle);
                self.phase_timer_ms = 1600;
            }
        }
    }

    fn step_autonomous_roam(&mut self, dt_ms: u32, dt_sec: f32, events: &mut Vec<PetTickEvent>) {
        if self.state == PetState::Walk || self.state == PetState::Swim {
            let min_x = self.work_area.left as f32;
            let max_x = (self.work_area.right - SPRITE_SIZE).max(self.work_area.left) as f32;
            self.x += self.walk_dir * self.walk_speed * dt_sec;
            if self.x <= min_x {
                self.x = min_x;
                self.walk_dir = 1.0;
            } else if self.x >= max_x {
                self.x = max_x;
                self.walk_dir = -1.0;
            }
            self.facing = if self.walk_dir >= 0.0 {
                Facing::Right
            } else {
                Facing::Left
            };
        }

        if self.phase_timer_ms > dt_ms {
            self.phase_timer_ms -= dt_ms;
            return;
        }

        let roll = self.next_rand() % 10;
        if self.state == PetState::Walk || self.state == PetState::Swim {
            if roll < 3 {
                self.set_state(self.signature_idle_state());
                if self.pet_id == PetId::Nemo && self.state == PetState::Bubble {
                    events.push(PetTickEvent::EmitParticle(
                        ParticleKind::Bubble,
                        self.x + 68.0,
                        self.y + 32.0,
                    ));
                }
                self.phase_timer_ms = 2200;
            } else {
                self.set_state(PetState::Idle);
                self.phase_timer_ms = 2400;
            }
        } else {
            if roll.is_multiple_of(2) {
                self.walk_dir = -self.walk_dir;
            }
            self.facing = if self.walk_dir >= 0.0 {
                Facing::Right
            } else {
                Facing::Left
            };
            self.set_state(self.move_state(false));
            self.phase_timer_ms = 2800 + (roll * 200);
        }
    }

    fn move_horizontally(&mut self, dx: f32, speed_mult: f32, dt_sec: f32, fast: bool) {
        let dir = if dx >= 0.0 { 1.0 } else { -1.0 };
        self.facing = if dir >= 0.0 {
            Facing::Right
        } else {
            Facing::Left
        };
        self.set_state(self.move_state(fast));
        let step = dir * self.walk_speed * speed_mult * dt_sec;
        if step.abs() >= dx.abs() {
            self.x += dx;
        } else {
            self.x += step;
        }
        self.x = self.work_area.clamp_x(self.x.round() as i32, SPRITE_SIZE) as f32;
    }

    fn move_state(&self, fast: bool) -> PetState {
        if !fast {
            return if self.aquatic {
                PetState::Swim
            } else {
                PetState::Walk
            };
        }
        match self.pet_id {
            PetId::BlackDog | PetId::Tepig | PetId::Oshawott => PetState::Run,
            PetId::Nemo => PetState::Dart,
            PetId::Kitten => PetState::Zoomies,
            PetId::BlackCat | PetId::BrazilTurtle | PetId::FatCat => PetState::Walk,
        }
    }

    const fn signature_idle_state(&self) -> PetState {
        match self.pet_id {
            PetId::BlackDog | PetId::Tepig | PetId::Oshawott => PetState::Sit,
            PetId::BlackCat => PetState::Groom,
            PetId::BrazilTurtle => PetState::Bask,
            PetId::Nemo => PetState::Bubble,
            PetId::FatCat => PetState::Loaf,
            PetId::Kitten => PetState::Idle,
        }
    }

    fn set_state(&mut self, new_state: PetState) {
        if self.state != new_state {
            self.state = new_state;
            self.frame_index = 0;
            self.frame_elapsed_ms = 0;
        }
    }

    fn advance_animation(&mut self, dt_ms: u32) {
        let Some(manifest) = &self.manifest else {
            return;
        };
        let Some(spec) = manifest
            .states
            .get(&self.state)
            .or_else(|| manifest.states.get(&PetState::Idle))
        else {
            return;
        };

        let frames = spec.frames as usize;
        if frames == 0 {
            return;
        }

        self.frame_elapsed_ms = self.frame_elapsed_ms.saturating_add(dt_ms);
        let frame_dur = spec.duration_ms(self.frame_index).max(16);
        if self.frame_elapsed_ms >= frame_dur {
            self.frame_elapsed_ms %= frame_dur;
            self.frame_index = (self.frame_index + 1) % frames;
        }
    }

    fn next_rand(&mut self) -> u32 {
        self.rng_state = self
            .rng_state
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        self.rng_state >> 16
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK_AREA: WorkArea = WorkArea {
        left: 0,
        top: 0,
        right: 1280,
        bottom: 720,
    };

    #[test]
    fn smooth_go_to_sleep_walks_to_corner_and_wakes_on_click() {
        let mut actor = PetActor::new(PetId::Kitten, WORK_AREA, 110.0, false, 0, None);
        actor.x = 120.0;

        let events = actor.toggle_sleep();
        assert!(events.is_empty());
        assert_eq!(actor.state, PetState::Walk);

        for step in 0..40 {
            let _ = actor.update(100, step * 100);
            if actor.state == PetState::Sleep {
                break;
            }
        }
        assert_eq!(actor.state, PetState::Sleep);
        assert!((actor.x - 24.0).abs() <= 4.1);

        let wake_events = actor.on_click(5000);
        assert_eq!(actor.state, PetState::Idle);
        assert!(wake_events.contains(&PetTickEvent::PlaySfx(SfxEvent::Wake)));
    }

    #[test]
    fn falling_food_draws_pet_into_feed_state_and_consumes() {
        let mut actor = PetActor::new(PetId::BlackDog, WORK_AREA, 120.0, false, 0, None);
        actor.drop_food();
        assert!(actor.food.is_some());

        let mut entered_feed = false;
        for step in 0..90 {
            let _ = actor.update(50, step * 50);
            if actor.state == PetState::Feed {
                // Instant handoff: falling food must already be cleared while eating.
                assert!(actor.food.is_none());
                entered_feed = true;
            }
        }
        assert!(entered_feed);
        assert!(actor.food.is_none());
        assert_eq!(actor.state, PetState::Idle);
    }

    #[test]
    fn feed_aligns_mouth_facing_right_and_left_on_128px_canvas() {
        let mut right_pet = PetActor::new(PetId::Kitten, WORK_AREA, 120.0, false, 0, None);
        right_pet.x = 400.0;
        right_pet.drop_food_at(600.0);
        for step in 0..90 {
            let _ = right_pet.update(50, step * 50);
            if right_pet.state == PetState::Feed {
                break;
            }
        }
        assert_eq!(right_pet.state, PetState::Feed);
        assert!(right_pet.food.is_none());
        assert_eq!(right_pet.facing, Facing::Right);
        assert!((right_pet.x - 524.0).abs() <= 0.5);
        let hover = right_pet.on_cursor_hover(
            (right_pet.x + 120.0) as i32,
            (right_pet.y + 64.0) as i32,
            10_000,
        );
        assert!(hover.is_empty());
        assert_eq!(right_pet.state, PetState::Feed);

        let mut left_pet = PetActor::new(PetId::Kitten, WORK_AREA, 120.0, false, 0, None);
        left_pet.x = 600.0;
        left_pet.drop_food_at(400.0);
        for step in 0..90 {
            let _ = left_pet.update(50, step * 50);
            if left_pet.state == PetState::Feed {
                break;
            }
        }
        assert_eq!(left_pet.state, PetState::Feed);
        assert!(left_pet.food.is_none());
        assert_eq!(left_pet.facing, Facing::Left);
        assert!((left_pet.x - 380.0).abs() <= 0.5);
    }

    #[test]
    fn black_cat_triggers_tsundere_after_more_than_five_clicks_in_3s() {
        let mut cat = PetActor::new(PetId::BlackCat, WORK_AREA, 95.0, false, 0, None);
        for i in 0..5 {
            let _ = cat.on_click(1000 + i * 200);
            assert_eq!(cat.state, PetState::Purr);
        }
        let events = cat.on_click(2100);
        assert_eq!(cat.state, PetState::Tsundere);
        assert!(events.contains(&PetTickEvent::PlaySfx(SfxEvent::Special)));
    }

    #[test]
    fn brazil_turtle_drag_release_lands_with_shell_slide() {
        let mut turtle = PetActor::new(PetId::BrazilTurtle, WORK_AREA, 26.0, false, 0, None);
        turtle.on_drag_start();
        assert_eq!(turtle.state, PetState::Drag);
        turtle.on_drag_move(400.0, 500.0);
        turtle.on_drag_end();

        for step in 0..60 {
            let _ = turtle.update(50, step * 50);
            if turtle.state == PetState::ShellSlide {
                break;
            }
        }
        assert_eq!(turtle.state, PetState::ShellSlide);
    }

    #[test]
    fn nemo_applies_sinusoidal_aquatic_bobbing_around_resting_y() {
        let mut nemo = PetActor::new(PetId::Nemo, WORK_AREA, 85.0, true, 18, None);
        let base_y = nemo.resting_y as i32;
        let _ = nemo.update(650, 650);
        let (_, render_y) = nemo.render_position();
        assert_ne!(render_y, base_y);
        assert!((render_y - base_y).abs() <= 6);
    }
}
