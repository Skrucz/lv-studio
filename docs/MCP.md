# MCP reference

LV Studio exposes its whole document model to AI agents through the [Model Context Protocol](https://modelcontextprotocol.io).

## Connecting

* **Live** — start the editor; it serves MCP on `http://127.0.0.1:7421/mcp` (port auto-increments if busy). Agents then edit *the project you have open* and you see every change instantly. In Claude Code:

  ```bash
  claude mcp add --transport http lv-studio http://127.0.0.1:7421/mcp
  ```

* **Headless** — no GUI needed, the server edits a project file directly (auto-saves after every change):

  ```json
  { "mcpServers": { "lv-studio": { "command": "lv-studio", "args": ["mcp", "/path/to/project.lvstudio"] } } }
  ```

The HTTP endpoint binds to loopback only and rejects requests whose `Host` or `Origin` header is not local.

## Instructions sent to the agent

> LV Studio is a visual UI designer for LVGL 9 (embedded GUI library). You edit a project made of screens containing a tree of widgets, then export C code. Pixels are rendered by the real LVGL library, so `render_screen` shows exactly what the device will show.
> 
> Workflow: 1) `get_project` to see the display size, screens, styles and variables. 2) `get_catalog` (optionally with `kind`) to learn a widget's properties and enum values. 3) Build the UI with `add_widget` / `update_widget` / `set_style`, or send many edits atomically with `batch`. 4) ALWAYS check your work with `render_screen` and iterate. 5) `validate`, then `export_code`.
> 
> Widgets are referenced by name (unique, a C identifier) or numeric id. Colors are "#RRGGBB". Sizes are pixels, "50%" or "content". Positions are relative to the parent's content area; `align` (e.g. "center", "top_right") plus x/y offsets position a widget inside its parent. Containers can use flex or grid layouts (`layout`), which then control children positions.
> Read the `lvstudio://guide` resource for design conventions.

## Tools

### Inspect

#### `get_project`

Overview of the open project: display, theme, screens (with widget counts), styles (base `properties` plus extra selector `blocks`), variables, assets, components, animations, selection and file state.

#### `get_catalog`

Describe widget types: properties with types/defaults, parts, states, style properties, enum values and actions. Pass `kind` to get one widget type only (smaller). Call this before using unfamiliar properties.

| argument | | description |
|---|---|---|
| `kind` | string | Optional widget type, e.g. "slider" |
| `section` | string | Which part of the catalog (default: widgets summary). `all` = every section with widget types as summaries; get one widget type's full definition with `kind`. |

#### `get_screen`

Return the widget tree of a screen as a compact outline (default) or full JSON.

| argument | | description |
|---|---|---|
| `screen` | string | Screen name or id (default: the screen open in the editor) |
| `format` | string |  |
| `depth` | integer | Max depth for json format |

#### `get_widget`

Full JSON description of one widget (and optionally its subtree).

| argument | | description |
|---|---|---|
| `widget` | string/integer · required | Widget name (preferred) or numeric id |
| `depth` | integer | Child depth to include (default 0 = none) |

#### `find_widgets`

Search widgets by name, kind or text content.

| argument | | description |
|---|---|---|
| `query` | string |  |
| `kind` | string |  |

#### `get_selection`

The widgets currently selected in the editor (if a human is working in the GUI) and the current screen.

#### `validate`

Check the project for problems that would break the export (duplicate names, missing assets, dangling references, ...).

#### `list_devices`

List the built-in display presets usable with set_display `device`.

#### `list_boards`

List the display boards in the catalog usable with set_display `board` (plus the pseudo id "custom" for a custom display).

### See & test

#### `render_screen`

Render a screen with the real LVGL library and return it as a PNG image plus the bounds of every widget (pass include_bounds: false to leave them out and save tokens). Use it after every change to check the result.

