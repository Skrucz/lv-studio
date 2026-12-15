# LV Studio

<p align="center"><b>A visual UI designer for <a href="https://lvgl.io">LVGL</a> — in Rust.</b><br>
Drag, style and wire up embedded UIs on a canvas that is rendered by the <i>real</i> LVGL library,<br>
then export clean C code. Comes with an MCP server so AI agents can design alongside you.</p>

<p align="center"><a href="https://georgewoodall82.github.io/lv-studio/"><b>Website</b></a> · <a href="#install">Install</a> · <a href="docs/MCP.md">MCP reference</a></p>

<p align="center"><img src="docs/screenshots/editor-dark.png" alt="LV Studio editing a 3D printer UI" width="900"></p>

## Why

SquareLine Studio and EEZ Studio are the tools people reach for to design LVGL UIs. LV Studio is an open, scriptable
alternative built around one idea: **the preview must never lie**.

* The canvas is drawn by **LVGL 9.6 itself** (compiled in, run in a sandboxed worker process) — same fonts, same
  anti-aliasing, same flex/grid layout, same theme, same pixels as on your device.
* The **code generator and the preview execute the same instruction list**. What you see is literally the sequence of
  `lv_*` calls that gets written to your `.c` files.
* Everything the GUI can do, an **AI agent can do over MCP** — on the very document you have open.

## Features

| | |
|---|---|
| **Design** | Infinite canvas with rulers, grid, snapping guides, zoom/pan, resize handles, multi-select, align & distribute, in-place text editing, drag-and-drop from the widget palette, reorder by dragging in the hierarchy |
| **Widgets** | 27 LVGL 9 widgets (plus list items, tabs and tiles): container, label, button, image, line, switch, checkbox, slider, dropdown, roller, text area, spinbox, keyboard, button matrix, arc, bar, LED, spinner, scale, chart, table, QR code, calendar, list, tab view, tile view, message box … |
| **Layout** | Absolute positioning with 9-point alignment, **flex** and **grid** layouts, percent/content sizing, per-child grow & cells |
| **Styling** | Full LVGL style model — 69 properties, every part (`main`, `indicator`, `knob`, …) × state (`pressed`, `checked`, `disabled`, …), gradients, shadows, outlines, transforms; **shared styles**; Material palette picker; custom TTF fonts, cut down to the characters your UI uses on export |
| **Behaviour** | Events → actions (change screen with transition, set text/value, show/hide, add/clear state, play animation, call your C function), **variables** with data bindings (LVGL subjects), **animations** |
| **Reuse** | Components (linked prefabs), copy/paste, duplicate, wrap in container |
| **Assets** | PNG/JPG/BMP/GIF/WebP → LVGL image arrays (ARGB8888, RGB565, RGB565A8, RGB888, L8, A8) or files; TTF/OTF via tiny_ttf |
| **Simulate** | Press **F5**: the real LVGL runtime runs inside the editor — click, drag, type, switch screens, watch animations |
| **Export** | LVGL 9 **C**: `ui.c/h`, one file per screen, styles, images, fonts, helpers, CMake, and a user-owned `ui_events.c` that is never overwritten. Or **MicroPython** (lv_micropython / lvgl_micropython), **CircuitPython** (omnipython-lvgl), or an **ESPHome** package (`lvgl:` YAML) — the first export asks which, once — see [docs/EXPORT_TARGETS.md](docs/EXPORT_TARGETS.md) |
| **Devices** | A display catalog on the *New project* screen (tabs per manufacturer; picking a display fills in resolution, colour format and pixel density), 21 generic size presets, any custom size, light/dark LVGL theme, RGB565/ARGB preview formats |
| **Starter projects** | For supported boards: a ready-to-flash **ESP-IDF**, **Arduino**, **MicroPython** or **CircuitPython** project with the screen and touch working, your UI exported into it, and a beginner README. Offered after creating a project, or any time via *File ▸ Create starter project* (`lv-studio starter`) |
| **AI** | MCP server: 50+ tools, a design guide, prompts. Agents render screenshots, click through the UI, validate and export |
| **Quality of life** | Undo/redo, command palette (Ctrl+K), crash isolation (the renderer lives in its own process), recovery snapshots, light & dark editor themes |

