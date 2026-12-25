//! Hidden Duo choreography (`tepig` + `oshawott`), hybrid triggers, and atomic `256x128` swap.

use crate::audio::SfxEvent;
use crate::fsm::{Facing, FoodDrop, PetActor};
use crate::particles::ParticleKind;
use crate::taskbar::WorkArea;
use deskpals_core::{
    CoupleState, DuoAnimationManifest, PetId, PetState, COUPLE_CELL_HEIGHT_PX, COUPLE_CELL_WIDTH_PX,
};

const SPRITE_SIZE: i32 = 128;
const FOOD_SIZE: i32 = 32;
const GRAVITY_LAND: f32 = 420.0;
const APPROACH_TIMEOUT_MS: u32 = 7000;
const DRAG_PARTNER_THRESHOLD_PX: f32 = 128.0;
const AUTO_COOLDOWN_MIN_MS: u32 = 22_000;
const AUTO_COOLDOWN_MAX_MS: u32 = 38_000;
const CALM_IDLE_TRIGGER_MS: u32 = 120_000;
const TEPIG_APPROACH_OFFSET_PX: f32 = -106.0;
const OSHAWOTT_APPROACH_OFFSET_PX: f32 = -22.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DuoPhase {
    Approach,
    Perform,
}

/// Active exclusive Duo scene coordinated across `tepig` (left) and `oshawott` (right).
#[derive(Debug, Clone)]
pub struct ActiveDuoScene {
    pub state: CoupleState,
    pub phase: DuoPhase,
    pub meet_x: f32,
    pub phase_elapsed_ms: u32,
    pub phase_limit_ms: u32,
    pub frame_index: usize,
    pub frame_elapsed_ms: u32,
    pub fx_emitted: bool,
    pub user_triggered: bool,
    pub loop_indefinite: bool,
}

/// Side-effect events emitted by [`DuoDirector::update`] and user triggers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DuoTickEvent {
    EmitParticle(ParticleKind, f32, f32),
    PlayPetSfx(PetId, SfxEvent),
    PlayCoupleSfx(CoupleState),
}

/// Fisher-Yates shuffle bag guaranteeing zero back-to-back repeats across all 6 couple scenes.
#[derive(Debug, Clone)]
struct DuoShuffleBag {
    items: Vec<CoupleState>,
    cursor: usize,
    last_drawn: Option<CoupleState>,
    rng: u32,
}

impl DuoShuffleBag {
    fn new(seed: u32) -> Self {
        let mut bag = Self {
            items: CoupleState::ALL.to_vec(),
            cursor: 0,
            last_drawn: None,
            rng: seed.max(1),
        };
        bag.reshuffle();
        bag
    }

    fn next_rand(&mut self) -> u32 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x.max(1);
        x
    }

    fn reshuffle(&mut self) {
        let n = self.items.len();
        for i in (1..n).rev() {
            let j = (self.next_rand() as usize) % (i + 1);
            self.items.swap(i, j);
        }
        if let Some(prev) = self.last_drawn {
            if n > 1 && self.items[0] == prev {
                self.items.swap(0, 1);
            }
        }
        self.cursor = 0;
    }

    fn draw(&mut self) -> CoupleState {
        if self.cursor >= self.items.len() {
            self.reshuffle();
        }
        let picked = self.items[self.cursor];
        self.cursor += 1;
        self.last_drawn = Some(picked);
        picked
    }
}

fn default_couple_frames_and_fps(state: CoupleState) -> (usize, u32) {
    match state {
        CoupleState::CoupleHug => (8, 8),
        CoupleState::CoupleNuzzle => (8, 8),
        CoupleState::CoupleCuddleSleep => (6, 3),
        CoupleState::CouplePoutComfort => (8, 7),
        CoupleState::CoupleShareSnack => (8, 8),
        CoupleState::CoupleLeanTogether => (6, 4),
    }
}

fn default_perform_limit_ms(state: CoupleState, user_triggered: bool) -> u32 {
    match state {
        CoupleState::CoupleHug => 3800,
        CoupleState::CoupleNuzzle => 3500,
        CoupleState::CouplePoutComfort => 4200,
        CoupleState::CoupleShareSnack => 4000,
        CoupleState::CoupleLeanTogether => {
            if user_triggered {
                9000
            } else {
                6800
            }
        }
        CoupleState::CoupleCuddleSleep => 7000,
    }
}

