# Project file format

A project is one pretty-printed JSON document (`*.lvstudio`, format version 1). Asset paths are relative to the file.

```jsonc
{
  "format": 1,
  "name": "Thermostat",
  "display": { "width": 480, "height": 320, "round": false, "dpi": 130, "color_format": "RGB565", "device": "…" },
  "theme":   { "name": "Ocean", "kind": "default", "dark": true, "primary": "#F2A33A", "secondary": "#4FC3F7", "font": "montserrat_14" },
  "export":  { "out_dir": "", "prefix": "ui", "lvgl_include": "lvgl.h", "image_mode": "c_array", "split_screens": true, "event_stubs": true, "build_system": "cmake", "lvgl_component": "lvgl__lvgl", "lvgl_version": "9.6", "language": "c" },
  "screens": [ /* widget trees, the root of each is a widget of kind "screen" */ ],
  "styles":  [ { "id": 2, "name": "card", "props": { "bg_color": "#20242B", "radius": 14 } } ],
  "variables": [ { "id": 3, "name": "target_temp", "kind": "int", "value": 21 } ],
  "animations": [ { "id": 4, "name": "pulse", "on_screen_load": "home",
                    "steps": [ { "target": "status_label", "prop": "opacity", "from": 255, "to": 90, "duration": 900,
                                 "easing": "ease_in_out", "repeat": -1, "playback": 900 } ] } ],
  "assets": [ { "id": 5, "name": "logo", "kind": "image", "path": "assets/logo.png", "format": "auto" },
              { "id": 6, "name": "inter", "kind": "font", "path": "assets/Inter.ttf", "subset": true, "keep_chars": "äöü",
                "glyphs": [ { "name": "lightbulb", "code": "U+F0643" } ] } ],
  "components": [ { "id": 6, "name": "footer_bar", "root": { /* widget */ } } ],
  "next_id": 40
}
```

`theme.name` is an optional label for the project's theme in the editor and is omitted when empty; LVGL's theme is configured by `kind`, `dark`, `primary`, `secondary` and `font`.

`display.color_format` (`RGB565`, `RGB888`, `ARGB8888`, `XRGB8888`) is the colour format of the target framebuffer. The preview renders in it (RGB565 shows the same gradient banding as a 16-bit panel), images are converted to it, and the exported README lists the matching `LV_COLOR_FORMAT_DEFAULT` / `LV_COLOR_DEPTH` setting together with the other `lv_conf.h` options the UI needs (fonts, `LV_USE_OBSERVER`, ...).

Font assets (`kind: "font"`) have `subset` (default `true`, also for files saved before the field existed), `keep_chars` and an optional `glyphs` list of `{ "name": "...", "code": "U+F0643" }` (`code` accepts `U+`, `0x`, `\U` or bare hex). Glyph names are global across the project's font assets and must be unique. In a label text `\N{name}` expands to the named glyph, and `\U000F0643` / `\uF643` expand to the code point; unknown names and malformed escapes stay literal and unknown names produce a validation warning. On export a subset font keeps only the glyphs for the characters in the project's text (labels, options, tab names, variable start values), the declared glyphs, printable ASCII (when the font has it) and `keep_chars`, so the TTF linked into the firmware is a few kilobytes instead of the whole file. With `subset: false` the whole file is exported. The preview always draws with the whole font.

Icons can be mixed with ordinary text: when the UI uses a named glyph (or an icon code point typed directly), every text font gets the icon font, at its own size, as its LVGL `fallback`. Built-in fonts are `const`, so the export uses writable copies of them.