| argument | | description |
|---|---|---|
| `screen` | string | Screen name or id (default: current) |
| `scale` | integer | Integer upscale factor (default 1) |
| `annotate` | boolean | Draw widget bounding boxes |
| `include_bounds` | boolean | Return the bounds of every widget (default true). Set false for a much smaller reply on big screens. |
| `highlight` | array | Only draw boxes for these widgets |

#### `simulate`

Run the interactive LVGL simulation: perform actions (click widgets, drag, wait) and return a screenshot plus the active screen. Use it to test navigation and events.

| argument | | description |
|---|---|---|
| `screen` | string | Start screen (default: current) |
| `actions` | array · required | Each item is one of: {"click": widget}, {"click_at": [x, y]}, {"long_press": widget, "ms": 800}, {"drag": {"from": [x,y], "to": [x,y], "ms": 300}}, {"wait": ms} |
| `settle_ms` | integer | Wait after the last action (default 400) |
| `scale` | integer |  |
| `include_bounds` | boolean | Return the bounds of every widget (default true). Set false for a much smaller reply. |

### Edit

#### `batch`

Apply several edit operations atomically (all or nothing, one undo step). `operations` is a list of {tool, arguments} using any editing tool (add_widget, update_widget, set_style, create_style, ...).

| argument | | description |
|---|---|---|
| `operations` | array · required |  |

#### `add_screen`

Add a new screen. With `shared_layer: true`, add the project's one shared layer instead: a screen drawn on top of every screen (navigation bar, status bar). Build it with add_widget like a screen; set `current_on` on its nav buttons to the screen on which each is `checked`, and `hide_shared_layer` on screens that should not show it.

| argument | | description |
|---|---|---|
| `name` | string |  |
| `shared_layer` | boolean | add the shared layer instead of a screen |

#### `add_widget`

Add a widget (and optionally a whole subtree via `children`). Any patch field (x, y, w, h, align, props, style, layout, ...) can be given at the same time. `kind` may also be the name of a component, or the preset `layout_box` (an invisible flex row container with no background, border or padding).

| argument | | description |
|---|---|---|
| `parent` | string/integer | Widget name (preferred) or numeric id |
| `kind` | string · required |  |
| `index` | integer | Position among siblings (default: last) |
| `children` | array | Nested widget specs, same fields as add_widget |
| `x` | integer |  |
| `y` | integer |  |
| `w` | integer/string | Width: pixels, "50%" or "content" |
| `h` | integer/string | Height: pixels, "50%" or "content" |
| `align` | string | e.g. top_left, center, bottom_mid, out_right_mid |
| `name` | string | Unique C identifier (renames the widget) |
| `current_on` | string | Widgets of the shared layer: the screen on which this one is checked (nav buttons); empty = none |
| `hide_shared_layer` | boolean | Screens: do not show the shared layer on this one |
| `props` | object | Widget specific properties, see get_catalog (e.g. {"text": "Hi"} for a label) |
| `style` | object | Local styles: {"bg_color": "#fff"} (main part) or {"indicator:checked": {"bg_color": "#0f0"}}. null removes a property. |
| `style_refs` | array |  |
| `flags` | object | {"hidden": true, "scrollable": false, "clickable": true, ...} |
| `states` | array | Initial states: checked, disabled, ... |
| `layout` | object | {kind: none\|flex\|grid, flow, main, cross, track, cols, rows, grid_col_align, grid_row_align} |
| `cell` | object | Child placement in a flex/grid parent: {grow, col, row, col_span, row_span, x_align, y_align} |
| `locked` | boolean |  |
| `note` | string |  |
| `home_assistant_action` | object/null | ESPHome only: call this Home Assistant action on click, e.g. {"action": "scene.turn_on", "entity": "scene.movie_night"} (`scene.activate` is accepted as an alias); null removes it. |

#### `update_widget`

Change a widget: position/size/alignment, props, local styles, flags, states, layout, rename, Home Assistant action.

