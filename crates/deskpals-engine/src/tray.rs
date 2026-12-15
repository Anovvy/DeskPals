//! System Tray icon and context menu powered by `tray-icon` and `muda`.

use muda::{CheckMenuItem, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem, Submenu};
use std::path::Path;
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

const ID_FEED: &str = "deskpals.feed";
const ID_MUTE: &str = "deskpals.mute";
const ID_VOL_25: &str = "deskpals.vol_25";
const ID_VOL_50: &str = "deskpals.vol_50";
const ID_VOL_100: &str = "deskpals.vol_100";
const ID_OPEN_CLI: &str = "deskpals.open_cli";
const ID_SLEEP: &str = "deskpals.sleep";
const ID_EXIT: &str = "deskpals.exit";

/// Actions emitted by the DeskPals System Tray context menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    FeedPet,
    ToggleMute,
    SetVolume(u8),
    OpenCli,
    ToggleSleep,
    Exit,
}

/// Maps a `muda::MenuId` to a typed [`TrayAction`].
pub fn action_for_menu_id(id: &MenuId) -> Option<TrayAction> {
    match id.as_ref() {
        ID_FEED => Some(TrayAction::FeedPet),
        ID_MUTE => Some(TrayAction::ToggleMute),
        ID_VOL_25 => Some(TrayAction::SetVolume(25)),
        ID_VOL_50 => Some(TrayAction::SetVolume(50)),
        ID_VOL_100 => Some(TrayAction::SetVolume(100)),
        ID_OPEN_CLI => Some(TrayAction::OpenCli),
        ID_SLEEP => Some(TrayAction::ToggleSleep),
        ID_EXIT => Some(TrayAction::Exit),
        _ => None,
    }
}

/// Generates a crisp `16x16` RGBA procedural fallback tray icon.
///
/// Used when `assets/icons/tray_icon.ico` has not been generated yet.
pub fn procedural_tray_icon_rgba() -> (Vec<u8>, u32, u32) {
    const PATTERN: [&str; 16] = [
        "................",
        "....OO....OO....",
        "...OAAO..OAAO...",
        "...OAAOOOOAAO...",
        "..OABBBBBBBBAO..",
        "..OBBBBBBBBBBO..",
        "..OBBEBBBBBEBO..",
        "..OBBBBBBBBBBO..",
        "..OBBSSSSSSBBO..",
        "...OBBBBBBBBO...",
        "...OOBBBBBBOO...",
        "....OBBBBBBO....",
        "....OB.BB.BO....",
        ".....O....O.....",
        "................",
        "................",
    ];

    let mut rgba = Vec::with_capacity(16 * 16 * 4);
    for row in PATTERN {
        for ch in row.bytes() {
            let px = match ch {
                b'O' => [20, 24, 34, 255],
                b'B' => [34, 38, 52, 255],
                b'S' => [244, 244, 248, 255],
                b'A' => [245, 148, 66, 255],
                b'E' => [82, 214, 255, 255],
                _ => [0, 0, 0, 0],
            };
            rgba.extend_from_slice(&px);
        }
    }
    (rgba, 16, 16)
}

/// Loads `ico_path` when present on disk, or falls back to [`procedural_tray_icon_rgba`].
pub fn load_tray_icon(ico_path: Option<&Path>) -> Result<Icon, String> {
    if let Some(path) = ico_path.filter(|p| p.is_file()) {
        if let Ok(img) = image::open(path) {
            let rgba = img.to_rgba8();
            let (width, height) = rgba.dimensions();
            if let Ok(icon) = Icon::from_rgba(rgba.into_raw(), width, height) {
                return Ok(icon);
            }
        }
    }
    let (rgba, width, height) = procedural_tray_icon_rgba();
    Icon::from_rgba(rgba, width, height)
        .map_err(|err| format!("failed to build fallback tray icon: {err}"))
}

/// Owns the Windows System Tray icon and context menu state.
pub struct TrayController {
    _tray_icon: TrayIcon,
    mute_item: CheckMenuItem,
    vol_25_item: CheckMenuItem,
    vol_50_item: CheckMenuItem,
    vol_100_item: CheckMenuItem,
    sleep_item: CheckMenuItem,
    muted: bool,
    volume_percent: u8,
    sleeping: bool,
}

