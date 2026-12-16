# FerroCord

Installs custom tweaks into your Discord client. One small window: pick your Discord, press
Install. Tweaks are JavaScript plugins in `plugins/`, compiled into the program, so the `.exe`
is the whole installer.

## Using it

Double-click `ferrocord.exe` (Windows 10 or 11). Nothing else needs to be installed.

1. Close Discord completely (check the tray icon).
2. Pick the install in the list. Use Browse if yours is not listed.
3. Press Install, then open Discord again.

Press Update / Repair after Discord updates itself, or after you tick or untick a plugin.
Uninstall puts Discord's original files back.

Windows SmartScreen may say the app is unrecognised, because the .exe is not code-signed.
Choose "More info", then "Run anyway".

## Building the .exe

You need these only to build. The finished .exe needs none of them.

* Rust from <https://rustup.rs>, with the default `msvc` toolchain
* Visual Studio Build Tools with the "Desktop development with C++" workload

Then, in this folder:

    cargo build --release --bin ferrocord

The program is `target\release\ferrocord.exe`, about 3 to 4 MB.

`.cargo/config.toml` links the C runtime into the .exe (`+crt-static`), so a fresh Windows
install does not need the Visual C++ Redistributable or any other DLL. `Cargo.toml` turns on
link-time optimisation and stripping to keep the file small, and `#![windows_subsystem = "windows"]`
in `src/main.rs` keeps the black console window from opening.

## What is baked into the .exe

* `runtime/*.js` and `plugins/*.js`, with `include_str!` in `src/bundle.rs`
* the window icon, `assets/icon-64.rgba`, with `include_bytes!` in `src/main.rs`
* the file icon and version information, which `build.rs` writes into the .exe from `assets/icon.ico`

To embed another file, put it in `assets/` and read it with
`const DATA: &[u8] = include_bytes!("../assets/your-file.bin");`. The path is relative to the
`.rs` file that contains the line. `assets/make_icon.py` redraws the icon files.

## Command line

The same installer as a console program, for scripts and testing:

    cargo run --bin ferrocord-cli -- status
    cargo run --bin ferrocord-cli -- install ptb

## Adding a plugin

1. Put the script in `plugins/`. It registers itself with `FerroCord.register({ name, start(api) })`.
2. Add one entry to `plugins` in `src/bundle.rs`. It then appears as a checkbox in the window.
3. Rebuild, then press Update / Repair.

Helpers that several plugins share live in `runtime/` and are listed under `runtime` in
`src/bundle.rs`.

## If the window does not open

The window is drawn with OpenGL 2.0 or newer. On a very old PC or a virtual machine without
graphics drivers, install the latest graphics driver.

## Development

    cargo test
