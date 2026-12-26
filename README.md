# LV Studio

<p align="center"><b>A visual UI designer for <a href="https://lvgl.io">LVGL</a> — in Rust.</b><br>
Drag, style and wire up embedded UIs on a canvas that is rendered by the <i>real</i> LVGL library,<br>
then export clean C code. Comes with an MCP server so AI agents can design alongside you.</p>

<p align="center"><a href="docs/GETTING_STARTED.md"><b>Getting started</b></a> · <a href="docs/HOME_ASSISTANT.md">Home Assistant guide</a> · <a href="docs/README.md">All docs</a> · <a href="https://georgewoodall82.github.io/lv-studio/">Website</a> · <a href="#install">Install</a></p>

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
| **Design** | Infinite canvas with rulers, grid, snapping guides, zoom/pan, resize handles, multi-select, align & distribute, in-place text editing, drag-and-drop from the widget palette, drag onto a container to nest, reorder by dragging in the hierarchy |
| **Widgets** | 27 LVGL 9 widgets (plus list items, tabs and tiles): container, label, button, image, line, switch, checkbox, slider, dropdown, roller, text area, spinbox, keyboard, button matrix, arc, bar, LED, spinner, scale, chart, table, QR code, calendar, list, tab view, tile view, message box … |
| **Layout** | Absolute positioning with 9-point alignment, **flex** and **grid** layouts, percent/content sizing, per-child grow & cells |
| **Styling** | Full LVGL style model — 69 properties, every part (`main`, `indicator`, `knob`, …) × state (`pressed`, `checked`, `disabled`, …), gradients, shadows, outlines, transforms; **shared styles** with base plus per-part/state blocks; Material palette picker; custom TTF fonts, cut down to the characters your UI uses on export |
| **Behaviour** | Events → actions (change screen with transition, set text/value, show/hide, add/clear state, play animation, call your C function), **variables** (integer, decimal or text) with data bindings (LVGL subjects), **animations** |
| **Reuse** | A **shared layer** for the navigation or status bar that every screen shows, components (linked prefabs, with a preview on hover), shareable **theme bundles** (`.lvtheme`) and **component bundles** (`.lvcomp`) to move themes, styles, components and their fonts/images between projects, copy/paste, duplicate, wrap in container |
| **Assets** | PNG/JPG/BMP/GIF/WebP → LVGL image arrays (ARGB8888, RGB565, RGB565A8, RGB888, L8, A8) or files; TTF/OTF via tiny_ttf |
| **Simulate** | Press **F5**: the real LVGL runtime runs inside the editor — click, drag, type, switch screens, watch animations |
| **Export** | LVGL 9 **C**: `ui.c/h`, one file per screen, styles, images, fonts, helpers, CMake, and a user-owned `ui_events.c` that is never overwritten. Or **MicroPython** (lv_micropython / lvgl_micropython), **CircuitPython** (omnipython-lvgl), or an **ESPHome** package (`ui.yaml`, optional generated `hardware.yaml`, display sleep) — the first export asks which, once — see [docs/EXPORT_TARGETS.md](docs/EXPORT_TARGETS.md) |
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

**If the editor crashes**, it shows a report the next time it starts (and under **Help ▸ Last crash report…**): the
version, system, graphics card, memory use, project size and the names of your last actions, plus the error when there
was one. It is kept on your computer and nothing is sent; paste it into an issue if you want the crash fixed. The reports
are in the `lv-studio/crashes` folder of your configuration directory.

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
| Sunton ESP32-4848S040 4.0″ HMI (ESP32-S3, 480 × 480, ST7701S, GT911) | Arduino (GFX Library for Arduino), MicroPython |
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
* **MicroPython and ESPHome:** *Project ▸ Export settings ▸ Export as* (or `lv-studio export --language micropython|esphome`) writes the same UI as Python for lv_micropython or as an ESPHome package instead of C. For ESPHome, boards whose wiring LV Studio knows (such as the Sunton ESP32-4848S040) also get a `hardware.yaml` package with the display, touch, backlight and LVGL wiring; **Display sleep (seconds)** adds after-touch idle sleep. The generated code is run against real lv_micropython and a real ESPHome build in the tests; what maps and what does not is in [docs/EXPORT_TARGETS.md](docs/EXPORT_TARGETS.md).
* `ui_events.c` is created once and then belongs to you: put the bodies of your `Call C function` actions there. Prefer your own files (or a `main.cpp`)? Turn off *Event stubs* in Project settings; the prototypes stay in `ui_events.h`.

