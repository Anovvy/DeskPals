//! Squad interaction choreography, exclusive locking, fairness scheduler, and separation physics.

use crate::audio::SfxEvent;
use crate::fsm::{Facing, PetActor, PetTickEvent};
use crate::particles::ParticleKind;
use crate::taskbar::WorkArea;
use deskpals_core::pet::{PetId, PetState};

const SPRITE_SIZE: i32 = 128;
const APPROACH_TIMEOUT_MS: u32 = 7000;
const DEFAULT_PERFORM_MS: u32 = 3400;
const PARADE_PERFORM_MS: u32 = 6500;
const GLOBAL_COOLDOWN_MIN_MS: u32 = 18_000;
const GLOBAL_COOLDOWN_MAX_MS: u32 = 30_000;
const TIER2_INTERVAL_MIN_MS: u32 = 180_000;
const TIER2_INTERVAL_MAX_MS: u32 = 300_000;
const TIER3_QUIET_MIN_MS: u32 = 480_000;
const TIER3_QUIET_MAX_MS: u32 = 720_000;
const TIER3_PARADE_MIN_MS: u32 = 720_000;
const TIER3_PARADE_MAX_MS: u32 = 1_200_000;
const STAGE_SEPARATION_BUFFER_PX: f32 = 120.0;
const SOFT_SEPARATION_MIN_PX: f32 = 96.0;
const KAKAK_MAX_TURTLE_TRAVEL_PX: f32 = 220.0;
const DUET_PARTNER_OFFSET_PX: f32 = 104.0;

/// All choreographed Squad scenes across the 3 fairness tiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SquadScene {
    // Tier 1: Core 7 Friendship Easter Eggs
    SiblingBanter,
    WiseAdvice,
    BroHangout,
    CalmOverthink,
    KepoSpying,
    OneSidedCrush,
    SilentSignal,
    // Tier 2: Reliable Backup Intervention
    ReliableBackup,
    // Tier 3: Rare Special Moments
    QuietStrength,
    SquadParade,
}

impl SquadScene {
    /// Canonical list of all 7 Tier 1 core friendship scenes.
    pub const TIER1_CORE: [Self; 7] = [
        Self::SiblingBanter,
        Self::WiseAdvice,
        Self::BroHangout,
        Self::CalmOverthink,
        Self::KepoSpying,
        Self::OneSidedCrush,
        Self::SilentSignal,
    ];

    /// Priority level used for arbitration (`User > Tier3 > Tier2 > Tier1`).
    pub const fn priority(&self) -> ScenePriority {
        match self {
            Self::QuietStrength | Self::SquadParade => ScenePriority::Tier3Rare,
            Self::ReliableBackup => ScenePriority::Tier2Backup,
            _ => ScenePriority::Tier1Normal,
        }
    }

    /// Pets locked exclusively by this scene.
    pub fn participants(&self) -> &'static [PetId] {
        match self {
            Self::SiblingBanter => &[PetId::Kitten, PetId::BlackDog],
            Self::WiseAdvice => &[PetId::BrazilTurtle, PetId::Kitten],
            Self::BroHangout => &[PetId::Kitten, PetId::FatCat],
            Self::CalmOverthink => &[PetId::Kitten, PetId::Nemo],
            Self::KepoSpying => &[PetId::Nemo, PetId::Kitten],
            Self::OneSidedCrush => &[PetId::FatCat, PetId::Nemo],
            Self::SilentSignal => &[PetId::BlackCat, PetId::Kitten],
            Self::ReliableBackup => &[PetId::BlackCat, PetId::Nemo],
            Self::QuietStrength => &[PetId::BrazilTurtle, PetId::BlackCat],
            Self::SquadParade => &PetId::ALL,
        }
    }
}

