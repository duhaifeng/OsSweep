# OsSweep

[English](README.md) | [简体中文](README.zh-CN.md)

A lightweight cleaner for macOS and Linux. Scan first, preview what was found, then confirm before anything is removed. The interface follows that same order: look at disk space, inspect each path and size, and only then move the selected items to the Trash.

The current version is written in Rust:

- `sweep-core`: disk scan, size accounting, platform rules, and safe cleanup
- `sweep-gui`: native egui interface, without a WebView

Without a flag, `ossweep` opens the graphical interface. The same binary can also scan or analyze an app from the terminal.

The interface follows the system language on first launch and currently supports English and Simplified Chinese. The flag button beside the OsSweep icon shows the current language; click it to switch. The choice is remembered. `--lang en` or `--lang zh-Hans` overrides the language for that run.

## Features

- Disk overview with available space
- System caches and logs
- Developer caches such as Xcode and simulator data
- Package-manager caches for npm, Cargo, pnpm, and the user `.cache` directory
- Preview of every path and size before cleanup
- Selected items go to the Trash first, so they can be restored
- App uninstall: lists installed apps with icons, sortable by name or size, then finds leftover data in `~/Library` (Application Support, Caches, Preferences, Containers, and similar locations) and hidden home-directory folders
  - Exact Bundle ID matches are selected by default; name-only matches and system-level files are left unchecked
  - Files that belong to another installed app, such as `com.x.App.Beta`, are excluded; a running app cannot be uninstalled
  - On Linux, apps installed from system packages stay listed, but the package itself is left for the system package manager

## Requirements

- [Rust](https://rustup.rs) stable with the 2024 edition (1.95 or newer)

On Linux, the interface also needs the usual windowing libraries. On Debian or Ubuntu:

```bash
sudo apt-get install build-essential pkg-config \
  libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev libxkbcommon-dev libwayland-dev
```

## Build and run

```bash
cargo run -p sweep-gui
```

On macOS and Linux, `./restart.sh` rebuilds and starts the app. It stops a previous build of this repository first, so the binary can be replaced.

```bash
./restart.sh                  # debug build, open the interface
./restart.sh --release        # release build
./restart.sh -- --scan        # remaining arguments are passed to the program
```

Scan without opening a window:

```bash
cargo run -p sweep-gui -- --scan
```

## Command line

These flags stay in the terminal.

```bash
ossweep --scan
ossweep --analyze
ossweep --analyze "App Name"
ossweep --lang en --scan
```

`--scan` prints the largest findings and the total size. `--analyze` lists installed apps; with a name, it prints that app's bundle and leftover files, including which ones would be selected by default.

## Packages

Packaging scripts live in the repository. They are not required to build from source.

| Script | Output |
| --- | --- |
| `./package-mac.sh` | `dist/OsSweep.app` and a zip, on macOS |
| `./package-deb.sh` | `dist/ossweep_<version>_amd64.deb`. On Linux x86_64 it builds locally; elsewhere it builds `linux/amd64` with Docker |

On macOS, a copy downloaded from the browser is quarantined. If the system says the app is damaged or cannot be opened, clear that attribute and open it again:

```bash
xattr -dr com.apple.quarantine /Applications/OsSweep.app
```

If `OsSweep.app` is not in Applications, use its actual path.

There is no Windows installer script. OsSweep currently targets macOS and Linux.

## Safety

- Home, `Library`, Documents, Desktop, Downloads, and other protected paths are never deleted
- By default only known cache locations under the user directory are scanned
- Cleanup always asks for confirmation first

## Development

```bash
cargo test
cargo build --release -p sweep-gui
```

## License

[MIT](LICENSE). You may use, modify, and distribute this software, including in commercial products, as long as the copyright notice and license text stay with the copies.