## Connect a display to Home Assistant

> Full step-by-step guide, including on/off switch links and button tap events: [docs/HOME_ASSISTANT.md](docs/HOME_ASSISTANT.md).

Choose **Project ▸ Export settings ▸ Export as ▸ ESPHome**. The editor and the exported
`preview.yaml` use local values, so trying a control in preview cannot change your home.
The display uses the same design with live values from Home Assistant.

### Start with a blank panel

1. Add a **Label**. In **Interactions ▸ Data bindings**, click **Link new Home Assistant variable**.
   Paste an entity ID such as `sensor.deck_temperature`. Leave **Attribute** empty to read
   the state. Set **Text** to `Outside: {value} °C` if the sensor reports Celsius.
   The shortcut creates a String so readings like 18.5 keep their decimals.
2. Add a **Slider**. Use the same shortcut, enter `input_number.brightness` and tick
   **Send changes to Home Assistant**. Set the slider minimum and maximum in Design to match
   the helper. Number controls use whole units, so choose a helper with step 1.
3. To show the slider's value beside it, add another label. Click the **link icon** in
   Data bindings and pick the slider's variable from **Variable**. Set **Text** to
   `Brightness: {value}%`. The two widgets now share one subscription.
4. Export, install the updated firmware and try changing the helper in Home Assistant.
   The slider and label should follow. Move the slider and check the helper after you pause.

Use **Data ▸ Variables ▸ Link to Home Assistant** to connect existing variables. Editing
a link affects all its widgets. **Integer** rounds incoming numbers to the nearest whole
unit. **String** displays text or a number exactly as received. To read an attribute,
enter its key, for example `current_temperature` on `climate.study`. Links start read-only.
You can enable writes for an Integer reading an `input_number` state, a `climate` entity's
`temperature` attribute, a `light` entity's `brightness` attribute, or the state of a
`switch`, `light`, `input_boolean` or `fan` with no attribute. Slider, arc and spinbox
value bindings and **Set variable** or **Increment variable** actions can all edit the same
number.

### Switch a lamp from the panel

Bind an LVGL **Switch** to an **Integer** variable and
link it to `switch.desk_lamp` with **Attribute** empty. On export, an Integer linked to a
`switch`, `light`, `input_boolean`, `fan` or `binary_sensor` state reads a
`binary_sensor: platform: homeassistant` source with `trigger_on_initial_state: true` that
maps `on` to `1` and `off` to `0`, so the switch follows Home Assistant and picks up the
current state on boot. Tick **Send changes to Home Assistant** on a `switch`, `light`,
`input_boolean` or `fan` link to write back: the panel sends `<domain>.turn_on` when the
Integer is nonzero and `<domain>.turn_off` when it is zero, straight away (no delay).
`binary_sensor` links are read-only. Most links with an **Attribute** stay on the numeric
read-only path, except a `light` `brightness` link on an Integer variable: it reads 0-100%
(scaled from 0-255, and off means 0) and, with **Send changes to Home Assistant** on, sends
`light.turn_on` with `brightness_pct` for nonzero values or `light.turn_off` at 0 after the
usual 450 ms pause. Writing still requires
**Allow the device to perform Home Assistant actions** in the ESPHome integration; reads
do not. Export, flip the switch on the panel and the lamp should change; change the lamp
in Home Assistant and the switch should follow. If you use a **Button** instead of a Switch,
tick **Checkable** in **Behavior ▸ Flags** first or it won't toggle.