/// 4-level arbitration priority (`User > Tier 3 > Tier 2 > Tier 1`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[allow(dead_code)]
pub enum ScenePriority {
    Tier1Normal = 1,
    Tier2Backup = 2,
    Tier3Rare = 3,
    UserTrigger = 4,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScenePhase {
    Approach,
    Perform,
}

/// Active exclusive `InteractionLock` held by `SquadDirector`.
#[derive(Debug, Clone)]
pub struct ActiveScene {
    pub scene: SquadScene,
    pub phase: ScenePhase,
    pub phase_elapsed_ms: u32,
    pub phase_limit_ms: u32,
    pub stage_targets: Vec<(PetId, f32)>,
    pub fx_beat_emitted: bool,
    pub parade_dir: f32,
}

/// Fisher-Yates shuffle bag guaranteeing zero back-to-back repeats across reshuffles.
#[derive(Debug, Clone)]
pub struct ShuffleBag {
    items: Vec<SquadScene>,
    cursor: usize,
    last_drawn: Option<SquadScene>,
    rng: u32,
}

impl ShuffleBag {
    /// Creates a new shuffled Tier 1 fairness bag seeded deterministically.
    pub fn new(seed: u32) -> Self {
        let mut bag = Self {
            items: SquadScene::TIER1_CORE.to_vec(),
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
        // Prevent consecutive repeat across bag boundary.
        if let Some(prev) = self.last_drawn {
            if n > 1 && self.items[0] == prev {
                self.items.swap(0, 1);
            }
        }
        self.cursor = 0;
    }

    /// Draws the next core Tier 1 scene with no immediate back-to-back repeats.
    pub fn draw(&mut self) -> SquadScene {
        if self.cursor >= self.items.len() {
            self.reshuffle();
        }
        let picked = self.items[self.cursor];
        self.cursor += 1;
        self.last_drawn = Some(picked);
        picked
    }
}

/// Computes *Coming to Kakak* stage positions `(turtle_target_x, partner_target_x)` so slow
/// `BrazilTurtle` moves at most `220 px` while the faster partner walks to her side.
pub fn compute_kakak_stage(turtle_x: f32, partner_x: f32, work_area: WorkArea) -> (f32, f32) {
    let min_x = work_area.left as f32;
    let max_x = (work_area.right - SPRITE_SIZE).max(work_area.left) as f32;

    let raw_turtle_target = if (partner_x - turtle_x).abs() <= KAKAK_MAX_TURTLE_TRAVEL_PX {
        let mid = (turtle_x + partner_x) * 0.5;
        mid.clamp(
            turtle_x - KAKAK_MAX_TURTLE_TRAVEL_PX,
            turtle_x + KAKAK_MAX_TURTLE_TRAVEL_PX,
        )
    } else {
        // Turtle stays anchored near her spot (tiny polite step <= 64 px toward partner).
        let dir = (partner_x - turtle_x).signum();
        turtle_x + dir * 48.0
    };

    let turtle_target = raw_turtle_target.clamp(min_x, max_x);
    let side_sign = if partner_x >= turtle_target {
        1.0
    } else {
        -1.0
    };
    let mut partner_target = turtle_target + side_sign * DUET_PARTNER_OFFSET_PX;
    if partner_target < min_x || partner_target > max_x {
        partner_target = (turtle_target - side_sign * DUET_PARTNER_OFFSET_PX).clamp(min_x, max_x);
    }

    (turtle_target, partner_target)
}

/// Coordinates exclusive Squad scenes, fairness timers, user preemption, and soft separation.
#[derive(Debug)]
pub struct SquadDirector {
    pub active: Option<ActiveScene>,
    pub shuffle_bag: ShuffleBag,
    pub global_cooldown_ms: u32,
    pub tier2_countdown_ms: u32,
    pub quiet_strength_countdown_ms: u32,
    pub parade_countdown_ms: u32,
    rng: u32,
}

impl SquadDirector {
    /// Creates a `SquadDirector` ready to arbitrate all 6 pets after Squad Terminal Leap.
    pub fn new(seed: u32) -> Self {
        let mut director = Self {
            active: None,
            shuffle_bag: ShuffleBag::new(seed.wrapping_add(17)),
            global_cooldown_ms: 8_000,
            tier2_countdown_ms: 195_000,
            quiet_strength_countdown_ms: 510_000,
            parade_countdown_ms: 780_000,
            rng: seed.max(1),
        };
        // Prime randomized Tier 2 / Tier 3 initial intervals within spec ranges.
        director.tier2_countdown_ms =
            director.rand_range(TIER2_INTERVAL_MIN_MS, TIER2_INTERVAL_MAX_MS);
        director.quiet_strength_countdown_ms =
            director.rand_range(TIER3_QUIET_MIN_MS, TIER3_QUIET_MAX_MS);
        director.parade_countdown_ms =
            director.rand_range(TIER3_PARADE_MIN_MS, TIER3_PARADE_MAX_MS);
        director
    }

