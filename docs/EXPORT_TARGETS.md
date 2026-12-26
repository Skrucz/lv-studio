# Export targets: C, MicroPython, CircuitPython, ESPHome

A project exports to one of four targets. The first time a project is exported the editor asks which (and remembers
the answer in the project and as the default for new projects); change it any time under *Project ▸ Export settings ▸
Export as*, with `lv-studio export PROJECT --language c|micropython|circuitpython|esphome`, or in the project file
(`export.language`, see [PROJECT_FORMAT.md](PROJECT_FORMAT.md)). MCP agents use `set_export` with `language`.

All of them start from the same intermediate representation (the list of LVGL calls that the preview runs), so a
widget, a property or an action means the same thing everywhere. What differs is only how it is written down.

| | C | MicroPython | CircuitPython | ESPHome |
|---|---|---|---|---|
| Output | `ui.c/h`, one file per screen, helpers, build files | `ui.py`, `ui_helpers.py`, `ui_events.py`, `assets/` | the same files | `<name>.yaml`, and in the hidden folder `.<name>/`: `ui.yaml` (a package), optional `hardware.yaml`, `preview.yaml`, assets, helper headers |
| Runs on | any LVGL 9 build | [lv_micropython](https://github.com/lvgl/lv_micropython) or [lvgl_micropython](https://github.com/lvgl-micropython/lvgl_micropython) (`import lvgl`) | CircuitPython firmware with the `lvgl` module of [omnipython-lvgl](https://github.com/PyDevices/omnipython-lvgl) | ESPHome's [`lvgl:`](https://esphome.io/components/lvgl/) component |
| LVGL version | 9.0 – 9.6, your choice | the one your firmware bundles (set it in the export settings; 9.3 for lv_micropython, 9.4 for lvgl_micropython) | 9.6 (what omnipython-lvgl bundles) | 9.6 (what ESPHome bundles) |
| Custom fonts | TinyTTF, cut down to the used characters | TinyTTF if the firmware binds it, same subsetting | not bound: the default font is used (LVGL `.bin` fonts can be loaded) | ESPHome `font:` with only the used/declared glyphs the font has as `glyphs` (icon fonts are not given ASCII) |
| Images | C arrays or files | raw pixel files (`assets/*.bin`) or files | the same | ESPHome `image:` entries with `platform: file` (`assets/*.png`) |
| Variables | LVGL subjects | `ui_helpers.Var` objects | the same | `globals` + one refresh `script` per variable |
| Not exported | | | | chart, scale, calendar, message box (warning in the export) |

Every export collects **warnings** for anything that did not carry over (the code viewer, `lv-studio export` and the
MCP `generate_code` / `export_code` tools all show them). Nothing is dropped silently.

## The shared layer

A project's [shared layer](PROJECT_FORMAT.md#the-shared-layer) is exported to LVGL's top layer, so it is built once and stays while screens change. In C, MicroPython and CircuitPython it is a see-through container on `lv_display_get_layer_top()`, and each screen gets a `SCREEN_LOAD_START` handler that shows or hides it and checks the highlighted widgets; that also covers screens your own code loads. In ESPHome it is the `top_layer:` of the `lvgl:` component, with the same work in each page's `on_load`.

## MicroPython

```bash
lv-studio export project.lvstudio -o ui/ --language micropython --lvgl-version 9.3
```

Copy `ui.py`, `ui_helpers.py`, `ui_events.py` (and `assets/` when the UI has images or fonts) to the board, set up the
display and touch driver of your board as usual, then:

```python
import ui
ui.init()
```

* Widgets are module level variables named like in C: `ui.ui_temp_label.set_text("22°")`.
* Variables are `ui_helpers.Var` objects: `ui.ui_var_target_temp.set(23)` updates every bound widget, `.get()` reads it.
* `ui_events.py` is yours (created once). `Call function` actions call the function of that name in it.
* To try it on a computer, turn on *Example main* (`export.example_main`): `main.py` opens an SDL window in the
  lv_micropython unix port.
* The README next to the code lists the `lv_conf.h` options the firmware needs (built-in fonts, TinyTTF).

Things to know:

* The names follow the LVGL release you pick. lv_micropython bundles one fixed LVGL (9.3 when this was written), so switching
  a project that targets the newest release to MicroPython sets 9.3 for you (and back). A wrong choice shows up as an
  `AttributeError` for a renamed constant when the UI starts.
* The lv_micropython snapshot this was tested with does not bind the **list** and **spinner** widgets (its binding generator
  only reads `lvgl_private.h`) or **TinyTTF**. The export warns about each; `ui_helpers.ttf()` falls back to the default
  font with a message instead of crashing.
* Animations, bindings and the flex baseline helper are implemented in `ui_helpers.py`, not with LVGL's own subject API.

## CircuitPython

```bash
lv-studio export project.lvstudio -o CIRCUITPY/ --language circuitpython
```

The Python is the same as for MicroPython: both bind LVGL as `import lvgl as lv` with the same names, because both are
generated from LVGL's headers. What differs is the firmware: **stock CircuitPython has no LVGL**. The `lvgl` module comes
from [omnipython-lvgl](https://github.com/PyDevices/omnipython-lvgl), which has to be built into the firmware (its guide
*Build CircuitPython firmware with LVGL*; for a 16 MB ESP32-S3 board, *Flash LVGL CircuitPython on a Qualia*). The display
and touch screen are connected to LVGL by [OmniPython](https://github.com/PyDevices/omnipython)'s `appdev.lvgl.start()`,
which reads a `board_config.py` for the board: a [starter project](#starter-projects-for-micropython-and-circuitpython)
writes one. With *Example main* on, the export also writes a `code.py` that starts it.

* omnipython-lvgl's default build has the Montserrat fonts 14, 16, 24, 32 and 40 only. Built-in fonts are therefore looked
  up by `ui_helpers.font()`, which loads the missing size from `assets/montserrat_N.bin` (copy it from omnipython-lvgl's
  [`fonts` folder](https://github.com/PyDevices/omnipython-lvgl/tree/main/fonts)) and otherwise uses the nearest size
  it has. The README the export writes names the sizes your UI needs. The same helper is used for MicroPython.
* There is no TinyTTF binding, so TrueType fonts fall back to the default font (the export warns).
* `list` and `spinner` are bound (they are not in the lv_micropython snapshot).

## ESPHome

See the [Home Assistant guide](HOME_ASSISTANT.md) for the panel, thermostat, light
brightness and button tap walkthroughs. For linked projects, `ui.yaml` imports each
variable once using internal Home Assistant sensors: numeric states and attributes as
`sensor`, strings as `text_sensor`, and an Integer reading the state (no attribute) of a
`switch`, `light`, `input_boolean`, `fan` or `binary_sensor` as a `binary_sensor` with
`trigger_on_initial_state: true` whose `on_state` maps true to 1 and false to 0 (so the
panel picks up the current state on boot). An Integer reading a `light` `brightness`
attribute is the special dimmer case: a `sensor` reads the 0-255 brightness as 0-100
percent and a companion `binary_sensor` tracks the light's on/off state (off -> 0, and it
picks up the current state on boot). Incoming values run only the widget refresh script.
Local edits can also schedule an opted-in write: a writable on/off state sends
`<domain>.turn_on` when the Integer is nonzero and `<domain>.turn_off` when it is zero,
straight away (no delay). `input_number`, `climate` temperature and light brightness links
keep a 450 ms debounce and send their fixed action; a writable brightness link sends
`light.turn_on` with `brightness_pct` when the value is not 0, and `light.turn_off` at 0.
`binary_sensor` links and other attributes stay read-only for writes. The generated
`preview.yaml` uses a separate `preview-ui.yaml` package with local variables and no Home
Assistant connection. The editor simulator also uses the project's starting values.

```bash
lv-studio export project.lvstudio -o esphome/ --language esphome
cd esphome
esphome run .my-panel/preview.yaml   # the UI in a window on your computer (SDL2 and a C++ compiler needed)
esphome run my-panel.yaml            # after describing your display and touch controller in it
```

The layout suits the ESPHome dashboard, which lists every YAML file at the top of its configuration folder, so export
straight into that folder:

```
my-panel.yaml        yours: board, Wi-Fi, sensors. The only file the dashboard shows
.my-panel/
  ui.yaml  hardware.yaml  preview.yaml  preview-ui.yaml
  assets/  ui_helpers.h  ui_events.h  README.md
```

`my-panel` is the **Device name** in the export settings (`export.esphome_name`); left empty it comes from the project's
name. It is also the `esphome: name:`, so it is lowercase letters, digits and hyphens, at most 31 characters. The first
export from the editor (or MCP `export_code`) saves the name into the project, so renaming the project later keeps the same
files; `lv-studio export` never writes to the project file. Changing the device name starts a new device file and folder;
copy your settings across. ESPHome resolves `file:` and `includes:` paths from the
folder of the configuration being run, so `ui.yaml` names them as `.my-panel/...`; `preview-ui.yaml` is the same UI
without that prefix for the preview, which runs from inside the folder.

LV Studio 0.8.0 and older wrote every file at the top of the folder. The first export over such a folder copies your
`device.yaml` to `<name>.yaml` (pointing it at the new packages) and your `ui_events.h` into the new folder, deletes
nothing, and warns that the old files are no longer updated.

* `ui.yaml` is a package: `lvgl:` (pages, styles, theme), `font:`, `image:` (entries with `platform: file` and
  `assets/*.png` beside it), `globals:`, `script:`. It is regenerated on every export. Include it from your device
  configuration with `packages: ui: !include .my-panel/ui.yaml`.
* `hardware.yaml` is written for boards whose wiring LV Studio knows (the Sunton ESP32-4848S040 and similar ST7701S RGB
  panels with GT911 touch): PSRAM, the `backlight_output` / `display_backlight` light, `lcd_spi`, `touchscreen_bus`,
  `tft_display` and `tft_touch`, and the `lvgl:` display / touch keys. It is regenerated on every export from **Project ▸
  Display & device ▸ Hardware**; keep a copy if you edit it yourself. The generated device file includes it next to
  `ui.yaml`. ESPHome merges the two `lvgl:` blocks, so the UI package stays free of hardware ids and still works in
  `preview.yaml`.
* `<name>.yaml`, the device file, is created once and is yours: board, Wi-Fi, sensors. It includes `ui.yaml` and, for a supported board,
  `hardware.yaml`. When there is no hardware description, LV Studio cannot know your wiring and the display and touch
  blocks are commented examples. An existing device file is never overwritten: add
  `hardware: !include .my-panel/hardware.yaml` to it yourself if you choose such a board later.
* Custom `font:` entries list only the characters the UI uses plus declared glyphs/`keep_chars`, filtered to the font's cmap; a font that maps printable ASCII (a text font) also keeps printable ASCII, while icon fonts get only their used/declared icons.
* Icons inside ordinary text use `lv_font_t::fallback`. ESPHome has no YAML setting for it, so an `on_boot` lambda sets it on `ttf:` fonts and gives widgets that use a built-in Montserrat a copy with the fallback. In the Python exports `ui_helpers.with_fallback` copies the font; where the binding cannot load TrueType fonts (see above) icons do not show.
* `preview.yaml` uses ESPHome's `host` platform and an SDL display; the mouse is the touch screen, so you can click through the UI.
  It is also the quickest way to see what ESPHome makes of it, and needs none of the hardware ids.

**Offline screen.** *Export settings ▸ Offline screen* (`export.esphome_offline_screen`) names a boot screen. It is
written as the first page (with `skip: true`), so it shows at start-up, and an `interval:` switches between it and the
first other screen with `api.connected` (`state_subscription_only: true`, i.e. Home Assistant rather than the log viewer).
The package then enables `api:`, which needs Wi-Fi in your device file. `preview-ui.yaml` has neither and starts on the
first other screen.

**Display sleep.** Under *Project ▸ Export settings ▸ Display sleep (seconds)*, set a number from 1 to 3600 to turn the
backlight off and pause LVGL after that long without a touch (`on_idle` → `light.turn_off: display_backlight` and
`lvgl.pause: {show_snow: false}`). Releasing a touch resumes it (`on_release:` →
`lvgl.is_paused`, `light.turn_on`, `lvgl.resume`, `lvgl.widget.redraw`). It waits for the finger to
lift: with `on_touch:`, resuming while the finger is still down makes LVGL see the rest of the wake tap as a press on
whatever widget is under it. 0 (the default) writes no sleep actions. Sleep needs the generated `hardware.yaml`: without a
supported board, or without a backlight / touchscreen, LV Studio omits the actions that would refer to missing ids and
warns instead.

How things map:

| LV Studio | ESPHome |
|---|---|
| screens | `pages:` (`lvgl.page.show` with the transition for *Change screen*) |
| container, button, label, image, line, switch, checkbox, slider, dropdown, roller, text area, spinbox, keyboard, button matrix, arc, bar, LED, spinner, table, QR code, tab view, tile view, list | the widget of the same name |
| flex / grid layout | `layout:` with `flex_flow`, `flex_align_*`, `grid_columns`, … and the cells of the children |
| style properties and parts × states | the same names; `indicator:`, `knob:`, `pressed:`, `checked:` … blocks. States are lowercase (`alt`, `checked`, `focused`, `focus_key`, `edited`, `hovered`, `pressed`, `scrolled`, `disabled`, `user_1` … `user_4`); ESPHome takes one state per block, so a multi-state selector keeps the first state with a warning |
| shared styles | the base block in `style_definitions:` (applied with `styles:`), extra selector blocks inlined on the widget as nested `pressed:`, `checked:`, `items:` … blocks; a single-block style applied on a non-main part/state is inlined there too |
| theme (dark, primary and secondary colour) | `theme:` and per widget colours: ESPHome sets the default theme up with its own colours |
| Button ▸ Interactions ▸ Expose tap to Home Assistant | A template event named `<widget name> tap` and an `event.trigger` action on click. See [toggling a switch from a button](HOME_ASSISTANT.md#toggle-a-switch-from-a-touchscreen-button). |
| Widget ▸ Interactions ▸ Call Home Assistant action | A guarded `homeassistant.action` (`action` + `entity_id`) in the widget's `on_click` list, only while `api.connected` (plain connection, no state subscription required). `scene.activate` is accepted as an alias for `scene.turn_on`. See [activating a scene](HOME_ASSISTANT.md#activate-a-scene-from-a-touchscreen-button). |
| events and actions | `on_click:`, `on_press:`, … with ESPHome actions; what has none (animations, toggles) is a C++ lambda using `ui_helpers.h` |
| variables | `globals:`; changing one runs its `script:`, which updates every bound widget; bound widgets write back through `on_change` |

Shared style blocks export as separate LVGL styles in C, MicroPython and CircuitPython (`ui_style_button` for the base and e.g. `ui_style_button_pressed` / `ui_style_button_items_checked` for the extra blocks), applied together with their part/state selectors. In ESPHome the base block stays a `style_definitions:` entry while each extra block is written as the nested state/part block on every widget that uses the style.

Not exported (with a warning): **chart, scale, calendar and message box** (no ESPHome widget), alignments outside the
parent (`out_*`), the orientation of sliders / bars / switches (ESPHome follows the size), a start tab / tile other than
the first, and images given as a path instead of an image asset. A symbol shown by an
image widget becomes a label. List buttons are plain buttons in an ESPHome `list`.

## Starter projects for MicroPython and CircuitPython

An exported `ui.py` has no display: something has to create it and read the touch panel. For the boards in the catalog
(and any [hardware description](PROJECT_FORMAT.md)) *File ▸ Create starter project* and `lv-studio starter PROJECT
--framework micropython|circuitpython` write that part, with the UI exported into the folder you copy to the board
(`src/` or `CIRCUITPY/`). Each uses the library that already drives the part, nothing is written from scratch: where no
library exists for a board the choice is not offered, and the dialog says why.

| Board | MicroPython | CircuitPython |
|---|---|---|
| CrowPanel Advance 7.0″ (RGB, GT911, helper chip) | lvgl_micropython | omnipython-lvgl, display made in Python |
| MaTouch 7.0″ (RGB, GT911) | lvgl_micropython | omnipython-lvgl on CircuitPython's own `makerfabs_tft7` board definition |
| CrowPanel 5.0″ (RGB, GT911, PCA9557) | lvgl_micropython | no: 4 MB of flash, the LVGL firmware is about 3 MB |
| CrowPanel ESP Terminal 3.5″, MaTouch 3.5″ (ILI9488, 16-bit 8080 bus, FT6236) | lvgl_micropython | no: CircuitPython's `ParallelBus` is 8 bits wide |
| MaTouch 1.9″ (ST7789, 8-bit 8080 bus, CST816) | lvgl_micropython | no: the touch orientation of a rotated panel has to be calibrated |
| MaTouch 4.0″, Rotary 2.1″ (ST7701, RGB panel with 3-wire SPI start-up) | lvgl_micropython (`st7701`, marked work in progress upstream) | no: CircuitPython starts such panels through an I/O expander only |
| Waveshare ESP32-C6-LCD-1.3 (ST7789, SPI) | lvgl_micropython | no: 4 MB of flash |
| CrowPanel Pico 2.4″ (ILI9341, XPT2046, RP2040) | lv_micropython (generic `ili9xxx`, `xpt2046`) | no: 2 MB of flash |
| CrowPanel Pico 3.5″ (ILI9488, RP2040) | no: no ILI9488 driver for the Pico | no |
| MaTouch AMOLED 1.8″ (SH8601, QSPI) | no: no SH8601 driver in lvgl_micropython | no |

* **MicroPython** (ESP32): [lvgl_micropython](https://github.com/lvgl-micropython/lvgl_micropython) compiles the display and
  touch drivers into the firmware (`python3 make.py esp32 BOARD=... DISPLAY=... INDEV=...`; `build-firmware.sh` has the exact
  command). `src/board_setup.py` creates the bus, display and touch driver from the numbers at its top, `src/main.py`
  starts them, loads the UI and runs `TaskHandler`. The UI is exported for LVGL 9.4, the release it bundles. Touch panels
  with mirrored or swapped axes are calibrated by tapping targets once (the library stores the result).
* The firmware's REPL goes where the USB cable is: the UART (through the board's USB-to-serial chip) by default, the chip's own USB Serial/JTAG port when the board has no such chip (`native_usb` in the hardware description, and every ESP32-C6). On the wrong one `mpremote` only says `could not enter raw repl`. On Linux ModemManager also blocks the port: each starter README has a *Trouble connecting* section.
* Found on the first real board (Waveshare ESP32-C6-LCD-1.3, lvgl_micropython built for `ESP32_GENERIC_C6`): `display.invert_colors()` does not exist (the method is `set_color_inversion(True)`), and when the driver allocates its own draw buffers the ST7789 constructor failed with `ValueError: bad typecode` or the chip crashed with a Load access fault, depending on what had run before. Buffers allocated by the program first (`bus.allocate_framebuffer`, passed as `frame_buffer1` / `frame_buffer2`) worked on every boot, so the SPI and 8080 starters do that. `tests/python_starters.rs::display_methods_called_by_the_starters_exist` checks every method the starters call on `display` against the library (opt-in, `LVS_LVGL_MICROPYTHON_SRC`).
* **MicroPython** (Pico): the official lv_micropython and its generic SPI drivers; the driver files are copied to the board.
  LVGL 9.3.
* **CircuitPython**: firmware from [omnipython-builds](https://github.com/PyDevices/omnipython-builds) with omnipython-lvgl as a
  user module (`build-firmware.sh`), OmniPython's `omnipython` and `gt911` packages on the board, `CIRCUITPY/board_config.py`
  (display, touch, backlight), `CIRCUITPY/code.py` (`appdev.lvgl.start()`, `ui.init()`, `app.run()`).

None of the starters has run on a real board. What was checked: every generated Python file compiles; every keyword
argument of every call in `board_setup.py` / `board_config.py` exists in the library's own signature (`tests/python_starters.rs`
with clones of the libraries); and the exported UI runs in the real lvgl_micropython (unix port, LVGL 9.4), lv_micropython
(9.3) and omnipython-lvgl (the same `lvgl` module as the CircuitPython firmware, in a CPython wheel, 9.6), clicking every
button of every example. The pins, timings, helper-chip sequences and touch resets come from the vendors' documentation
and example code, like the C starters; each README says so and names the first numbers to try when something looks wrong.

## How this was tested

* `crates/lvs-core/tests/export_targets.rs` checks the structure of both outputs (files, translated constants, assets,
  warnings, determinism). With `LVS_MICROPYTHON=<path to a lv_micropython unix port binary>` it also runs every bundled
  example in the real binding on a headless display, pressing every button, and with `esphome` installed it validates
  every package with `esphome config`. Both are skipped (with a message) when the tool is missing.
* **MicroPython**, lv_micropython (LVGL 9.3.0, built with all fonts) against the preview (LVGL 9.6), pixels that differ by more
  than a few levels of 384 000 per screen: kitchen sink project (every widget and property, minus list and spinner) 2;
  widget gallery basic / input / display 0; the message box of the gallery's containers screen differs because LVGL 9.3 lays
  it out differently; printer screens ≤ 475 (animations caught mid-way). Clicks, variables and bindings, screen changes,
  `destroy()` and image assets were checked with a script (all pass).
* **CircuitPython**, the omnipython-lvgl wheel (the CPython build of the `lvgl` module the CircuitPython firmware gets;
  LVGL 9.6, like the preview): the widget gallery's first screen differs from the preview in 0 pixels when the Montserrat
  `.bin` fonts are next to it (1 763 of 384 000 with the nearest built-in size instead). Every example runs and every button
  can be pressed (`LVS_OMNIPYTHON`). The firmware itself was not built.
* **lvgl_micropython** (unix port, LVGL 9.4): every example runs and every button can be pressed (`LVS_LVGL_MICROPYTHON`); the
  gallery's first screen differs from the preview in 1 764 pixels, the same few as above: this build lacks Montserrat 48.
* **ESPHome**, each screen compiled with `esphome compile` for the `host` platform (LVGL 9.6, like the preview), run in a
  virtual X display and compared pixel by pixel:

  | screen | differing pixels | why |
  |---|---|---|
  | thermostat home / settings | 244 / 0 | an opacity animation caught mid-way |
  | printer home / files / settings / move | 265 / 0 / 0 / 0 | the pulsing LED |
  | printer temps | 1 205 | the temperature chart is not exported |
  | gallery basic | 0 | |
  | gallery input | 2 027 | the keyboard's key spacing differs slightly |
  | gallery display / containers | 22 153 / 24 400 | chart, scale, calendar and message box are not exported, the rest reflows; the list is approximated |

  Clicking "+" twice in the thermostat host build moves the variable from 21 to 23 and the arc and the label follow, so
  globals, scripts and bindings work.
* Not tested: a real board for either target, TrueType fonts in lv_micropython (the binding lacks TinyTTF), ESPHome on an
  ESP32 (the host build runs the same LVGL code from the same YAML), the ESPHome `lvgl.list` approximation beyond the
  gallery, and Windows / macOS for any of it.

### Rebuilding the test setup

* lvgl_micropython: `git clone https://github.com/lvgl-micropython/lvgl_micropython`, remove `-Werror` from
  `lib/micropython/ports/unix/Makefile` after the first (failing) build with a recent GCC, then
  `python3 make.py unix DISPLAY=sdl_display INDEV=sdl_pointer`; run `build/lvgl_micropy_unix` with `SDL_VIDEODRIVER=dummy`.
* omnipython-lvgl: `python -m venv v && v/bin/pip install omnipython-lvgl pillow`; `LVS_OMNIPYTHON=v/bin/python`.
  For `tests/python_starters.rs` also clone `PyDevices/omnipython` and unpack `circuitpython-stubs` from PyPI.

* lv_micropython: clone `lvgl/lv_micropython`, `git submodule update --init user_modules/lv_binding_micropython`, then inside
  it `git submodule update --init lvgl pycparser`; `make -C mpy-cross`, `make -C ports/unix submodules`,
  `make -C ports/unix VARIANT=lvgl` (remove `-Werror` from `ports/unix/Makefile` with a recent GCC; enable the built-in
  fonts you need in `user_modules/lv_binding_micropython/lv_conf.h`). The result is `ports/unix/build-lvgl/micropython`;
  run it with `-X heapsize=128M`.
* ESPHome: `pipx install esphome`; `esphome compile .<name>/preview.yaml` builds the host program (needs SDL2 development files),
  run it under `xvfb-run` and take a screenshot with `import -window root`.
