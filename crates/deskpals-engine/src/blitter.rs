//! Pure-Rust RGBA sprite frame extraction, nearest-neighbor scaling, and Win32 BGRA blitting.

use deskpals_core::{
    CoupleState, PetId, COUPLE_CELL_HEIGHT_PX, COUPLE_CELL_WIDTH_PX, SPRITE_CELL_PX,
};
use std::path::Path;

/// Raw RGBA8 frame buffer (`[R, G, B, A]` per pixel, row-major top-to-bottom).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RgbaFrame {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl RgbaFrame {
    /// Creates a validated RGBA frame buffer.
    pub fn new(width: u32, height: u32, pixels: Vec<u8>) -> Result<Self, String> {
        if width == 0 || height == 0 {
            return Err("frame dimensions must be positive".to_string());
        }
        let expected_len = (width as usize)
            .checked_mul(height as usize)
            .and_then(|px| px.checked_mul(4))
            .ok_or_else(|| "frame buffer size overflow".to_string())?;
        if pixels.len() != expected_len {
            return Err(format!(
                "expected {expected_len} RGBA bytes for {width}x{height}, got {}",
                pixels.len()
            ));
        }
        Ok(Self {
            width,
            height,
            pixels,
        })
    }

    /// Creates a fully transparent RGBA frame buffer of size `width` x `height`.
    pub fn new_transparent(width: u32, height: u32) -> Result<Self, String> {
        if width == 0 || height == 0 {
            return Err("frame dimensions must be positive".to_string());
        }
        let len = (width as usize)
            .checked_mul(height as usize)
            .and_then(|px| px.checked_mul(4))
            .ok_or_else(|| "frame buffer size overflow".to_string())?;
        Self::new(width, height, vec![0u8; len])
    }

    /// Composites `src` onto `self` at `(dst_x, dst_y)` using straight-alpha blending.
    pub fn blit_over(&mut self, src: &RgbaFrame, dst_x: i32, dst_y: i32) {
        let dst_w = self.width as i32;
        let dst_h = self.height as i32;
        let src_w = src.width as i32;
        let src_h = src.height as i32;

        let x_start = 0.max(-dst_x);
        let y_start = 0.max(-dst_y);
        let x_end = src_w.min(dst_w - dst_x);
        let y_end = src_h.min(dst_h - dst_y);
        if x_start >= x_end || y_start >= y_end {
            return;
        }

        for sy in y_start..y_end {
            let dy = (dst_y + sy) as usize;
            for sx in x_start..x_end {
                let dx = (dst_x + sx) as usize;
                let s_idx = ((sy as usize) * (src.width as usize) + (sx as usize)) * 4;
                let sa = src.pixels[s_idx + 3] as u32;
                if sa == 0 {
                    continue;
                }
                let d_idx = (dy * (self.width as usize) + dx) * 4;
                if sa == 255 {
                    self.pixels[d_idx..d_idx + 4].copy_from_slice(&src.pixels[s_idx..s_idx + 4]);
                    continue;
                }

                let inv_sa = 255 - sa;
                let da = self.pixels[d_idx + 3] as u32;
                let out_a = sa + (da * inv_sa + 127) / 255;
                if out_a == 0 {
                    self.pixels[d_idx..d_idx + 4].fill(0);
                    continue;
                }
                for ch in 0..3 {
                    let sc = src.pixels[s_idx + ch] as u32;
                    let dc = self.pixels[d_idx + ch] as u32;
                    let numer = sc * sa + ((dc * da * inv_sa + 127) / 255);
                    self.pixels[d_idx + ch] = ((numer + out_a / 2) / out_a).min(255) as u8;
                }
                self.pixels[d_idx + 3] = out_a.min(255) as u8;
            }
        }
    }

    /// Extracts a `cell_width` x `cell_height` frame cell `(col, row)` from a flat RGBA spritesheet buffer.
    pub fn from_spritesheet_cell(
        sheet_rgba: &[u8],
        sheet_width: u32,
        sheet_height: u32,
        cell_width: u32,
        cell_height: u32,
        col: u32,
        row: u32,
    ) -> Result<Self, String> {
        let expected_sheet_len = (sheet_width as usize)
            .checked_mul(sheet_height as usize)
            .and_then(|px| px.checked_mul(4))
            .ok_or_else(|| "spritesheet size overflow".to_string())?;
        if sheet_rgba.len() != expected_sheet_len {
            return Err(format!(
                "spritesheet byte length {} does not match {sheet_width}x{sheet_height} RGBA",
                sheet_rgba.len()
            ));
        }
        if cell_width == 0 || cell_height == 0 {
            return Err("cell dimensions must be positive".to_string());
        }

        let x0 = col.saturating_mul(cell_width);
        let y0 = row.saturating_mul(cell_height);
        if x0.saturating_add(cell_width) > sheet_width
            || y0.saturating_add(cell_height) > sheet_height
        {
            return Err(format!(
                "cell ({col}, {row}) out of bounds for {sheet_width}x{sheet_height} spritesheet"
            ));
        }

        let cell_row_bytes = (cell_width as usize) * 4;
        let sheet_stride = (sheet_width as usize) * 4;
        let mut pixels = vec![0u8; cell_row_bytes * (cell_height as usize)];

        for dy in 0..cell_height as usize {
            let src_start = ((y0 as usize + dy) * sheet_stride) + (x0 as usize) * 4;
            let dst_start = dy * cell_row_bytes;
            pixels[dst_start..dst_start + cell_row_bytes]
                .copy_from_slice(&sheet_rgba[src_start..src_start + cell_row_bytes]);
        }

        Self::new(cell_width, cell_height, pixels)
    }

    /// Extracts a `128x128` frame cell `(col, row)` from a flat RGBA spritesheet buffer.
    pub fn from_spritesheet_rgba(
        sheet_rgba: &[u8],
        sheet_width: u32,
        sheet_height: u32,
        col: u32,
        row: u32,
    ) -> Result<Self, String> {
        Self::from_spritesheet_cell(
            sheet_rgba,
            sheet_width,
            sheet_height,
            SPRITE_CELL_PX,
            SPRITE_CELL_PX,
            col,
            row,
        )
    }

    /// Loads a PNG spritesheet from `path` and extracts the `128x128` cell at `(col, row)`.
    #[allow(dead_code)]
    pub fn load_png_cell(path: &Path, col: u32, row: u32) -> Result<Self, String> {
        let img = image::open(path)
            .map_err(|err| format!("failed to open {}: {err}", path.display()))?
            .to_rgba8();
        let (width, height) = img.dimensions();
        Self::from_spritesheet_rgba(img.as_raw(), width, height, col, row)
    }

    /// Integer nearest-neighbor upscaling (`factor >= 1`) with crisp pixel edges.
    pub fn scale_nearest(&self, factor: u32) -> Result<Self, String> {
        if factor == 0 {
            return Err("scale factor must be >= 1".to_string());
        }
        if factor == 1 {
            return Ok(self.clone());
        }

        let out_w = self.width * factor;
        let out_h = self.height * factor;
        let f = factor as usize;
        let mut out = vec![0u8; (out_w as usize) * (out_h as usize) * 4];

        for y in 0..self.height as usize {
            for x in 0..self.width as usize {
                let src_idx = (y * self.width as usize + x) * 4;
                let px = &self.pixels[src_idx..src_idx + 4];
                for dy in 0..f {
                    let dst_y = y * f + dy;
                    for dx in 0..f {
                        let dst_x = x * f + dx;
                        let dst_idx = (dst_y * out_w as usize + dst_x) * 4;
                        out[dst_idx..dst_idx + 4].copy_from_slice(px);
                    }
                }
            }
        }

        Self::new(out_w, out_h, out)
    }

    /// Returns a horizontally mirrored copy of this frame.
    #[allow(dead_code)]
    pub fn flip_horizontal(&self) -> Self {
        let w = self.width as usize;
        let h = self.height as usize;
        let mut out = vec![0u8; self.pixels.len()];

        for y in 0..h {
            for x in 0..w {
                let src_idx = (y * w + x) * 4;
                let dst_idx = (y * w + (w - 1 - x)) * 4;
                out[dst_idx..dst_idx + 4].copy_from_slice(&self.pixels[src_idx..src_idx + 4]);
            }
        }

        Self {
            width: self.width,
            height: self.height,
            pixels: out,
        }
    }

    /// Converts straight RGBA8 into Win32 `UpdateLayeredWindow` (`ULW_ALPHA`) premultiplied BGRA8.
    pub fn to_premultiplied_bgra(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.pixels.len());
        for px in self.pixels.as_chunks::<4>().0 {
            let r = px[0] as u16;
            let g = px[1] as u16;
            let b = px[2] as u16;
            let a = px[3] as u16;
            let b_pm = ((b * a + 127) / 255) as u8;
            let g_pm = ((g * a + 127) / 255) as u8;
            let r_pm = ((r * a + 127) / 255) as u8;
            out.extend_from_slice(&[b_pm, g_pm, r_pm, a as u8]);
        }
        out
    }

    /// Per-pixel alpha hit test in frame-local coordinates `(x, y)`.
    #[allow(dead_code)]
    pub fn hit_test(&self, x: i32, y: i32, alpha_threshold: u8) -> bool {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return false;
        }
        let idx = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
        self.pixels[idx + 3] >= alpha_threshold
    }
}