| argument | | description |
|---|---|---|
| `widget` | string/integer · required | Widget name (preferred) or numeric id |
| `x` | integer |  |
| `y` | integer |  |
| `w` | integer/string | Width: pixels, "50%" or "content" |
| `h` | integer/string | Height: pixels, "50%" or "content" |
| `align` | string | e.g. top_left, center, bottom_mid, out_right_mid |
| `name` | string | Unique C identifier (renames the widget) |
| `current_on` | string | Widgets of the shared layer: the screen on which this one is checked (nav buttons); empty = none |
| `hide_shared_layer` | boolean | Screens: do not show the shared layer on this one |
| `props` | object | Widget specific properties, see get_catalog (e.g. {"text": "Hi"} for a label) |
| `style` | object | Local styles: {"bg_color": "#fff"} (main part) or {"indicator:checked": {"bg_color": "#0f0"}}. null removes a property. |
| `style_refs` | array |  |
| `flags` | object | {"hidden": true, "scrollable": false, "clickable": true, ...} |
| `states` | array | Initial states: checked, disabled, ... |
| `layout` | object | {kind: none\|flex\|grid, flow, main, cross, track, cols, rows, grid_col_align, grid_row_align} |
| `cell` | object | Child placement in a flex/grid parent: {grow, col, row, col_span, row_span, x_align, y_align} |
| `locked` | boolean |  |
| `note` | string |  |
| `home_assistant_action` | object/null | ESPHome only: call this Home Assistant action on click, e.g. {"action": "scene.turn_on", "entity": "scene.movie_night"} (`scene.activate` is accepted as an alias); null removes it. |

#### `set_style`

Set (or with null remove) local style properties on a widget part/state.

| argument | | description |
|---|---|---|
| `widget` | string/integer · required | Widget name (preferred) or numeric id |
| `selector` | string | part[:state], default "main" |
| `properties` | object · required | e.g. {"bg_color": "#202830", "radius": 12} |

#### `delete_widget`

Delete a widget (or a whole screen) and its children. (destructive)

| argument | | description |
|---|---|---|
| `widget` | string/integer · required | Widget name (preferred) or numeric id |

#### `move_widget`

Move a widget to another parent / position.

| argument | | description |
|---|---|---|
| `widget` | string/integer · required | Widget name (preferred) or numeric id |
| `parent` | string/integer · required | Widget name (preferred) or numeric id |
| `index` | integer |  |

#### `duplicate_widget`

Duplicate a widget with its subtree.

| argument | | description |
|---|---|---|
| `widget` | string/integer · required | Widget name (preferred) or numeric id |

#### `reorder_widget`

Change the z-order of a widget among its siblings.

| argument | | description |
|---|---|---|
| `widget` | string/integer · required | Widget name (preferred) or numeric id |
| `to` | string · required |  |

#### `create_style`

Create a shared style. `selector` picks the block the properties go into: `"main"` (default, the base block) or a part/state selector such as `"main:pressed"` or `"items:checked"`. The response includes the canonical `selector`, the base `properties` and the `blocks` map.

| argument | | description |
|---|---|---|
| `name` | string · required |  |
| `selector` | string | part[:state] block to write, default "main" (the base block) |
| `properties` | object |  |

#### `update_style`

Change a shared style block's properties (null removes one), rename the style, or both. `selector` defaults to `"main"`; other selectors address extra blocks like `"main:pressed"`. Removing the last property of a non-main block removes that block. The response always includes the canonical `selector`, the selected block's `properties` (the base block for `main`, also when renaming only) and the style's `blocks` map.

| argument | | description |
|---|---|---|
| `name` | string · required |  |
| `selector` | string | part[:state] block to edit, default "main" |
| `properties` | object |  |
| `rename` | string |  |

#### `delete_style`

Delete a shared style (removes it from widgets). (destructive)

| argument | | description |
|---|---|---|
| `name` | string · required |  |

#### `apply_style`

Apply a shared style to a widget part/state. A multi-block style applied with selector `"main"` applies its base block and all its extra selector blocks together; a non-main selector uses the matching block once or falls back to the base block. Removes widget-local style entries for the selectors the shared style covers and returns the removed selectors in `removed`.

