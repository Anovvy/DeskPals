//! Colored ANSI half-block (`▀`) sprite preview renderer for `128x128` RGBA frames.

use deskpals_core::{PetAnimationManifest, PetId, PetMetadata, PetState, SPRITE_CELL_PX};
use image::{Rgba, RgbaImage};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span, Text};
use std::path::{Path, PathBuf};

const ALPHA_THRESHOLD: u8 = 128;

/// High-contrast dark slate stage background so dark pets stand out cleanly in CLI cards.
pub const STAGE_BG: Color = Color::Rgb(30, 35, 50);

/// Loads the tight-cropped CLI preview (`42x34`) or falls back to the `128x128` `IDLE` frame
/// (and finally a procedural avatar when disk assets are absent).
pub fn load_idle_frame(pet: &PetMetadata) -> RgbaImage {
    try_load_cli_preview_from_disk(pet)
        .or_else(|| try_load_idle_from_disk(pet))
        .unwrap_or_else(|| procedural_idle_frame(pet.pet_id))
}

fn try_load_cli_preview_from_disk(pet: &PetMetadata) -> Option<RgbaImage> {
    let rel = format!("assets/cli/cli_preview_{}.png", pet.pet_id.as_str());
    let path = resolve_asset_path(&rel)?;
    Some(image::open(path).ok()?.to_rgba8())
}

fn resolve_asset_path(relative: &str) -> Option<PathBuf> {
    let cwd_path = Path::new(relative);
    if cwd_path.is_file() {
        return Some(cwd_path.to_path_buf());
    }
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join(relative)))
        .filter(|path| path.is_file())
}

fn try_load_idle_from_disk(pet: &PetMetadata) -> Option<RgbaImage> {
    let manifest_path = resolve_asset_path(&pet.anim_manifest)?;
    let sheet_path = resolve_asset_path(&pet.spritesheet)?;

    let manifest = PetAnimationManifest::load_from_path(&manifest_path).ok()?;
    let idle = manifest.states.get(&PetState::Idle)?;
    let sheet = image::open(sheet_path).ok()?.to_rgba8();

    let x0 = 0;
    let y0 = idle.row.checked_mul(SPRITE_CELL_PX)?;
    if x0 + SPRITE_CELL_PX > sheet.width() || y0 + SPRITE_CELL_PX > sheet.height() {
        return None;
    }

    let mut frame = RgbaImage::new(SPRITE_CELL_PX, SPRITE_CELL_PX);
    for y in 0..SPRITE_CELL_PX {
        for x in 0..SPRITE_CELL_PX {
            frame.put_pixel(x, y, *sheet.get_pixel(x0 + x, y0 + y));
        }
    }
    Some(frame)
}

/// Renders an RGBA frame into colored ANSI half-block (`▀`) `Text` scaled to `target_width`
/// columns by `target_height_px` pixels (producing `target_height_px / 2` terminal rows).
#[allow(dead_code)]
pub fn rgba_to_half_block_scaled(
    frame: &RgbaImage,
    target_width: u32,
    target_height_px: u32,
) -> Text<'static> {
    rgba_to_half_block_with_bg(frame, target_width, target_height_px, None)
}