### Try the thermostat

Open the thermostat example. Under **Data ▸ Variables ▸ Connect thermostat**, enter
`climate.study` (replace it with your entity) and click **Link setpoint and status**.
This connects `target_temp` to `temperature` with writes enabled, and `status` to
`hvac_action`. The arc and +/− buttons set the same target. Use a single-setpoint
thermostat and match its units and range. The example uses 10–30 and whole steps.
If your thermostat lacks `hvac_action`, clear **Attribute** on `status` to show its mode instead.

### Set up the panel once

- Export into your ESPHome configuration folder. Only your device file, `<name>.yaml`, sits
  at the top; the rest goes in the hidden folder `.<name>/`, so the dashboard shows one device.
- Keep your working board and network configuration in the device file. Use the generated
  `ui.yaml` package and, for a supported board, `hardware.yaml` (display, touch, backlight
  and LVGL wiring). On a new panel the device file is a starting point and needs Wi-Fi and
  `api:` setup. Re-export leaves an existing device file untouched.
- Linked variables enable the [ESPHome native API](https://esphome.io/components/api/) in the
  package. Configure API encryption in the device file before installation. Add the panel
  through the [ESPHome integration](https://www.home-assistant.io/integrations/esphome/).
- For writes, open **Settings ▸ Devices & services ▸ ESPHome**, configure this panel and enable
  **Allow the device to perform Home Assistant actions**. Only grant this to a trusted panel.
  Reads and tap events do not require this permission.
- Labels show `--` until a valid reading arrives, on an invalid reading, or after the last
  subscribed API client disconnects. Controls may still show their previous position.
  No offline edits are queued. A new reading or a disconnect cancels a pending numeric edit,
  and never schedules a write. Numeric writes wait 450 ms without another edit and use
  `input_number.set_value` or `climate.set_temperature`; on/off writes use
  `<domain>.turn_on` / `<domain>.turn_off` and send straight away.
  The display updates locally first. Check Home Assistant for confirmation if the action
  is denied, the number is outside the allowed range or an attribute stops updating.

## Toggle a Home Assistant switch from a touchscreen button

1. Choose *Project ▸ Export settings ▸ Export as ▸ ESPHome*. Select the **Button** in the outline
   (its child label has separate interactions). Give it a unique name such as `desk_lamp`.
2. Open **Interactions** and tick **Expose tap to Home Assistant**. Export and upload the updated
   firmware using your working panel configuration. The panel needs networking, the ESPHome native
   API (`api:`) and the [ESPHome integration](https://www.home-assistant.io/integrations/esphome/).
   LV Studio regenerates `ui.yaml` and leaves your device file alone.
3. In Home Assistant, find **desk_lamp tap** under the panel. Tap twice and check that the
   [event entity](https://www.home-assistant.io/integrations/event/) timestamp updates each time.
4. Create an automation with the **Event received** entity trigger, select **desk_lamp tap** and
   event type **tap**, then choose **Switch: Toggle** and select your switch. Save and try it.
   On older versions use a state trigger on the entity's timestamp, excluding transitions from
   or to `unknown` and `unavailable`. The event type stays the same on consecutive taps.

The switch target lives in Home Assistant, so you can change it without reflashing. The button
still runs its local click actions. This sends taps only and does not mirror switch state. If
you already toggle the switch with a press sensor, disable that automation to avoid double toggles.

## Run a Home Assistant scene from a touchscreen button

Select the **Button** with **Export as** set to ESPHome, open **Interactions** and tick
**Call Home Assistant action**. The **Action** defaults to `scene.turn_on`; enter the scene's
entity ID such as `scene.movie_night` under **Entity ID**. Export and upload, then enable
**Allow the device to perform Home Assistant actions** for the panel in the ESPHome integration.
Pressing the button calls the action while the panel is connected to Home Assistant. The same
fields work for other actions like `script.turn_on` or `light.toggle`; local click actions still
run too.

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
