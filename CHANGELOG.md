# Changelog

## [0.4.0](https://github.com/Anovvy/DeskPals/compare/v0.3.0...v0.4.0) (2026-12-15)


### Features

* **engine:** add pet FSM, particle overlay, and rodio cooldown audio engine ([ee42cd4](https://github.com/Anovvy/DeskPals/commit/ee42cd44f4dce6e199f34a31ce3005eb7e1fa943))
* **engine:** wire Win32 mouse interaction, compositing, and tray actions ([ab9a8b1](https://github.com/Anovvy/DeskPals/commit/ab9a8b1b791d536499d746728a67f875d27cc102))

## [0.3.0](https://github.com/Anovvy/DeskPals/compare/v0.2.0...v0.3.0) (2026-12-15)


### Features

* **engine:** add sprite blitter, scaling, BGRA conversion, and hit-testing ([ccfc8ba](https://github.com/Anovvy/DeskPals/commit/ccfc8bada2b35d26bc10d8a0562ad9447050c9c8))
* **engine:** add system tray menu shell and fallback 16x16 icon ([ef69ea4](https://github.com/Anovvy/DeskPals/commit/ef69ea4ee92558331558d0dedffc63fae6e19fb9))
* **engine:** add taskbar work-area query and pet/leap placement math ([c79e0d4](https://github.com/Anovvy/DeskPals/commit/c79e0d4b53d92bf52f671ee1884a8d2020bedaf5))
* **engine:** add Win32 layered overlay window and main tray event loop ([adb1b71](https://github.com/Anovvy/DeskPals/commit/adb1b714aa6c4b2e5c42a07a251e73fdab7014b2))

## [0.2.0](https://github.com/Anovvy/DeskPals/compare/v0.1.0...v0.2.0) (2026-12-15)


### Features

* **core:** add compile-time secret code verifier, profile storage, and IPC protocol ([6d61b29](https://github.com/Anovvy/DeskPals/commit/6d61b2919c5e765d20acb93845fa8dec2f2682b3))
* **core:** add pet domain models, animation manifest, and public registry ([d509ab8](https://github.com/Anovvy/DeskPals/commit/d509ab81699d3d10a4d2eaf71cb62e016a489cc7))


### Fixes

* **ci:** pass DESKPALS_CODE_MAP explicitly instead of secrets inherit ([53105bb](https://github.com/Anovvy/DeskPals/commit/53105bb11c12682f3c83bef04a0887e4cb8e2791))
* **ci:** pass workflow expressions via env vars to satisfy Semgrep SAST ([0dc28cc](https://github.com/Anovvy/DeskPals/commit/0dc28ccf88e19657d49352224306af463dbd751d))
* **ci:** remove invalid job-level hashFiles condition from ci.yml ([1fe1c62](https://github.com/Anovvy/DeskPals/commit/1fe1c62aef3636ddb9ef219943b79224c6bec5b0))
* **ci:** update Trivy action to v0.36.0 and migrate Semgrep to CLI ([54b938a](https://github.com/Anovvy/DeskPals/commit/54b938a0b3fbc9d1582b4492540abdea1285cc37))
