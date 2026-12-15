# DeskPals

Lightweight, high-detail pixel art virtual desktop pets for Windows 10/11 (x64), built natively in **Rust** (`< 15 MB` RAM target in single-pet mode, `~0%` idle CPU). Combines a modern terminal UI (`ratatui`) with a transparent, click-through Windows desktop overlay.

## Official 6-Pet Roster

| Pet ID | Character | Signature Style |
| :--- | :--- | :--- |
| `black_dog` | Black Great Dane | Glowing red eyes, loyal & goofy shadow hound |
| `black_cat` | Sleek Black Shorthair | Vivid ice-blue eyes, observant & dependable |
| `brazil_turtle` | Red-Eared Slider | Light-blue ribbon bow, calm & wise slow-motion comedy |
| `nemo` | Expressive Goldfish | Chubby fins & aquatic sinusoidal float above the taskbar |
| `fat_cat` | Chonky Ginger & White Cat | Lazy chonk, expressive loaf/roll, big appetite |
| `kitten` | Tuxedo-Cow Kitten | Tiny, energetic, black mustache mark & zoomies |

## Planned Installation (Windows PowerShell)

> *Note: Prebuilt Windows release binaries will be published starting with `v0.1.0`.*

```powershell
irm https://raw.githubusercontent.com/Anovvy/DeskPals/main/install.ps1 | iex
```

## CLI Usage Overview

* `DeskPals` — Launch the interactive `ratatui` CLI, enter a personal pet code, and preview your pet in colored ANSI half-block pixel art.
* `deskpals roam` — Trigger the **Terminal Leap** choreography out of the terminal window and release your pet onto the desktop above the taskbar.
* `deskpals squad` — Open the 6-pet **Squad Showcase** in the CLI, then run `deskpals roam` for a staggered Squad Terminal Leap with automatic CLI window close.

## Tech Stack

* **Workspace:** Rust Cargo Workspace (`deskpals-core`, `deskpals-cli`, `deskpals-engine`)
* **CLI / TUI:** `ratatui`, `crossterm`, `clap`
* **Windows Overlay & System Tray:** `windows` (`windows-rs`), `winit`, `softbuffer`, `tray-icon`, `muda`
* **Audio & Assets:** `rodio`, `image`, `serde`, `serde_json`

## License

Licensed under the [MIT License](LICENSE).