/// Generates a crisp `64x64` procedural fallback pixel-art sprite for `pet_id`.
///
/// Used when generated spritesheet PNG assets are not yet present on disk.
pub fn procedural_fallback_frame(pet_id: PetId) -> RgbaFrame {
    // 16x16 ASCII masks upscaled 4x to 64x64: '.'=transparent, 'B'=primary, 'S'=secondary, 'E'=accent/eyes.
    let (mask, primary, secondary, accent): ([&str; 16], [u8; 4], [u8; 4], [u8; 4]) = match pet_id {
        PetId::BlackDog => (
            [
                "................",
                "...BB......BB...",
                "..BBBB....BBBB..",
                "..BBBBBBBBBBBB..",
                "..BBBEBBBBBEBB..",
                "..BBBBBBBBBBBB..",
                "...BBBBSSBBBB...",
                "....BBBBBBBB....",
                "...BBBBBBBBBB...",
                "..BBBBBBBBBBBB..",
                "..BBBBBBBBBBBB..",
                "..BBBBBBBBBBBB..",
                "...BB..BB..BB...",
                "...BB..BB..BB...",
                "................",
                "................",
            ],
            [24, 24, 30, 255],
            [70, 32, 38, 255],
            [235, 48, 56, 255],
        ),
        PetId::BlackCat => (
            [
                "................",
                "...BB......BB...",
                "..BBBS....SBBB..",
                "..BBBBBBBBBBBB..",
                "..BBBEBBBBBEBB..",
                "..BBBBBBBBBBBB..",
                "...BBBBSSBBBB...",
                "....BBBBBBBB....",
                "...BBBBBBBBBB...",
                "..BBBBBBBBBBBB..",
                "..BBBBBBBBBBBB..",
                "...BBBBBBBBBBB..",
                "...BB..BB...BB..",
                "...BB..BB...BB..",
                "................",
                "................",
            ],
            [22, 24, 32, 255],
            [64, 72, 92, 255],
            [72, 208, 255, 255],
        ),
        PetId::BrazilTurtle => (
            [
                "................",
                ".......EE.......",
                "......EEEE......",
                "....SSSSSSSS....",
                "...SSBBBBBBSS...",
                "..SSBBBBBBBBSS..",
                "..SBBBBBBBBBBSS.",
                ".BBBBBBBBBBBBBBB",
                ".BBBEBBBBBBBBBBB",
                ".BBBBBBBBBBBBBBB",
                "..SSBBBBBBBBSS..",
                "...SS..SS..SS...",
                "...SS..SS..SS...",
                "................",
                "................",
                "................",
            ],
            [56, 128, 72, 255],
            [118, 174, 96, 255],
            [120, 210, 255, 255],
        ),
        PetId::Nemo => (
            [
                "................",
                "......BBBB......",
                "....BBBBBBBB....",
                "...BBBSSBBSSB...",
                "..BBBSSBBSSBBE..",
                ".BBBBSSBBSSBBBB.",
                ".BBBSSBBEBSSBBB.",
                ".BBBBSSBBSSBBBB.",
                "..BBBSSBBSSBBB..",
                "...BBBBBBBBBB...",
                ".....BBBBBB.....",
                "......B..B......",
                "................",
                "................",
                "................",
                "................",
            ],
            [245, 138, 36, 255],
            [252, 224, 152, 255],
            [28, 28, 36, 255],
        ),
        PetId::FatCat => (
            [
                "................",
                "...BB......BB...",
                "..BBBB....BBBB..",
                "..BBBBBBBBBBBB..",
                "..BBBEBBBBBEBB..",
                "..BBBBSSSSBBBB..",
                "...BBSSSSSSBB...",
                "..BBBBSSSSBBBB..",
                ".BBBBSSSSSSBBBB.",
                ".BBBBSSSSSSBBBB.",
                ".BBBBSSSSSSBBBB.",
                "..BBBBBBBBBBBB..",
                "...SS..SS..SS...",
                "...SS..SS..SS...",
                "................",
                "................",
            ],
            [232, 146, 62, 255],
            [248, 242, 232, 255],
            [42, 46, 56, 255],
        ),
        PetId::Kitten => (
            [
                "................",
                "...BB......BB...",
                "..BBBB....BBBB..",
                "..BBBBBBBBBBBB..",
                "..BBBEBBBBBEBB..",
                "..BBBSSSSSSBBB..",
                "...SSBBSSBBSS...",
                "....SSSSSSSS....",
                "...BBSSSSSSBB...",
                "..BBBBSSSSBBBB..",
                "..BBBBSSSSBBBB..",
                "...SS..SS..SS...",
                "...SS..SS..SS...",
                "................",
                "................",
                "................",
            ],
            [28, 30, 38, 255],
            [246, 246, 250, 255],
            [92, 212, 164, 255],
        ),
        PetId::Tepig => (
            [
                "................",
                "...SS......SS...",
                "...SS......SS...",
                "...SSSEEEESSS...",
                "..BBSSSEESSBBB..",
                "..BBBBBBBBBBBB..",
                "..BBBBBBBBBBBB..",
                "..BBBBSSSSBBBB..",
                ".E.SSSSSSSSSS...",
                ".EESSSSSSSSSS...",
                "..BSSBBBBBBSSB..",
                "..BBBBBBBBBBBB..",
                "...BB..BB..BB...",
                "...SS..SS..SS...",
                "................",
                "................",
            ],
            [230, 123, 66, 255],
            [59, 52, 54, 255],
            [245, 214, 75, 255],
        ),
        PetId::Oshawott => (
            [
                "................",
                "...EEBBBBBBEE...",
                "...EBBBBBBBBE...",
                "...BBBBBBBBBB...",
                "..BBBBBBBBBBBB..",
                "..BBBBSSSSBBBB..",
                "...SSSSSSSSSS...",
                "...BBBBBBBBBB...",
                "..BBBBEEEBBBBB..",
                "..BBBBEEEBBBBB..",
                "...BBBEEEBBBB...",
                "...BBBBBBBBBB...",
                "...EE..BB..EEE..",
                "..EEE......EE...",
                "................",
                "................",
            ],
            [100, 186, 201, 255],
            [242, 247, 252, 255],
            [239, 224, 168, 255],
        ),
    };

    let mut base = Vec::with_capacity(16 * 16 * 4);
    for row in mask {
        for ch in row.bytes() {
            let rgba = match ch {
                b'B' => primary,
                b'S' => secondary,
                b'E' => accent,
                _ => [0, 0, 0, 0],
            };
            base.extend_from_slice(&rgba);
        }
    }

    RgbaFrame::new(16, 16, base)
        .expect("16x16 base buffer is valid")
        .scale_nearest(8)
        .expect("8x upscale to 128x128 is valid")
}