fn clamp_meet_x(raw_meet_x: f32, work_area: WorkArea) -> f32 {
    let half = (COUPLE_CELL_WIDTH_PX / 2) as f32;
    let min_x = work_area.left as f32 + half;
    let max_x = (work_area.right as f32 - half).max(min_x);
    raw_meet_x.clamp(min_x, max_x)
}

fn duo_midpoint(actors: &[PetActor], work_area: WorkArea) -> f32 {
    let tepig = actors.iter().find(|a| a.pet_id == PetId::Tepig);
    let oshawott = actors.iter().find(|a| a.pet_id == PetId::Oshawott);
    let raw = match (tepig, oshawott) {
        (Some(t), Some(o)) => ((t.x + 64.0) + (o.x + 64.0)) * 0.5,
        (Some(t), None) => t.x + 64.0,
        (None, Some(o)) => o.x + 64.0,
        (None, None) => work_area.left as f32 + work_area.width() as f32 * 0.5,
    };
    clamp_meet_x(raw, work_area)
}

/// Orchestrates autonomous and user-triggered romantic Duo scenes with atomic `256x128` swaps.
#[derive(Debug)]
pub struct DuoDirector {
    pub active: Option<ActiveDuoScene>,
    bag: DuoShuffleBag,
    global_cooldown_ms: u32,
    idle_since_user_ms: u32,
    next_drag_hug: bool,
    pending_drag_partner_check: bool,
    shared_food: Option<FoodDrop>,
}

impl DuoDirector {
    /// Creates a new [`DuoDirector`] seeded deterministically for balanced shuffle-bag order.
    pub fn new(seed: u32) -> Self {
        let mut bag = DuoShuffleBag::new(seed);
        let initial_cd = AUTO_COOLDOWN_MIN_MS
            + (bag.next_rand() % (AUTO_COOLDOWN_MAX_MS - AUTO_COOLDOWN_MIN_MS));
        Self {
            active: None,
            bag,
            global_cooldown_ms: initial_cd,
            idle_since_user_ms: 0,
            next_drag_hug: true,
            pending_drag_partner_check: false,
            shared_food: None,
        }
    }

