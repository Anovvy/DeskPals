//! Parabolic Terminal Leap choreography for single and 6-pet Squad spawns.

use crate::taskbar::{leap_origin, pet_resting_y, WorkArea};
use deskpals_core::ipc::TerminalRect;
use deskpals_core::pet::PetId;

/// Canonical staggered Squad launch order from terminal exit portal (`200ms` step).
pub const SQUAD_LEAP_ORDER: [PetId; 6] = [
    PetId::Kitten,
    PetId::BlackCat,
    PetId::BlackDog,
    PetId::Nemo,
    PetId::FatCat,
    PetId::BrazilTurtle,
];

/// Canonical staggered Duo launch order (`220ms` step).
pub const DUO_LEAP_ORDER: [PetId; 2] = [PetId::Tepig, PetId::Oshawott];

const SQUAD_STAGGER_MS: u32 = 200;
const DUO_STAGGER_MS: u32 = 220;
const SINGLE_LEAP_DURATION_MS: u32 = 520;
const SQUAD_LEAP_DURATION_MS: u32 = 420;
const DUO_LEAP_DURATION_MS: u32 = 460;
const SQUAD_SPREAD_SPACING_PX: i32 = 128;
const DUO_LANDING_HALF_OFFSET_PX: i32 = 72;

/// Active parabolic trajectory for one pet jumping out of the terminal portal.
#[derive(Debug, Clone)]
pub struct LeapTrajectory {
    pub pet_id: PetId,
    pub delay_remaining_ms: u32,
    pub elapsed_ms: u32,
    pub duration_ms: u32,
    pub start_x: f32,
    pub start_y: f32,
    pub end_x: f32,
    pub end_y: f32,
    pub arc_peak_px: f32,
    pub started: bool,
    pub landed: bool,
}

impl LeapTrajectory {
    /// Returns true once the pet has launched from the portal and not yet touched down.
    pub const fn is_in_flight(&self) -> bool {
        self.started && !self.landed
    }

    /// Computes the current screen `(x, y)` coordinate along the quadratic parabolic arc.
    pub fn position(&self) -> (i32, i32) {
        let t = if self.duration_ms == 0 {
            1.0
        } else {
            (self.elapsed_ms as f32 / self.duration_ms as f32).clamp(0.0, 1.0)
        };
        let x = self.start_x + (self.end_x - self.start_x) * t;
        let linear_y = self.start_y + (self.end_y - self.start_y) * t;
        let arc_lift = 4.0 * t * (1.0 - t) * self.arc_peak_px;
        let y = linear_y - arc_lift;
        (x.round() as i32, y.round() as i32)
    }

    /// Advances the leap timer by `dt_ms`, returning `(just_started, just_landed)`.
    pub fn advance(&mut self, dt_ms: u32) -> (bool, bool) {
        if self.landed {
            return (false, false);
        }

        let mut just_started = false;
        let mut remaining = dt_ms;

        if !self.started {
            if remaining < self.delay_remaining_ms {
                self.delay_remaining_ms -= remaining;
                return (false, false);
            }
            remaining -= self.delay_remaining_ms;
            self.delay_remaining_ms = 0;
            self.started = true;
            just_started = true;
        }

        self.elapsed_ms = (self.elapsed_ms + remaining).min(self.duration_ms);
        let just_landed = self.elapsed_ms >= self.duration_ms;
        if just_landed {
            self.landed = true;
        }

        (just_started, just_landed)
    }
}

/// Builds a single-pet Terminal Leap trajectory from the bottom edge of `terminal`.
pub fn build_single_leap(
    pet_id: PetId,
    work_area: WorkArea,
    terminal: TerminalRect,
    sprite_size: i32,
    hover_height_px: u16,
) -> LeapTrajectory {
    let origin = leap_origin(work_area, terminal, sprite_size, sprite_size);
    let end_x = work_area.clamp_x(origin.0 + 110, sprite_size);
    let end_y = pet_resting_y(work_area, sprite_size, pet_id.is_aquatic(), hover_height_px);

    LeapTrajectory {
        pet_id,
        delay_remaining_ms: 0,
        elapsed_ms: 0,
        duration_ms: SINGLE_LEAP_DURATION_MS,
        start_x: origin.0 as f32,
        start_y: origin.1 as f32,
        end_x: end_x as f32,
        end_y: end_y as f32,
        arc_peak_px: 165.0,
        started: true,
        landed: false,
    }
}

/// Builds 6 staggered parabolic trajectories ordered by [`SQUAD_LEAP_ORDER`].
pub fn build_squad_leaps<F>(
    work_area: WorkArea,
    terminal: TerminalRect,
    sprite_size: i32,
    hover_height_fn: F,
) -> Vec<LeapTrajectory>
where
    F: Fn(PetId) -> u16,
{
    let origin = leap_origin(work_area, terminal, sprite_size, sprite_size);
    let total = SQUAD_LEAP_ORDER.len() as i32;
    let center_shift = (total - 1) as f32 / 2.0;

    SQUAD_LEAP_ORDER
        .iter()
        .enumerate()
        .map(|(idx, &pet_id)| {
            let offset_px =
                ((idx as f32 - center_shift) * SQUAD_SPREAD_SPACING_PX as f32).round() as i32;
            let end_x = work_area.clamp_x(origin.0 + offset_px, sprite_size);
            let end_y = pet_resting_y(
                work_area,
                sprite_size,
                pet_id.is_aquatic(),
                hover_height_fn(pet_id),
            );
            let delay_ms = (idx as u32) * SQUAD_STAGGER_MS;
            let arc_peak = 120.0 + ((idx % 3) as f32) * 18.0;

            LeapTrajectory {
                pet_id,
                delay_remaining_ms: delay_ms,
                elapsed_ms: 0,
                duration_ms: SQUAD_LEAP_DURATION_MS,
                start_x: origin.0 as f32,
                start_y: origin.1 as f32,
                end_x: end_x as f32,
                end_y: end_y as f32,
                arc_peak_px: arc_peak,
                started: delay_ms == 0,
                landed: false,
            }
        })
        .collect()
}

