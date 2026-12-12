# Project file format

A project is one pretty-printed JSON document (`*.lvstudio`, format version 1). Asset paths are relative to the file.

```jsonc
{
  "format": 1,
  "name": "Thermostat",
  "display": { "width": 480, "height": 320, "round": false, "dpi": 130, "color_format": "RGB565", "device": "…" },
  "theme":   { "kind": "default", "dark": true, "primary": "#F2A33A", "secondary": "#4FC3F7", "font": "montserrat_14" },
  "export":  { "out_dir": "", "prefix": "ui", "lvgl_include": "lvgl.h", "image_mode": "c_array", "split_screens": true, "event_stubs": true, "build_system": "cmake", "lvgl_component": "lvgl__lvgl", "lvgl_version": "9.6", "language": "c" },
  "screens": [ /* widget trees, the root of each is a widget of kind "screen" */ ],
  "styles":  [ { "id": 2, "name": "card", "props": { "bg_color": "#20242B", "radius": 14 } } ],
  "variables": [ { "id": 3, "name": "target_temp", "kind": "int", "value": 21 } ],
  "animations": [ { "id": 4, "name": "pulse", "on_screen_load": "home",
                    "steps": [ { "target": "status_label", "prop": "opacity", "from": 255, "to": 90, "duration": 900,
                                 "easing": "ease_in_out", "repeat": -1, "playback": 900 } ] } ],
  "assets": [ { "id": 5, "name": "logo", "kind": "image", "path": "assets/logo.png", "format": "auto" },
              { "id": 6, "name": "inter", "kind": "font", "path": "assets/Inter.ttf", "subset": true, "keep_chars": "äöü" } ],
  "components": [ { "id": 6, "name": "footer_bar", "root": { /* widget */ } } ],
  "next_id": 40
}
```

`display.color_format` (`RGB565`, `RGB888`, `ARGB8888`, `XRGB8888`) is the colour format of the target framebuffer. The preview renders in it (RGB565 shows the same gradient banding as a 16-bit panel), images are converted to it, and the exported README lists the matching `LV_COLOR_FORMAT_DEFAULT` / `LV_COLOR_DEPTH` setting together with the other `lv_conf.h` options the UI needs (fonts, `LV_USE_OBSERVER`, ...).

Font assets (`kind: "font"`) have `subset` (default `true`, also for files saved before the field existed) and `keep_chars`. On export a subset font keeps only the glyphs for the characters in the project's text (labels, options, tab names, variable start values), printable ASCII and `keep_chars`, so the TTF linked into the firmware is a few kilobytes instead of the whole file. With `subset: false` the whole file is exported. The preview always draws with the whole font.

`display.board` is the id of the catalog board the project was made for (`crates/lvs-core/src/boards.rs`), empty for a custom display. `display.hw` (optional) is a hardware description for starter projects of boards that are not in the catalog: microcontroller, display and touch driver ids, pins, backlight (`none`, `gpio`, `pwm` or an I2C helper chip), and for SPI and 8080 parallel panels `invert` / `bgr` (inverted colours, swapped red and blue), `flip` (turned by 180°) and `gap_x` / `gap_y` (where the visible area starts inside the controller's memory). The display `bus` is `rgb16`, `spi`, `i80` (8080 parallel: `wr`, `rd`, `dc`, `cs`, `rst`, `data` with 8 or 16 pins, `freq_hz`) or `qspi` (`cs`, `sclk`, `data` with 4 pins, `rst`, `freq_hz`, 0 = the library's speed); RGB buses may also set `pclk_idle_high` / `de_idle_high` / `hsync_idle_low` / `vsync_idle_low` and `init_spi` (`cs`, `sclk`, `mosi`: the 3-wire SPI some controllers such as the ST7701 are set up over). `display.init` picks one of a controller's start-up sequences (`type1` ... `type9` for the ST7701). The backlight may also be `controller` (AMOLED: brightness set in the display controller, `enable_pin` powers the panel), and `native_usb` says the board's only USB port is the chip's own The touch controller may carry `swap_xy`, `mirror_x`, `mirror_y`, `raw_x_max`, `raw_y_max` (axis conversion, applied in that order) and, for resistive panels, `calibration` (TFT_eSPI's five `setTouch` numbers); its `reset` is `none`, `pin`, `i2c_byte` or `pca9557` (an I/O expander on the touch I2C bus). All of these fields are optional (`crates/lvs-core/src/hw.rs`; `lv-studio boards --hw <board id>` prints one).

