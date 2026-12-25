# VuNMix Desktop 0.6.2 for Windows x64

Rust desktop for VuNMix firmware 0.5.3. Hardware checks are pending. Close the old desktop from its tray menu before launching this build.

Extract the entire portable ZIP or use the per-user setup program. Keep espflash.exe beside VuNMix.exe. No Python runtime is required. The original Python app, device firmware, calibration, and user data are preserved. Choose Settings to select the port if multiple devices are connected.

Launch VuNMix.exe normally for the control center. Closing the window minimizes to the tray. Use Exit to stop the app. Use Overview for speaker, microphone, app volume and playback. In Audio, select Mixer, Profiles or Media & OBS to manage sources, automation and streaming, Clock for the 16 clock previews, Device to select appearance, and Updates for independent desktop and firmware actions. Use Save settings to commit a draft. Open logs or copy diagnostics from Settings.

The first start imports config.json, profiles.json and audio_automation.json from %LOCALAPPDATA%\VuNMix into rust-preview. Legacy files remain untouched. Existing desktop update and Windows startup choices are respected. Automatic firmware flashing is disabled on import from Python. Check Settings after upgrading. Malformed input is copied to backups and automatic audio actions pause until recovery is confirmed. Exit this version and open desktop 0.5.3 to roll back. Changes in the Rust copy do not propagate back.

Use firmware 0.5.3 for this version. No flash is required on an up-to-date board. Manual flashing writes only an ESP32-S3 application image at 0x10000. Never select a merged or full flash image. Keep power connected until the device reports its version. Use a spare board for validation.

## Development

Keep the committed Cargo.lock. gpu-allocator 0.27 accepts multiple windows crate releases. Its windows dependency must stay at 0.58.0 to match wgpu-hal 24 for Direct3D 12. sysinfo uses 0.57.0 independently.

Use Rust stable MSVC and run `cargo test --workspace --locked` and `cargo build --release --locked` from desktop-rs. Run `./package.ps1` only in a disposable Windows test environment with Inno Setup 6. The packaging test installs and removes its test copy. See .github/workflows/desktop-rust.yml. Run CI to exercise upgrades from Python 0.5.3, Rust 0.6.0 and Rust 0.6.1. The legacy clients discover the stable v0.6.2 desktop release independently of firmware 0.5.3.

The clock masks are from VuNMix 0.5.3, DSEG, Montserrat and LVGL. See licenses/clock-preview-fonts.txt. The bundled Rust espflash CLI is from https://github.com/esp-rs/espflash/releases/tag/v4.7.0.
