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
& ([scriptblock]::Create((irm https://raw.githubusercontent.com/Anovvy/DeskPals/main/install.ps1))) -Version v0.7.1
```

To uninstall DeskPals (pass `-RemoveProfile` to also clear `%APPDATA%\DeskPals`):

```powershell
irm https://raw.githubusercontent.com/Anovvy/DeskPals/main/uninstall.ps1 | iex
```

## Usage & Controls

### CLI & TUI Commands

The interactive TUI intentionally omits inline command hints for a clean, minimal interface. Use the reference table below:

| Command | Context | Description |
| :--- | :--- | :--- |
| `deskpals` | Terminal | Open the interactive TUI (personal code entry or Single Showcase). |
| `deskpals roam` | Terminal | Release your active saved pet onto the desktop via Terminal Leap. |
| `deskpals squad` | Terminal | Open the 6-pet Squad Showcase in the TUI. |
| `deskpals squad --roam` | Terminal | Directly trigger the staggered 6-pet Squad Terminal Leap and auto-close. |
| `deskpals duo` | Terminal | Open the hidden Duo Showcase (Tepig & Oshawott; unlocks for Duo profiles, rolling out in `v1.0.0`). |
| `deskpals duo --roam` | Terminal | Directly trigger the Duo Terminal Leap (Duo profiles only). |
| `deskpals roam` / `roam` | TUI prompt | Release the active pet (Single Showcase), Squad (Squad Showcase), or Duo (Duo Showcase) and auto-close. |
| `deskpals squad` / `squad` | TUI prompt | Switch to the 6-pet Squad Showcase. |
| `deskpals duo` / `duo` | TUI prompt | Switch to the hidden Duo Showcase (Duo profiles only). |
| `back` / `single` | TUI prompt | Return from Showcase to Single Showcase. |
| `code` / `unlock` | TUI prompt | Return to the personal code entry screen to switch pets. |
| `quit` / `exit` | TUI prompt | Exit the TUI cleanly (or press `Esc` / `Ctrl+C`). |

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