| argument | | description |
|---|---|---|
| `widget` | string/integer · required | Widget name (preferred) or numeric id |
| `style` | string · required |  |
| `selector` | string | part[:state], default "main" |

#### `remove_style_ref`

Remove a shared style from a widget.

| argument | | description |
|---|---|---|
| `widget` | string/integer · required | Widget name (preferred) or numeric id |
| `style` | string · required |  |
| `selector` | string |  |

#### `add_event`

Add an event handler to a widget: when `trigger` fires, run `action` (see get_catalog -> actions for names and args). Returns only the new event and the widget's event count.

| argument | | description |
|---|---|---|
| `widget` | string/integer · required | Widget name (preferred) or numeric id |
| `trigger` | string · required |  |
| `action` | string · required |  |
| `args` | object |  |

#### `remove_event`

Remove an event handler by index (see get_widget).

| argument | | description |
|---|---|---|
| `widget` | string/integer · required | Widget name (preferred) or numeric id |
| `index` | integer · required |  |

#### `create_variable`

Create a variable (LVGL subject) that widgets can bind to.

| argument | | description |
|---|---|---|
| `name` | string · required |  |
| `kind` | string · required | float has three decimal places |
| `value` | any |  |

#### `update_variable`

Change a variable's initial value or rename it. Renames reject blank and duplicate names and update bindings and variable event arguments in screens and components.

| argument | | description |
|---|---|---|
| `name` | string · required |  |
| `value` | any |  |
| `rename` | string |  |

#### `delete_variable`

Delete a variable.

| argument | | description |
|---|---|---|
| `name` | string · required |  |

#### `bind`

Bind a widget property to a variable: prop is text (label), value (arc/slider/roller/dropdown), checked or hidden_if_eq.

| argument | | description |
|---|---|---|
| `widget` | string/integer · required | Widget name (preferred) or numeric id |
| `prop` | string · required |  |
| `variable` | string · required |  |
| `format` | string | printf format for text, e.g. "%d%%" |
| `value` | integer |  |

#### `unbind`

Remove a binding.

| argument | | description |
|---|---|---|
| `widget` | string/integer · required | Widget name (preferred) or numeric id |
| `prop` | string · required |  |

#### `create_animation`

Create an animation (a set of property tweens) that can be started by the play_animation action or on screen load.

| argument | | description |
|---|---|---|
| `name` | string · required |  |
| `on_screen_load` | string | Screen name to auto-start on |
| `steps` | array · required |  |

#### `delete_animation`

Delete an animation.

| argument | | description |
|---|---|---|
| `name` | string · required |  |

#### `add_asset`

Import an image (png/jpg/bmp/gif/webp) or a TTF/OTF font. Give an absolute `path`, or `data_base64` + `filename`.

| argument | | description |
|---|---|---|
| `path` | string |  |
| `data_base64` | string |  |
| `filename` | string |  |
| `name` | string |  |
| `format` | string |  |
| `subset` | boolean | Fonts: export only the glyphs the UI uses (default true) |
| `keep_chars` | string | Fonts: extra characters to keep for text your own code sets at run time |
| `glyphs` | array | Fonts: named glyphs `[{name, code}]` (code e.g. `U+F0643`), used in labels as `\N{name}` |

A font is cut down on export to the characters in the project's text (plus declared `glyphs`, printable ASCII when the font has it, and `keep_chars`), because LVGL's TinyTTF embeds the whole file otherwise. Set `subset` to false to export it whole. Labels accept `\N{name}`, `\U000F0643` and `\uF643`; unknown names are left literal. A label keeps its text font: icons the font lacks are drawn from the icon font asset, set as its LVGL fallback in the preview and the exports.

#### `set_asset`

Change an asset's options: an image's pixel `format`, or a font's `subset`, `keep_chars` and `glyphs` (array of `{name, code}`; null clears).