    fn next_rand(&mut self) -> u32 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x.max(1);
        x
    }

    fn rand_range(&mut self, min_inclusive: u32, max_inclusive: u32) -> u32 {
        if max_inclusive <= min_inclusive {
            return min_inclusive;
        }
        let span = max_inclusive - min_inclusive + 1;
        min_inclusive + (self.next_rand() % span)
    }

    /// Returns true if `pet_id` is currently holding an exclusive scene lock.
    pub fn is_locked(&self, pet_id: PetId) -> bool {
        self.active
            .as_ref()
            .is_some_and(|scene| scene.scene.participants().contains(&pet_id))
    }

    /// Immediately aborts an active scene if the user interacts with one of its participants.
    pub fn abort_for_user_action(&mut self, pet_id: PetId) {
        if self.is_locked(pet_id) {
            self.active = None;
            self.global_cooldown_ms =
                self.rand_range(GLOBAL_COOLDOWN_MIN_MS, GLOBAL_COOLDOWN_MAX_MS);
        }
    }

    /// Aborts any active Squad scene unconditionally (used for FeedAll / ToggleSleep).
    pub fn abort_all(&mut self) {
        if self.active.take().is_some() {
            self.global_cooldown_ms =
                self.rand_range(GLOBAL_COOLDOWN_MIN_MS, GLOBAL_COOLDOWN_MAX_MS);
        }
    }

    /// Triggers Squad Feeding Frenzy across all 6 actors with spaced food targets.
    pub fn trigger_squad_feed(&mut self, actors: &mut [PetActor], work_area: WorkArea) {
        self.abort_all();
        if actors.is_empty() {
            return;
        }
        let center_x = work_area.left as f32 + (work_area.width() - SPRITE_SIZE) as f32 * 0.5;
        let count = actors.len() as f32;
        for (idx, actor) in actors.iter_mut().enumerate() {
            let offset = (idx as f32 - (count - 1.0) * 0.5) * 96.0;
            actor.drop_food_at(center_x + offset);
        }
    }

    /// Toggles Squad Sleep across all 6 pets, gathering them softly at corner cuddle spots.
    pub fn toggle_squad_sleep(
        &mut self,
        actors: &mut [PetActor],
        work_area: WorkArea,
    ) -> Vec<PetTickEvent> {
        self.abort_all();
        let mut events = Vec::new();
        let any_awake = actors
            .iter()
            .any(|a| a.state != PetState::Sleep && !a.is_user_busy());

        if !any_awake {
            for actor in actors.iter_mut() {
                events.extend(actor.wake_up());
            }
            return events;
        }

        let left_anchor = (work_area.left + 28) as f32;
        let right_anchor = (work_area.right - SPRITE_SIZE - 28).max(work_area.left) as f32;

        for (idx, actor) in actors.iter_mut().enumerate() {
            let group_slot = (idx / 2) as f32 * 52.0;
            let target_x = if idx.is_multiple_of(2) {
                left_anchor + group_slot
            } else {
                right_anchor - group_slot
            };
            actor.begin_sleep_at(target_x);
        }
        events
    }

