//! Crisp pixel-art particle overlay and procedural food sprite fallback.

use crate::blitter::RgbaFrame;
use deskpals_core::PetId;

/// Visual particle categories emitted by pet state changes and interactions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum ParticleKind {
    Zzz,
    Heart,
    Bubble,
    Dust,
    Portal,
    FxLaugh,
    FxWarmGlow,
    FxTinyCloud,
    FxLightbulb,
    FxHeartEyes,
    FxPoutPuff,
    FxOverthinkSpiral,
    FxQuestion,
    FxBlueAlert,
    FxChatBubble,
}

/// Active screen-space particle instance.
#[derive(Debug, Clone, PartialEq)]
pub struct Particle {
    pub kind: ParticleKind,
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub age_ms: u32,
    pub lifetime_ms: u32,
}

/// Manages active pixel particles and composites them onto overlay frames.
#[derive(Debug, Default)]
pub struct ParticleSystem {
    particles: Vec<Particle>,
    spawn_seq: u32,
}

impl ParticleSystem {
    /// Creates an empty particle system.
    pub fn new() -> Self {
        Self::default()
    }

    /// Spawns a new particle of `kind` at screen coordinates `(x, y)`.
    pub fn spawn(&mut self, kind: ParticleKind, x: f32, y: f32) {
        self.spawn_seq = self.spawn_seq.wrapping_add(1);
        let sway = if self.spawn_seq.is_multiple_of(2) {
            8.0
        } else {
            -8.0
        };
        let (vx, vy, lifetime_ms) = match kind {
            ParticleKind::Zzz => (sway, -22.0, 1500),
            ParticleKind::Heart => (sway * 0.8, -32.0, 1000),
            ParticleKind::Bubble => (sway * 0.6, -28.0, 1200),
            ParticleKind::Dust => (sway * 2.2, -14.0, 500),
            ParticleKind::Portal => (0.0, 0.0, 450),
            ParticleKind::FxLaugh => (sway * 1.1, -24.0, 950),
            ParticleKind::FxWarmGlow => (0.0, -10.0, 1300),
            ParticleKind::FxTinyCloud => (sway * 0.4, -8.0, 1400),
            ParticleKind::FxLightbulb => (0.0, -14.0, 1200),
            ParticleKind::FxHeartEyes => (sway * 0.5, -26.0, 1100),
            ParticleKind::FxPoutPuff => (sway * 1.4, -18.0, 950),
            ParticleKind::FxOverthinkSpiral => (0.0, -12.0, 1350),
            ParticleKind::FxQuestion => (0.0, -16.0, 1150),
            ParticleKind::FxBlueAlert => (0.0, -20.0, 900),
            ParticleKind::FxChatBubble => (sway * 0.3, -10.0, 1250),
        };
        self.particles.push(Particle {
            kind,
            x,
            y,
            vx,
            vy,
            age_ms: 0,
            lifetime_ms,
        });
    }

    /// Advances active particles by `dt_ms` and removes expired ones.
    pub fn update(&mut self, dt_ms: u32) {
        let dt_sec = dt_ms as f32 / 1000.0;
        for p in &mut self.particles {
            p.age_ms = p.age_ms.saturating_add(dt_ms);
            p.x += p.vx * dt_sec;
            p.y += p.vy * dt_sec;
        }
        self.particles.retain(|p| p.age_ms < p.lifetime_ms);
    }

    /// Returns the number of currently alive particles.
    #[allow(dead_code)]
    pub fn active_count(&self) -> usize {
        self.particles.len()
    }

    /// Returns the screen bounding box `(min_x, min_y, max_x, max_y)` of alive particles.
    pub fn bounding_rect(&self) -> Option<(i32, i32, i32, i32)> {
        let mut iter = self.particles.iter();
        let first = iter.next()?;
        let mut min_x = first.x.floor() as i32 - 6;
        let mut min_y = first.y.floor() as i32 - 6;
        let mut max_x = first.x.ceil() as i32 + 6;
        let mut max_y = first.y.ceil() as i32 + 6;
        for p in iter {
            min_x = min_x.min(p.x.floor() as i32 - 6);
            min_y = min_y.min(p.y.floor() as i32 - 6);
            max_x = max_x.max(p.x.ceil() as i32 + 6);
            max_y = max_y.max(p.y.ceil() as i32 + 6);
        }
        Some((min_x, min_y, max_x, max_y))
    }

    /// Composites all alive particles onto `canvas` relative to `canvas_origin`.
    pub fn composite_onto(
        &self,
        canvas: &mut RgbaFrame,
        canvas_origin_x: i32,
        canvas_origin_y: i32,
    ) {
        for p in &self.particles {
            let sprite = particle_sprite(p.kind);
            let local_x = p.x.round() as i32 - canvas_origin_x - (sprite.width as i32 / 2);
            let local_y = p.y.round() as i32 - canvas_origin_y - (sprite.height as i32 / 2);
            canvas.blit_over(&sprite, local_x, local_y);
        }
    }
}

