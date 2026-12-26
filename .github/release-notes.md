## LV Studio 0.8.3

- New **Offline screen** setting for ESPHome (Project settings ▸ Code export): a boot screen that shows at start-up and while Home Assistant is not connected, then makes way for your first other screen.
- Fixed ESPHome displays such as the ESP32-4848S040 not starting after a power cycle. The start-up table is now written as `- 1` instead of `- [0x01]`. Export again and reinstall your panel.
- If LV Studio crashes, it now shows a report the next time it starts, also under **Help ▸ Last crash report**. It stays on your computer; please paste it into an issue so the crash can be fixed.
- Thanks to @ageurtse for the reports!

## LV Studio 0.8.2

- New **Float** variable type with up to three decimal places, so a button can step a value by 0.5 or 0.2. It works in the preview, in every export and with Home Assistant, where it can also write to an `input_number` or a climate temperature. In your own C code, use `ui_subject_set_float()` and `ui_subject_get_float()`.
- Components can be renamed now, with the pencil on their row or by right-clicking them. Hovering over a component shows what it looks like.
- "Make transparent" is now a **Transparent** checkbox, so you can see whether a container is transparent and switch it back.
- Fixed a label showing the wrong thing after its variable's type was changed.
- Thanks to @ageurtse for the report!

## LV Studio 0.8.1

- New shared layer for navigation and status bars: build the bar once and it shows on every screen. Screens can hide it, and a button can be highlighted on its own screen. It works in the preview and in every export. The layers button beside the screen tabs adds one, and the Forge X1 example now uses it for its navbar.
- Dragging a widget onto a container on the canvas now puts it inside, so "Make component" includes it. Hold Ctrl (⌘ on macOS) to lay a widget over a container without putting it inside.
- Widgets that are off the screen, or outside their container, now show as dashed outlines you can drag back. Right-click one and choose "Bring into view" to centre it.
- ESPHome exports are laid out for the ESPHome dashboard: one device file at the top of the folder and everything else in a hidden folder beside it, with a new Device name setting. Exporting over an older export copies your `device.yaml` to the new name and leaves the old files where they are.
- Thanks to @ageurtse for the reports!

## LV Studio 0.8.0

- Icons and named glyphs now show up in ordinary text. Your icon fonts are used as fallbacks for the text fonts, in the preview and in every export, so you no longer get a square box.
- There is a new picker beside each text field: it lists your project's named glyphs and LVGL's symbols with their pictures, so you don't have to guess names. Typing `\N` offers your glyphs too.
- Better glyph editing: the Assets tab previews each glyph, warns when the font lacks it, and keeps the name of a new glyph while its code is still empty.
- New thermostat example, with a glowing dial, climate and weather cards, one-tap Home / Eco / Away presets and a matching settings screen.
- Tidier top bar, and layout fixes across the inspector, side panels and dialogs. Quick style now says "Theme default" for anything you haven't set.
- Fixed Ctrl/⌘ C, X and V doing nothing on the desktop.
- Fixed shortcuts editing the project behind an open dialog, and Escape not closing dialogs.
- Fixed cutting a selected screen deleting it without copying it, pasted widgets landing inside the one you copied, and palette drops landing offset in padded containers.
- Fixed leftover memory showing behind screens on projects with the theme set to none.
- Fixed "already exists" errors for new styles, variables and animations, bring to front / send to back reordering several widgets, wrong undo names, and multi-line comments in the code view.
- Thanks to @ageurtse for the reports!

## LV Studio 0.7.1

- Fixed removing an image or font asset leaving references behind. Deleting an asset now clears it from screen and widget styles (including pressed/checked blocks), shared styles, components, action icons/images and the theme font, all in one undoable step. So ESPHome and the C/Python exports don't reference a background that isn't there anymore.
- If an older project still has a dangling asset reference, validation flags it and the exports skip it instead of emitting broken YAML or code.
- Thanks to @ageurtse for the report!

## LV Studio 0.7.0

- Big UI cleanup. The whole editor has one consistent set of colours, text sizes and controls now. The toolbar is tidier (Run and Export on the right, view controls in a small floating bar on the canvas), the left panel tabs are labelled (Widgets, Assets, Styles, Data, Components), and the New project, Project settings, Code export, Starter project, AI assistant and Keyboard shortcuts dialogs got a redesign.
- Inspector tabs are now Properties, Appearance and Interactions. Colour, text colour, corner radius and padding are right at the top as Essentials (and as Quick style in Properties) instead of hidden behind + Set. The part/state picker is at the top of Appearance, and shared styles sit above the main style properties.
- New project has board search and clear selected cards, and Project settings and Code export are grouped into what to generate, where, and advanced settings.
- Fonts can have named glyphs now: add a name and code (like `lightbulb` and `U+F0643`) under Assets > font, then use `\N{lightbulb}` or `\U000F0643` in labels. Glyphs work in the preview and in every export. Icon fonts no longer ask ESPHome for ASCII, so the "missing 95 glyphs" error is gone.
- Fixed Home Assistant button actions on ESPHome not firing when the project had no state links, and `scene.activate` is accepted as an alias for `scene.turn_on` (HA's action is still `scene.turn_on` under the hood). Added a warning when a Home Assistant action is on a non-button widget.
- Unsaved changes are guarded when you create or open another project, the Problems status updates properly even when the console is closed, and the MCP server is off by default on fresh installs.
- LV Studio checks GitHub for updates now and shows a "vX.Y.Z available" button left of Run when there is a newer release. Click it to open the release page.
- Cleaned up all build warnings.
- Thanks to @ageurtse for the reports and the test files!

## LV Studio 0.6.3

- Buttons can call a Home Assistant action on press now, so scene buttons are easy: select the button, open Interactions, tick **Call Home Assistant action**, set Action to `scene.turn_on` and Entity ID to your scene (like `scene.movie_night`). It runs when the button is clicked while connected to Home Assistant and works alongside normal click events and Expose tap. Other actions like `script.turn_on` or `light.toggle` work too, and MCP takes `home_assistant_action` on `add_widget` / `update_widget`.
- Fixed shared styles with pressed/checked blocks not properly applying to buttons. Applying a shared style now removes the widget's local style blocks that the shared style replaces, so editing the style's pressed/checked blocks actually changes the button. Creating a shared style from a widget moves all of its state blocks into the new style too, not just the base look.
- If an older project still has local blocks shadowing a shared style, the Style tab shows an "Overrides shared style" warning with a **Use shared style** button to clean it up.
- Thanks to @ageurtse for the reports and the test files!