impl TrayController {
    /// Creates and registers the DeskPals System Tray icon and context menu.
    pub fn new(ico_path: Option<&Path>) -> Result<Self, String> {
        let feed_item = MenuItem::with_id(ID_FEED, "Feed Pet", true, None);
        let mute_item = CheckMenuItem::with_id(ID_MUTE, "Mute / Unmute", true, false, None);
        let vol_25_item = CheckMenuItem::with_id(ID_VOL_25, "25%", true, false, None);
        let vol_50_item = CheckMenuItem::with_id(ID_VOL_50, "50%", true, false, None);
        let vol_100_item = CheckMenuItem::with_id(ID_VOL_100, "100%", true, true, None);
        let volume_menu =
            Submenu::with_items("Volume", true, &[&vol_25_item, &vol_50_item, &vol_100_item])
                .map_err(|err| format!("failed to build Volume submenu: {err}"))?;
        let open_cli_item = MenuItem::with_id(ID_OPEN_CLI, "Open CLI", true, None);
        let sleep_item = CheckMenuItem::with_id(ID_SLEEP, "Sleep / Wake", true, false, None);
        let exit_item = MenuItem::with_id(ID_EXIT, "Exit DeskPals", true, None);

        let sep1 = PredefinedMenuItem::separator();
        let sep2 = PredefinedMenuItem::separator();
        let sep3 = PredefinedMenuItem::separator();

        let menu = Menu::with_items(&[
            &feed_item,
            &sep1,
            &mute_item,
            &volume_menu,
            &sep2,
            &open_cli_item,
            &sleep_item,
            &sep3,
            &exit_item,
        ])
        .map_err(|err| format!("failed to build tray menu: {err}"))?;

        let icon = load_tray_icon(ico_path)?;
        let tray_icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("DeskPals")
            .with_icon(icon)
            .build()
            .map_err(|err| format!("failed to create tray icon: {err}"))?;

        Ok(Self {
            _tray_icon: tray_icon,
            mute_item,
            vol_25_item,
            vol_50_item,
            vol_100_item,
            sleep_item,
            muted: false,
            volume_percent: 100,
            sleeping: false,
        })
    }

    /// Drains pending `muda::MenuEvent` items, updates checkmarks, and returns typed actions.
    pub fn poll_actions(&mut self) -> Vec<TrayAction> {
        let mut actions = Vec::new();
        while let Ok(event) = MenuEvent::receiver().try_recv() {
            if let Some(action) = action_for_menu_id(event.id()) {
                self.apply_action_state(action);
                actions.push(action);
            }
        }
        actions
    }

    /// Returns whether audio is currently muted via the tray toggle.
    pub const fn is_muted(&self) -> bool {
        self.muted
    }

    /// Returns the selected tray volume percentage (`25`, `50`, or `100`).
    #[allow(dead_code)]
    pub const fn volume_percent(&self) -> u8 {
        self.volume_percent
    }

    /// Returns whether sleep mode is currently toggled via the tray.
    #[allow(dead_code)]
    pub const fn is_sleeping(&self) -> bool {
        self.sleeping
    }

    fn apply_action_state(&mut self, action: TrayAction) {
        match action {
            TrayAction::ToggleMute => {
                self.muted = !self.muted;
                self.mute_item.set_checked(self.muted);
            }
            TrayAction::SetVolume(pct) => {
                self.volume_percent = pct;
                self.vol_25_item.set_checked(pct == 25);
                self.vol_50_item.set_checked(pct == 50);
                self.vol_100_item.set_checked(pct == 100);
            }
            TrayAction::ToggleSleep => {
                self.sleeping = !self.sleeping;
                self.sleep_item.set_checked(self.sleeping);
            }
            TrayAction::FeedPet | TrayAction::OpenCli | TrayAction::Exit => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn procedural_tray_icon_is_16x16_rgba_with_alpha_shape() {
        let (rgba, w, h) = procedural_tray_icon_rgba();
        assert_eq!(w, 16);
        assert_eq!(h, 16);
        assert_eq!(rgba.len(), 16 * 16 * 4);
        assert_eq!(rgba[3], 0);
        assert!(rgba.as_chunks::<4>().0.iter().any(|px| px[3] == 255));
        assert!(Icon::from_rgba(rgba, w, h).is_ok());
    }

    #[test]
    fn maps_all_tray_menu_ids_to_typed_actions() {
        assert_eq!(
            action_for_menu_id(&MenuId::new(ID_FEED)),
            Some(TrayAction::FeedPet)
        );
        assert_eq!(
            action_for_menu_id(&MenuId::new(ID_MUTE)),
            Some(TrayAction::ToggleMute)
        );
        assert_eq!(
            action_for_menu_id(&MenuId::new(ID_VOL_25)),
            Some(TrayAction::SetVolume(25))
        );
        assert_eq!(
            action_for_menu_id(&MenuId::new(ID_VOL_50)),
            Some(TrayAction::SetVolume(50))
        );
        assert_eq!(
            action_for_menu_id(&MenuId::new(ID_VOL_100)),
            Some(TrayAction::SetVolume(100))
        );
        assert_eq!(
            action_for_menu_id(&MenuId::new(ID_OPEN_CLI)),
            Some(TrayAction::OpenCli)
        );
        assert_eq!(
            action_for_menu_id(&MenuId::new(ID_SLEEP)),
            Some(TrayAction::ToggleSleep)
        );
        assert_eq!(
            action_for_menu_id(&MenuId::new(ID_EXIT)),
            Some(TrayAction::Exit)
        );
        assert_eq!(action_for_menu_id(&MenuId::new("unknown")), None);
    }
}