fn particle_sprite(kind: ParticleKind) -> RgbaFrame {
    let (pattern, fg, hi): ([&str; 8], [u8; 4], [u8; 4]) = match kind {
        ParticleKind::Zzz => (
            [
                "........", ".FFFFFF.", "....FF..", "...FF...", "..FF....", ".FFFFFF.", "........",
                "........",
            ],
            [186, 230, 253, 240],
            [255, 255, 255, 255],
        ),
        ParticleKind::Heart => (
            [
                "........", ".FF..FF.", "FHHFFHHF", "FFFFFFFF", ".FFFFFF.", "..FFFF..", "...FF...",
                "........",
            ],
            [244, 63, 94, 255],
            [253, 164, 175, 255],
        ),
        ParticleKind::Bubble => (
            [
                "..FFFF..", ".FHHHHF.", "FH....FF", "F......F", "F......F", "FF....FF", ".FFFFFF.",
                "..FFFF..",
            ],
            [125, 211, 252, 220],
            [240, 249, 255, 255],
        ),
        ParticleKind::Dust => (
            [
                "........", "..FFFF..", ".FHHHHF.", "FFHHHHFF", ".FFFFFF.", "..FFFF..", "........",
                "........",
            ],
            [180, 174, 162, 200],
            [224, 218, 206, 220],
        ),
        ParticleKind::Portal => (
            [
                "..FFFF..", ".FHHHHF.", "FH....HF", "F..HH..F", "F..HH..F", "FH....HF", ".FHHHHF.",
                "..FFFF..",
            ],
            [139, 92, 246, 235],
            [196, 181, 253, 255],
        ),
        ParticleKind::FxLaugh => (
            [
                ".F....F.", "..F..F..", "F..HH..F", "..HHHH..", "F..HH..F", "..F..F..", ".F....F.",
                "........",
            ],
            [250, 204, 21, 255],
            [254, 240, 138, 255],
        ),
        ParticleKind::FxWarmGlow => (
            [
                "..HHHH..", ".HFFFFH.", "HF....FH", "HF.HH.FH", "HF.HH.FH", "HF....FH", ".HFFFFH.",
                "..HHHH..",
            ],
            [251, 146, 60, 225],
            [254, 215, 170, 245],
        ),
        ParticleKind::FxTinyCloud => (
            [
                "........", "..FFFF..", ".FHHHHF.", "FHHHHHHF", "FFFFFFFF", ".FFFFFF.", "........",
                "........",
            ],
            [148, 163, 184, 235],
            [226, 232, 240, 250],
        ),
        ParticleKind::FxLightbulb => (
            [
                "..FFFF..", ".FHHHHF.", "FHHHHHHF", "FHHHHHHF", ".FHHHHF.", "..FFFF..", "..HHHH..",
                "........",
            ],
            [234, 179, 8, 255],
            [254, 249, 195, 255],
        ),
        ParticleKind::FxHeartEyes => (
            [
                ".FF..FF.", "FHHFFHHF", "FFFFFFFF", ".FFFFFF.", "..FFFF..", "...FF...", "........",
                "........",
            ],
            [244, 63, 94, 255],
            [255, 228, 230, 255],
        ),
        ParticleKind::FxPoutPuff => (
            [
                "........", ".FF..FF.", "FHHFFHHF", "FHHHHHHF", ".FFFFFF.", "..FFFF..", "........",
                "........",
            ],
            [251, 113, 133, 240],
            [254, 205, 211, 255],
        ),
        ParticleKind::FxOverthinkSpiral => (
            [
                ".FFFFFF.", "F......F", "F.HHHH.F", "F.H..H.F", "F.H....F", "F.HHHHHF", ".FFFFFF.",
                "........",
            ],
            [168, 85, 247, 245],
            [233, 213, 255, 255],
        ),
        ParticleKind::FxQuestion => (
            [
                "..FFFF..", ".FHHHHF.", ".F...HF.", "...FFH..", "..FFH...", "........", "..FF....",
                "........",
            ],
            [56, 189, 248, 255],
            [224, 242, 254, 255],
        ),
        ParticleKind::FxBlueAlert => (
            [
                "...FF...", "..FHHF..", "..FHHF..", "..FHHF..", "...FF...", "........", "..FHHF..",
                "........",
            ],
            [37, 99, 235, 255],
            [147, 197, 253, 255],
        ),
        ParticleKind::FxChatBubble => (
            [
                ".FFFFFF.", "FHHHHHHF", "FH.HH.HF", "FHHHHHHF", "FFFFFFFF", ".FFFFF..", ".FF.....",
                "........",
            ],
            [71, 85, 105, 245],
            [248, 250, 252, 255],
        ),
    };

    let mut pixels = Vec::with_capacity(8 * 8 * 4);
    for row in pattern {
        for ch in row.bytes() {
            let px = match ch {
                b'F' => fg,
                b'H' => hi,
                _ => [0, 0, 0, 0],
            };
            pixels.extend_from_slice(&px);
        }
    }
    RgbaFrame::new(8, 8, pixels).expect("8x8 particle sprite is valid")
}