`display.board` is the id of the catalog board the project was made for (`crates/lvs-core/src/boards.rs`), empty for a custom display. Selecting a catalog board in Project settings ▸ Hardware clears `display.hw` so the board's preset description is used; editing that hardware saves a copy in `display.hw` (and "Reset to board preset" removes it again, so the preset is used once more). `display.hw` (optional) is a hardware description for custom displays, edited catalog-board hardware (stored next to `display.board`) and starter projects of boards that are not in the catalog: microcontroller, display and touch driver ids, pins, backlight (`none`, `gpio`, `pwm` or an I2C helper chip), and for SPI and 8080 parallel panels `invert` / `bgr` (inverted colours, swapped red and blue), `flip` (turned by 180°) and `gap_x` / `gap_y` (where the visible area starts inside the controller's memory). The display `bus` is `rgb16`, `spi`, `i80` (8080 parallel: `wr`, `rd`, `dc`, `cs`, `rst`, `data` with 8 or 16 pins, `freq_hz`) or `qspi` (`cs`, `sclk`, `data` with 4 pins, `rst`, `freq_hz`, 0 = the library's speed); RGB buses may also set `pclk_idle_high` / `de_idle_high` / `hsync_idle_low` / `vsync_idle_low` and `init_spi` (`cs`, `sclk`, `mosi`: the 3-wire SPI some controllers such as the ST7701 are set up over). `display.init` picks one of a controller's start-up sequences (`type1` ... `type9` for the ST7701). `display.hw.esphome_init_sequence` (default `[]`) is the byte-wise start-up table for ESPHome instead: a list of commands, each a list of bytes (`[[1], [255, 119, 1, 0, 0, 16], [205, 0]]`); the Hardware editor shows one command per line in decimal or `0x` hex and parser errors are never saved. A first entry of `[1]` is not a command: the export writes it as `- 1`, which makes ESPHome send its built-in start-up table 1. The Sunton ESP32-4848S040 preset carries this table; the other board presets keep an empty one. The backlight may also be `controller` (AMOLED: brightness set in the display controller, `enable_pin` powers the panel), and `native_usb` says the board's only USB port is the chip's own The touch controller may carry `swap_xy`, `mirror_x`, `mirror_y`, `raw_x_max`, `raw_y_max` (axis conversion, applied in that order) and, for resistive panels, `calibration` (TFT_eSPI's five `setTouch` numbers); its `reset` is `none`, `pin`, `i2c_byte` or `pca9557` (an I/O expander on the touch I2C bus). All of these fields are optional (`crates/lvs-core/src/hw.rs`; `lv-studio boards --hw <board id>` prints one).

`export.out_dir` is the folder the generated code is written to, relative to the project file or absolute. Empty means not chosen yet: the editor then asks on the first export and stores the answer (relative when the folder is inside the project folder); the CLI and MCP use `ui` next to the project meanwhile.

`export.lvgl_version` (`9.0` … `9.6`, default the newest) is the LVGL release the exported C is written for: renamed functions and constants use that release's spelling (e.g. `lv_chart_set_axis_range` vs `lv_chart_set_range`), 9.6 uses the per-flag setters and `lv_subject_create`, older ones the generic ones, and 9.0 has no variables (they are left out with a warning). The preview always runs the bundled LVGL. The data lives in `crates/lvs-core/src/compat.rs`.

`export.language` (`c`, `micropython`, `circuitpython` or `esphome`, default `c`) chooses what the export writes: LVGL C sources, Python for lv_micropython / lvgl_micropython, Python for CircuitPython (omnipython-lvgl), or an ESPHome package (see [EXPORT_TARGETS.md](EXPORT_TARGETS.md)). `export.language_chosen` (default `false`) says that someone picked the language: the editor asks on the first export of a project where it is `false` and `language` is `c`, then stores the answer. `lvgl_version` also applies to the Python exports (it picks the names of the binding: 9.3 for lv_micropython, 9.4 for lvgl_micropython, 9.6 for CircuitPython); ESPHome always bundles LVGL 9.6. `export.esphome_sleep_s` (default `0`, omitted from the file when zero) sets ESPHome's display sleep: after that many seconds without a touch the generated `hardware.yaml` turns off `display_backlight` and pauses LVGL; releasing a touch wakes it (`on_release`, so the wake tap does not click a widget). Sleep is skipped (with a warning) when the project has no supported hardware description. `export.esphome_offline_screen` (default empty, omitted from the file) names a screen that an ESPHome panel shows at start-up and whenever Home Assistant is not connected; the first other screen in the project opens when it connects. `export.esphome_name` (default empty, omitted from the file) is ESPHome's device name, which names the exported device file `<name>.yaml` and the hidden folder `.<name>/` beside it; empty takes the name from the project, and the first export from the editor or MCP stores it here. The other options (`build_system`, `lvgl_include`, `split_screens`, `lvgl_component`) only affect C.

`export.build_system` picks the build file written next to the sources: `cmake` (a plain CMake library, the default), `esp_idf` (an `idf_component_register` component with an explicit source list requiring `export.lvgl_component`: `lvgl__lvgl` for the component registry package, `lvgl` for LVGL copied into `components/`) or `none`.

A variable's `kind` is `int`, `float` or `string`. A `float` has three decimal places and a `value` within ±2000000. In C it is an integer subject holding thousandths, so that steps such as 0.2 add up exactly and neither `LV_USE_FLOAT` nor a recent LVGL is needed: use `ui_subject_set_float()` / `ui_subject_get_float()` from `ui_helpers.h`. The Python exports and ESPHome hold it as an ordinary float. It binds to label text, arcs, sliders (which show the nearest whole number) and `hidden_if_eq`; `checked`, rollers and dropdowns need an `int`.

A component with `export_function: true` (default `false`, omitted from the file when off) is also exported as a C function that creates one more copy of it at run time, as often as needed. `ui_components.h` / `ui_components.c` (included by `ui.h`) then have, for a component `<name>` and the export prefix `ui`:

```c
typedef struct { lv_obj_t * root; /* and the other members, see below */ } ui_<name>_t;
void ui_<name>_create(lv_obj_t * parent, ui_<name>_t * out);
```

It works in the C export only; the MicroPython, CircuitPython and ESPHome exports skip it with a warning. Actions on the component's widgets are not part of the function (the export warns about each).

The struct has one member per widget plus chart series, a styled drop-down's list and message box buttons; `root` is the component's root. The function uses the component's definition, so size, flag and style changes made on an instance on a screen are not in it. Variables bound in the component are shared by all copies; per-row values are set through the struct. `out` must not be NULL, and its pointers are invalid once that row (`out->root`) or its parent is deleted. With the prefix `ui`, a component named `anim_prop` is not exported (the export warns): `ui_anim_prop_t` is a type of `ui_helpers.h`.

## Theme and component bundles

Themes and components can be shared between projects as self-contained JSON bundles: `.lvtheme` (one theme) and `.lvcomp` (one component). Both have `"format": 1` and a `"kind"` (`"theme"` or `"component"`); imports reject unknown formats and the wrong kind. Names that collide with what the project already has are renamed (with a numeric suffix) and references are rewritten. Assets travel inside the bundle as base64 so the file is portable; on import they are written to the project's `assets/` folder (the project must be saved first if new assets have to be written).

```jsonc
// .lvtheme
{
  "format": 1, "kind": "theme", "name": "Ocean",
  "theme": { "kind": "default", "dark": true, "primary": "#2196F3", "secondary": "#F44336",
             "font": "ttf:inter:18", "name": "Ocean" },
  "styles": [ { "name": "card", "props": { "bg_color": "#20242B", "radius": 14 } } ],
  "assets": [ { "name": "inter", "kind": "font", "format": "auto", "subset": true,
                "keep_chars": "", "filename": "Inter.ttf", "data_base64": "AAEAAA…" } ]
}
```

Exporting a theme can leave out the shared styles (`include_styles: false`); the assets referenced by `theme.font` (`ttf:<asset>:<px>`) and, when styles are included, by style `bg_image_src` / `text_font` properties are embedded. Importing replaces the project's theme and merges the styles: a style with a new name is added, one whose name, properties and blocks already match is reused, and one with the same name but different properties or blocks is added under a unique name (`card2`). Assets with the same name, kind, format, `subset`, `keep_chars`, `glyphs` and identical bytes are reused; a conflicting asset gets a unique asset name and a unique file name in `assets/`. Importing a bundle with new assets into an unsaved project fails with "Save the project first…", because the files have nowhere to go; if writing an asset fails, files already written by that import are removed again. Screens, widgets, variables and animations are untouched.

```jsonc
// .lvcomp
{
  "format": 1, "kind": "component", "name": "card",
  "root": { /* widget tree */ },
  "export_function": true,   // omitted when off
  "styles": [ /* shared styles used by the subtree, including their blocks */ ],
  "variables": [ { "name": "temp", "kind": "int", "value": 21 } ],
  "animations": [ { "name": "pulse", "steps": [ /* … */ ], "on_screen_load": "" } ],
  "assets": [ /* images and fonts used by the subtree */ ]
}
```

A component that contains an instance of another component must have it detached before exporting. On import the whole bundle is validated before anything changes: the component (and its root widget) gets a name that is free in the project, every widget gets a fresh id and unique name, and styles (compared by name, properties and blocks), variables, animations and assets merge with the same rename-on-conflict rules as themes. Variables are reused only when name, kind, value and `home_assistant` are all identical, otherwise the imported variable gets a unique name; animations are reused only when name, steps and `on_screen_load` match; assets are reused only when name, kind, format, `subset`, `keep_chars` and bytes match. Animations whose steps target a widget inside the component's own subtree are rejected in both directions for now (animations on internal widgets aren't supported yet; target a widget outside the component instead). References inside the subtree (style refs, local style fonts/images, widget image props, variables, widget targets, keyboard text area links, animation targets and `play_animation` actions) are rewritten to the final names; `change_screen` targets and missing external references (including image/font assets) are left as they are and reported as warnings. Importing a bundle with new assets into an unsaved project fails with "Save the project first…"; failed asset writes are rolled back. The component is added to the Components tab, not instantiated.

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

### The shared layer

A navigation or status bar that belongs on every screen is a root in `screens` with `"shared_layer": true` (its `kind` is still `screen`). A project has at most one, kept last in the list. It is not a screen that can be loaded: it is drawn on top of whichever screen is shown, its background is not painted, and touches pass through where it has no widget. Screens do not shrink to make room for it, and it also covers pop-ups that a screen creates. Because it is never loaded or clicked itself, put events on its widgets, not on the layer.

* `hide_shared_layer` (on a screen, default `false`): the layer is hidden while that screen is shown.
* `current_on` (on a widget of the layer, default empty): the name of the screen on which the widget has the `checked` state, which is how a navigation button shows where you are. It follows renames of the screen.

```jsonc
"screens": [
  { "id": 1, "name": "home", "kind": "screen", "children": [ ] },
  { "id": 2, "name": "splash", "kind": "screen", "hide_shared_layer": true, "children": [ ] },
  { "id": 3, "name": "shared_layer", "kind": "screen", "shared_layer": true, "children": [
      { "id": 4, "name": "nav_home", "kind": "button", "align": "bottom_left", "current_on": "home",
        "events": [ { "trigger": "clicked", "action": "change_screen", "args": { "screen": "home" } } ] } ] }
]
```

Colors are `#RRGGBB`. Text may contain LVGL symbol glyphs (private-use code points); editors and MCP accept `{home}`
style tokens, font glyph escapes `\N{name}`, `\U000F0643` and `\uF643`. Fonts are `montserrat_8 … montserrat_48`, `unscii_8/16` or `ttf:<asset>:<px>`.
Radius `32767` means `LV_RADIUS_CIRCLE`.

Style selectors are `part`, `part:state` or `part:state+state`. The states are `alt`, `checked`, `focused`,
`focus_key`, `edited`, `hovered`, `pressed`, `scrolled`, `disabled` and `user_1` … `user_4` (`default` is the bare
part).

## Shared styles

A shared style keeps its base (main) look in `props` and can hold extra part/state blocks in `blocks`, keyed by a
canonical selector (`main:pressed`, `items:checked`, `main:pressed+focused`). `main` is never stored in `blocks`:
when a project loads, every key in `blocks` is canonicalised, so hand-written aliases such as `blocks["main"]`,
`blocks["main:default"]` or `blocks["main "]` fold into `props` and `main:default+pressed` is stored as
`main:pressed`. Existing values are kept when merging (values already in `props` win over a folded main block; exact
canonical keys win over aliases, and aliases merge in sorted order). Invalid selector keys are left untouched for
`validate()` to report. The empty `blocks` map is omitted from saved files, so projects from before blocks existed
load and save unchanged.

```jsonc
"styles": [
  {
    "id": 2, "name": "button",
    "props": { "bg_color": "#333333", "radius": 8 },
    "blocks": {
      "main:pressed": { "bg_color": "#111111" },
      "main:checked": { "bg_color": "#111111", "text_color": "#F6FF00" },
      "items:checked": { "bg_color": "#333333" }
    }
  }
]
```

A widget's `style_refs` entry `{ "style": "button", "selector": "main" }` applies the base block under `main` and
every extra block under its own selector. A single-block style (no `blocks`) keeps the older behaviour: its `props`
apply under the ref's selector, including non-main selectors such as `main:pressed`. For a multi-block style, a
non-main ref selector applies the matching block under that selector (once, without also applying the base there);
if no block matches, the base block falls back to that selector. An empty `props` with blocks applies only the
blocks. Widget local `styles` (also keyed by selector) override shared styles applied to the same selector;
applying a shared style (editor, `apply_style` / `ops::apply_style`) removes the widget's local entries for the
selectors that style covers so its base and state blocks take effect, while manually set local entries still win.

A button may set `"esphome_tap": true` alongside `events`. It defaults to false and is omitted
when off. Only ESPHome exports publish the button's clicks as a named event entity.

A widget may set `"home_assistant_action": {"action": "scene.turn_on", "entity": "scene.movie_night"}`
to call a Home Assistant action when clicked. Both fields default to empty and the object is
omitted when unset. `action` is a `domain.service` name such as `scene.turn_on` or `script.turn_on` (`scene.activate` is accepted as an alias for `scene.turn_on`);
`entity` is the target entity ID, and `scene.turn_on` requires a `scene.` entity. The field is
ESPHome-only: C, MicroPython and CircuitPython exports ignore it. In ESPHome it adds a guarded
`homeassistant.action` to the widget's `on_click` action and enables the native API when needed.

An optional `home_assistant` object on a variable applies only to ESPHome. For example,
`"home_assistant": {"entity":"climate.study","attribute":"temperature","write":true}`.
Omit the object for a local variable. The default attribute is empty (entity state) and
`write` defaults to false. All variables can read states and attributes. Float variables can
also write to an input_number state or climate temperature. Only Integer variables linked to an input_number state, climate temperature, a light
`brightness` attribute, or the state (no attribute) of a writable on/off entity (`switch`,
`light`, `input_boolean`, `fan`) allow writes. `binary_sensor` state links and other
attributes are read-only. Widget bindings still refer to the variable by name.

The complete catalog — widget types, properties, style properties, enums, events and actions — is machine readable:
`lv-studio mcp` → `get_catalog`, or the `lvstudio://catalog` resource.