    /// Advances active choreography, schedules fair scenes, and applies 56px soft separation.
    pub fn update(
        &mut self,
        actors: &mut [PetActor],
        in_flight: &[PetId],
        dt_ms: u32,
        now_ms: u64,
    ) -> Vec<PetTickEvent> {
        let mut events = Vec::new();

        self.global_cooldown_ms = self.global_cooldown_ms.saturating_sub(dt_ms);
        self.tier2_countdown_ms = self.tier2_countdown_ms.saturating_sub(dt_ms);
        self.quiet_strength_countdown_ms = self.quiet_strength_countdown_ms.saturating_sub(dt_ms);
        self.parade_countdown_ms = self.parade_countdown_ms.saturating_sub(dt_ms);

        // If any participant entered a user-busy state, abort scene immediately (`User > All`).
        if let Some(active) = &self.active {
            let interrupted = active.scene.participants().iter().any(|pid| {
                in_flight.contains(pid)
                    || actors
                        .iter()
                        .find(|a| a.pet_id == *pid)
                        .is_none_or(PetActor::is_user_busy)
            });
            if interrupted {
                self.abort_all();
            }
        }

        // Advance active scene, or attempt to start a ready scene if global cooldown elapsed.
        if self.active.is_some() {
            self.step_active_scene(actors, dt_ms, &mut events);
        } else if self.global_cooldown_ms == 0 && actors.len() >= 2 {
            self.try_start_next_scene(actors, in_flight);
        }

        // Update unlocked autonomous actors normally and keep unlocked wanderers softly separated.
        for actor in actors.iter_mut() {
            if !in_flight.contains(&actor.pet_id) && !self.is_locked(actor.pet_id) {
                events.extend(actor.update(dt_ms, now_ms));
            }
        }
        self.apply_soft_separation(actors, in_flight);

        events
    }

    fn try_start_next_scene(&mut self, actors: &[PetActor], in_flight: &[PetId]) {
        // Respect arbitration priority: Tier 3 > Tier 2 > Tier 1.
        let mut candidates = Vec::new();
        if self.parade_countdown_ms == 0 {
            candidates.push(SquadScene::SquadParade);
        }
        if self.quiet_strength_countdown_ms == 0 {
            candidates.push(SquadScene::QuietStrength);
        }
        if self.tier2_countdown_ms == 0 {
            candidates.push(SquadScene::ReliableBackup);
        }
        candidates.sort_by_key(|s| std::cmp::Reverse(s.priority()));

        // Fall back to Tier 1 fairness shuffle bag if no higher-priority timer is due.
        let picked = if let Some(scene) = candidates
            .into_iter()
            .find(|s| self.participants_ready(*s, actors, in_flight))
        {
            match scene {
                SquadScene::ReliableBackup => {
                    self.tier2_countdown_ms =
                        self.rand_range(TIER2_INTERVAL_MIN_MS, TIER2_INTERVAL_MAX_MS);
                }
                SquadScene::QuietStrength => {
                    self.quiet_strength_countdown_ms =
                        self.rand_range(TIER3_QUIET_MIN_MS, TIER3_QUIET_MAX_MS);
                }
                SquadScene::SquadParade => {
                    self.parade_countdown_ms =
                        self.rand_range(TIER3_PARADE_MIN_MS, TIER3_PARADE_MAX_MS);
                }
                _ => {}
            }
            scene
        } else {
            let core_pick = self.shuffle_bag.draw();
            if !self.participants_ready(core_pick, actors, in_flight) {
                return;
            }
            core_pick
        };

        let stage_targets = build_stage_targets(picked, actors);
        let limit_ms = match picked {
            SquadScene::SquadParade => PARADE_PERFORM_MS,
            _ => APPROACH_TIMEOUT_MS,
        };
        self.active = Some(ActiveScene {
            scene: picked,
            phase: if picked == SquadScene::SquadParade {
                ScenePhase::Perform
            } else {
                ScenePhase::Approach
            },
            phase_elapsed_ms: 0,
            phase_limit_ms: limit_ms,
            stage_targets,
            fx_beat_emitted: false,
            parade_dir: if self.next_rand().is_multiple_of(2) {
                1.0
            } else {
                -1.0
            },
        });
    }

