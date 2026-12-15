# DeskPals

Lightweight, `128x128` high-detail Chibi pixel art virtual desktop pets for Windows 10/11 (x64), built natively in **Rust** (`~0%` idle CPU). Combines an interactive `ratatui` terminal UI with a transparent layered Windows desktop overlay, parabolic **Terminal Leap** handoffs, **SquadDirector** friendship choreography, and normalized CC0 organic micro-SFX.

## Official 6-Pet Roster

| Pet ID | Character | Signature Style |
| :--- | :--- | :--- |
| `black_dog` | Black Great Dane | Muscular guardian build, glowing crimson eyes, goofy belly rub |
| `black_cat` | Sleek Black Shorthair | Vivid ice-blue eyes, observant empathy & dependable backup |
| `brazil_turtle` | Red-Eared Slider | Light-blue ribbon bow, calm & wise slow-motion comedy |
| `nemo` | Expressive Goldfish | Chubby fins & aquatic sinusoidal float above the taskbar |
| `fat_cat` | Chonky Ginger & White Cat | Lazy chonk, expressive loaf/roll, childish pout, big appetite |
| `kitten` | Tuxedo-Cow Kitten | Tiny, energetic, black mustache mark & zoomies |

## Installation (Windows PowerShell)

Install the latest release (with automatic `SHA256SUMS.txt` verification and User `PATH` setup):

```powershell
irm https://raw.githubusercontent.com/Anovvy/DeskPals/main/install.ps1 | iex
```

To pin a specific release version or customize the install path:

```powershell
& ([scriptblock]::Create((irm https://raw.githubusercontent.com/Anovvy/DeskPals/main/install.ps1))) -Version v0.5.0
```

To uninstall DeskPals (pass `-RemoveProfile` to also clear `%APPDATA%\DeskPals`):

```powershell
irm https://raw.githubusercontent.com/Anovvy/DeskPals/main/uninstall.ps1 | iex
```

## Usage & Controls

### CLI & Terminal Leap

* `deskpals` — Launch the interactive `ratatui` CLI, unlock your pet with your personal code, preview `128x128` sprites in ANSI half-block color, and press **Enter** to leap onto your desktop.
* `deskpals roam` — Jump directly out of the current terminal window for your active saved pet.
* `deskpals squad` — Open the 6-pet **Squad Showcase** in the CLI, then press **Enter** (or run `deskpals squad --roam`) for the staggered **Squad Terminal Leap** and automatic CLI window close.
* Set `DESKPALS_NO_AUTOCLOSE=1` before running `deskpals` or `deskpals roam` to keep your terminal window open during testing.

### Desktop Overlay & System Tray

* **Mouse Interactions:** Click to pet (`Heart` / `Purr` / `BellyRub` / `ShellHide`; rapid clicks trigger `black_cat`'s `Tsundere`), click-and-drag anywhere on screen (`ShellSlide` on `brazil_turtle` landing), or hover near a pet for proximity reactions.
* **System Tray Menu:** Drop favorite food (`Feed Pet`), smooth walk-to-corner sleep (`Toggle Sleep`), mute or adjust SFX volume (`100%` / `60%` / `30%`), reopen `deskpals.exe`, or exit cleanly.

## Local Development & Verification

* **Build & Verify Workspace (Windows MSVC):**
  ```powershell
  cargo fmt --all -- --check
  cargo clippy --workspace --all-targets -- -D warnings
  cargo test --workspace
  cargo build --workspace --release
  ```
* **Asset Validation (Python 3 + Pillow):**
  ```powershell
  python tools/validate_assets.py --registry config/pets_registry.json --require-fx
  python -m unittest discover -s tools/tests
  ```
* **Dev Codes vs Release Secret Codes:** Local debug/test builds without `DESKPALS_CODE_MAP` automatically accept safe `demo_<pet_id>` codes (e.g. `demo_kitten`, `demo_black_dog`, `demo_nemo`), while release builds embed salted PBKDF2-HMAC-SHA256 hashes from `DESKPALS_CODE_MAP`.

## Tech Stack

* **Workspace:** Rust Cargo Workspace (`deskpals-core`, `deskpals-cli`, `deskpals-engine`)
* **CLI / TUI:** `ratatui`, `crossterm`, `clap`
* **Windows Overlay & System Tray:** `windows` (`UpdateLayeredWindow`, Named Pipe IPC, `CreateMutexW`), `tray-icon`, `muda`
* **Audio & Assets:** `rodio`, `image`, `serde`, `serde_json`, `pbkdf2`, Python 3 + Pillow + NumPy (`tools/`)

## License

Licensed under the [MIT License](LICENSE).