/// Renders an RGBA frame into colored ANSI half-block (`▀`) `Text`, filling transparent pixels
/// with `stage_bg` when provided.
pub fn rgba_to_half_block_with_bg(
    frame: &RgbaImage,
    target_width: u32,
    target_height_px: u32,
    stage_bg: Option<Color>,
) -> Text<'static> {
    let src_w = frame.width();
    let src_h = frame.height();
    if src_w == 0 || src_h == 0 || target_width == 0 || target_height_px < 2 {
        return Text::default();
    }

    let out_h = target_height_px - (target_height_px % 2);
    let mut lines = Vec::with_capacity((out_h / 2) as usize);

    for py in (0..out_h).step_by(2) {
        let src_y_top = (py * src_h) / out_h;
        let src_y_bot = (((py + 1) * src_h) / out_h).min(src_h - 1);

        let mut spans: Vec<Span<'static>> = Vec::new();
        let mut run_text = String::new();
        let mut run_style: Option<Style> = None;

        for px in 0..target_width {
            let src_x = (px * src_w) / target_width;
            let top = frame.get_pixel(src_x, src_y_top).0;
            let bot = frame.get_pixel(src_x, src_y_bot).0;
            let (ch, style) = half_block_cell_on_bg(top, bot, stage_bg);

            if run_style == Some(style) {
                run_text.push(ch);
            } else {
                if let Some(prev_style) = run_style.replace(style) {
                    spans.push(Span::styled(std::mem::take(&mut run_text), prev_style));
                }
                run_text.push(ch);
            }
        }

        if let Some(last_style) = run_style {
            spans.push(Span::styled(run_text, last_style));
        }
        lines.push(Line::from(spans));
    }

    Text::from(lines)
}

/// Renders the best available preview (`assets/cli/` `42x34` or fallback) preserving aspect ratio
/// inside `max_cols` × `max_rows` terminal cells against [`STAGE_BG`].
pub fn render_pet_cli_preview(pet: &PetMetadata, max_cols: u32, max_rows: u32) -> Text<'static> {
    let frame = load_idle_frame(pet);
    let src_w = frame.width().max(1);
    let src_h = frame.height().max(2);
    let avail_w = max_cols.max(2);
    let avail_h = (max_rows.saturating_mul(2)).max(2);

    let scale = (avail_w as f32 / src_w as f32)
        .min(avail_h as f32 / src_h as f32)
        .min(1.0);
    let target_w = ((src_w as f32 * scale).round() as u32).clamp(2, avail_w);
    let mut target_h = ((src_h as f32 * scale).round() as u32).clamp(2, avail_h);
    target_h -= target_h % 2;
    if target_h < 2 {
        target_h = 2;
    }

    rgba_to_half_block_with_bg(&frame, target_w, target_h, Some(STAGE_BG))
}

fn half_block_cell_on_bg(top: [u8; 4], bot: [u8; 4], stage_bg: Option<Color>) -> (char, Style) {
    let top_vis = top[3] >= ALPHA_THRESHOLD;
    let bot_vis = bot[3] >= ALPHA_THRESHOLD;
    let bg_apply = |mut style: Style| {
        if let Some(bg) = stage_bg {
            style = style.bg(bg);
        }
        style
    };

    match (top_vis, bot_vis) {
        (true, true) => (
            '▀',
            Style::default()
                .fg(Color::Rgb(top[0], top[1], top[2]))
                .bg(Color::Rgb(bot[0], bot[1], bot[2])),
        ),
        (true, false) => (
            '▀',
            bg_apply(Style::default().fg(Color::Rgb(top[0], top[1], top[2]))),
        ),
        (false, true) => (
            '▄',
            bg_apply(Style::default().fg(Color::Rgb(bot[0], bot[1], bot[2]))),
        ),
        (false, false) => (' ', bg_apply(Style::default())),
    }
}

