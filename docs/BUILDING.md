# Building from source

Most people should use the installers from the [releases page](https://github.com/georgewoodall82/lv-studio/releases/latest).
Build from source to hack on LV Studio or to run a version that has not been released yet.

LVGL is vendored in `third_party/lvgl` (v9.6.0, MIT) and compiled by `crates/lvgl-sys`, so no system LVGL is needed.
The first build takes a few minutes. On every platform you need three things: a **Rust toolchain**, a **C compiler**
and **libclang** (used by `bindgen`), plus Git.

## Linux

```bash
# Rust (any distro)
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

# Debian / Ubuntu
sudo apt install git build-essential pkg-config libclang-dev libxkbcommon-dev libwayland-dev libgl1-mesa-dev libx11-dev libxcursor-dev libxi-dev libxrandr-dev
# Fedora
sudo dnf install git gcc clang-devel libxkbcommon-devel wayland-devel mesa-libGL-devel libX11-devel libXcursor-devel libXi-devel libXrandr-devel
# Arch
sudo pacman -S git base-devel clang libxkbcommon wayland libx11 libxcursor libxi libxrandr
```

## macOS

```bash
xcode-select --install                 # compiler + libclang
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

## Windows

In PowerShell:

```powershell
winget install Rustlang.Rustup                       # Rust (MSVC toolchain)
winget install Microsoft.VisualStudio.2022.BuildTools --override "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
winget install LLVM.LLVM                             # libclang
winget install Git.Git
[Environment]::SetEnvironmentVariable("LIBCLANG_PATH", "C:\Program Files\LLVM\bin", "User")
```

Open a new terminal afterwards so the environment variable is picked up.

## Build and run

```bash
git clone https://github.com/georgewoodall82/lv-studio.git
cd lv-studio
cargo install --path crates/lv-studio --locked    # installs `lv-studio` into ~/.cargo/bin (Windows: %USERPROFILE%\.cargo\bin)
lv-studio                                         # open the editor
```

Or run it straight from the checkout without installing:

```bash
cargo run --release                                      # open the editor
cargo run --release -- examples/thermostat.lvstudio      # multi-screen dark UI with bindings & animation
cargo run --release -- examples/printer.lvstudio         # 3D printer touch UI: 5 screens, 800 × 480
cargo run --release -- examples/widget-gallery.lvstudio  # every widget on four screens
```

The editor is an [egui](https://github.com/emilk/egui) app (X11 or Wayland on Linux).

## Tests

```bash
cargo test --workspace -- --test-threads=1    # LVGL is not thread safe, so tests must not run in parallel
```

The tests that compile the generated C need a `cc` on the PATH (Linux and macOS).

## Building the installers

The installers are built by the [Release workflow](../.github/workflows/release.yml) on GitHub Actions. Run it by
hand from the Actions tab to get the files as downloadable artifacts, or push a version tag to publish a release:

```bash
# 1. bump `version` in the workspace Cargo.toml (and commit it)
# 2. tag and push; the tag must be "v" + that version
git tag v0.4.0 && git push origin v0.4.0
```

The packaging itself lives in `packaging/` and can be run locally on the matching OS:

| file | builds | needs |
|---|---|---|
| `packaging/linux/build-packages.sh VERSION BINARY OUT_DIR` | `.deb`, `.rpm`, `.AppImage` | `dpkg-deb`, `rpmbuild`, `curl`; for AppImage, `libxkbcommon-x11-0` and `libxcb-xkb1` on Debian/Ubuntu |
| `packaging/macos/build-dmg.sh VERSION BINARY OUT.dmg` | `.dmg` with an ad-hoc signed `LV Studio.app` | macOS (`sips`, `iconutil`, `hdiutil`, `codesign`) |
| `packaging/windows/installer.nsi` | per-user setup `.exe` | [NSIS](https://nsis.sourceforge.io) (`makensis`) |
| `packaging/windows/build-portable.ps1 -Version V -Binary EXE -Out ZIP` | portable `.zip` (program, icon, licence, examples) | PowerShell (`pwsh` or Windows PowerShell) |

Release binaries are built on Ubuntu 22.04 (so they run on distributions with glibc 2.35 or newer) and the Windows
build links the C runtime statically, so it needs no Visual C++ redistributable.