<p align="center"><img src="docs/screenshots/printer-screens.png" alt="3D printer example, five screens" width="900"><br>
<sub>examples/printer.lvstudio — five linked screens with live bindings, presets and a pulsing status LED</sub></p>

## In the browser

The whole editor also runs in a web page, with the real LVGL as the preview: **[open it](https://georgewoodall82.github.io/lv-studio/app/)** (details in [docs/WEB.md](docs/WEB.md)). Projects,
exports and starter projects are downloads; the AI-agent (MCP) server is desktop only.

## Install

Download the installer for your system from the [latest release](https://github.com/georgewoodall82/lv-studio/releases/latest).

| System | Download |
|---|---|
| **Windows** 10/11 (64-bit) | [`LV-Studio-Windows-x64-setup.exe`](https://github.com/georgewoodall82/lv-studio/releases/latest/download/LV-Studio-Windows-x64-setup.exe) |
| **Windows** 10/11, portable (no install) | [`LV-Studio-Windows-x64-portable.zip`](https://github.com/georgewoodall82/lv-studio/releases/latest/download/LV-Studio-Windows-x64-portable.zip) |
| **macOS** Apple silicon (M1 and later) | [`LV-Studio-macOS-arm64.dmg`](https://github.com/georgewoodall82/lv-studio/releases/latest/download/LV-Studio-macOS-arm64.dmg) |
| **macOS** Intel | [`LV-Studio-macOS-x86_64.dmg`](https://github.com/georgewoodall82/lv-studio/releases/latest/download/LV-Studio-macOS-x86_64.dmg) |
| **Linux** x86-64 (glibc 2.35+) | [`LV-Studio-x86_64.AppImage`](https://github.com/georgewoodall82/lv-studio/releases/latest/download/LV-Studio-x86_64.AppImage) |
| **Linux** Debian, Ubuntu, Mint | [`lv-studio-linux-x86_64.deb`](https://github.com/georgewoodall82/lv-studio/releases/latest/download/lv-studio-linux-x86_64.deb) |
| **Linux** Fedora, RHEL, openSUSE | [`lv-studio-linux-x86_64.rpm`](https://github.com/georgewoodall82/lv-studio/releases/latest/download/lv-studio-linux-x86_64.rpm) |
| **Linux** (any distro with snapd) | [Snap Store](https://snapcraft.io/lv-studio) — `sudo snap install lv-studio` |

### Windows

Run the setup program. It installs for your user only (no administrator rights), adds a Start menu entry and opens
`.lvstudio` files. The installer is not code-signed, so Windows SmartScreen may say *"Windows protected your PC"*:
click **More info**, then **Run anyway**.

Prefer not to install anything? Download the portable zip instead, unzip it anywhere and run `lv-studio.exe`. It writes no
registry keys and adds no Start menu entry; delete the folder to remove it. Settings are kept in `%APPDATA%\lv-studio`.
The program is unsigned too, so the SmartScreen warning is the same.

### macOS

Open the disk image and drag **LV Studio** onto **Applications**. The app is not signed with an Apple developer
certificate, so the first launch is blocked with a message that Apple cannot check it. To open it anyway, either
right-click the app and choose **Open** (then **Open** again), or go to **System Settings ▸ Privacy & Security** and
click **Open Anyway**. From a terminal: `xattr -dr com.apple.quarantine "/Applications/LV Studio.app"`.

### Linux

```bash
# AppImage: no installer; reads the system graphics libraries
chmod +x LV-Studio-x86_64.AppImage && ./LV-Studio-x86_64.AppImage

# Debian / Ubuntu / Mint
sudo apt install ./lv-studio-linux-x86_64.deb

# Fedora / RHEL / openSUSE
sudo dnf install ./lv-studio-linux-x86_64.rpm

# Snap (any distro with snapd)
sudo snap install lv-studio
```

The packages are built on Ubuntu 22.04 and need glibc 2.35 or newer (e.g. Ubuntu 22.04+ or Debian 12+).
The AppImage uses the host's glibc and graphics stack, so it is not for musl-only distributions such as Alpine.
If FUSE is unavailable, launch with `./LV-Studio-x86_64.AppImage --appimage-extract-and-run`.
Builds with the matching `.AppImage.zsync` release asset support AppImageUpdate; they do not update automatically.

The deb, rpm and snap install the `.desktop` launcher, icon, and `.lvstudio` file association.

The editor follows the system theme when available (light otherwise). Use **View** to choose light or dark, or to return to the system theme.

> **Platform status:** developed and tested on Linux. The Windows and macOS builds are compiled and smoke-tested on
> every release (command line export and render), but they have had little testing with the graphical editor on real
> machines. Please open an issue for anything that misbehaves.

**Building from source** (to hack on LV Studio or run an unreleased version): see [docs/BUILDING.md](docs/BUILDING.md).

### Command line

The same program is the command line tool. With the deb/rpm, snap or a source build it is on your `PATH` as `lv-studio`; with the AppImage run
`./LV-Studio-x86_64.AppImage export ...`; on macOS it is `"/Applications/LV Studio.app/Contents/MacOS/lv-studio"`; on Windows it is
`"$env:LOCALAPPDATA\Programs\LV Studio\lv-studio.exe"`.

```bash
lv-studio                                    # editor
lv-studio PROJECT.lvstudio                   # open a project
lv-studio export PROJECT -o ui/              # generate C code
lv-studio export PROJECT -o ui/ --language micropython   # or: esphome (see docs/EXPORT_TARGETS.md)
lv-studio render PROJECT --screen home -o home.png --scale 2
lv-studio validate PROJECT
lv-studio new "My UI" --size 800x480 --template thermostat   # or: blank, hello, printer
lv-studio mcp [PROJECT] [--http 7421]        # MCP over stdio (headless)
```

## Boards and starter projects

*File ▸ New project* shows a catalog of displays, grouped by manufacturer. Pick one and its options are filled in with
the best values for that display. Pick **Custom display** for any other screen.

For boards with hardware support LV Studio then offers to create a **starter project**: a folder with the display and
touch screen already working, your UI exported into it, and a `README.md` that explains how to build and flash it. Choose
**ESP-IDF**, **Arduino**, **MicroPython** or **CircuitPython** (see below). Your own code goes into the one `main.c` / `.ino` / `main.py` file; the display code lives apart. The
export folder is set for you, so pressing **Export** updates the UI inside the starter project. You can create one
at any time from the *File* menu, or with `lv-studio starter project.lvstudio --framework espidf -o DIR`.

| Display | Starter projects |
|---|---|
| Elecrow CrowPanel Advance 7.0″ HMI (ESP32-S3, 800 × 480) | ESP-IDF, Arduino, MicroPython, CircuitPython (hardware revisions V1.3 – V1.5) |
| Elecrow CrowPanel ESP32 Display 5.0″ HMI, DIS07050H (ESP32-S3, 800 × 480) | ESP-IDF, Arduino, MicroPython (hardware version V3.0) |
| Elecrow CrowPanel ESP Terminal 3.5″ parallel, DLC35010R (ESP32-S3, 480 × 320, ILI9488) | Arduino, MicroPython |
| Elecrow CrowPanel Pico Display 2.4″ DIS09024P (RP2040, resistive touch) | Arduino, MicroPython |
| Elecrow CrowPanel Pico Display 3.5″ DIS01135P (RP2040, resistive touch) | Arduino |
| Makerfabs MaTouch ESP32-S3 Parallel TFT 7.0″ (800 × 480) | ESP-IDF, Arduino, MicroPython, CircuitPython |
| Makerfabs MaTouch ESP32-S3 Parallel TFT 3.5″ ILI9488, ESP32S335D (480 × 320) | Arduino, MicroPython |
| Makerfabs MaTouch 1.9″ TFT Breakout, MA1989BRK (320 × 170, ST7789V2) | Arduino, MicroPython |
| Makerfabs MaTouch 4.0″ ST7701 (480 × 480), Rotary IPS 2.1″ ST7701 (480 × 480, round) | Arduino (GFX Library for Arduino), MicroPython |
| Makerfabs MaTouch AMOLED 1.8″ SH8601 (368 × 448) | Arduino (GFX Library for Arduino) |
| Waveshare ESP32-C6-LCD-1.3 (ESP32-C6, 240 × 240, no touch) | ESP-IDF, Arduino, MicroPython |

The starter projects for these boards compile (ESP-IDF 5.5, Arduino ESP32 core 3.3.12, earlephilhower RP2040 core), but
only the CrowPanel Advance 7.0″ Arduino project has been run on a real board so far: please report what does not work.

**MicroPython and CircuitPython starters** use the libraries that already drive these displays, and the ones that need
a library nobody has written are left out (the reason is shown in the *Create starter project* dialog and by
`lv-studio starter`). They are checked against the libraries' own code (every call's arguments, and the exported UI runs in
the real library), not run on the boards:

* **MicroPython**: [lvgl_micropython](https://github.com/lvgl-micropython/lvgl_micropython) on the ESP32 boards (RGB, SPI and
  8080 parallel panels, ST7701, GT911 / FT6x36 / CST816 touch), and the official
  [lv_micropython](https://github.com/lvgl/lv_micropython) with its generic drivers on the Pico (ILI9341 + XPT2046).
  Left out: the AMOLED (no SH8601 driver), the Pico 3.5″ (no ILI9488 driver for the Pico).
* **CircuitPython**: stock CircuitPython has no LVGL; the starters use [omnipython-lvgl](https://github.com/PyDevices/omnipython-lvgl)
  (build the firmware once) and [OmniPython](https://github.com/PyDevices/omnipython)'s `appdev.lvgl`. Only the RGB boards with
  16 MB of flash are done: CircuitPython's parallel bus is 8 bits wide, the LVGL firmware does not fit smaller flash, and rotated
  touch panels need a calibration that cannot be generated.

**Your own hardware:** on the *New project* screen pick **Custom display**, then under *Starter project hardware* choose
the microcontroller, the display driver and the touch driver (pins have sensible defaults; *Pins and timing* lets you change
them). The same editor is in *Project settings ▸ Hardware*. Supported so far:

| Part | Choices |
|---|---|
| Microcontroller | ESP32-S3 and ESP32-C6 (ESP-IDF, Arduino or MicroPython), Raspberry Pi Pico / RP2040 (Arduino, earlephilhower core, or MicroPython); CircuitPython on 16 MB ESP32-S3 boards with an RGB panel |
| Display driver | 16-bit RGB parallel panel (ESP32-S3), ST7701 (RGB panel set up over 3-wire SPI, ESP32-S3) and SH8601 AMOLED (QSPI, ESP32-S3), ST7789 (SPI, or 8080 parallel on the ESP32-S3), ILI9341 and ILI9488 (SPI, or 8080 parallel for the ILI9488 on the ESP32-S3), ILI9225 176 × 220 SPI |
| Touch driver | GT911, FT6236 / FT3168 and CST816 / CST826 (I2C), XPT2046 (resistive, SPI, Raspberry Pi Pico only), or none |

Touch controllers that count from another corner or in another range can be swapped, mirrored and stretched
(`swap_xy`, `mirror_x`, `mirror_y`, `raw_x_max`, `raw_y_max`), and a display can be turned by 180° (`flip`) or start at an offset
inside its controller's memory (`gap_x`, `gap_y`).

Starter projects are generated from that description: the Arduino ones use LovyanGFX (RGB, SPI and 8080 parallel panels
on the ESP32 family), the GFX Library for Arduino (ST7701 and SH8601, which LovyanGFX lacks) or TFT_eSPI (SPI displays LovyanGFX has no driver for, such as the ILI9225, and everything on the
Pico), the ESP-IDF ones `esp_lcd` (RGB and SPI panels). The description can also be a JSON file:
`lv-studio boards --hw rp2040` prints one, `lv-studio starter project.lvstudio --framework arduino --hw my_board.json`
uses it. Adding parts is a few lines of data; see `AGENTS.md`.

## Using the generated code

```c
#include "ui.h"

lv_init();
/* ... create your display and input devices ... */
ui_init();                       /* builds every screen and loads the first one */
lv_label_set_text(ui_temp_label, "22°");   /* widgets are globals: ui_<name> */
lv_subject_set_int(ui_var_target_temp, 23); /* variables drive bound widgets (LVGL 9.6: pointer; before 9.6: &ui_var_target_temp) */
```

* Add the output folder to your build (a `CMakeLists.txt` is included; ESP-IDF projects can export a component instead)
  and apply the `lv_conf.h` options listed in the generated `README.md` (for example `LV_USE_OBSERVER` for bindings
  and `LV_USE_TINY_TTF` for custom fonts).
* **Choose your LVGL version per project** (*Project ▸ Export settings ▸ LVGL version*, 9.0 – 9.6). The exported
  code then uses exactly the API of that release: no deprecated calls on 9.6, the older names on 9.1 – 9.5. Variables and
  bindings need 9.1+. The preview always runs the bundled LVGL 9.6.
* The first **Export** (Ctrl+E) asks for the output folder and remembers it in the project; after that it writes there
  directly. Change it any time under *Project ▸ Export settings ▸ Output folder*.
* Pick the display **colour format** (e.g. RGB565) under *Project ▸ Display & device*: the preview renders in it, so gradients
  show the banding your device will have.
* **MicroPython and ESPHome:** *Project ▸ Export settings ▸ Export as* (or `lv-studio export --language micropython|esphome`) writes the same UI as Python for lv_micropython or as an ESPHome package instead of C. The generated code is run against real lv_micropython and a real ESPHome build in the tests; what maps and what does not is in [docs/EXPORT_TARGETS.md](docs/EXPORT_TARGETS.md).
* `ui_events.c` is created once and then belongs to you: put the bodies of your `Call C function` actions there. Prefer your own files (or a `main.cpp`)? Turn off *Event stubs* in Project settings; the prototypes stay in `ui_events.h`.

## AI agents (MCP)

Start the editor and connect any MCP client to `http://127.0.0.1:7421/mcp`:

```bash
claude mcp add --transport http lv-studio http://127.0.0.1:7421/mcp
```

or run it headless: `lv-studio mcp project.lvstudio`. Agents can read the project, add and restyle widgets (atomic
`batch` edits, one undo step), **render screenshots with the real LVGL**, drive the simulator to test navigation, validate
and export. See [docs/MCP.md](docs/MCP.md) for the full tool reference. The server only accepts local connections.

## How it works

```
 project (.lvstudio, JSON) ──► lvs-core ── emit ──► IR: a list of lv_* calls
                                   │                     │
                                   │                     ├─► codegen ─► C files for your firmware
                                   │                     └─► lvs-sim  ─► real LVGL (child process) ─► pixels + widget bounds
                                   ▼
                      egui editor  ◄─────────────►  MCP server (stdio / HTTP)   both edit the same Session
```

| crate | role |
|---|---|
| `crates/lvgl-sys` | Builds the vendored LVGL, generates bindings and a name→function dispatcher from them |
| `crates/lvs-core` | Document model, widget/style catalog, editing operations, undo, IR emission, C generation, validation |
| `crates/lvs-sim` | Runs the IR against LVGL in a worker process; frames, hit-testing rectangles, live input |
| `crates/lvs-mcp` | MCP server (JSON-RPC over stdio and loopback HTTP) |
| `crates/lv-studio` | The egui application and the CLI |

Because LVGL is C with global state, it runs in `lv-studio --sim-worker` (the editor re-executes itself); if a
widget configuration ever crashes LVGL the editor shows a message, restarts the worker and keeps your work.

The project file is plain JSON, see [docs/PROJECT_FORMAT.md](docs/PROJECT_FORMAT.md).

## Tests

```bash
cargo test --workspace -- --test-threads=1    # more in docs/BUILDING.md
```

includes end-to-end checks that every widget renders without LVGL errors, that every call the generator can emit exists
in LVGL, that the **generated C compiles** against the LVGL headers with `-Wall -Wextra`, that clicks in the simulator
change state and navigate, and a scripted MCP session.

## Status

LV Studio is young. It covers the day-to-day LVGL design workflow end to end, but a few things are not there yet:
LVGL's `menu`, `win`, `span`, `canvas`, `animimg` and `imagebutton` widgets, styling of sub-objects such as the drop-down
list popup, translations and MicroPython output. The Windows and macOS builds have had little testing with the graphical editor so far. Issues and pull
requests are welcome.

## License

MIT for LV Studio. LVGL (MIT), Inter and JetBrains Mono (SIL OFL 1.1) and the Lucide icons (ISC) are bundled — see
[THIRD_PARTY.md](THIRD_PARTY.md).
