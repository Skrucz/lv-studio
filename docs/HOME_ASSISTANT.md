# Connect a display to Home Assistant

When a project is exported as **ESPHome**, its variables can be linked to Home Assistant entities. The display then shows live states and attributes, and for some entities it can send changes back: numbers, thermostats, light brightness and on/off controls. Buttons can also publish taps as event entities for automations.

LV Studio writes the Home Assistant side for you. A link lives on a **variable**, so every widget bound to that variable shares one subscription. The editor preview and `preview.yaml` always use the project's local starting values, so trying a control in the editor can never change anything in your home.

![The thermostat example's home screen](screenshots/thermo-home.png)

*The bundled thermostat example: `target_temp` drives the arc and readout, `status` shows the mode, and the − / + buttons and presets change the same variables.*

## How it works

Set **Project ▸ Export settings ▸ Export as** to **ESPHome** (the first export asks and remembers), then export. You get one device file, named after the project (or the **Device name** in the export settings), and a hidden folder of the same name. Export into your ESPHome configuration folder: the dashboard then lists only your device file.

| File | What it is |
|---|---|
| `<name>.yaml` | Created once and yours: board, Wi-Fi, sensors and `api:`. Includes `ui.yaml` and, when generated, `hardware.yaml`. Never overwritten |
| `.<name>/ui.yaml` | The UI as an ESPHome package: `lvgl:` pages, styles and theme, `font:` entries, `image:` entries (`platform: file` with `assets/*.png`), `globals:` for variables, refresh scripts, and the Home Assistant sensors and send scripts for linked variables. Regenerated on every export |
| `.<name>/hardware.yaml` | Written for boards whose wiring LV Studio knows: PSRAM, backlight, display, touch and the `lvgl:` display / touch / idle wiring. Regenerated on every export |
| `.<name>/preview.yaml` | Runs the UI in an SDL window on your computer: `esphome run .<name>/preview.yaml` |
| `.<name>/preview-ui.yaml` | The UI the preview runs: the same, with any links removed, so it uses local values and opens no API port |
| `.<name>/assets/`, `ui_helpers.h`, `README.md` | Fonts and images, helpers for the YAML's lambdas, and a short generated README |

A linked variable turns on ESPHome's [native API](https://esphome.io/components/api/) in `ui.yaml`, imports each entity with the `homeassistant` sensor platform (`sensor`, `text_sensor` or `binary_sensor`) and gives the variable a refresh script. Writable links get a send script that calls `homeassistant.action`.

## Set up the panel once

1. Create or open a project and set **Export as** to **ESPHome**.
2. Export. For a supported board (such as the Sunton ESP32-4848S040) the export also writes `hardware.yaml` with the display, touch, backlight and LVGL wiring; add Wi-Fi and `api:` in your device file, `<name>.yaml`. For any other board, describe the display and touch controller there yourself. Set **Display sleep (seconds)** under Export settings to turn the backlight off and pause LVGL after a period without touches; releasing a touch wakes it (`on_release`, so the wake tap does not click a widget).
3. API encryption: the generated package enables the native API. To encrypt it, add the key to `api:` in your device file before installing (see ESPHome's [native API](https://esphome.io/components/api/) docs for the key format). Re-exports never touch it.
4. Install it from the ESPHome dashboard, or build and upload from the export folder:

   ```bash
   esphome run my-panel.yaml
   ```

5. In Home Assistant, add the panel if it is not there yet: **Settings ▸ Devices & services ▸ Add integration ▸ ESPHome**, then enter the panel's host name or IP address.
6. **For writes only**, open the panel's entry under **Settings ▸ Devices & services ▸ ESPHome**, click **Configure** and turn on **Allow the device to perform Home Assistant actions**. Only grant this to a panel you trust. Reads and button taps do not need it.

## Link a variable

There are two ways in, and both edit the same link:

* **From a widget:** select a **Label**, **Slider**, **Arc** or **Spinbox**, open **Interactions ▸ Data bindings** and click **Link new Home Assistant variable**. LV Studio creates a fresh variable, binds it to the widget's natural property (Text for a label, Value for the others) and shows its link fields. For other widgets (a **Switch**, say) bind it to an Integer variable with the link icon, then tick **Link to Home Assistant** in the link editor that appears under the binding.
* **From a variable:** open **Data & animation ▸ Variables** and tick **Link to Home Assistant** under a variable. Use this to link a variable you already have, or to edit a link shared by several widgets. The same fields appear under any binding in **Interactions** when the export is ESPHome.

The fields:

| Field | What to put there |
|---|---|
| **Entity ID** | The full entity ID, for example `sensor.deck_temperature`, `input_number.brightness`, `climate.study` or `switch.desk_lamp` |
| **Attribute (optional)** | Leave blank to read the entity's state. To read an attribute, enter its key, for example `current_temperature` or `temperature` on a climate entity, or `brightness` on a light. Climate links show quick **Setpoint**, **Room** and **Status** buttons |
| **Send changes to Home Assistant** | Lets the panel write to the entity. Off by default, and only offered for Integer links to entities that can take writes (see the [table below](#what-each-link-does)) |

Pick the variable's type with the link in mind:

* **String** shows text or a number exactly as received, such as `18.5`. It is read-only and is the right choice for labels.
* **Integer** rounds incoming numbers to the nearest whole unit. Controls and writes need a number variable.
* **Float** keeps up to three decimal places, such as a thermostat set to `21.5`. It can write to an `input_number` or a `climate` `temperature`; on/off entities and light brightness need an Integer.

The editor checks the link as you type and shows a message for a malformed entity ID or attribute, or if writes were ticked on something that cannot take them. An invalid link stops the export with the same message.

> [!NOTE]
> A link belongs to the variable, not the widget. Change it once and every widget bound to that variable follows. To share a variable between widgets, bind the second widget to the same variable: click the link icon on its **Data bindings** header and pick the variable from the **Variable** dropdown.

## Recipes

### Show a boot screen until Home Assistant is connected

1. Add a screen (name it `boot`, say) with whatever the panel should show while it waits: a logo, a spinner, "Connecting…".
2. Under **Project ▸ Export settings**, set **Offline screen** to that screen.
3. If the project has a shared layer (navigation or status bar), select the boot screen and turn off **Shared layer ▸ Show on this screen** in the inspector.
4. Export and upload. The device file needs Wi-Fi and `api:`.

The panel starts on the boot screen. When Home Assistant connects it opens the first other screen in the project, and when the connection drops it returns to the boot screen until Home Assistant is back. It checks twice a second for a client that subscribes to states, so the ESPHome log viewer alone does not count. `preview.yaml` has no Home Assistant, so it starts on the first other screen.

### Show a sensor on a label

1. With **Export as** set to ESPHome, add a **Label**.
2. In **Interactions ▸ Data bindings**, click **Link new Home Assistant variable**. Enter `sensor.deck_temperature` as the **Entity ID** and leave **Attribute** blank.
3. The shortcut creates a String variable named `<label name>_value` and binds the label's **Text** to it. Set **Text** to `Outside: {value} °C` (the **Insert value** button adds `{value}` where the reading goes).
4. Export and upload. Until the first valid reading arrives the label shows `--`.

### Follow and set a number control (`input_number`)

1. Add a **Slider** (an **Arc** or **Spinbox** works the same way).
2. **Interactions ▸ Data bindings ▸ Link new Home Assistant variable**. Enter `input_number.brightness`, leave **Attribute** blank and tick **Send changes to Home Assistant**.
3. In **Design**, set the slider's **Minimum** and **Maximum** to match the helper's range. Number controls send whole units, so choose a helper whose **Step size** is 1.
4. To show the value too, add a **Label** and click the link icon on its **Data bindings** header. Choose the slider's variable from the **Variable** dropdown and set **Text** to `Brightness: {value}%`. Both widgets now share one subscription.
5. Export and upload. Drag the slider on the panel: it moves straight away, and 450 ms after your last drag the panel calls `input_number.set_value`. Change the helper in Home Assistant and the slider and label follow.

### Switch a lamp from the panel (on/off entities)

This works with `switch`, `light`, `input_boolean` and `fan` entities. New in LV Studio 0.4.6: these links are two-way.

1. Add a **Switch** (the LVGL switch widget) and select it.
2. Add an Integer variable under **Data & animation ▸ Variables** (click **+**, rename it to `desk_lamp`, keep **Integer** and set its value to `0`).
3. In **Interactions ▸ Data bindings**, click the link icon. A binding to **Checked** appears; choose `desk_lamp` from the **Variable** dropdown.
4. In the link editor under the binding, tick **Link to Home Assistant** and enter `switch.desk_lamp`. Leave **Attribute** blank, then tick **Send changes to Home Assistant**. (The same link is on the variable under **Data & animation ▸ Variables**.)
5. Export and upload.

The variable is now exported as a `binary_sensor` source that maps Home Assistant's `on` to `1` and `off` to `0`, so the switch on the panel follows the lamp. The exported `binary_sensor` uses `trigger_on_initial_state: true`, so after boot or a reflash the panel picks up Home Assistant's current state as soon as it connects, without you having to toggle the entity once in Home Assistant. With **Send changes** on, flipping the switch on the panel calls `switch.turn_on` when the variable is nonzero and `switch.turn_off` when it is zero, and it sends that straight away (no 450 ms wait). A `light`, `input_boolean` or `fan` uses that domain's own action. Home Assistant's new state then comes back and updates the switch.

To use a **Button** as an on/off control instead of a Switch, a plain Button only changes its checked state if the **Checkable** flag is on. Select the Button, tick **Behavior ▸ Flags ▸ Checkable**, then bind its **Checked** state to the Integer variable and link that variable to the entity with **Send changes to Home Assistant** on (same as the Switch). Without Checkable the button never changes state, so nothing is sent.

* **Read-only on/off controls**: a `binary_sensor` state link works the same way for reading, but cannot send changes.
* **Most attributes stay read-only**: a link with an **Attribute** reads a sensor value. A light's `brightness` is the special case: link an Integer variable to `light.<name>` with attribute `brightness` and the variable is a 0-100 percent level (see below). Other attributes, such as a light's `color_temp`, and a light brightness linked to a String variable, stay read-only.
* If you tick **Send changes to Home Assistant** on something that cannot take writes, the link shows a message and the export stops with it.

### Dim a light (brightness)

New in LV Studio 0.4.8: you can show and control a dimmable light from a Slider or Arc. The variable is a 0-100 percent level, which matches a slider or arc range of 0 to 100.

1. Add a **Slider** (or an **Arc**).
2. In **Interactions ▸ Data bindings**, click **Link new Home Assistant variable**. Enter the light, for example `light.lamp_truus`, and set **Attribute** to `brightness`. Leave **Send changes to Home Assistant** off to only follow the light; tick it to dim the light from the panel.
3. The shortcut creates an Integer variable bound to the slider's **Value** (rename it under **Data & animation ▸ Variables** if you like). In **Design**, set the slider's **Minimum** to `0` and **Maximum** to `100`.
4. Export and upload.

How it works:

* Reading scales Home Assistant's 0-255 brightness to 0-100 percent. It also tracks the light's on/off state, so an off light shows 0 and the panel picks up the real state on boot/connect. A missing or invalid brightness reading is ignored rather than clearing the slider, so an off light never leaves it stuck.
* When **Send changes to Home Assistant** is on, moving the slider waits for the usual 450 ms pause, then sends one action: `light.turn_off` when the value is 0, or `light.turn_on` with `brightness_pct` for any other level.
* Incoming updates from Home Assistant never send an action back, and they cancel a pending send.
* A read-only brightness link works too (follow the light, no writes).

### Try the thermostat (`climate`)

1. Open the bundled thermostat example: **File ▸ Open example ▸ Thermostat**. It has `target_temp` (Integer) driving the arc and readout, `status` (String) on the status label, and − / + buttons that increment `target_temp`. In your own project you need unlinked variables with those two names and types.
2. Set **Export as** to **ESPHome**. Under **Data & animation ▸ Variables**, open **Connect thermostat**.
3. Enter your climate entity, for example `climate.study`, and click **Link setpoint and status**.
4. This links `target_temp` to `climate.study`'s `temperature` attribute with **Send changes** on, and `status` to its `hvac_action` attribute read-only. The arc, − / + buttons and presets now change one setpoint and send `climate.set_temperature`. The status label shows what the thermostat is doing.
5. Use a single-setpoint thermostat and match its range and units. The example uses 10 to 30 in whole degrees. If your thermostat has no `hvac_action` attribute, clear **Attribute** on `status` to show its mode instead.
6. Configure the panel's permission as above, export and upload.

### Activate a scene from a touchscreen button

A button can call a Home Assistant action directly, for example turning on a scene (`scene.turn_on`; `scene.activate` is accepted as an alias). The action only runs while the panel is connected to Home Assistant (no state subscription is needed).

1. With **Export as** set to ESPHome, select the **Button** itself (not its child label) and give it a unique name, for example `movie_button`.
2. Open **Interactions** and tick **Call Home Assistant action**. Leave **Action** as `scene.turn_on` and enter the scene's entity ID under **Entity ID**, for example `scene.movie_night`.
3. Export and upload. The generated `ui.yaml` adds an `api.connected` check to the button's `on_click` action, then calls `homeassistant.action` with `action: scene.turn_on` and `data: entity_id: "scene.movie_night"`. Pressing the button on the panel sends the action. `scene.activate` is accepted as an alias for `scene.turn_on` and is written as `scene.turn_on`.
4. In Home Assistant, open **Settings ▸ Devices & services ▸ ESPHome**, configure this panel and enable **Allow the device to perform Home Assistant actions**. Scenes and other actions need this permission.

The same fields accept other actions such as `script.turn_on` or `light.toggle`; use the matching entity ID for the action. Local click actions on the button still run as well. The panel does not show the scene's state because scenes have no on/off state in Home Assistant.

### Toggle a switch from a touchscreen button

Buttons can publish their taps as an [event entity](https://www.home-assistant.io/integrations/event/) in Home Assistant, so an automation decides what a tap does. This is new in LV Studio 0.4.5.

1. With **Export as** set to ESPHome, select a **Button** itself (not its child label). Give it a unique name with F2, for example `desk_lamp`.
2. Open **Interactions** and tick **Expose tap to Home Assistant**. The hint underneath shows the event it will create: `ESPHome event: desk_lamp tap`.
3. Export and upload the firmware, then reload the integration page in Home Assistant. The panel now has an event entity named **desk_lamp tap** (event type `tap`). Tap the button twice and check the entity's timestamp changes each time.
4. Create an automation with the **Event received** trigger: select **desk_lamp tap** and event type `tap`. Choose the action (**Switch: Toggle** and select your switch), save, and try the button.
5. On older Home Assistant versions without the event trigger, use a **State** trigger on the entity's timestamp and exclude transitions from or to `unknown` and `unavailable`. The event type stays `tap` on consecutive taps.

The switch target lives in Home Assistant, so you can retarget the automation without reflashing. The button still runs its own local click actions as well. Only taps are sent and switch state is not mirrored. If you already toggle the switch from a press sensor, disable that automation to avoid double toggles.

## What each link does

| Variable and link | Read as | Can send changes? | Action sent |
|---|---|---|---|
| String variable, entity state or attribute | `text_sensor` | No | none |
| Integer or Float variable, `sensor` state or attribute (also `climate` attributes such as `current_temperature`) | `sensor` | No | none |
| Integer or Float variable, `input_number` state | `sensor` | Yes | `input_number.set_value` (`value`) |
| Integer or Float variable, `climate` with attribute `temperature` | `sensor` | Yes | `climate.set_temperature` (`temperature`) |
| Integer variable, `switch`, `light`, `input_boolean` or `fan` state (no attribute) | `binary_sensor`, `on_state` maps `on` → 1 and `off` → 0 | Yes | `<domain>.turn_on` when nonzero, `<domain>.turn_off` when zero |
| Integer variable, `binary_sensor` state (no attribute) | `binary_sensor` | No | none |
| Integer variable, `light` `brightness` attribute | `sensor` (0-100%) + `binary_sensor` for the light's state (off -> 0) | Yes (tick "Send changes to Home Assistant") | `light.turn_on` with `brightness_pct` when the value is not 0, `light.turn_off` when it is 0 |
| Integer variable, any other attribute (for example a light's `color_temp`) | `sensor` | No | none |
| Button with **Expose tap to Home Assistant** | Event entity `<button name> tap`, event type `tap` | No | your automation decides |
| Widget with **Call Home Assistant action** | No entity created | Yes (needs **Allow the device to perform Home Assistant actions**) | `homeassistant.action` with `action` and `entity_id`, for example `scene.turn_on` on `scene.movie_night`, only while connected |

## How reads and writes behave

* **Home Assistant owns the value.** An incoming state or attribute updates the variable and every widget bound to it. Incoming updates never schedule a write, and they cancel one that was waiting. Only local edits schedule writes: dragging a slider or arc, changing a spinbox, flipping a switch, or **Set variable** / **Increment variable** actions.
* **Initial state.** For on/off links the exported `binary_sensor` uses `trigger_on_initial_state: true`, so the panel picks up Home Assistant's current state as soon as it connects after boot or a reflash, even when that state is `off`. A light brightness link also tracks the light's state this way, so it starts at 0 when the light is off and at the current brightness when it is on. Numeric and text readings also update the variable on the first value they receive.
* **When writes are sent.** On/off links (`switch`, `light`, `input_boolean`, `fan`) send straight away: when the panel is connected and the value differs from the last known state, it calls `<domain>.turn_on` or `<domain>.turn_off` immediately. Numeric links (`input_number`, `climate` temperature and light brightness) wait 450 ms after the last local edit, and another edit restarts the wait, so dragging and repeated + / - presses are coalesced into one action.
* **The display updates first.** The panel shows your edit straight away and Home Assistant's next state confirms or corrects it. Nothing is queued while offline: edits made without a connection stay local.
* **Missing or bad readings.** Labels show `--` until the first valid reading, on an invalid reading, and after the last API client disconnects. Controls may still show their previous position. Numeric readings must be finite numbers, and string readings must not be empty, `unknown`, `unavailable` or `None`. A light brightness reading outside 0-255 or not a number is ignored, and the light's off state sets the slider to 0.
* **Cancelled writes and rejected actions.** The send is skipped if the API is not connected or the value already matches the last known state. A new reading or a disconnect cancels a pending numeric write and never schedules a write, so stale edits are not replayed. If Home Assistant denies the action, the number is outside the helper's range or an attribute stops updating, the panel keeps showing its local value until the next reading arrives. Check Home Assistant's logs and the entity's history.

## Troubleshooting

| Symptom | What to check |
|---|---|
| A label shows `--` | Entity ID spelling (lowercase domain and name, one dot, no spaces), the entity exists in Home Assistant and is not `unknown` or `unavailable`, and the **Attribute** exists. For a string reading, an empty or `None` state counts as invalid |
| A slider, arc or spinbox does not change Home Assistant | **Send changes to Home Assistant** is ticked, the panel is allowed to perform actions (step 6 above), the value is inside the helper's, thermostat's or light's range (0-100 for brightness), and for climate the attribute is `temperature`. For a light use **Attribute** `brightness` |
| **Send changes to Home Assistant** is missing or shows a message | Only number variables linked to an `input_number` state or a `climate` `temperature` attribute, and Integer variables linked to a `light` `brightness` attribute or the state of a `switch`, `light`, `input_boolean` or `fan` can send writes. Other attributes and `binary_sensor` links are read-only |
| A switch shows the wrong thing or never follows Home Assistant | Link an Integer variable to the entity with **Attribute** left blank so it uses the `binary_sensor` path. With an attribute set it reads that attribute numerically instead; only a light's `brightness` attribute can also send. After boot the panel should pick up the current state once it connects; if an older export is on the panel, re-export and upload |
| A Button used as a switch does not toggle or send | A plain Button only changes its checked state if **Checkable** is on. Select the Button, tick **Behavior ▸ Flags ▸ Checkable**, then bind **Checked** to the Integer variable and link that variable with **Send changes to Home Assistant** |
| The **desk_lamp tap** entity is not in Home Assistant | The export language is ESPHome, the tick is on the **Button** itself (not its child label), the button name is unique, and the new firmware is running. Reload the integration page |
| A button with a Home Assistant action does nothing | Check the **Action** and **Entity ID** fields show no warning, the export language is ESPHome, the panel is connected to the API, and **Allow the device to perform Home Assistant actions** is on in the ESPHome integration. A `scene.turn_on` action needs a `scene.` entity |
| Tapping the button toggles the switch twice | An older automation still reacts to the button, for example a press sensor. Disable it |

## Next

* [Export targets](EXPORT_TARGETS.md#esphome) for everything ESPHome export maps and leaves out.
* [Project format](PROJECT_FORMAT.md) for the `home_assistant` fields in the project file.
* [Getting started](GETTING_STARTED.md) if you have not built a screen yet.
* [AI agents (MCP)](MCP.md): agents can inspect, edit, render and export the project. Home Assistant links and **Expose tap** are set in the editor, and every export includes them.