| argument | | description |
|---|---|---|
| `name` | string · required |  |
| `format` | string |  |
| `subset` | boolean |  |
| `keep_chars` | string |  |
| `glyphs` | array |  |

#### `delete_asset`

Remove an asset from the project and every reference to it (styles, widget properties, theme font).

| argument | | description |
|---|---|---|
| `name` | string · required |  |

#### `set_display`

Change the display: pass `board` (a catalog board id from list_boards, or "custom" for a custom display: clears stale custom hardware and, for catalog boards, applies the preset), `device` (a generic preset name from list_devices; clears board and hardware), or width/height/round/color_format (RGB565|RGB888|ARGB8888|XRGB8888; the preview renders in it)/dpi.

| argument | | description |
|---|---|---|
| `board` | string |  |
| `device` | string |  |
| `width` | integer |  |
| `height` | integer |  |
| `round` | boolean |  |
| `color_format` | string |  |
| `dpi` | integer |  |

#### `set_theme`

Configure the LVGL theme.

| argument | | description |
|---|---|---|
| `name` | string | Optional label for the project's theme (editor only) |
| `kind` | string |  |
| `dark` | boolean |  |
| `primary` | string |  |
| `secondary` | string |  |
| `font` | string |  |

#### `import_theme`

Import a theme bundle (`.lvtheme`): pass exactly one of `path` (a file on disk) or `json` (the bundle text). Replaces the project's theme and merges its shared styles and assets (a style or asset is reused only when its name and content/metadata are identical: styles by name, properties and blocks, assets by name, kind, format, `subset`, `keep_chars`, `glyphs` and bytes; a conflicting import gets a unique name and references are rewritten). Importing a bundle with new assets into an unsaved project fails with "Save the project first…" because the files have nowhere to be written. Returns a summary such as:

```json
{
  "theme_name": "Ocean",
  "styles_added": 2,
  "styles_renamed": [{ "old": "card", "new": "card2" }],
  "assets_added": 1,
  "assets_reused": 0,
  "warnings": []
}
```

| argument | | description |
|---|---|---|
| `path` | string | Path to a `.lvtheme` file |
| `json` | string | The bundle JSON text |

#### `set_export`

Configure code export (language c|micropython|circuitpython|esphome: what the export produces, micropython moves lvgl_version from the newest to 9.3, the release lv_micropython bundles, circuitpython uses the newest; out_dir, prefix, lvgl_include, image_mode c_array|file, file_prefix, split_screens, event_stubs, build_system cmake|esp_idf|none, lvgl_component for ESP-IDF, lvgl_version = the LVGL release the exported C is written for, esphome_sleep_s = seconds without a touch before the ESPHome display sleeps, 0 = never, esphome_offline_screen = screen an ESPHome display shows at start-up and while Home Assistant is not connected (the first other screen opens when it connects), empty = none, esphome_name = ESPHome device name: the export writes <name>.yaml and a hidden .<name>/ folder, empty = from the project name).

| argument | | description |
|---|---|---|
| `lvgl_version` | string |  |
| `language` | string |  |
| `build_system` | string |  |
| `lvgl_component` | string |  |
| `out_dir` | string | Export folder, relative to the project file or absolute (the editor remembers its choice here) |
| `prefix` | string |  |
| `lvgl_include` | string |  |
| `image_mode` | string |  |
| `file_prefix` | string |  |
| `split_screens` | boolean |  |
| `event_stubs` | boolean |  |
| `esphome_sleep_s` | integer | 0–3600 seconds before the display sleeps and LVGL pauses; 0 disables it (needs a board with ESPHome hardware settings) |
| `esphome_offline_screen` | string | ESPHome boot screen: a screen name, shown at start-up and while Home Assistant is not connected; the first other screen opens when it connects. Empty = none |
| `esphome_name` | string | ESPHome device name (lowercase letters, digits, hyphens, at most 31): names `<name>.yaml` and `.<name>/`; empty = from the project name; the first `export_code` stores it |

#### `create_component`

Turn a widget (and its subtree) into a reusable component; the widget becomes an instance.