    fn participants_ready(
        &self,
        scene: SquadScene,
        actors: &[PetActor],
        in_flight: &[PetId],
    ) -> bool {
        scene.participants().iter().all(|pid| {
            !in_flight.contains(pid)
                && actors
                    .iter()
                    .find(|a| a.pet_id == *pid)
                    .is_some_and(|a| !a.is_user_busy())
        })
    }

    fn step_active_scene(
        &mut self,
        actors: &mut [PetActor],
        dt_ms: u32,
        events: &mut Vec<PetTickEvent>,
    ) {
        let Some(mut active) = self.active.take() else {
            return;
        };
        active.phase_elapsed_ms = active.phase_elapsed_ms.saturating_add(dt_ms);

        match active.phase {
            ScenePhase::Approach => {
                let mut all_arrived = true;
                for (pid, target_x) in &active.stage_targets {
                    if let Some(actor) = actors.iter_mut().find(|a| a.pet_id == *pid) {
                        let speed_mult = if *pid == PetId::BlackDog || *pid == PetId::Nemo {
                            1.35
                        } else {
                            1.1
                        };
                        let arrived =
                            actor.step_scripted_walk_toward(*target_x, speed_mult, dt_ms, false);
                        if !arrived {
                            all_arrived = false;
                        }
                    }
                }

                if all_arrived {
                    active.phase = ScenePhase::Perform;
                    active.phase_elapsed_ms = 0;
                    active.phase_limit_ms = DEFAULT_PERFORM_MS;
                    apply_perform_poses(active.scene, actors, events);
                    active.fx_beat_emitted = true;
                    self.active = Some(active);
                } else if active.phase_elapsed_ms >= APPROACH_TIMEOUT_MS {
                    // Timeout safeguard: release locks cleanly and cool down.
                    for (pid, _) in &active.stage_targets {
                        if let Some(actor) = actors.iter_mut().find(|a| a.pet_id == *pid) {
                            actor.set_scripted_state(PetState::Idle, actor.facing);
                        }
                    }
                    self.global_cooldown_ms =
                        self.rand_range(GLOBAL_COOLDOWN_MIN_MS, GLOBAL_COOLDOWN_MAX_MS);
                } else {
                    self.active = Some(active);
                }
            }
            ScenePhase::Perform => {
                if active.scene == SquadScene::SquadParade {
                    let facing = if active.parade_dir >= 0.0 {
                        Facing::Right
                    } else {
                        Facing::Left
                    };
                    for actor in actors.iter_mut() {
                        let march_state = if actor.aquatic {
                            PetState::Swim
                        } else {
                            PetState::Walk
                        };
                        actor.set_scripted_state(march_state, facing);
                        let target = actor.x + active.parade_dir * 42.0;
                        let _ = actor.step_scripted_walk_toward(target, 1.15, dt_ms, false);
                    }
                    if !active.fx_beat_emitted {
                        if let Some(leader) = actors.first() {
                            events.push(PetTickEvent::EmitParticle(
                                ParticleKind::FxLaugh,
                                leader.x + 32.0,
                                leader.y - 6.0,
                            ));
                            events.push(PetTickEvent::PlaySfx(SfxEvent::Happy));
                        }
                        active.fx_beat_emitted = true;
                    }
                } else {
                    for pid in active.scene.participants() {
                        if let Some(actor) = actors.iter_mut().find(|a| a.pet_id == *pid) {
                            actor.advance_visuals_only(dt_ms);
                        }
                    }
                }

                if active.phase_elapsed_ms >= active.phase_limit_ms {
                    for pid in active.scene.participants() {
                        if let Some(actor) = actors.iter_mut().find(|a| a.pet_id == *pid) {
                            actor.set_scripted_state(PetState::Idle, actor.facing);
                        }
                    }
                    self.global_cooldown_ms =
                        self.rand_range(GLOBAL_COOLDOWN_MIN_MS, GLOBAL_COOLDOWN_MAX_MS);
                } else {
                    self.active = Some(active);
                }
            }
        }
    }