/// Generates a crisp `16x16` procedural pixel-art fallback sprite for `pet_id`'s favorite food.
pub fn procedural_food_frame(pet_id: PetId) -> RgbaFrame {
    let (primary, highlight, accent): ([u8; 4], [u8; 4], [u8; 4]) = match pet_id {
        PetId::BlackDog => (
            [196, 62, 62, 255],
            [244, 148, 148, 255],
            [248, 244, 236, 255],
        ),
        PetId::BlackCat => ([92, 168, 226, 255], [186, 230, 253, 255], [28, 42, 64, 255]),
        PetId::BrazilTurtle => ([84, 196, 88, 255], [166, 236, 142, 255], [36, 114, 52, 255]),
        PetId::Nemo => (
            [218, 134, 54, 255],
            [250, 198, 108, 255],
            [164, 62, 42, 255],
        ),
        PetId::FatCat => (
            [168, 180, 196, 255],
            [244, 136, 152, 255],
            [72, 82, 96, 255],
        ),
        PetId::Kitten => (
            [125, 211, 252, 255],
            [252, 250, 244, 255],
            [56, 142, 196, 255],
        ),
        PetId::Tepig => (
            [230, 108, 48, 255],
            [255, 210, 112, 255],
            [138, 48, 36, 255],
        ),
        PetId::Oshawott => (
            [248, 224, 192, 255],
            [255, 248, 240, 255],
            [244, 114, 182, 255],
        ),
    };

    const PATTERN: [&str; 8] = [
        "........", "..AAAA..", ".APPPPA.", "APHHHPPA", "APPPPPPA", ".APPPPA.", "..AAAA..",
        "........",
    ];

    let mut base = Vec::with_capacity(8 * 8 * 4);
    for row in PATTERN {
        for ch in row.bytes() {
            let px = match ch {
                b'P' => primary,
                b'H' => highlight,
                b'A' => accent,
                _ => [0, 0, 0, 0],
            };
            base.extend_from_slice(&px);
        }
    }
    RgbaFrame::new(8, 8, base)
        .expect("8x8 food sprite is valid")
        .scale_nearest(2)
        .expect("2x upscale to 16x16 is valid")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn particles_drift_composite_and_expire() {
        let mut sys = ParticleSystem::new();
        sys.spawn(ParticleKind::Heart, 64.0, 64.0);
        sys.spawn(ParticleKind::Dust, 64.0, 64.0);
        assert_eq!(sys.active_count(), 2);

        let mut canvas = RgbaFrame::new_transparent(128, 128).unwrap();
        sys.composite_onto(&mut canvas, 0, 0);
        assert!(canvas.pixels.as_chunks::<4>().0.iter().any(|px| px[3] > 0));

        sys.update(600);
        assert_eq!(sys.active_count(), 1);
        sys.update(500);
        assert_eq!(sys.active_count(), 0);
    }

    #[test]
    fn procedural_food_builds_16x16_for_all_pets() {
        for pet in PetId::ALL {
            let food = procedural_food_frame(pet);
            assert_eq!(food.width, 16);
            assert_eq!(food.height, 16);
        }
    }

    #[test]
    fn all_ten_squad_fx_particles_composite_visible_pixels() {
        let kinds = [
            ParticleKind::FxLaugh,
            ParticleKind::FxWarmGlow,
            ParticleKind::FxTinyCloud,
            ParticleKind::FxLightbulb,
            ParticleKind::FxHeartEyes,
            ParticleKind::FxPoutPuff,
            ParticleKind::FxOverthinkSpiral,
            ParticleKind::FxQuestion,
            ParticleKind::FxBlueAlert,
            ParticleKind::FxChatBubble,
        ];
        for kind in kinds {
            let mut sys = ParticleSystem::new();
            sys.spawn(kind, 32.0, 32.0);
            let mut canvas = RgbaFrame::new_transparent(64, 64).unwrap();
            sys.composite_onto(&mut canvas, 0, 0);
            assert!(
                canvas.pixels.as_chunks::<4>().0.iter().any(|px| px[3] > 0),
                "expected visible pixels for {kind:?}"
            );
        }
    }
}