| argument | | description |
|---|---|---|
| `widget` | string/integer · required | Widget name (preferred) or numeric id |
| `name` | string · required |  |

#### `instantiate_component`

Place an instance of a component.

| argument | | description |
|---|---|---|
| `component` | string · required |  |
| `parent` | string/integer | Widget name (preferred) or numeric id |
| `index` | integer |  |
| `x` | integer |  |
| `y` | integer |  |
| `w` | integer/string | Width: pixels, "50%" or "content" |
| `h` | integer/string | Height: pixels, "50%" or "content" |
| `align` | string | e.g. top_left, center, bottom_mid, out_right_mid |
| `name` | string | Unique C identifier (renames the widget) |
| `current_on` | string | Widgets of the shared layer: the screen on which this one is checked (nav buttons); empty = none |
| `hide_shared_layer` | boolean | Screens: do not show the shared layer on this one |
| `props` | object | Widget specific properties, see get_catalog (e.g. {"text": "Hi"} for a label) |
| `style` | object | Local styles: {"bg_color": "#fff"} (main part) or {"indicator:checked": {"bg_color": "#0f0"}}. null removes a property. |
| `style_refs` | array |  |
| `flags` | object | {"hidden": true, "scrollable": false, "clickable": true, ...} |
| `states` | array | Initial states: checked, disabled, ... |
| `layout` | object | {kind: none\|flex\|grid, flow, main, cross, track, cols, rows, grid_col_align, grid_row_align} |
| `cell` | object | Child placement in a flex/grid parent: {grow, col, row, col_span, row_span, x_align, y_align} |
| `locked` | boolean |  |
| `note` | string |  |

#### `detach_component`

Replace a component instance with a plain copy of its widgets.

| argument | | description |
|---|---|---|
| `widget` | string/integer · required | Widget name (preferred) or numeric id |

#### `rename_component`

Rename a component. Its instances follow; they keep their own widget names.

| argument | | description |
|---|---|---|
| `name` | string · required |  |
| `new_name` | string · required |  |

#### `set_component_function`

Choose whether the C export also has a function that creates the component at run time. A flagged component is written to `ui_components.h` / `ui_components.c` (included by `ui.h`):

```c
typedef struct { lv_obj_t * root; /* and the other members, see below */ } ui_<name>_t;
void ui_<name>_create(lv_obj_t * parent, ui_<name>_t * out);
```

`ui` is the export prefix. Every call creates a new copy below `parent` and stores the new pointers in `out`. C only: the MicroPython, CircuitPython and ESPHome exports skip it with a warning. Actions on the component's widgets are not part of the function (the export warns about each). `get_project` shows `export_function: true` on a flagged component, and `.lvcomp` bundles keep the flag.

The struct has one member per widget plus chart series, a styled drop-down's list and message box buttons; `root` is the component's root. The function uses the component's definition, so size, flag and style changes made on an instance on a screen are not in it. Variables bound in the component are shared by all copies; per-row values are set through the struct. `out` must not be NULL, and its pointers are invalid once that row (`out->root`) or its parent is deleted. With the prefix `ui`, a component named `anim_prop` is not exported (the export warns): `ui_anim_prop_t` is a type of `ui_helpers.h`.

| argument | | description |
|---|---|---|
| `name` | string · required | Component name |
| `export_function` | boolean · required |  |

#### `delete_component`

Delete a component definition (instances are detached first).

| argument | | description |
|---|---|---|
| `name` | string · required |  |

#### `import_component`

Import a component bundle (`.lvcomp`): pass exactly one of `path` (a file on disk) or `json` (the bundle text). Adds the component definition (ready to instantiate, not instantiated) together with the shared styles, variables, animations and assets it uses. Identical items are reused: styles when name, properties and blocks match, variables only when name, kind, value and `home_assistant` all match, animations when name, steps and `on_screen_load` match, and assets when name, kind, format, `subset`, `keep_chars`, `glyphs` and bytes match. Colliding names are renamed and references inside the subtree are rewritten. Animations whose steps target a widget inside the component are rejected for now. Importing a bundle with new assets into an unsaved project fails with "Save the project first…". Returns a summary (`component_name`, `widgets`, `styles_added`, `assets_added`, `variables_added`, `animations_added`, rename lists and `warnings`).

