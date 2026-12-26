# Getting started

LV Studio is a visual designer for [LVGL](https://lvgl.io) user interfaces. You lay out screens on a canvas drawn by the real LVGL library, wire up behaviour, try it in a built-in simulator, then export code for your firmware: LVGL C, MicroPython, CircuitPython or ESPHome.

This guide goes from a fresh install to a small thermostat screen running in the editor and in exported code. It takes about fifteen minutes and assumes no LVGL knowledge.

![The LV Studio editor with the Forge X1 example open](screenshots/editor-dark.png)

*The editor with the bundled Forge X1 3D printer example open: Hierarchy and the library on the left, the real LVGL render in the middle, the inspector on the right.*

## What you need

* A computer running Linux, Windows 10 or 11, or macOS. LVGL is bundled with LV Studio, so there is nothing else to install.
* Optional: an ESP32 or RP2040 board to run the result on. Everything here works without one, and there is a [starter project](#starter-projects) for supported boards when you are ready to flash.
* No install? The [browser version](https://georgewoodall82.github.io/lv-studio/app/) has the same editor. Projects, exports and starter projects download as files instead of being written to disk ([details](WEB.md)).

## 1. Install LV Studio

Download the installer for your system from the [latest release](https://github.com/georgewoodall82/lv-studio/releases/latest), or install from the [Snap Store](https://snapcraft.io/lv-studio) on Linux. The [install section of the README](../README.md#install) lists every download and has the notes for each system. The installers are not code-signed yet, so Windows SmartScreen asks you to click **More info** and then **Run anyway**, and macOS asks you to right-click the app and choose **Open** the first time.

> [!TIP]
> Want to hack on LV Studio or run an unreleased version? [Build it from source](BUILDING.md).

Start LV Studio. The welcome screen has **New project**, **Open project…**, the bundled examples and your recent projects.

## 2. Create a project

Click **New project** (or press Ctrl+N, or **File ▸ New project…**). The screen has the display catalog on the left and the project settings on the right.

**Pick a display.** The tabs along the top are **Custom**, **Elecrow**, **Makerfabs** and **Waveshare**. Each card is a real display: click one and its resolution, colour format and pixel density are filled in for you. Choose **Custom display** for any other panel and type the resolution yourself.

**Fill in the settings.** Picking a display sets sensible values, and you can change any of them:

| Setting | What it does |
|---|---|
| **Project name** | The name shown in the editor and used for the project file |
| **Resolution** | Screen size in pixels. Fixed for a catalog display. For a custom display, type the width and height or pick a **Preset** |
| **Shape** | Rectangle or round (custom displays only) |
| **Colours** | The framebuffer colour format: RGB565, RGB888, ARGB8888 or XRGB8888. The preview renders in this format, so 16-bit banding shows up before you flash |
| **Pixel density** | DPI. LVGL's default theme is sized from it |
| **Start from** | **Blank screen**, **Hello world**, **Example: thermostat** or **Example: 3D printer** |
| **Theme** | Light or dark LVGL theme (applies to the blank and Hello world starts) |

To follow along, pick **Custom display** (it starts at 480 × 320), leave **Start from** on **Blank screen** and click **Create project**. The editor opens with one empty screen, `home`.

> [!NOTE]
> The thermostat example is designed for 480 × 320 and the 3D printer example for 800 × 480. Starting from one opens an editable copy of it, which is a quick way to poke at a complete project.

### Custom displays and hardware

If you picked **Custom display**, the screen has a **Starter project hardware (optional)** section at the bottom: **Chip** (the microcontroller: ESP32-S3, ESP32-C6 or a Raspberry Pi Pico / RP2040), **Display driver** and **Touch driver** (GT911, FT6236 / FT3168, CST816 / CST826, XPT2046 or none). The pins and timings have defaults and can be changed under **Pins and timing**. A [starter project](#starter-projects) uses this description to set up the display and touch screen for you. The same editor is under **Project ▸ Hardware** (also **Project ▸ Display & device**, **Hardware** tab), where the **Board** dropdown also switches between catalog boards and **Custom display**.

### The starter project offer

If the display you picked can create a starter project, LV Studio asks straight after **Create project**: *Create a starter project?* Pick a framework (ESP-IDF, Arduino, MicroPython or CircuitPython, whichever the board supports), choose where to create it and click **Create starter project**. You get a ready-to-build project with the display and touch screen already working, your UI exported into it and a README that explains how to build and flash it. Click **No thanks** to design first. See [Starter projects](#starter-projects) below.

## 3. A tour of the editor

| Area | What is there |
|---|---|
| **Menu bar** | **File** (new, open, save, export, examples), **Edit**, **View** (zoom, rulers, grid, console, editor theme), **Project** (display, LVGL theme, export settings, new screen, check for problems) and **Help** |
| **Toolbar** | Undo and redo, zoom and fit, rulers, grid, widget bounds, snap, the display preset dropdown, the LVGL light/dark toggle, **Run** (F5) and **Export** (Ctrl+E) |
| **Hierarchy** (top left) | Every screen and widget, nested as they are on the canvas. Click to select (Shift-click to add to the selection), drag rows to reorder them or move them into another container, and type in **Filter widgets** to find one by name |
| **Library** (bottom left) | Five tabs: **Widgets** (the palette), **Assets** (images and fonts), **Styles** (shared styles), **Data & animation** (variables and animations) and **Components** |
| **Canvas** (centre) | The **Design** and **Code** tabs, the screen tabs with their **+**, and the live LVGL render of the current screen with rulers. **Code** shows the C the exporter would write for the project |
| **Inspector** (right) | The selected widget's **Design**, **Style** and **Interactions** tabs. With a screen selected it shows the screen's own settings |
| **Status bar** (bottom) | Resolution, widget and screen counts, the current selection, **Console**, the problem count and the MCP server indicator |

A few things that work everywhere:

* **Undo and redo** with Ctrl+Z and Ctrl+Shift+Z (Ctrl+Y also redoes).
* **Command palette** with Ctrl+K: type to search every command, widget and property.
* **Rename** the selected widget with F2. **Delete** it with Delete or Backspace. **Duplicate** with Ctrl+D. Copy, cut and paste with Ctrl+C, Ctrl+X and Ctrl+V.
* **Zoom** with Ctrl+plus, Ctrl+minus, Ctrl+0 to fit and Ctrl+1 for 100%.
* **Add a widget** by clicking it in **Widgets**, or drag it onto the canvas where you want it. Clicked widgets go into the selected container, or the screen if nothing container-like is selected.
* **Put a widget inside a container** by dragging it onto the container: it is highlighted, and on release the widget moves into it where you dropped it. Dragging it off again moves it back out. Hold **Ctrl** (**⌘** on macOS) to place a widget over a container without putting it inside. A button only takes a label or an image this way.
* **Get a lost widget back**: one that sits wholly off the screen, or outside the container it belongs to, is not drawn by LVGL, so the canvas shows its outline. Drag the outline back, or right-click the widget and choose **Bring into view** to centre it in its parent.
* **Add a screen** with **+** next to the screen tabs or in the Hierarchy. Right-click a screen tab to rename, duplicate or delete it.
* **Check for problems** from the status bar or **Project ▸ Check for problems**. Problems open the console at the bottom, which also shows export warnings and simulator messages (**View ▸ Console / problems**).

> [!NOTE]
> The editor's own light and dark interface is under **View**. The bulb in the toolbar toggles the LVGL theme of your design, so you can see the UI light or dark without changing the editor.

## 4. Build a thermostat screen

Let's put together a small thermostat panel on the blank 480 × 320 screen: a dial, a readout and − / + buttons. You will use a variable, a data binding and an event on the way. The variable, `target_temp`, is the same one the bundled thermostat example uses, so you can connect the screen to Home Assistant afterwards.

### Add a variable

1. Open **Data & animation** on the left and click **+** next to **Variables**.
2. Rename the new variable to `target_temp` (the name field is on the left of its row), keep its type on **Integer** and set its value to `21`.

### Add the dial

1. In **Widgets**, under **Display**, click **Arc** (or drag it onto the canvas). It is added to the screen and selected.
2. With the arc selected, open **Design** on the right. Under **Position & size**, set **Width** and **Height** to `190`, then click the middle square of the **Align** grid to centre it. Under the **Arc** section set **Minimum** to `10` and **Maximum** to `30`.
3. Open **Interactions** and click the link icon on the **Data bindings** header (the tooltip says *Bind to a variable*). A binding to **Value** appears. Choose `target_temp` from the **Variable** dropdown. The arc now shows 21.

### Add the readout

1. In **Widgets**, under **Basic**, click **Label**.
2. Drag it under the middle of the dial.
3. With the label selected, open **Interactions**, click the link icon on **Data bindings** and choose `target_temp`. The binding starts on **Text**. Set the **Text** field to `{value}°` (the **Insert value** button adds `{value}` for you). The label now reads `21°`.

### Add the minus and plus buttons

1. In **Widgets**, under **Basic**, click **Button** twice. Each button comes with a child label. Put one button to the left of the dial and the other to the right.
2. Select each button's child label (in the Hierarchy under the button, or by clicking it on the canvas) and change **Text** under **Design** to `−` on the left and `+` on the right.
3. Select the left **Button** itself in the Hierarchy. Open **Interactions**, click **+** next to **Events**, leave **When** on `clicked` and set **Do** to **Increment variable**. Set **Variable** to `target_temp` and **Delta** to `-1`.
4. Do the same for the right button with **Delta** `1`.

For half degrees, set the variable's type to **Float** and use a **Delta** of `0.5`. A Float has three decimal places. Its label shows as many as it needs (`21`, `21.5`); write the **Text** as `%.1f°` to always show one. Arcs and sliders still move in whole numbers and show the nearest one.

### Add a second screen and navigation

1. Click **+** next to the screen tabs to add a screen. Right-click its tab and choose **Rename**, and call it `settings`.
2. On `settings`, add a **Label** (`Text` = `Settings`) and a **Button**. Set the button's child label to `Back`.
3. Select the **Back** button and add an event in **Interactions**: **Do** **Change screen**, **Screen** `home`, **Animation** `Move right`, **Time** `300`.
4. Switch back to `home`, add a small **Button** with the label `Settings`, and give it a **Change screen** event to `settings` with **Move left** and **Time** `300`.

### A navigation bar on every screen

For a bar that belongs on every screen, build it once in the **shared layer** instead of repeating the buttons. Click the layers button next to the screen tabs (or **Project** menu > **Add shared layer**). What you put on that tab is drawn on top of every screen.

1. Add a button per screen along one edge, each with a **Change screen** event.
2. Select a button and set **Highlight on** (under **Shared layer**) to the screen it opens. It gets the `checked` state there, so style that state to mark the current screen. If the unmarked button is transparent, still give it the marked one's background colour: otherwise the theme's button colour shows for a moment while it fades from one to the other.
3. On a screen that should not show the bar, turn off **Show on this screen**.

Screens do not shrink to make room for the bar, so leave space for it on each of them.

### Try it

Press **F5** (or **Run** in the toolbar) and press the buttons: the readout and the dial follow `target_temp`. Click **Settings** to change screen. Press **F5** again (or **Esc**) to stop. The simulator runs the real LVGL runtime with the project's starting values, so nothing leaves your computer.

### Make it yours

Every widget has three tabs in the inspector:

* **Design**: position, size, alignment, layout (**None**, **Flex** or **Grid**) and the widget's own properties.
* **Style**: pick a **Part** (Main, Indicator, Knob, ...) and a **State** (default, pressed, checked, ...; combine several states with **+**), then change colours, borders, radius, text and so on. **Default** is the base look; each other state is a separate style block, and state/part chips show how many local properties each block has. The **Local blocks** list shows the widget's existing blocks — click one to edit it, or **X** to remove it. For example, select the arc, choose the **Indicator** part and set the **Arc** group's **Color** to `#F2A33A`. **Shared styles** save a look as a named style you can apply to other widgets: the shared style editor has the same Part/State chips and block list, so a button style can hold its base plus `pressed` and `checked` blocks. **Create a shared style** from a widget moves all of its local state/part blocks into the new style and applies the new style to that widget; applying a shared style removes the widget's matching local overrides so its blocks take effect (applying a multi-block style under `main` applies all its blocks together). The **Styles** tab lists all shared styles with their block and property counts.
* **Interactions**: events, data bindings and animations for the widget.

Other things to explore when you need them: the **Assets** tab imports PNG/JPG/BMP/GIF/WebP images and TTF/OTF fonts (TTF fonts are cut down to the characters your UI uses on export), **Data & animation ▸ Animations** animates properties such as opacity, **Components** makes reusable widgets (hover one to see it, and use the pencil or right-click it to rename it), and Ctrl+D duplicates anything you have selected.

Themes and components can be shared as bundles. In **Project ▸ LVGL theme** (in the app's **Project settings**), **Export theme…** saves a `.lvtheme` file with the theme, its shared styles and the fonts/images they use (untick **Include shared styles** to export just the theme), and **Import theme…** replaces the theme and merges its styles and assets into another project without touching screens, widgets, variables, animations or components. In the **Components** tab, **Import component…** loads a `.lvcomp` file, and right-clicking a component offers **Export component…**. Component import adds the component definition (it does not instantiate it) and renames colliding styles, assets, variables, animations and components instead of overwriting yours. Both imports are a single undo step.

## 5. Save the project

**File ▸ Save** (Ctrl+S) writes a `.lvstudio` file. **Save as…** is Ctrl+Shift+S. It is a single, pretty-printed JSON document. Imported images and fonts live in an `assets/` folder next to it and the project stores their paths. The whole format is documented in [Project format](PROJECT_FORMAT.md).

## 6. Try it in the simulator

Press **F5** or click **Run** in the toolbar. The canvas becomes the live simulator: click buttons, drag sliders, type, change screens and watch animations, all driven by the real LVGL runtime. Press **F5** again, **Esc** or **Stop** to go back to editing.

The simulator uses your project's starting variable values and never connects to Home Assistant. That only happens in an ESPHome build. Simulator logs and problems appear in the console (**View ▸ Console / problems**).

## 7. Export and run the code

Click **Export** in the toolbar (or press Ctrl+E).

The first time you export a project, LV Studio asks **What do you want to export?** Pick:

* **C (LVGL)** for any C project that uses LVGL, including ESP-IDF and Arduino.
* **MicroPython** for [lv_micropython](https://github.com/lvgl/lv_micropython) or [lvgl_micropython](https://github.com/lvgl-micropython/lvgl_micropython).
* **CircuitPython** for CircuitPython firmware with the `lvgl` module from [omnipython-lvgl](https://github.com/PyDevices/omnipython-lvgl).
* **ESPHome** for [ESPHome's LVGL component](https://esphome.io/components/lvgl/). See the [Home Assistant guide](HOME_ASSISTANT.md).

The answer is saved in the project and remembered as the default for new projects. Change it any time under **Project ▸ Export settings ▸ Export as**. The same screen has **Output folder**: the first export asks where to write and remembers it, and later exports write there directly. For ESPHome it also has **Display sleep (seconds)**: 0 keeps the backlight on, or set 1–3600 to turn it off and pause LVGL after that long without a touch (releasing a touch wakes it with `on_release`, so the wake tap does not click a widget; this needs a board with generated `hardware.yaml`). (In the browser, Export downloads a zip instead.)

For **C** you get `ui.c`, `ui.h`, one file per screen in `screens/`, styles, images, fonts, `ui_events.c` and `ui_events.h`, and a build file (CMake by default, or an ESP-IDF component). The generated `README.md` lists the `lv_conf.h` options the UI needs, such as `LV_USE_OBSERVER`, `LV_USE_TINY_TTF`, the fonts and the colour depth that matches your colour format.

To use it:

```c
#include "ui.h"

lv_init();
/* create your display, touch and input devices, then: */
ui_init();  /* builds every screen and loads the first */
lv_label_set_text(ui_label, "Hello");  /* widgets: ui_<name> */
/* variables: ui_var_<name> */
lv_subject_set_int(ui_var_target_temp, 23);
```

* `ui_init()` builds every screen and loads the first. Widgets are globals named `ui_<name>`, and variables are `ui_var_<name>` subjects. On LVGL 9.6 a subject is a pointer, as above. On 9.0 to 9.5 pass its address (`&ui_var_target_temp`).
* Add the export folder to your build (it has a `CMakeLists.txt`, or set **Build files** to **ESP-IDF** for an `idf_component_register` component).
* **Components as functions**: to create a component as often as needed at run time (say, one row per sensor), right-click it in the **Components** tab and choose **Export as a function** (a check mark shows that it is on). The export then has `ui_components.h` / `ui_components.c`; call the function after `ui_init()`:

  ```c
  ui_zone_row_t row;                   /* component zone_row: the pointers, row.root and the rest */
  ui_zone_row_create(parent, &row);    /* every call creates new widgets below parent */
  lv_label_set_text(row.name, "North");
  lv_obj_delete(row.root);             /* removes this copy */
  ```

  The struct has one member per widget plus chart series, a styled drop-down's list and message box buttons. The function uses the component's definition, so size, flag and style changes made on an instance on a screen are not in it. Variables bound in the component are shared by all copies; set per-row values through the struct. `out` must not be NULL, and its pointers are invalid once that row or its parent is deleted.

  This works in the C export only, and actions on the component's widgets are not part of the function (the export warns about each). Text set at run time only shows characters the exported font has: add the others to the font's `keep_chars`.
* **LVGL version**: choose the release you build against under **Project ▸ Export settings ▸ LVGL version** (9.0 to 9.6). The exported code uses that release's API, and variables and bindings need 9.1 or newer. The preview always runs the bundled LVGL 9.6.
* Put the bodies of **Call C function** actions in `ui_events.c`. It is created once and never overwritten, and the **Copy code** button in the Interactions tab copies the function skeleton for you. Prefer your own files? Turn **Event stubs** off in Export settings.
* Look at the console after an export: warnings name anything that did not carry over, such as a widget the target does not have.

The other targets write the same design in their own form:

| Target | Files | To run it |
|---|---|---|
| MicroPython / CircuitPython | `ui.py`, `ui_helpers.py`, `ui_events.py`, `assets/` | copy them to your board and call `ui.init()` from your `main.py` / `code.py` |
| ESPHome | `<name>.yaml` (yours), and the hidden folder `.<name>/` with `ui.yaml` (a package), optional `hardware.yaml` for supported boards, `preview.yaml`, helper headers | export into your ESPHome folder and install from the dashboard; `esphome run .<name>/preview.yaml` previews on your computer |

[Export targets](EXPORT_TARGETS.md) explains what maps to each language and what does not, and the [Home Assistant guide](HOME_ASSISTANT.md) covers the ESPHome connection in detail.

### Starter projects

For supported boards, **File ▸ Create starter project…** creates a complete project around your UI: display and touch already set up, your UI exported into it, and a README with the build and flash steps. You choose ESP-IDF, Arduino, MicroPython or CircuitPython depending on what the board supports. The boards are the Elecrow CrowPanel Advance 7.0″, CrowPanel 5.0″ HMI, ESP Terminal 3.5″, CrowPanel Pico 2.4″ and 3.5″, the Makerfabs MaTouch 7.0″, 3.5″, 1.9″, 4.0″, Rotary 2.1″ and AMOLED 1.8″, and the Waveshare ESP32-C6-LCD-1.3. The [README](../README.md#boards-and-starter-projects) has the full table, and custom displays can use their own [hardware description](#custom-displays-and-hardware).

```bash
lv-studio starter project.lvstudio --framework arduino -o ~/Projects
```

After that, every **Export** updates the UI inside the starter project.

### Command line

Everything the editor does from the toolbar also works from a terminal:

```bash
lv-studio export project.lvstudio -o ui/                     # C (LVGL)
lv-studio export project.lvstudio -o ui/ --language esphome  # or micropython, circuitpython
lv-studio validate project.lvstudio
lv-studio render project.lvstudio --screen home -o home.png --scale 2
lv-studio new "My UI" --size 480x320 --template blank
```

`lv-studio` is on your `PATH` with the deb, rpm, snap or a source build. With the AppImage run `./LV-Studio-x86_64.AppImage export …`. The [README](../README.md#command-line) has the exact paths for macOS and Windows.

## 8. Connect it to Home Assistant

The screen you built uses `target_temp` like any other variable. If your panel runs ESPHome, you can link that variable to a Home Assistant entity: the dial and readout follow your thermostat, and the − / + buttons (or a slider) can send changes back. The [Home Assistant guide](HOME_ASSISTANT.md) takes you through the one-time panel setup, sensor labels, sliders, on/off switches, the thermostat preset and button taps as automation triggers.

## Next steps

* **Examples**: **File ▸ Open example** has the Forge X1 3D printer UI (five screens), the thermostat and the widget gallery. They are also in the [`examples/`](../examples) folder.
* **Export targets**: [what each language writes and what maps](EXPORT_TARGETS.md).
* **AI agents**: LV Studio runs an MCP server on localhost so an agent can inspect, edit, render and test the project you have open. See the [MCP reference](MCP.md).
* **In the browser**: [try the web version](https://georgewoodall82.github.io/lv-studio/app/) or read [how it works](WEB.md).
* **Keyboard shortcuts**: **Help ▸ Keyboard shortcuts** lists every one.
* Something not working, or a widget you need? [Open an issue](https://github.com/georgewoodall82/lv-studio/issues).