type PixelGrid = [&'static str; 16];
type PaletteFn = fn(char) -> [u8; 4];

/// Generates a crisp `128x128` procedural pixel-art `IDLE` fallback avatar for `pet_id`.
pub fn procedural_idle_frame(pet_id: PetId) -> RgbaImage {
    let (grid, palette): (&PixelGrid, PaletteFn) = match pet_id {
        PetId::BlackDog => (&BLACK_DOG_GRID, black_dog_palette),
        PetId::BlackCat => (&BLACK_CAT_GRID, black_cat_palette),
        PetId::BrazilTurtle => (&BRAZIL_TURTLE_GRID, brazil_turtle_palette),
        PetId::Nemo => (&NEMO_GRID, nemo_palette),
        PetId::FatCat => (&FAT_CAT_GRID, fat_cat_palette),
        PetId::Kitten => (&KITTEN_GRID, kitten_palette),
        PetId::Tepig => (&TEPIG_GRID, tepig_palette),
        PetId::Oshawott => (&OSHAWOTT_GRID, oshawott_palette),
    };
    rasterize_16x16_to_cell(grid, palette)
}

fn rasterize_16x16_to_cell(grid: &PixelGrid, palette: PaletteFn) -> RgbaImage {
    let scale = (SPRITE_CELL_PX / 16).max(1);
    let mut img = RgbaImage::from_pixel(SPRITE_CELL_PX, SPRITE_CELL_PX, Rgba([0, 0, 0, 0]));
    for (gy, row) in grid.iter().enumerate() {
        for (gx, ch) in row.chars().take(16).enumerate() {
            let rgba = palette(ch);
            if rgba[3] == 0 {
                continue;
            }
            for dy in 0..scale {
                for dx in 0..scale {
                    img.put_pixel(
                        (gx as u32) * scale + dx,
                        (gy as u32) * scale + dy,
                        Rgba(rgba),
                    );
                }
            }
        }
    }
    img
}

#[rustfmt::skip]
const BLACK_DOG_GRID: [&str; 16] = [
    "...dd......dd...",
    "...ddd....ddd...",
    "...dddddddddd...",
    "...ddssddssdd...",
    "...ddeddddedd...",
    "...ddddnndddd...",
    "....dddddddd....",
    "....cccccccc....",
    "...dddddddddd...",
    "..dddddddddddd..",
    "..dd.dddddd.dd..",
    "..dd.dddddd.ddd.",
    ".....dd..dd...d.",
    ".....dd..dd.....",
    "....sss..sss....",
    "................",
];

fn black_dog_palette(ch: char) -> [u8; 4] {
    match ch {
        'd' => [32, 35, 44, 255],
        's' => [60, 66, 82, 255],
        'e' => [255, 46, 62, 255],
        'c' => [186, 36, 54, 255],
        'n' => [16, 18, 22, 255],
        _ => [0, 0, 0, 0],
    }
}

#[rustfmt::skip]
const BLACK_CAT_GRID: [&str; 16] = [
    "..d........d....",
    "..ds......sd....",
    "..ddd....ddd....",
    "..dddddddddd....",
    "..ddeddddedd....",
    "..ddddnndddd....",
    "...dddddddd.....",
    "....dddddd......",
    "...dddddddd...d.",
    "...dddddddd..dd.",
    "...dddddddd.dd..",
    "...dddddddddd...",
    "....dd..dd......",
    "....dd..dd......",
    "...sss..sss.....",
    "................",
];

fn black_cat_palette(ch: char) -> [u8; 4] {
    match ch {
        'd' => [24, 26, 36, 255],
        's' => [58, 64, 84, 255],
        'e' => [82, 232, 255, 255],
        'n' => [235, 132, 152, 255],
        _ => [0, 0, 0, 0],
    }
}

#[rustfmt::skip]
const BRAZIL_TURTLE_GRID: [&str; 16] = [
    ".......bb.......",
    "......bbbb......",
    "....gggggggg....",
    "...gggggggggg...",
    "..gggggggggggg..",
    "..gggggggggggg.h",
    ".gggggggggggghrh",
    ".ggggggggggggheh",
    ".yyyyyyyyyyyyhhh",
    "..yyyyyyyyyyyy..",
    "...hh......hh...",
    "...hh......hh...",
    "..hhh......hhh..",
    "................",
    "................",
    "................",
];

fn brazil_turtle_palette(ch: char) -> [u8; 4] {
    match ch {
        'g' => [68, 138, 78, 255],
        'h' => [104, 182, 110, 255],
        'y' => [216, 188, 108, 255],
        'r' => [228, 70, 58, 255],
        'b' => [127, 212, 255, 255],
        'e' => [22, 26, 30, 255],
        _ => [0, 0, 0, 0],
    }
}

#[rustfmt::skip]
const NEMO_GRID: [&str; 16] = [
    "................",
    "......oooo......",
    "....ookwwkoo....",
    "...oookwwkooo...",
    ".ookoookwwkoek..",
    "oookoookwwkooo..",
    "ooookookwwkoooo.",
    "oookoookwwkooo..",
    ".ookoookwwkooo..",
    "...oookwwkff....",
    "....ookwwkoo....",
    "......oooo......",
    "................",
    "................",
    "................",
    "................",
];

fn nemo_palette(ch: char) -> [u8; 4] {
    match ch {
        'o' => [255, 132, 36, 255],
        'w' => [252, 224, 152, 255],
        'k' => [32, 24, 24, 255],
        'e' => [18, 22, 28, 255],
        'f' => [255, 178, 86, 255],
        _ => [0, 0, 0, 0],
    }
}

#[rustfmt::skip]
const FAT_CAT_GRID: [&str; 16] = [
    "..g........g....",
    "..gg......gg....",
    "..ggggwwgggg....",
    ".ggwwwwwwwwgg...",
    ".ggwewwwwwewg...",
    ".ggggwwpwwggg...",
    "..wwwwwwwwww....",
    ".gwwwwwwwwwwg...",
    "ggwwwwwwwwwwgg..",
    "ggwwwwwwwwwwggg.",
    "gwwwwwwwwwwwwgg.",
    ".wwwwwwwwwwww...",
    "..ww.wwww.ww....",
    "..ww.wwww.ww....",
    "................",
    "................",
];

fn fat_cat_palette(ch: char) -> [u8; 4] {
    match ch {
        'w' => [252, 245, 234, 255],
        'g' => [232, 132, 58, 255],
        'e' => [34, 34, 42, 255],
        'p' => [240, 148, 164, 255],
        _ => [0, 0, 0, 0],
    }
}

#[rustfmt::skip]
const KITTEN_GRID: [&str; 16] = [
    "...b......b.....",
    "...bp....pb.....",
    "...bbwwwwbb.....",
    "...bwwwwwwb.....",
    "...bwewwweb.....",
    "...bwwbbwwb.....",
    "....wwwwww......",
    "....bbbbbb......",
    "...bbwwwwbb.....",
    "...bbwwwwbbb....",
    "...bbwwwwb.b....",
    "....ww..ww......",
    "....ww..ww......",
    "................",
    "................",
    "................",
];

fn kitten_palette(ch: char) -> [u8; 4] {
    match ch {
        'w' => [246, 248, 252, 255],
        'b' => [28, 30, 38, 255],
        'e' => [98, 214, 132, 255],
        'p' => [244, 152, 172, 255],
        _ => [0, 0, 0, 0],
    }
}

#[rustfmt::skip]
const TEPIG_GRID: [&str; 16] = [
    "...d........d...",
    "...dd......dd...",
    "...ddd....ddd...",
    "...dddyyydddd...",
    "..ooddyyyddooo..",
    "..ooeddyydeooo..",
    "..ooooppppoooo..",
    "..ooooppppoooo..",
    ".r.dddddddddd...",
    ".rrdddddddddd...",
    "..odddoooodddo..",
    "..oooooooooooo..",
    "...oo..oo..oo...",
    "...dd..dd..dd...",
    "................",
    "................",
];

fn tepig_palette(ch: char) -> [u8; 4] {
    match ch {
        'o' => [230, 123, 66, 255],
        'd' => [59, 52, 54, 255],
        'y' => [245, 214, 75, 255],
        'p' => [224, 126, 126, 255],
        'r' => [209, 91, 84, 255],
        'e' => [26, 20, 24, 255],
        _ => [0, 0, 0, 0],
    }
}

#[rustfmt::skip]
const OSHAWOTT_GRID: [&str; 16] = [
    "...ddwwwwwwdd...",
    "...dwwwwwwwwd...",
    "...wwwwwwwwww...",
    "..wwwewwwwweww..",
    "..wwwwnnnnwwww..",
    "..fwwwwwwwwwwf..",
    "...llllllllll...",
    "...lttttttttl...",
    "..wwttssssttww..",
    "..wwttssssttww..",
    "...tttssssttt...",
    "...tttttttttt...",
    "...dd..tt..ddd..",
    "..ddd......dd...",
    "................",
    "................",
];

fn oshawott_palette(ch: char) -> [u8; 4] {
    match ch {
        'w' => [242, 247, 252, 255],
        'd' => [59, 95, 138, 255],
        't' => [100, 186, 201, 255],
        'l' => [122, 200, 212, 255],
        's' => [239, 224, 168, 255],
        'n' => [168, 113, 67, 255],
        'f' => [93, 132, 176, 255],
        'e' => [26, 20, 24, 255],
        _ => [0, 0, 0, 0],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_64x64_rgba_into_32_half_block_lines() {
        let mut img = RgbaImage::from_pixel(64, 64, Rgba([0, 0, 0, 0]));
        img.put_pixel(0, 0, Rgba([255, 10, 20, 255]));
        img.put_pixel(0, 1, Rgba([30, 40, 250, 255]));
        img.put_pixel(1, 0, Rgba([120, 220, 90, 255]));
        img.put_pixel(2, 1, Rgba([200, 180, 60, 255]));

        let text = rgba_to_half_block_scaled(&img, 64, 64);
        assert_eq!(text.lines.len(), 32);

        let first_line = &text.lines[0];
        let total_chars: usize = first_line
            .spans
            .iter()
            .map(|s| s.content.chars().count())
            .sum();
        assert_eq!(total_chars, 64);

        assert_eq!(first_line.spans[0].content.as_ref(), "▀");
        assert_eq!(first_line.spans[0].style.fg, Some(Color::Rgb(255, 10, 20)));
        assert_eq!(first_line.spans[0].style.bg, Some(Color::Rgb(30, 40, 250)));

        assert_eq!(first_line.spans[1].content.as_ref(), "▀");
        assert_eq!(first_line.spans[1].style.fg, Some(Color::Rgb(120, 220, 90)));
        assert_eq!(first_line.spans[1].style.bg, None);

        assert_eq!(first_line.spans[2].content.as_ref(), "▄");
        assert_eq!(first_line.spans[2].style.fg, Some(Color::Rgb(200, 180, 60)));
    }

    #[test]
    fn procedural_avatars_exist_for_all_official_pets() {
        for pet_id in PetId::ALL {
            let frame = procedural_idle_frame(pet_id);
            assert_eq!(frame.dimensions(), (128, 128));
            let has_opaque_pixels = frame.pixels().any(|px| px.0[3] >= ALPHA_THRESHOLD);
            assert!(has_opaque_pixels, "avatar for {pet_id} must be visible");

            let preview = rgba_to_half_block_scaled(&frame, 16, 16);
            assert_eq!(preview.lines.len(), 8);
        }
    }

    #[test]
    fn resolve_asset_path_handles_missing_and_repo_files() {
        assert!(resolve_asset_path("nonexistent_deskpals_missing_file.json").is_none());
        let found = resolve_asset_path("config/pets_registry.json")
            .or_else(|| resolve_asset_path("../../config/pets_registry.json"));
        assert!(found.is_some());
    }

    #[test]
    fn cli_preview_assets_load_and_render_with_stage_bg() {
        let registry = deskpals_core::PetRegistry::from_json_str(include_str!(
            "../../../config/pets_registry.json"
        ))
        .expect("registry parses");
        for pet_id in PetId::SQUAD {
            let meta = registry.get(pet_id).expect("pet metadata");
            let text = render_pet_cli_preview(meta, 42, 17);
            assert!(!text.lines.is_empty());
            assert!(text.lines.len() <= 17);
            let has_stage_bg = text.lines.iter().any(|line| {
                line.spans
                    .iter()
                    .any(|span| span.style.bg == Some(STAGE_BG))
            });
            assert!(has_stage_bg, "expected STAGE_BG on preview for {pet_id}");
        }
    }
}