| argument | | description |
|---|---|---|
| `path` | string | Path to a `.lvcomp` file |
| `json` | string | The bundle JSON text |

### Project & export

#### `generate_code`

Generate the code for the project: LVGL 9 C by default, MicroPython (lv_micropython), CircuitPython (omnipython-lvgl firmware) or ESPHome YAML when set_export `language` says so. Returns the file list; pass `file` to read one file's content.

| argument | | description |
|---|---|---|
| `file` | string | Path of one generated file to return, e.g. "screens/ui_home.c" |

#### `export_code`

ESPHome exports include any button taps enabled in the editor under **Interactions**.
This option is saved on the widget and is independent of the MCP event action list.
Exports also honor links configured in **Data ▸ Variables ▸ Link to Home Assistant** and widget actions set with `home_assistant_action` (for example a scene button).
The editor saves the connection on the variable. Use ordinary widget bindings to share it.

Write the generated code (C, MicroPython, CircuitPython or ESPHome YAML, see set_export `language`) to a directory on disk.

| argument | | description |
|---|---|---|
| `out_dir` | string | Output directory (default: the project's export directory next to the project file) |

#### `export_theme`

Export the project's LVGL theme as a `.lvtheme` bundle: the theme settings, its shared styles (`include_styles`, default true) and the font/image assets they reference as base64. With `path` the bundle is written to that file (returns `{"path": …, "bytes": …}`); otherwise returns the bundle JSON object (with `format`, `kind`, `name`, `theme`, `styles`, `assets`).

| argument | | description |
|---|---|---|
| `include_styles` | boolean | Include shared styles and their assets (default true) |
| `path` | string | Write the bundle to this file instead of returning it |

#### `export_component`

Export a component as a `.lvcomp` bundle: its widget tree plus the shared styles, variables, animations and assets it references. With `path` it is written to that file; otherwise returns the bundle JSON object. Fails if the component uses another component (detach the instance first).

| argument | | description |
|---|---|---|
| `name` | string · required | Component name |
| `path` | string | Write the bundle to this file instead of returning it |

#### `save_project`

Save the project to its .lvstudio file (or to `path`).

| argument | | description |
|---|---|---|
| `path` | string |  |

#### `open_project`

Open a .lvstudio project file, replacing the current project. (destructive)

| argument | | description |
|---|---|---|
| `path` | string · required |  |
| `discard_changes` | boolean | Required if the current project has unsaved changes |

#### `new_project`

Create a new project, replacing the current one. (destructive)

| argument | | description |
|---|---|---|
| `name` | string · required |  |
| `width` | integer |  |
| `height` | integer |  |
| `template` | string |  |
| `discard_changes` | boolean |  |

#### `undo`

Undo the last change.

#### `redo`

Redo the last undone change.

#### `select`

Select a widget in the editor GUI (and switch to its screen).

| argument | | description |
|---|---|---|
| `widget` | string/integer · required | Widget name (preferred) or numeric id |

## Resources & prompts

* `lvstudio://project` — the project JSON
* `lvstudio://catalog` — widget catalog (same as `get_catalog {section:all}`)
* `lvstudio://guide` — the design guide below
* prompts `design_screen` and `review_design`

## Design guide served to agents

# LV Studio design guide for agents

## Model
* A **project** has a display (width x height, optionally round), a theme (LVGL default theme with primary/secondary colour, dark or light), **screens**, shared **styles**, **variables** (LVGL subjects), **assets** (images, TTF fonts), **animations** and **components**.
* A **screen** is the root widget of a tree. Children are positioned relative to their parent's content area (inside padding).
* Every widget has: `name`, `kind`, `x`, `y`, `w`, `h`, `align`, `props` (widget specific), `styles` (local style per `part[:state]` selector), `style_refs` (shared styles), `flags`, `states`, `layout`, `events`, `bindings`, `children`.

## Styling
* Style properties: see `get_catalog` -> `style_properties` (bg_color, radius, border_*, shadow_*, pad_*, text_color, text_font, arc_*, ...).
* Selector `main` is the widget body, `indicator`, `knob`, `items`, `selected`, `cursor`, `scrollbar` are parts. Add states with a colon: `main:pressed`, `indicator:checked`, `knob:pressed+focused`. States: `alt`, `checked`, `focused`, `focus_key`, `edited`, `hovered`, `pressed`, `scrolled`, `disabled`, `user_1` … `user_4`.
* A shared style has a base block (`properties`, selector `main`) plus optional selector blocks (`blocks`, e.g. `main:pressed`, `items:checked`). `create_style` and `update_style` accept an optional `selector` to edit a block; `apply_style` with selector `main` applies the base and all blocks together and removes matching widget-local overrides (returned as `removed`).
* The LVGL default theme already styles every widget; only override what you want to change.
* Fonts: `montserrat_8..48` (even sizes), `unscii_8`, `unscii_16`, or a TTF asset as `ttf:<asset>:<px>`.
* Symbols (icons) are glyphs of the built-in Montserrat fonts. In `text` use the private-use characters returned by `get_catalog` -> `symbols` (name list) via the `{name}` token form: writing `"text": "{wifi} Network"` is converted automatically.

## Layout
* `layout: {kind: "flex", flow: "row"|"column"|"row_wrap"..., main: "space_between", cross: "center", track: "auto"}`; child `cell: {grow: 1}` makes it expand.
* `layout: {kind: "grid", cols: ["100","1fr","2fr"], rows: ["content","1fr"]}`; child `cell: {col, row, col_span, row_span, x_align: "stretch", y_align: "center"}`.
* Children of a flex/grid container ignore `x`/`y` unless they have the `floating` flag.
* `cross` alone is enough to centre a single row/column across its size: `track` defaults to `"auto"`, which follows `cross` (and is `start` for wrapped flows). Set `track` explicitly only for wrapped flows or unusual cases.
* `cross: "baseline"` lines up the text baselines of the labels in a row (LVGL has no native baseline alignment; it is emulated, so avoid hand-tuned bottom margins).
* Gauges: arc `display_only: true` hides the knob and ignores touch, `show_indicator: false` draws only the background track. Charts: `show_points: false` hides the dot on every data point.
* Use `"w": "100%"` for responsive sizing. Containers (`container`) are transparent only if you set `bg_opa: 0` and `border_width: 0`.
* Disable scrolling on containers that hold fixed layouts: `flags: {scrollable: false}`.

## Interaction
* Events: `add_event` with a trigger (`clicked`, `value_changed`, `screen_loaded`...) and an action (`change_screen`, `set_text`, `set_value`, `show`, `hide`, `toggle_visibility`, `add_state`, `set_variable`, `increment_variable`, `play_animation`, `call_function`).
* Variables bind to widgets (`bind`): label `text` (printf format e.g. `"%d%%"`), `value` of arc/slider/roller/dropdown, `checked` state.
* For ESPHome exports, set a widget's `home_assistant_action` (`{"action": "scene.turn_on", "entity": "scene.movie_night"}`) to call a Home Assistant action on click, or `null` to clear it (`scene.activate` is accepted as an alias for `scene.turn_on`).
* `simulate` clicks widgets in the real runtime and returns a screenshot, which is the best way to test navigation.

## Good practice
* Design for the project's display size; check bounds with `render_screen` (it also returns widget bounds).
* Keep widget names meaningful (`btn_start`, `lbl_temperature`): they become C identifiers `ui_<name>`.
* Prefer shared styles (`create_style` + `apply_style`) for anything used more than twice.
* Use `batch` for multi-step edits: it is atomic and a single undo step.