`export.out_dir` is the folder the generated code is written to, relative to the project file or absolute. Empty means not chosen yet: the editor then asks on the first export and stores the answer (relative when the folder is inside the project folder); the CLI and MCP use `ui` next to the project meanwhile.

`export.lvgl_version` (`9.0` … `9.6`, default the newest) is the LVGL release the exported C is written for: renamed functions and constants use that release's spelling (e.g. `lv_chart_set_axis_range` vs `lv_chart_set_range`), 9.6 uses the per-flag setters and `lv_subject_create`, older ones the generic ones, and 9.0 has no variables (they are left out with a warning). The preview always runs the bundled LVGL. The data lives in `crates/lvs-core/src/compat.rs`.

`export.language` (`c`, `micropython`, `circuitpython` or `esphome`, default `c`) chooses what the export writes: LVGL C sources, Python for lv_micropython / lvgl_micropython, Python for CircuitPython (omnipython-lvgl), or an ESPHome package (see [EXPORT_TARGETS.md](EXPORT_TARGETS.md)). `export.language_chosen` (default `false`) says that someone picked the language: the editor asks on the first export of a project where it is `false` and `language` is `c`, then stores the answer. `lvgl_version` also applies to the Python exports (it picks the names of the binding: 9.3 for lv_micropython, 9.4 for lvgl_micropython, 9.6 for CircuitPython); ESPHome always bundles LVGL 9.6. The other options (`build_system`, `lvgl_include`, `split_screens`, `lvgl_component`) only affect C.

`export.build_system` picks the build file written next to the sources: `cmake` (a plain CMake library, the default), `esp_idf` (an `idf_component_register` component with an explicit source list requiring `export.lvgl_component`: `lvgl__lvgl` for the component registry package, `lvgl` for LVGL copied into `components/`) or `none`.

## Widget

```jsonc
{
  "id": 16, "name": "btn_plus", "kind": "button",
  "x": -40, "y": 8, "w": 56, "h": 56,           // w/h: pixels, "50%" or "content"
  "align": "right_mid",                          // 9 inside + 12 outside alignments
  "props": { },                                  // widget specific, see `get_catalog`
  "styles": {                                    // local styles, key = part[:state[+state]]
    "main": { "radius": 32767, "bg_color": "#2A2F38" },
    "main:pressed": { "bg_color": "#F2A33A" }
  },
  "style_refs": [ { "style": "card", "selector": "main" } ],
  "flags": { "scrollable": false },              // overrides of LVGL's defaults
  "states": ["checked"],                         // initial states
  "layout": { "kind": "flex", "flow": "row", "main": "space_between", "cross": "center", "track": "auto" },
  "cell":   { "grow": 1 },                       // placement inside a flex / grid parent
  "events": [ { "trigger": "clicked", "action": "change_screen", "args": { "screen": "settings", "anim": "move_left", "time": 300 } } ],
  "bindings": [ { "prop": "text", "variable": "target_temp", "format": "%d°" } ],
  "children": [ ]
}
```

Colors are `#RRGGBB`. Text may contain LVGL symbol glyphs (private-use code points); editors and MCP accept `{home}`
style tokens. Fonts are `montserrat_8 … montserrat_48`, `unscii_8/16` or `ttf:<asset>:<px>`.
Radius `32767` means `LV_RADIUS_CIRCLE`.

The complete catalog — widget types, properties, style properties, enums, events and actions — is machine readable:
`lv-studio mcp` → `get_catalog`, or the `lvstudio://catalog` resource.