    fn apply_soft_separation(&self, actors: &mut [PetActor], in_flight: &[PetId]) {
        let len = actors.len();
        for i in 0..len {
            for j in (i + 1)..len {
                let id_a = actors[i].pet_id;
                let id_b = actors[j].pet_id;
                if in_flight.contains(&id_a)
                    || in_flight.contains(&id_b)
                    || self.is_locked(id_a)
                    || self.is_locked(id_b)
                    || actors[i].is_user_busy()
                    || actors[j].is_user_busy()
                {
                    continue;
                }
                let dx = actors[j].x - actors[i].x;
                if dx.abs() < SOFT_SEPARATION_MIN_PX {
                    let nudge = (SOFT_SEPARATION_MIN_PX - dx.abs()) * 0.12;
                    let push = if dx >= 0.0 { nudge } else { -nudge };
                    let wa_a = actors[i].work_area;
                    let wa_b = actors[j].work_area;
                    actors[i].x =
                        wa_a.clamp_x((actors[i].x - push).round() as i32, SPRITE_SIZE) as f32;
                    actors[j].x =
                        wa_b.clamp_x((actors[j].x + push).round() as i32, SPRITE_SIZE) as f32;
                }
            }
        }
    }
}

fn build_stage_targets(scene: SquadScene, actors: &[PetActor]) -> Vec<(PetId, f32)> {
    let participants = scene.participants();
    if participants.len() != 2 || actors.is_empty() {
        return Vec::new();
    }
    let wa = actors[0].work_area;
    let first_id = participants[0];
    let second_id = participants[1];
    let first_x = actors
        .iter()
        .find(|a| a.pet_id == first_id)
        .map_or(wa.left as f32 + 240.0, |a| a.x);
    let second_x = actors
        .iter()
        .find(|a| a.pet_id == second_id)
        .map_or(wa.left as f32 + 320.0, |a| a.x);

    if first_id == PetId::BrazilTurtle || second_id == PetId::BrazilTurtle {
        let (turtle_x, partner_x, partner_id) = if first_id == PetId::BrazilTurtle {
            (first_x, second_x, second_id)
        } else {
            (second_x, first_x, first_id)
        };
        let (turtle_target, partner_target) = compute_kakak_stage(turtle_x, partner_x, wa);
        return vec![
            (PetId::BrazilTurtle, turtle_target),
            (partner_id, partner_target),
        ];
    }

    // Standard duet stage: center between the two, pushed away from bystander pets by ~80 px.
    let mut center_x = (first_x + second_x) * 0.5;
    for bystander in actors {
        if bystander.pet_id != first_id
            && bystander.pet_id != second_id
            && (bystander.x - center_x).abs() < STAGE_SEPARATION_BUFFER_PX
        {
            let shift = if center_x >= bystander.x {
                STAGE_SEPARATION_BUFFER_PX
            } else {
                -STAGE_SEPARATION_BUFFER_PX
            };
            center_x += shift;
            break;
        }
    }

    let min_center = wa.left as f32 + DUET_PARTNER_OFFSET_PX * 0.5;
    let max_center = (wa.right - SPRITE_SIZE).max(wa.left) as f32 - DUET_PARTNER_OFFSET_PX * 0.5;
    center_x = center_x.clamp(min_center, max_center.max(min_center));

    let half = DUET_PARTNER_OFFSET_PX * 0.5;
    let left_target = wa.clamp_x((center_x - half).round() as i32, SPRITE_SIZE) as f32;
    let right_target = wa.clamp_x((center_x + half).round() as i32, SPRITE_SIZE) as f32;

    if first_x <= second_x {
        vec![(first_id, left_target), (second_id, right_target)]
    } else {
        vec![(first_id, right_target), (second_id, left_target)]
    }
}

fn face_each_other(a: &mut PetActor, b_x: f32) -> Facing {
    if b_x >= a.x {
        Facing::Right
    } else {
        Facing::Left
    }
}

fn apply_perform_poses(scene: SquadScene, actors: &mut [PetActor], events: &mut Vec<PetTickEvent>) {
    let participants = scene.participants();
    if participants.len() != 2 {
        return;
    }
    let id_a = participants[0];
    let id_b = participants[1];
    let Some(pos_a) = actors.iter().find(|a| a.pet_id == id_a).map(|a| (a.x, a.y)) else {
        return;
    };
    let Some(pos_b) = actors.iter().find(|a| a.pet_id == id_b).map(|a| (a.x, a.y)) else {
        return;
    };

    let (state_a, state_b, fx_a, fx_b, sfx) = match scene {
        SquadScene::SiblingBanter => (
            PetState::PrankPoke,
            PetState::GoofyLaugh,
            ParticleKind::FxLaugh,
            ParticleKind::FxLaugh,
            SfxEvent::Happy,
        ),
        SquadScene::WiseAdvice => (
            PetState::WiseComfort,
            PetState::ComfortTalk,
            ParticleKind::FxWarmGlow,
            ParticleKind::FxChatBubble,
            SfxEvent::Special,
        ),
        SquadScene::BroHangout => (
            PetState::BroVibe,
            PetState::BroChill,
            ParticleKind::FxChatBubble,
            ParticleKind::FxWarmGlow,
            SfxEvent::Happy,
        ),
        SquadScene::CalmOverthink => (
            PetState::ComfortTalk,
            PetState::Overthink,
            ParticleKind::FxLightbulb,
            ParticleKind::FxOverthinkSpiral,
            SfxEvent::Happy,
        ),
        SquadScene::KepoSpying => (
            PetState::KepoPeek,
            PetState::PlayBat,
            ParticleKind::FxQuestion,
            ParticleKind::Heart,
            SfxEvent::Happy,
        ),
        SquadScene::OneSidedCrush => (
            PetState::LoveStruck,
            PetState::KepoPeek,
            ParticleKind::FxHeartEyes,
            ParticleKind::FxQuestion,
            SfxEvent::Special,
        ),
        SquadScene::SilentSignal => (
            PetState::WarmChat,
            PetState::BroVibe,
            ParticleKind::FxChatBubble,
            ParticleKind::FxWarmGlow,
            SfxEvent::Special,
        ),
        SquadScene::ReliableBackup => (
            PetState::ReliableSide,
            PetState::Overthink,
            ParticleKind::FxBlueAlert,
            ParticleKind::FxWarmGlow,
            SfxEvent::Special,
        ),
        SquadScene::QuietStrength => (
            PetState::QuietSigh,
            PetState::ReliableSide,
            ParticleKind::FxTinyCloud,
            ParticleKind::FxWarmGlow,
            SfxEvent::Special,
        ),
        SquadScene::SquadParade => return,
    };

    if let Some(a) = actors.iter_mut().find(|a| a.pet_id == id_a) {
        let facing = face_each_other(a, pos_b.0);
        a.set_scripted_state(state_a, facing);
    }
    if let Some(b) = actors.iter_mut().find(|a| a.pet_id == id_b) {
        let facing = face_each_other(b, pos_a.0);
        b.set_scripted_state(state_b, facing);
    }

    events.push(PetTickEvent::EmitParticle(
        fx_a,
        pos_a.0 + 64.0,
        pos_a.1 - 4.0,
    ));
    events.push(PetTickEvent::EmitParticle(
        fx_b,
        pos_b.0 + 64.0,
        pos_b.1 - 4.0,
    ));
    events.push(PetTickEvent::PlaySfx(sfx));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_work_area() -> WorkArea {
        WorkArea {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1032,
        }
    }

    fn make_squad_actors(wa: WorkArea) -> Vec<PetActor> {
        PetId::ALL
            .iter()
            .enumerate()
            .map(|(i, &pid)| {
                let speed = if pid == PetId::BrazilTurtle {
                    20.0
                } else {
                    52.0
                };
                let mut actor = PetActor::new(pid, wa, speed, pid.is_aquatic(), 0, None);
                actor.x = 200.0 + (i as f32) * 160.0;
                actor
            })
            .collect()
    }

    #[test]
    fn shuffle_bag_prevents_back_to_back_repeats_across_reshuffles() {
        let mut bag = ShuffleBag::new(42);
        let mut prev = bag.draw();
        for _ in 0..100 {
            let next = bag.draw();
            assert_ne!(next, prev, "shuffle bag repeated scene back-to-back");
            prev = next;
        }
    }

    #[test]
    fn coming_to_kakak_bounds_turtle_travel_to_at_most_220_px() {
        let wa = test_work_area();
        for (turtle_x, partner_x) in [(120.0, 1650.0), (1600.0, 100.0), (500.0, 620.0)] {
            let (turtle_target, partner_target) = compute_kakak_stage(turtle_x, partner_x, wa);
            assert!(
                (turtle_target - turtle_x).abs() <= KAKAK_MAX_TURTLE_TRAVEL_PX,
                "turtle walked farther than 220px"
            );
            assert!(
                (partner_target - turtle_target).abs() <= DUET_PARTNER_OFFSET_PX + 1.0,
                "partner must walk up beside turtle"
            );
        }
    }

    #[test]
    fn approach_timeout_releases_exclusive_lock_after_7_seconds() {
        let wa = test_work_area();
        let mut actors = make_squad_actors(wa);
        // Place participants far apart with slow speed so approach exceeds 7s.
        actors[0].x = 40.0;
        actors[5].x = 1750.0;
        for actor in &mut actors {
            actor.walk_speed = 15.0;
        }

        let mut director = SquadDirector::new(9);
        director.active = Some(ActiveScene {
            scene: SquadScene::SiblingBanter,
            phase: ScenePhase::Approach,
            phase_elapsed_ms: 0,
            phase_limit_ms: APPROACH_TIMEOUT_MS,
            stage_targets: vec![(PetId::Kitten, 900.0), (PetId::BlackDog, 840.0)],
            fx_beat_emitted: false,
            parade_dir: 1.0,
        });

        for step in 0..71 {
            director.update(&mut actors, &[], 100, step * 100);
        }

        assert!(director.active.is_none(), "expected 7s approach timeout");
        assert!(director.global_cooldown_ms >= GLOBAL_COOLDOWN_MIN_MS);
    }

    #[test]
    fn user_action_preempts_active_squad_lock_immediately() {
        let wa = test_work_area();
        let mut actors = make_squad_actors(wa);
        let mut director = SquadDirector::new(5);
        director.active = Some(ActiveScene {
            scene: SquadScene::CalmOverthink,
            phase: ScenePhase::Perform,
            phase_elapsed_ms: 500,
            phase_limit_ms: DEFAULT_PERFORM_MS,
            stage_targets: vec![(PetId::Kitten, 400.0), (PetId::Nemo, 460.0)],
            fx_beat_emitted: true,
            parade_dir: 1.0,
        });

        assert!(director.is_locked(PetId::Nemo));
        actors[3].on_drag_start();
        director.update(&mut actors, &[], 33, 533);
        assert!(director.active.is_none());
        assert!(!director.is_locked(PetId::Nemo));
    }

    #[test]
    fn scene_priority_orders_user_above_tiers() {
        assert!(ScenePriority::UserTrigger > ScenePriority::Tier3Rare);
        assert!(ScenePriority::Tier3Rare > ScenePriority::Tier2Backup);
        assert!(ScenePriority::Tier2Backup > ScenePriority::Tier1Normal);
        assert_eq!(SquadScene::SquadParade.priority(), ScenePriority::Tier3Rare);
        assert_eq!(
            SquadScene::ReliableBackup.priority(),
            ScenePriority::Tier2Backup
        );
        assert_eq!(
            SquadScene::SiblingBanter.priority(),
            ScenePriority::Tier1Normal
        );
    }
}