/// Generates a crisp `256x128` touching-couple fallback frame with Tepig (left) and Oshawott (right).
pub fn procedural_couple_fallback_frame(state: CoupleState) -> RgbaFrame {
    let mut canvas = RgbaFrame::new_transparent(COUPLE_CELL_WIDTH_PX, COUPLE_CELL_HEIGHT_PX)
        .expect("256x128 couple buffer is valid");
    let tepig = procedural_fallback_frame(PetId::Tepig);
    let oshawott = procedural_fallback_frame(PetId::Oshawott).flip_horizontal();
    // Place bodies touching right across the x=128 seam.
    canvas.blit_over(&tepig, 24, 0);
    canvas.blit_over(&oshawott, 104, 0);

    let badge_color = match state {
        CoupleState::CoupleHug => [244, 63, 94, 255],
        CoupleState::CoupleNuzzle => [251, 113, 133, 255],
        CoupleState::CoupleCuddleSleep => [186, 230, 253, 255],
        CoupleState::CouplePoutComfort => [251, 191, 36, 255],
        CoupleState::CoupleShareSnack => [249, 115, 22, 255],
        CoupleState::CoupleLeanTogether => [167, 243, 208, 255],
    };
    const HEART: [&str; 6] = [
        ".XX.XX.", "XXXXXXX", "XXXXXXX", ".XXXXX.", "..XXX..", "...X...",
    ];
    let mut badge_px = Vec::with_capacity(7 * 6 * 4);
    for row in HEART {
        for ch in row.bytes() {
            badge_px.extend_from_slice(&if ch == b'X' {
                badge_color
            } else {
                [0, 0, 0, 0]
            });
        }
    }
    if let Ok(badge) = RgbaFrame::new(7, 6, badge_px).and_then(|f| f.scale_nearest(3)) {
        canvas.blit_over(&badge, 128 - (badge.width as i32 / 2), 14);
    }
    canvas
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_128x128_cell_from_spritesheet() {
        let sheet_w = SPRITE_CELL_PX * 2;
        let sheet_h = SPRITE_CELL_PX * 2;
        let mut sheet = vec![0u8; (sheet_w * sheet_h * 4) as usize];

        let target_x = SPRITE_CELL_PX + 5;
        let target_y = SPRITE_CELL_PX + 7;
        let idx = ((target_y * sheet_w + target_x) * 4) as usize;
        sheet[idx..idx + 4].copy_from_slice(&[12, 34, 56, 255]);

        let cell = RgbaFrame::from_spritesheet_rgba(&sheet, sheet_w, sheet_h, 1, 1)
            .expect("cell (1,1) should extract");
        assert_eq!(cell.width, 128);
        assert_eq!(cell.height, 128);
        let cell_idx = ((7 * 128 + 5) * 4) as usize;
        assert_eq!(&cell.pixels[cell_idx..cell_idx + 4], &[12, 34, 56, 255]);

        assert!(RgbaFrame::from_spritesheet_rgba(&sheet, sheet_w, sheet_h, 2, 0).is_err());
    }

    #[test]
    fn nearest_neighbor_scale_and_horizontal_flip_preserve_sharp_pixels() {
        let frame = RgbaFrame::new(
            2,
            1,
            vec![
                10, 20, 30, 255, // left
                40, 50, 60, 255, // right
            ],
        )
        .unwrap();

        let flipped = frame.flip_horizontal();
        assert_eq!(flipped.pixels, vec![40, 50, 60, 255, 10, 20, 30, 255]);

        let scaled = frame.scale_nearest(2).unwrap();
        assert_eq!(scaled.width, 4);
        assert_eq!(scaled.height, 2);
        assert_eq!(&scaled.pixels[0..4], &[10, 20, 30, 255]);
        assert_eq!(&scaled.pixels[4..8], &[10, 20, 30, 255]);
        assert_eq!(&scaled.pixels[8..12], &[40, 50, 60, 255]);
        assert_eq!(&scaled.pixels[12..16], &[40, 50, 60, 255]);
    }

    #[test]
    fn converts_to_premultiplied_bgra_and_hit_tests_alpha() {
        let frame = RgbaFrame::new(
            2,
            1,
            vec![
                200, 100, 50, 128, // semi-transparent
                255, 10, 20, 0, // fully transparent
            ],
        )
        .unwrap();

        let bgra = frame.to_premultiplied_bgra();
        assert_eq!(&bgra[0..4], &[25, 50, 100, 128]);
        assert_eq!(&bgra[4..8], &[0, 0, 0, 0]);

        assert!(frame.hit_test(0, 0, 16));
        assert!(!frame.hit_test(1, 0, 16));
        assert!(!frame.hit_test(-1, 0, 16));
        assert!(!frame.hit_test(2, 0, 16));
    }

    #[test]
    fn blit_over_handles_clipping_and_alpha_compositing() {
        let mut canvas = RgbaFrame::new_transparent(4, 4).unwrap();
        let red = RgbaFrame::new(2, 2, [200, 0, 0, 255].repeat(4)).unwrap();
        canvas.blit_over(&red, -1, 1);

        // (-1, 1) clipped; (0, 1) receives red pixel.
        assert_eq!(&canvas.pixels[4 * 4..4 * 4 + 4], &[200, 0, 0, 255]);
        assert_eq!(&canvas.pixels[(4 + 1) * 4..(4 + 1) * 4 + 4], &[0, 0, 0, 0]);

        let half_blue = RgbaFrame::new(1, 1, vec![0, 0, 200, 128]).unwrap();
        canvas.blit_over(&half_blue, 0, 1);
        assert_eq!(canvas.pixels[4 * 4 + 3], 255);
        assert!(canvas.pixels[4 * 4] < 120);
        assert!(canvas.pixels[4 * 4 + 2] > 80);
    }

    #[test]
    fn procedural_fallback_produces_128x128_frames_for_all_pets() {
        for pet_id in PetId::ALL {
            let frame = procedural_fallback_frame(pet_id);
            assert_eq!(frame.width, 128);
            assert_eq!(frame.height, 128);
            assert!(!frame.hit_test(0, 0, 1));
            assert!(frame
                .pixels
                .as_chunks::<4>()
                .0
                .iter()
                .any(|px| px[3] == 255));
        }
    }

    #[test]
    fn extracts_256x128_couple_cells_and_builds_all_couple_fallbacks() {
        let sheet_w = COUPLE_CELL_WIDTH_PX * 2;
        let sheet_h = COUPLE_CELL_HEIGHT_PX * 2;
        let mut sheet = vec![0u8; (sheet_w * sheet_h * 4) as usize];
        let target_x = COUPLE_CELL_WIDTH_PX + 10;
        let target_y = COUPLE_CELL_HEIGHT_PX + 12;
        let idx = ((target_y * sheet_w + target_x) * 4) as usize;
        sheet[idx..idx + 4].copy_from_slice(&[240, 120, 80, 255]);

        let cell = RgbaFrame::from_spritesheet_cell(
            &sheet,
            sheet_w,
            sheet_h,
            COUPLE_CELL_WIDTH_PX,
            COUPLE_CELL_HEIGHT_PX,
            1,
            1,
        )
        .expect("256x128 cell should extract");
        assert_eq!((cell.width, cell.height), (256, 128));
        let cell_idx = ((12 * 256 + 10) * 4) as usize;
        assert_eq!(&cell.pixels[cell_idx..cell_idx + 4], &[240, 120, 80, 255]);

        for state in CoupleState::ALL {
            let fallback = procedural_couple_fallback_frame(state);
            assert_eq!((fallback.width, fallback.height), (256, 128));
            assert!(fallback
                .pixels
                .as_chunks::<4>()
                .0
                .iter()
                .any(|px| px[3] == 255));
        }
    }
}