    /// Returns `true` while the combined `256x128` couple sprite should replace the 2 solo sprites.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn is_performing_couple(&self) -> bool {
        self.active
            .as_ref()
            .is_some_and(|scene| scene.phase == DuoPhase::Perform)
    }

    /// Returns `(state, top_left_x, top_left_y, frame_index)` during `DuoPhase::Perform`.
    pub fn active_couple_render(
        &self,
        work_area: WorkArea,
    ) -> Option<(CoupleState, i32, i32, usize)> {
        let scene = self.active.as_ref()?;
        if scene.phase != DuoPhase::Perform {
            return None;
        }
        let max_left = (work_area.right - COUPLE_CELL_WIDTH_PX as i32).max(work_area.left);
        let top_left_x = ((scene.meet_x - (COUPLE_CELL_WIDTH_PX / 2) as f32).round() as i32)
            .clamp(work_area.left, max_left);
        let top_left_y =
            (work_area.taskbar_top() - COUPLE_CELL_HEIGHT_PX as i32).max(work_area.top);
        Some((scene.state, top_left_x, top_left_y, scene.frame_index))
    }

    /// Returns the active shared treat drop (rendered while approaching `COUPLE_SHARE_SNACK`).
    pub fn shared_food(&self) -> Option<&FoodDrop> {
        self.shared_food.as_ref()
    }

    /// Resets the calm-idle timer whenever the user interacts with mouse or tray.
    pub fn note_user_activity(&mut self) {
        self.idle_since_user_ms = 0;
    }

    fn reset_cooldown(&mut self) {
        self.global_cooldown_ms = AUTO_COOLDOWN_MIN_MS
            + (self.bag.next_rand() % (AUTO_COOLDOWN_MAX_MS - AUTO_COOLDOWN_MIN_MS));
    }

    fn split_actors_from_meet(actors: &mut [PetActor], meet_x: f32) {
        for actor in actors {
            match actor.pet_id {
                PetId::Tepig => {
                    actor.set_position(meet_x - 98.0, actor.resting_y);
                    actor.set_scripted_state(PetState::Idle, Facing::Right);
                }
                PetId::Oshawott => {
                    actor.set_position(meet_x - 30.0, actor.resting_y);
                    actor.set_scripted_state(PetState::Idle, Facing::Left);
                }
                _ => {}
            }
        }
    }

    /// Immediately cancels any active Duo scene and splits back to solo sprites cleanly.
    pub fn abort_for_user_action(&mut self, actors: &mut [PetActor]) {
        if let Some(scene) = self.active.take() {
            if scene.phase == DuoPhase::Perform {
                Self::split_actors_from_meet(actors, scene.meet_x);
            }
            self.reset_cooldown();
        }
        self.pending_drag_partner_check = false;
        self.shared_food = None;
    }

    fn start_scene(
        &mut self,
        state: CoupleState,
        meet_x: f32,
        user_triggered: bool,
        loop_indefinite: bool,
    ) {
        self.active = Some(ActiveDuoScene {
            state,
            phase: DuoPhase::Approach,
            meet_x,
            phase_elapsed_ms: 0,
            phase_limit_ms: APPROACH_TIMEOUT_MS,
            frame_index: 0,
            frame_elapsed_ms: 0,
            fx_emitted: false,
            user_triggered,
            loop_indefinite,
        });
    }

    fn try_trigger_drag_partner(&mut self, actors: &mut [PetActor], work_area: WorkArea) -> bool {
        let Some(tepig) = actors.iter().find(|a| a.pet_id == PetId::Tepig) else {
            return false;
        };
        let Some(oshawott) = actors.iter().find(|a| a.pet_id == PetId::Oshawott) else {
            return false;
        };
        if (tepig.x - oshawott.x).abs() > DRAG_PARTNER_THRESHOLD_PX {
            return false;
        }
        let state = if self.next_drag_hug {
            CoupleState::CoupleHug
        } else {
            CoupleState::CoupleNuzzle
        };
        self.next_drag_hug = !self.next_drag_hug;
        let meet_x = duo_midpoint(actors, work_area);
        self.shared_food = None;
        self.note_user_activity();
        self.start_scene(state, meet_x, true, false);
        true
    }

    /// Handles drag release: defers partner check until gravity finishes landing, then triggers
    /// alternating `COUPLE_HUG` / `COUPLE_NUZZLE` when dropped near partner.
    pub fn on_drag_released(&mut self, actors: &mut [PetActor], work_area: WorkArea) -> bool {
        if actors.iter().any(PetActor::is_falling_from_drag) {
            self.pending_drag_partner_check = true;
            return false;
        }
        self.pending_drag_partner_check = false;
        self.try_trigger_drag_partner(actors, work_area)
    }

    /// Anchors `COUPLE_POUT_COMFORT` at Oshawott so Tepig rushes over to comfort her.
    pub fn on_oshawott_pout(&mut self, actors: &mut [PetActor], work_area: WorkArea) {
        let anchor = actors
            .iter()
            .find(|a| a.pet_id == PetId::Oshawott)
            .map(|o| clamp_meet_x(o.x + 22.0, work_area))
            .unwrap_or_else(|| duo_midpoint(actors, work_area));
        self.shared_food = None;
        self.note_user_activity();
        self.start_scene(CoupleState::CouplePoutComfort, anchor, true, false);
    }

    /// Drops one shared treat at the midpoint and approaches for `COUPLE_SHARE_SNACK`.
    pub fn trigger_duo_feed(&mut self, actors: &mut [PetActor], work_area: WorkArea) {
        self.abort_for_user_action(actors);
        self.note_user_activity();
        let meet_x = duo_midpoint(actors, work_area);
        let food_x = (meet_x - (FOOD_SIZE as f32) * 0.5).clamp(
            work_area.left as f32,
            (work_area.right - FOOD_SIZE).max(work_area.left) as f32,
        );
        let target_y = (work_area.taskbar_top() - FOOD_SIZE).max(work_area.top) as f32;
        let start_y = (target_y - 96.0).max(work_area.top as f32);
        self.shared_food = Some(FoodDrop {
            x: food_x,
            y: start_y,
            target_y,
            vy: 0.0,
            landed: false,
        });
        self.start_scene(CoupleState::CoupleShareSnack, meet_x, true, false);
    }

    /// Toggles `COUPLE_CUDDLE_SLEEP` near the closest taskbar corner (or wakes both).
    pub fn toggle_duo_sleep(
        &mut self,
        actors: &mut [PetActor],
        work_area: WorkArea,
    ) -> Vec<DuoTickEvent> {
        self.note_user_activity();
        if self
            .active
            .as_ref()
            .is_some_and(|s| s.state == CoupleState::CoupleCuddleSleep)
        {
            self.abort_for_user_action(actors);
            return vec![
                DuoTickEvent::PlayPetSfx(PetId::Tepig, SfxEvent::Wake),
                DuoTickEvent::PlayPetSfx(PetId::Oshawott, SfxEvent::Wake),
            ];
        }

        self.abort_for_user_action(actors);
        let cur_mid = duo_midpoint(actors, work_area);
        let left_meet = clamp_meet_x(work_area.left as f32 + 160.0, work_area);
        let right_meet = clamp_meet_x(work_area.right as f32 - 160.0, work_area);
        let corner_meet = if (cur_mid - left_meet).abs() <= (cur_mid - right_meet).abs() {
            left_meet
        } else {
            right_meet
        };
        self.start_scene(CoupleState::CoupleCuddleSleep, corner_meet, true, true);
        Vec::new()
    }

    fn step_shared_food(&mut self, dt_sec: f32) {
        if let Some(food) = &mut self.shared_food {
            if !food.landed {
                food.vy += GRAVITY_LAND * dt_sec;
                food.y += food.vy * dt_sec;
                if food.y >= food.target_y {
                    food.y = food.target_y;
                    food.vy = 0.0;
                    food.landed = true;
                }
            }
        }
    }

    /// Advances Duo physics, autonomous scheduling, approach routing, and `256x128` animation.
    pub fn update(
        &mut self,
        actors: &mut [PetActor],
        in_flight: &[PetId],
        manifest: Option<&DuoAnimationManifest>,
        work_area: WorkArea,
        dt_ms: u32,
        now_ms: u64,
    ) -> Vec<DuoTickEvent> {
        let mut events = Vec::new();
        let dt_sec = dt_ms as f32 / 1000.0;
        self.step_shared_food(dt_sec);

        if actors.iter().any(|a| in_flight.contains(&a.pet_id)) {
            return events;
        }

        // Keep stepping all actors while either pet is held or falling back from drag release,
        // otherwise gravity never completes and both pets freeze mid-air.
        if actors
            .iter()
            .any(|a| a.is_actively_dragged() || a.is_falling_from_drag())
        {
            for actor in actors.iter_mut() {
                let actor_events = actor.update(dt_ms, now_ms);
                for ev in actor_events {
                    match ev {
                        crate::fsm::PetTickEvent::EmitParticle(k, x, y) => {
                            events.push(DuoTickEvent::EmitParticle(k, x, y));
                        }
                        crate::fsm::PetTickEvent::PlaySfx(s) => {
                            events.push(DuoTickEvent::PlayPetSfx(actor.pet_id, s));
                        }
                    }
                }
            }
            if !actors
                .iter()
                .any(|a| a.is_actively_dragged() || a.is_falling_from_drag())
                && self.pending_drag_partner_check
            {
                self.pending_drag_partner_check = false;
                let _ = self.try_trigger_drag_partner(actors, work_area);
            }
            return events;
        }

        if self.pending_drag_partner_check {
            self.pending_drag_partner_check = false;
            if self.try_trigger_drag_partner(actors, work_area) {
                return events;
            }
        }

        if let Some(scene) = &mut self.active {
            scene.phase_elapsed_ms = scene.phase_elapsed_ms.saturating_add(dt_ms);
            match scene.phase {
                DuoPhase::Approach => {
                    let speed_mult = if scene.state == CoupleState::CouplePoutComfort
                        || scene.state == CoupleState::CoupleShareSnack
                    {
                        1.45
                    } else {
                        1.15
                    };
                    let fast = speed_mult > 1.2;
                    let mut all_arrived = true;
                    for actor in actors.iter_mut() {
                        match actor.pet_id {
                            PetId::Tepig => {
                                let target_x = scene.meet_x + TEPIG_APPROACH_OFFSET_PX;
                                let arrived = actor
                                    .step_scripted_walk_toward(target_x, speed_mult, dt_ms, fast);
                                if arrived {
                                    actor.set_scripted_state(PetState::Idle, Facing::Right);
                                }
                                all_arrived &= arrived;
                            }
                            PetId::Oshawott => {
                                if scene.state == CoupleState::CouplePoutComfort {
                                    actor.set_scripted_state(PetState::ScalchopPout, Facing::Left);
                                    actor.advance_visuals_only(dt_ms);
                                } else {
                                    let target_x = scene.meet_x + OSHAWOTT_APPROACH_OFFSET_PX;
                                    let arrived = actor.step_scripted_walk_toward(
                                        target_x, speed_mult, dt_ms, fast,
                                    );
                                    if arrived {
                                        actor.set_scripted_state(PetState::Idle, Facing::Left);
                                    }
                                    all_arrived &= arrived;
                                }
                            }
                            _ => {}
                        }
                    }
                    let food_ready = self.shared_food.as_ref().is_none_or(|f| f.landed);
                    if (all_arrived && food_ready) || scene.phase_elapsed_ms >= scene.phase_limit_ms
                    {
                        // Instant handoff: clear shared falling treat on atomic swap into COUPLE_SHARE_SNACK.
                        self.shared_food = None;
                        scene.phase = DuoPhase::Perform;
                        scene.phase_elapsed_ms = 0;
                        scene.phase_limit_ms =
                            default_perform_limit_ms(scene.state, scene.user_triggered);
                        scene.frame_index = 0;
                        scene.frame_elapsed_ms = 0;
                        scene.fx_emitted = false;
                        events.push(DuoTickEvent::PlayCoupleSfx(scene.state));
                    }
                }
                DuoPhase::Perform => {
                    let (frames, frame_dur) = manifest
                        .and_then(|m| m.states.get(&scene.state))
                        .map(|spec| {
                            (
                                spec.frames.max(1) as usize,
                                spec.duration_ms(scene.frame_index).max(16),
                            )
                        })
                        .unwrap_or_else(|| {
                            let (f, fps) = default_couple_frames_and_fps(scene.state);
                            (f, (1000 / fps.max(1)).max(16))
                        });

                    scene.frame_elapsed_ms = scene.frame_elapsed_ms.saturating_add(dt_ms);
                    if scene.frame_elapsed_ms >= frame_dur {
                        scene.frame_elapsed_ms %= frame_dur;
                        scene.frame_index = (scene.frame_index + 1) % frames;
                    }

                    if !scene.fx_emitted && scene.phase_elapsed_ms >= 350 {
                        scene.fx_emitted = true;
                        let fx_y = (work_area.taskbar_top() - SPRITE_SIZE + 18) as f32;
                        let particle = match scene.state {
                            CoupleState::CoupleCuddleSleep => ParticleKind::Zzz,
                            CoupleState::CouplePoutComfort => ParticleKind::FxPoutPuff,
                            CoupleState::CoupleLeanTogether => ParticleKind::FxWarmGlow,
                            CoupleState::CoupleHug
                            | CoupleState::CoupleNuzzle
                            | CoupleState::CoupleShareSnack => ParticleKind::Heart,
                        };
                        events.push(DuoTickEvent::EmitParticle(particle, scene.meet_x, fx_y));
                    }

                    if !scene.loop_indefinite && scene.phase_elapsed_ms >= scene.phase_limit_ms {
                        let meet_x = scene.meet_x;
                        self.active = None;
                        self.reset_cooldown();
                        Self::split_actors_from_meet(actors, meet_x);
                    }
                }
            }
            return events;
        }

        // Free roam: advance solo actors and check Calm Idle / autonomous shuffle-bag timers.
        for actor in actors.iter_mut() {
            let actor_events = actor.update(dt_ms, now_ms);
            for ev in actor_events {
                match ev {
                    crate::fsm::PetTickEvent::EmitParticle(k, x, y) => {
                        events.push(DuoTickEvent::EmitParticle(k, x, y));
                    }
                    crate::fsm::PetTickEvent::PlaySfx(s) => {
                        events.push(DuoTickEvent::PlayPetSfx(actor.pet_id, s));
                    }
                }
            }
        }

        let any_self_busy = actors.iter().any(|a| a.is_user_busy());
        if any_self_busy {
            return events;
        }

        self.idle_since_user_ms = self.idle_since_user_ms.saturating_add(dt_ms);
        if self.idle_since_user_ms >= CALM_IDLE_TRIGGER_MS {
            self.idle_since_user_ms = 0;
            let meet_x = duo_midpoint(actors, work_area);
            self.start_scene(CoupleState::CoupleLeanTogether, meet_x, false, false);
            return events;
        }

        self.global_cooldown_ms = self.global_cooldown_ms.saturating_sub(dt_ms);
        if self.global_cooldown_ms == 0 {
            let next_state = self.bag.draw();
            let meet_x = duo_midpoint(actors, work_area);
            self.start_scene(next_state, meet_x, false, false);
        }

        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WA: WorkArea = WorkArea {
        left: 0,
        top: 0,
        right: 1280,
        bottom: 720,
    };

    fn make_duo_actors() -> Vec<PetActor> {
        let mut tepig = PetActor::new(PetId::Tepig, WA, 102.0, false, 0, None);
        let mut oshawott = PetActor::new(PetId::Oshawott, WA, 96.0, false, 0, None);
        tepig.x = 460.0;
        oshawott.x = 680.0;
        vec![tepig, oshawott]
    }

    #[test]
    fn shuffle_bag_never_repeats_back_to_back() {
        let mut bag = DuoShuffleBag::new(42);
        let mut prev: Option<CoupleState> = None;
        for _ in 0..36 {
            let next = bag.draw();
            assert_ne!(prev, Some(next));
            prev = Some(next);
        }
    }

    #[test]
    fn approach_transitions_into_atomic_couple_render_and_splits_cleanly() {
        let mut director = DuoDirector::new(7);
        let mut actors = make_duo_actors();
        let meet_x = duo_midpoint(&actors, WA);
        director.start_scene(CoupleState::CoupleHug, meet_x, true, false);
        assert!(!director.is_performing_couple());

        let mut saw_perform = false;
        for step in 0..220 {
            let _ = director.update(&mut actors, &[], None, WA, 50, step * 50);
            if let Some((state, x, y, _)) = director.active_couple_render(WA) {
                saw_perform = true;
                assert_eq!(state, CoupleState::CoupleHug);
                assert!(x >= WA.left && x + COUPLE_CELL_WIDTH_PX as i32 <= WA.right);
                assert_eq!(y, WA.taskbar_top() - COUPLE_CELL_HEIGHT_PX as i32);
            } else if saw_perform {
                break;
            }
        }
        assert!(saw_perform);
        assert!(!director.is_performing_couple());
        assert_eq!(actors[0].state, PetState::Idle);
        assert_eq!(actors[1].state, PetState::Idle);
    }

    #[test]
    fn drag_to_partner_within_96px_alternates_hug_and_nuzzle() {
        let mut director = DuoDirector::new(11);
        let mut actors = make_duo_actors();
        actors[0].x = 500.0;
        actors[1].x = 580.0;
        assert!(director.on_drag_released(&mut actors, WA));
        assert_eq!(
            director.active.as_ref().unwrap().state,
            CoupleState::CoupleHug
        );

        director.abort_for_user_action(&mut actors);
        assert!(director.on_drag_released(&mut actors, WA));
        assert_eq!(
            director.active.as_ref().unwrap().state,
            CoupleState::CoupleNuzzle
        );

        // Beyond 128px threshold must not trigger.
        director.abort_for_user_action(&mut actors);
        actors[0].x = 300.0;
        actors[1].x = 700.0;
        assert!(!director.on_drag_released(&mut actors, WA));
    }

    #[test]
    fn midair_drag_release_falls_to_ground_then_triggers_hug_and_nuzzle() {
        let mut director = DuoDirector::new(37);
        let mut actors = make_duo_actors();

        // 1. Mid-air release near Oshawott falls smoothly to taskbar then triggers CoupleHug.
        let rest_y = actors[0].resting_y;
        let osha_x = actors[1].x;
        actors[0].on_drag_start();
        actors[0].on_drag_move(osha_x - 70.0, rest_y - 160.0);
        actors[0].on_drag_end();
        assert!(actors[0].is_falling_from_drag());
        assert!(!director.on_drag_released(&mut actors, WA));

        let mut landed_and_hugged = false;
        for step in 0..120 {
            let _ = director.update(&mut actors, &[], None, WA, 33, step * 33);
            if director.is_performing_couple() {
                assert_eq!(
                    director.active.as_ref().unwrap().state,
                    CoupleState::CoupleHug
                );
                assert!(!actors[0].is_falling_from_drag());
                landed_and_hugged = true;
                break;
            }
        }
        assert!(landed_and_hugged);

        // 2. Second mid-air release near Oshawott alternates to CoupleNuzzle.
        director.abort_for_user_action(&mut actors);
        let osha_x = actors[1].x;
        actors[0].on_drag_start();
        actors[0].on_drag_move(osha_x - 60.0, rest_y - 120.0);
        actors[0].on_drag_end();
        assert!(!director.on_drag_released(&mut actors, WA));

        let mut nuzzled = false;
        for step in 0..120 {
            let _ = director.update(&mut actors, &[], None, WA, 33, 5000 + step * 33);
            if director.is_performing_couple() {
                assert_eq!(
                    director.active.as_ref().unwrap().state,
                    CoupleState::CoupleNuzzle
                );
                nuzzled = true;
                break;
            }
        }
        assert!(nuzzled);

        // 3. Dropping far away lands cleanly without freezing and does not trigger a couple scene.
        director.abort_for_user_action(&mut actors);
        actors[0].on_drag_start();
        actors[0].on_drag_move(100.0, rest_y - 140.0);
        actors[0].on_drag_end();
        assert!(!director.on_drag_released(&mut actors, WA));

        for step in 0..60 {
            let _ = director.update(&mut actors, &[], None, WA, 33, 10_000 + step * 33);
            if !actors[0].is_falling_from_drag() {
                break;
            }
        }
        assert!(!actors[0].is_falling_from_drag());
        assert!((actors[0].y - rest_y).abs() <= 0.5);
        assert!(director.active.is_none());
    }

    #[test]
    fn oshawott_pout_triggers_pout_comfort_and_tepig_approaches() {
        let mut director = DuoDirector::new(19);
        let mut actors = make_duo_actors();
        director.on_oshawott_pout(&mut actors, WA);
        assert_eq!(
            director.active.as_ref().unwrap().state,
            CoupleState::CouplePoutComfort
        );
        let _ = director.update(&mut actors, &[], None, WA, 100, 100);
        assert_eq!(actors[1].state, PetState::ScalchopPout);
    }

    #[test]
    fn duo_feed_clears_shared_food_instantly_and_swaps_to_share_snack() {
        let mut director = DuoDirector::new(23);
        let mut actors = make_duo_actors();
        director.trigger_duo_feed(&mut actors, WA);
        assert!(director.shared_food().is_some());

        let mut entered_snack = false;
        for step in 0..160 {
            let _ = director.update(&mut actors, &[], None, WA, 50, step * 50);
            if director.is_performing_couple() {
                assert_eq!(
                    director.active.as_ref().unwrap().state,
                    CoupleState::CoupleShareSnack
                );
                assert!(director.shared_food().is_none());
                entered_snack = true;
                break;
            }
        }
        assert!(entered_snack);
    }

    #[test]
    fn duo_sleep_loops_until_wake_and_calm_idle_triggers_lean_together() {
        let mut director = DuoDirector::new(29);
        let mut actors = make_duo_actors();
        let _ = director.toggle_duo_sleep(&mut actors, WA);
        for step in 0..250 {
            let _ = director.update(&mut actors, &[], None, WA, 100, step * 100);
        }
        assert!(director.is_performing_couple());
        assert_eq!(
            director.active.as_ref().unwrap().state,
            CoupleState::CoupleCuddleSleep
        );

        let wake = director.toggle_duo_sleep(&mut actors, WA);
        assert!(!director.is_performing_couple());
        assert_eq!(wake.len(), 2);

        // Simulate calm idle exceeding 120s.
        let _ = director.update(
            &mut actors,
            &[],
            None,
            WA,
            CALM_IDLE_TRIGGER_MS + 100,
            99999,
        );
        assert_eq!(
            director.active.as_ref().unwrap().state,
            CoupleState::CoupleLeanTogether
        );
    }
}