/// Builds 2 staggered parabolic trajectories for the hidden Duo pair (`tepig` left, `oshawott` right).
pub fn build_duo_leaps(
    work_area: WorkArea,
    terminal: TerminalRect,
    sprite_size: i32,
) -> Vec<LeapTrajectory> {
    let origin = leap_origin(work_area, terminal, sprite_size, sprite_size);
    let end_y = pet_resting_y(work_area, sprite_size, false, 0);

    DUO_LEAP_ORDER
        .iter()
        .enumerate()
        .map(|(idx, &pet_id)| {
            let offset_px = if idx == 0 {
                -DUO_LANDING_HALF_OFFSET_PX
            } else {
                DUO_LANDING_HALF_OFFSET_PX
            };
            let end_x = work_area.clamp_x(origin.0 + offset_px, sprite_size);
            let delay_ms = (idx as u32) * DUO_STAGGER_MS;
            LeapTrajectory {
                pet_id,
                delay_remaining_ms: delay_ms,
                elapsed_ms: 0,
                duration_ms: DUO_LEAP_DURATION_MS,
                start_x: origin.0 as f32,
                start_y: origin.1 as f32,
                end_x: end_x as f32,
                end_y: end_y as f32,
                arc_peak_px: 145.0,
                started: delay_ms == 0,
                landed: false,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_work_area() -> WorkArea {
        WorkArea {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1032,
        }
    }

    fn sample_terminal() -> TerminalRect {
        TerminalRect {
            left: 500,
            top: 200,
            right: 1420,
            bottom: 720,
        }
    }

    #[test]
    fn single_leap_arcs_up_and_lands_on_resting_y() {
        let wa = sample_work_area();
        let term = sample_terminal();
        let mut leap = build_single_leap(PetId::Kitten, wa, term, 128, 0);

        let start_pos = leap.position();
        assert_eq!(start_pos, (leap.start_x as i32, leap.start_y as i32));

        let (_, landed_mid) = leap.advance(SINGLE_LEAP_DURATION_MS / 2);
        assert!(!landed_mid);
        let mid_pos = leap.position();
        let linear_mid_y = ((leap.start_y + leap.end_y) * 0.5).round() as i32;
        assert!(
            mid_pos.1 < linear_mid_y,
            "expected mid-leap arc ({}) above linear midpoint ({})",
            mid_pos.1,
            linear_mid_y
        );

        let (_, landed_end) = leap.advance(SINGLE_LEAP_DURATION_MS);
        assert!(landed_end);
        assert_eq!(leap.position(), (leap.end_x as i32, leap.end_y as i32));
    }

    #[test]
    fn squad_leaps_follow_staggered_order_and_nemo_aquatic_hover() {
        let wa = sample_work_area();
        let term = sample_terminal();
        let mut leaps = build_squad_leaps(
            wa,
            term,
            128,
            |pet_id| {
                if pet_id.is_aquatic() {
                    32
                } else {
                    0
                }
            },
        );

        assert_eq!(leaps.len(), 6);
        assert_eq!(
            leaps.iter().map(|l| l.pet_id).collect::<Vec<_>>(),
            SQUAD_LEAP_ORDER
        );
        assert_eq!(leaps[0].delay_remaining_ms, 0);
        assert!(leaps[0].started);
        assert_eq!(leaps[5].delay_remaining_ms, 1000);
        assert!(!leaps[5].started);

        let kitten_y = leaps[0].end_y;
        let nemo_y = leaps[3].end_y;
        assert_eq!(kitten_y - nemo_y, 32.0);

        // Spread landing positions remain distinct and clamped inside work area.
        for window in leaps.windows(2) {
            assert!(window[0].end_x < window[1].end_x);
            assert!(window[0].end_x >= wa.left as f32);
            assert!(window[1].end_x <= (wa.right - 128) as f32);
        }

        let (started_last, _) = leaps[5].advance(1000);
        assert!(started_last);
        assert!(leaps[5].is_in_flight());
    }

    #[test]
    fn duo_leaps_stagger_tepig_and_oshawott_side_by_side() {
        let wa = sample_work_area();
        let term = sample_terminal();
        let mut leaps = build_duo_leaps(wa, term, 128);
        assert_eq!(leaps.len(), 2);
        assert_eq!(leaps[0].pet_id, PetId::Tepig);
        assert_eq!(leaps[1].pet_id, PetId::Oshawott);
        assert!(leaps[0].started);
        assert!(!leaps[1].started);
        assert_eq!(leaps[1].delay_remaining_ms, DUO_STAGGER_MS);
        assert!(leaps[0].end_x < leaps[1].end_x);
        assert_eq!(leaps[0].end_y, leaps[1].end_y);

        let (started_second, _) = leaps[1].advance(DUO_STAGGER_MS);
        assert!(started_second);
        assert!(leaps[1].is_in_flight());
    }
}
