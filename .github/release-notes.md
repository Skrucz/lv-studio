## What's new in 0.4.0

**Export to MicroPython, CircuitPython and ESPHome, not only C.** The first time you press **Export**, LV Studio asks
which language you use (C, MicroPython, CircuitPython or ESPHome) and remembers it; change it later in *Settings ▸ Code
export*. Every target is generated from the same description of your UI that drives the preview, so the widgets, styles,
events and animations match.

* **MicroPython** for [lvgl_micropython](https://github.com/lvgl-micropython/lvgl_micropython) (LVGL 9.4, ESP32 family)
  and the official [lv_micropython](https://github.com/lvgl/lv_micropython) (LVGL 9.3, Raspberry Pi Pico).
* **CircuitPython** for [omnipython-lvgl](https://github.com/PyDevices/omnipython-lvgl) (LVGL 9.6, 16 MB ESP32-S3 boards).
* **ESPHome** as an `lvgl:` YAML package.
* `lv-studio export --language …`, the MCP `set_export` tool and `export.language` in the project file select it too.

**Starter projects for MicroPython and CircuitPython.** Boards get a ready-to-flash project with the right display and
touch drivers, a `build-firmware.sh` that builds the firmware, and a README: MicroPython for the CrowPanel Advance 7.0″
and 5.0″, the ESP Terminal 3.5″, the Makerfabs 7.0″, 3.5″, 4.0″, 1.9″ and Rotary 2.1″, the Waveshare ESP32-C6-LCD-1.3 and
the Pico 2.4″; CircuitPython for the CrowPanel Advance 7.0″ and the Makerfabs 7.0″. A board without a starter says why
(for example no ILI9488 driver for the Pico library, no SH8601 driver for MicroPython). Custom hardware works the same
way.

**Fixed after trying a starter on a real board** (Waveshare ESP32-C6-LCD-1.3, MicroPython):
* The REPL goes to the chip's own USB port on boards that have no USB-to-serial chip (every ESP32-C6), so `mpremote`
  can connect. The README has a *Trouble connecting* section (ModemManager on Linux, port names, permissions).
* The starter allocates the display's draw buffers itself: the library's own allocation failed on the C6.
* Inverted panels use the library's `set_color_inversion`, which exists; the old call did not.
* That board's red and blue were swapped; its description now says so, for every language.
* On the Pico, colour order and inversion are now passed on to the driver instead of being ignored.

**Windows portable zip.** `LV-Studio-Windows-x64-portable.zip` runs without installing: unzip, start `lv-studio.exe`.

**How well is it tested?** The exports run in the real bindings (lvgl_micropython's and lv_micropython's unix ports,
the omnipython-lvgl module) and ESPHome validates every package; the starters' calls are compared with the libraries'
own signatures. Only the Waveshare ESP32-C6-LCD-1.3 MicroPython starter has run on real hardware (its display shows the
UI); the other new starters have not been run on their boards, so pins and timings may need a tweak.

---

Installers for Linux, macOS and Windows. See the [install instructions](https://github.com/georgewoodall82/lv-studio#install) for details.

| Platform | File |
|---|---|
| Linux | `LV-Studio-x86_64.AppImage`, `lv-studio-linux-x86_64.deb`, `lv-studio-linux-x86_64.rpm` |
| macOS (Apple silicon) | `LV-Studio-macOS-arm64.dmg` |
| macOS (Intel) | `LV-Studio-macOS-x86_64.dmg` |
| Windows (64-bit) | `LV-Studio-Windows-x64-setup.exe` (installer), `LV-Studio-Windows-x64-portable.zip` (unzip and run, no install) |

**The macOS and Windows builds are not code-signed**, so macOS Gatekeeper and Windows SmartScreen will warn on first launch. The install instructions explain how to open them. SHA-256 checksums are in `SHA256SUMS.txt`.

**Platform status:** developed and tested on Linux. The Windows and macOS builds are compiled and smoke-tested in CI (command line export and render) but have had little testing with the graphical editor on real machines. Please open an issue for anything that misbehaves.
