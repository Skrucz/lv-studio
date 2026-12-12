//! MicroPython and CircuitPython starter projects.
//!
//! Neither interpreter ships LVGL, and a project that only has `ui.py` has no display. These starters add the part
//! that makes the display and touch panel work, using a library each (nothing is written from scratch here that a
//! library already does):
//!
//! * **MicroPython**: [lvgl_micropython](https://github.com/lvgl-micropython/lvgl_micropython) (ESP32 family). Its
//!   `make.py` builds MicroPython with LVGL and the display / touch drivers named on the command line (`DISPLAY=...`,
//!   `INDEV=...`); `board_setup.py` creates the bus, the display and the touch driver from the hardware description.
//! * **CircuitPython**: the `lvgl` module of [omnipython-lvgl](https://github.com/PyDevices/omnipython-lvgl) (stock
//!   CircuitPython has no LVGL) and [OmniPython](https://github.com/PyDevices/omnipython)'s `appdev.lvgl`, which takes
//!   the display and touch screen from a `board_config.py`.
//!
//! What a library cannot do for a board is reported by [`check`] (and shown to the user as "why not"), the same way the
//! ESP-IDF and Arduino generators do. The hardware description is the single source of the pins, so a board is data only.

use std::fmt::Write as _;

use super::{Built, Ctx, Target};
use crate::codegen::{GeneratedFile, GENERATOR};
use crate::hw::*;

/// The LVGL release lvgl_micropython (ESP32) bundles (its `lib/lvgl` submodule), which the exported UI is written for.
pub const LVGL_MICROPYTHON: &str = "9.4";
/// The LVGL release the official lv_micropython (used for the Raspberry Pi Pico) bundles.
pub const LVGL_LV_MICROPYTHON: &str = crate::model::MICROPYTHON_LVGL;

/// The LVGL release the MicroPython starter's UI is exported for: it depends on the library the board uses.
pub fn micropython_lvgl(hw: &Hw) -> &'static str {
    if mcu(&hw.mcu).map(|m| m.family == Family::Rp2040).unwrap_or(false) {
        LVGL_LV_MICROPYTHON
    } else {
        LVGL_MICROPYTHON
    }
}
/// The LVGL release omnipython-lvgl's CircuitPython firmware bundles.
pub const LVGL_CIRCUITPYTHON: &str = "9.6";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    MicroPython,
    CircuitPython,
}

impl Kind {
    pub fn of(fw: Framework) -> Option<Kind> {
        match fw {
            Framework::MicroPython => Some(Kind::MicroPython),
            Framework::CircuitPython => Some(Kind::CircuitPython),
            _ => None,
        }
    }
}

/// `(display driver id, lvgl_micropython module, class)`.
const MP_DISPLAYS: &[(&str, &str, &str)] = &[
    ("rgb16", "rgb_display", "RGBDisplay"),
    ("st7701", "st7701", "ST7701"),
    ("st7789", "st7789", "ST7789"),
    ("ili9341", "ili9341", "ILI9341"),
    ("ili9488", "ili9488", "ILI9488"),
];

/// `(touch driver id, lvgl_micropython module, class)`.
const MP_TOUCH: &[(&str, &str, &str)] = &[("gt911", "gt911", "GT911"), ("ft6236", "ft6x36", "FT6x36"), ("cst816", "cst816s", "CST816S"), ("xpt2046", "xpt2046", "XPT2046")];

/// Catalog boards that CircuitPython has a board definition for, which then provides `board.DISPLAY`
/// (`board id`, `CircuitPython board id`).
const CP_BOARDS: &[(&str, &str)] = &[("makerfabs-matouch-7-parallel", "makerfabs_tft7")];
/// What every other ESP32-S3 board with 8 MB of octal PSRAM is built from; the flash size is overridden in the build script.
const CP_GENERIC_S3: &str = "espressif_esp32s3_devkitc_1_n8r8";

fn bool_py(b: bool) -> &'static str {
    if b {
        "True"
    } else {
        "False"
    }
}

/// Can the starter project be generated for this hardware? `Err` says why not (shown in the editor and the CLI).
pub(crate) fn check(hw: &Hw, kind: Kind) -> Result<(), String> {
    let mcu = mcu(&hw.mcu).ok_or("unknown microcontroller")?;
    match kind {
        Kind::MicroPython => check_micropython(hw, mcu),
        Kind::CircuitPython => check_circuitpython(hw, mcu),
    }
}

/// The Raspberry Pi Pico: lvgl_micropython's SPI bus class exists only in its ESP32 port, so the official lv_micropython
/// is used, with its generic SPI drivers (ILI9341, the ST77xx family) and the XPT2046 touch driver.
fn check_lv_micropython_rp2(hw: &Hw) -> Result<(), String> {
    if !matches!(hw.display.driver.as_str(), "ili9341" | "st7789") {
        let d = display_driver(&hw.display.driver).map(|d| d.name).unwrap_or(hw.display.driver.as_str());
        return Err(format!("lv_micropython's generic SPI drivers cover the ILI9341 and the ST77xx family (ST7789), not the {d}"));
    }
    if hw.display.bgr && hw.display.driver == "ili9341" {
        return Err("lv_micropython's ILI9xxx driver has no option for a swapped red/blue colour order (the ST7789 driver has)".into());
    }
    if !matches!(hw.display.bus, Bus::Spi(_)) {
        return Err("lv_micropython's generic drivers drive SPI displays only".into());
    }
    match &hw.touch {
        Some(t) if t.driver != "xpt2046" => return Err(format!("lv_micropython's generic drivers have no `{}` touch driver (the XPT2046 is there)", t.driver)),
        _ => {}
    }
    if !matches!(hw.backlight, Backlight::None | Backlight::Gpio { .. } | Backlight::Pwm { .. }) {
        return Err("this backlight kind is not supported".into());
    }
    Ok(())
}

fn check_micropython(hw: &Hw, mcu: &McuDef) -> Result<(), String> {
    if mcu.family == Family::Rp2040 {
        return check_lv_micropython_rp2(hw);
    }
    if !MP_DISPLAYS.iter().any(|(id, _, _)| *id == hw.display.driver) {
        let d = display_driver(&hw.display.driver).map(|d| d.name).unwrap_or(hw.display.driver.as_str());
        return Err(format!("lvgl_micropython has no driver for the {d}"));
    }
    match &hw.display.bus {
        Bus::Qspi(_) => return Err("lvgl_micropython has no QSPI display bus".into()),
        Bus::I80(_) if mcu.id != "esp32s3" => return Err("the 8080 parallel interface needs an ESP32-S3".into()),
        Bus::Rgb16(_) if mcu.id != "esp32s3" => return Err("RGB panels need an ESP32-S3".into()),
        _ => {}
    }
    if let Some(t) = &hw.touch {
        if !MP_TOUCH.iter().any(|(id, _, _)| *id == t.driver) {
            return Err(format!("lvgl_micropython has no driver for the touch controller `{}`", t.driver));
        }
        if t.driver == "xpt2046" && !matches!(hw.display.bus, Bus::Spi(_)) {
            return Err("the XPT2046 shares the display's SPI bus in lvgl_micropython: the display must be an SPI one".into());
        }
    }
    if matches!(hw.backlight, Backlight::Controller { .. }) {
        return Err("a backlight set through the display controller (AMOLED) is not supported".into());
    }
    check_helper_bus(hw)?;
    Ok(())
}

/// A helper chip or an I/O expander is on the touch controller's I2C bus: without touch there is no bus to talk to it.
fn check_helper_bus(hw: &Hw) -> Result<(), String> {
    let needs = !hw.helper_chips().is_empty() || matches!(hw.touch.as_ref().map(|t| &t.reset), Some(TouchReset::Pca9557 { .. }));
    if needs && !matches!(hw.touch.as_ref().map(|t| &t.bus), Some(TouchBus::I2c { .. })) {
        return Err("the helper chip (backlight / touch reset) is reached over the touch controller's I2C bus, which this board description does not have".into());
    }
    Ok(())
}

fn check_circuitpython(hw: &Hw, mcu: &McuDef) -> Result<(), String> {
    if mcu.id != "esp32s3" {
        return Err(format!(
            "the LVGL build of CircuitPython (omnipython-lvgl) is about 3 MB and has only been built for ESP32-S3 boards with 16 MB of flash; {} has neither",
            mcu.name
        ));
    }
    if hw.memory.flash_mb < 16 {
        return Err(format!("the LVGL build of CircuitPython (omnipython-lvgl) is about 3 MB and needs a 4 MB app partition: this board has {} MB of flash, it needs 16 MB", hw.memory.flash_mb));
    }
    match &hw.display.bus {
        Bus::Rgb16(b) if b.init_spi.is_none() => {}
        Bus::Rgb16(_) => return Err("CircuitPython sets up an RGB panel that needs a start-up sequence over a 3-wire SPI (ST7701) only through an I/O expander: not implemented".into()),
        Bus::I80(b) if b.data.len() > 8 => return Err("CircuitPython's `ParallelBus` is 8 bits wide: this display is wired with 16 data lines".into()),
        Bus::I80(_) | Bus::Spi(_) => return Err("not implemented yet for CircuitPython: only RGB panels are (the touch orientation of a rotated panel has to be found by calibration with OmniPython's `appdev_touch_calibrate.py`)".into()),
        Bus::Qspi(_) => return Err("CircuitPython has no QSPI display bus".into()),
    }
    match &hw.touch {
        Some(t) if t.driver == "gt911" && matches!(t.bus, TouchBus::I2c { .. }) => {}
        Some(t) => return Err(format!("not implemented yet for CircuitPython: the `{}` touch controller (the GT911 is)", t.driver)),
        None => {}
    }
    if !matches!(hw.backlight, Backlight::None | Backlight::Gpio { .. } | Backlight::Pwm { .. } | Backlight::I2cByte { .. }) {
        return Err("this backlight kind is not supported".into());
    }
    if matches!(hw.touch.as_ref().map(|t| &t.reset), Some(TouchReset::Pca9557 { .. })) {
        return Err("not implemented yet for CircuitPython: a touch reset through a PCA9557 I/O expander".into());
    }
    check_helper_bus(hw)?;
    Ok(())
}

pub(crate) fn build(ctx: &Ctx, kind: Kind, t: &Target) -> Result<Built, String> {
    check(ctx.hw, kind)?;
    let slug = super::slug(&ctx.project.name);
    let files = match kind {
        Kind::MicroPython => micropython(ctx, t, &slug)?,
        Kind::CircuitPython => circuitpython(ctx, t, &slug)?,
    };
    Ok(Built { vars: vec![], overlay: None, files })
}

fn file(path: &str, text: String) -> GeneratedFile {
    GeneratedFile::text(path, text)
}

fn banner(file: &str, what: &str) -> String {
    format!("# {file}\n# {what}\n# Generated by {GENERATOR} {} from the board's hardware description. The pins and timings are numbers at the top: change one if your board is wired differently.\n\n", env!("CARGO_PKG_VERSION"))
}

// =============================================================================================
// MicroPython (lvgl_micropython)
// =============================================================================================

fn micropython(ctx: &Ctx, t: &Target, slug: &str) -> Result<Vec<GeneratedFile>, String> {
    let hw = ctx.hw;
    if ctx.mcu.family == Family::Rp2040 {
        return Ok(vec![
            file("src/board_setup.py", rp2_board(hw, t)?),
            file("src/main.py", RP2_MAIN.to_string()),
            file("build-firmware.sh", RP2_BUILD.to_string()),
            file("README.md", rp2_readme(ctx, t, slug)?),
        ]);
    }
    Ok(vec![
        file("src/board_setup.py", mp_board(hw, t)?),
        file("src/main.py", MP_MAIN.to_string()),
        file("build-firmware.sh", mp_build_script(hw)?),
        file("README.md", mp_readme(ctx, t, slug)?),
    ])
}

const MP_MAIN: &str = r#"# main.py: runs after boot.
import task_handler

import board_setup

display, touch = board_setup.init()

import ui

ui.init()

# keeps LVGL running (timers, animations, touch); keep the reference alive
th = task_handler.TaskHandler()
"#;

fn mp_module(driver: &str) -> (&'static str, &'static str) {
    MP_DISPLAYS.iter().find(|(id, _, _)| *id == driver).map(|(_, m, c)| (*m, *c)).unwrap()
}

fn mp_touch_module(driver: &str) -> (&'static str, &'static str) {
    MP_TOUCH.iter().find(|(id, _, _)| *id == driver).map(|(_, m, c)| (*m, *c)).unwrap()
}

/// The controller's own (portrait) size: the panel size lvgl_micropython wants for a bus-driven display, which
/// is then turned to landscape with `set_rotation`.
fn physical_size(hw: &Hw) -> (u32, u32) {
    let (w, h) = (hw.display.width, hw.display.height);
    match &hw.display.bus {
        Bus::Spi(_) | Bus::I80(_) => (w.min(h), w.max(h)),
        _ => (w, h),
    }
}

fn mp_board(hw: &Hw, t: &Target) -> Result<String, String> {
    let (dmod, dclass) = mp_module(&hw.display.driver);
    let (pw, ph) = physical_size(hw);
    let landscape_on_portrait = (pw, ph) != (hw.display.width, hw.display.height);
    let mut s = banner("board_setup.py", &format!("Display and touch set-up for {} with lvgl_micropython.", t.name));
    s.push_str("import lcd_bus\nimport lvgl as lv\nimport machine\nimport time\n");
    s.push_str(&format!("import {dmod}\n"));
    if hw.display.driver == "st7701" {
        s.push_str("import spi3wire\n");
    }
    if let Some(tc) = &hw.touch {
        let (tmod, _) = mp_touch_module(&tc.driver);
        s.push_str(&format!("import {tmod}\n"));
        if matches!(tc.bus, TouchBus::I2c { .. }) {
            s.push_str("import i2c\n");
        }
    }
    s.push('\n');

    // ---- constants -------------------------------------------------------------------------------
    let _ = writeln!(s, "# ---- display ({}) ----", display_driver(&hw.display.driver).map(|d| d.name).unwrap_or(""));
    if landscape_on_portrait {
        let _ = writeln!(s, "WIDTH = {pw}  # the controller's own (portrait) orientation: the picture is turned to {} x {} below\nHEIGHT = {ph}", hw.display.width, hw.display.height);
    } else {
        let _ = writeln!(s, "WIDTH = {pw}\nHEIGHT = {ph}");
    }
    match &hw.display.bus {
        Bus::Rgb16(b) => {
            let _ = writeln!(s, "PIN_DE = {}\nPIN_VSYNC = {}\nPIN_HSYNC = {}\nPIN_PCLK = {}", b.de, b.vsync, b.hsync, b.pclk);
            let _ = writeln!(s, "# data lines: blue 0..4, green 0..5, red 0..4 (the least significant bit of each first)");
            let list: Vec<String> = b.data.iter().map(|p| p.to_string()).collect();
            let _ = writeln!(s, "PINS_DATA = ({})", list.join(", "));
            let _ = writeln!(s, "PCLK_HZ = {}", b.pclk_hz);
            let _ = writeln!(s, "# horizontal and vertical sync: pulse, back porch, front porch (in pixels / lines)");
            let _ = writeln!(s, "HSYNC = ({}, {}, {})\nVSYNC = ({}, {}, {})", b.hsync_pulse, b.hsync_back, b.hsync_front, b.vsync_pulse, b.vsync_back, b.vsync_front);
            let _ = writeln!(s, "PCLK_ACTIVE_LOW = {}\nPCLK_IDLE_HIGH = {}\nDE_IDLE_HIGH = {}\nHSYNC_IDLE_LOW = {}\nVSYNC_IDLE_LOW = {}", bool_py(b.pclk_active_neg), bool_py(b.pclk_idle_high), bool_py(b.de_idle_high), bool_py(b.hsync_idle_low), bool_py(b.vsync_idle_low));
            if let Some(sp) = &b.init_spi {
                let _ = writeln!(s, "# the controller is set up over a 3-wire SPI before the picture starts\nPIN_SPI3_CS = {}\nPIN_SPI3_SCLK = {}\nPIN_SPI3_MOSI = {}", sp.cs, sp.sclk, sp.mosi);
                let variant = hw.display.init.trim_start_matches("type").parse::<u32>().unwrap_or(1);
                let _ = writeln!(s, "INIT_TYPE = {variant}  # which of the controller's start-up sequences this panel needs (1..17)");
            }
        }
        Bus::Spi(b) => {
            // lvgl_micropython counts the SPI hosts from 1 (host 0 is the flash / PSRAM): this description counts from the first free one
            let _ = writeln!(s, "SPI_HOST = {}  # SPI2\nPIN_SCLK = {}\nPIN_MOSI = {}\nPIN_MISO = {}\nPIN_CS = {}\nPIN_DC = {}\nPIN_RST = {}\nSPI_HZ = {}", b.host as u32 + 1, b.sclk, b.mosi, b.miso, b.cs, b.dc, b.rst, b.freq_hz);
        }
        Bus::I80(b) => {
            let _ = writeln!(s, "PIN_WR = {}\nPIN_DC = {}\nPIN_CS = {}\nPIN_RST = {}\nBUS_HZ = {}", b.wr, b.dc, b.cs, b.rst, b.freq_hz);
            let list: Vec<String> = b.data.iter().map(|p| p.to_string()).collect();
            let _ = writeln!(s, "PINS_DATA = ({})", list.join(", "));
        }
        Bus::Qspi(_) => return Err("QSPI".into()),
    }
    let _ = writeln!(s, "OFFSET_X = {}  # where the visible area starts inside the controller's memory\nOFFSET_Y = {}", hw.display.gap_x, hw.display.gap_y);
    let _ = writeln!(s, "BGR = {}  # red and blue swapped\nINVERT = {}  # the panel needs inverted colours", bool_py(hw.display.bgr), bool_py(hw.display.invert));
    if landscape_on_portrait {
        let _ = writeln!(s, "# The panel is portrait, the UI landscape: turn it. Upside down? Use _270 instead.\nROTATION = lv.DISPLAY_ROTATION.{}", if hw.display.flip { "_270" } else { "_90" });
    } else {
        let _ = writeln!(s, "ROTATION = lv.DISPLAY_ROTATION.{}  # _180 turns the picture upside down", if hw.display.flip { "_180" } else { "_0" });
    }
    let mut helper_printed = false;
    match &hw.backlight {
        Backlight::Gpio { pin, active_high } => {
            let _ = writeln!(s, "\n# ---- backlight (a GPIO, on / off) ----\nPIN_BACKLIGHT = {pin}\nBACKLIGHT_ACTIVE_HIGH = {}", bool_py(*active_high));
        }
        Backlight::Pwm { pin, active_high } => {
            let _ = writeln!(s, "\n# ---- backlight (PWM) ----\nPIN_BACKLIGHT = {pin}\nBACKLIGHT_ACTIVE_HIGH = {}", bool_py(*active_high));
        }
        Backlight::I2cByte { helper_addr, full, dimmest, off } => {
            helper_printed = true;
            let _ = writeln!(s, "\n# ---- backlight (a helper chip on the I2C bus takes one byte) ----\nHELPER_ADDR = 0x{helper_addr:02X}\nBACKLIGHT_FULL = {full}  # byte for full brightness\nBACKLIGHT_DIMMEST = {dimmest}\nBACKLIGHT_OFF = {off}");
        }
        _ => {}
    }
    if let Some(tc) = &hw.touch {
        let _ = writeln!(s, "\n# ---- touch ({}) ----", touch_driver(&tc.driver).map(|d| d.name).unwrap_or(""));
        match &tc.bus {
            TouchBus::I2c { port, sda, scl, freq_hz, addr } => {
                let _ = writeln!(s, "I2C_HOST = {port}\nPIN_SDA = {sda}\nPIN_SCL = {scl}\nI2C_HZ = {freq_hz}\nTOUCH_ADDR = 0x{addr:02X}");
            }
            TouchBus::Spi { cs, freq_hz } => {
                let _ = writeln!(s, "PIN_TOUCH_CS = {cs}\nTOUCH_SPI_HZ = {freq_hz}");
            }
        }
        match &tc.reset {
            TouchReset::Pin { pin } => {
                let _ = writeln!(s, "PIN_TOUCH_RST = {pin}");
            }
            TouchReset::I2cByte { helper_addr, value, int_pin } => {
                if !helper_printed {
                    let _ = writeln!(s, "HELPER_ADDR = 0x{helper_addr:02X}");
                }
                let _ = writeln!(s, "HELPER_TOUCH_RESET = {value}  # the byte that resets the touch controller\nPIN_TOUCH_INT = {int_pin}  # held low during the reset: that picks the I2C address");
            }
            TouchReset::Pca9557 { addr, reset_io, int_io } => {
                let _ = writeln!(s, "EXPANDER_ADDR = 0x{addr:02X}  # PCA9557 I/O expander: it resets the touch controller\nEXPANDER_RESET_IO = {reset_io}\nEXPANDER_INT_IO = {int_io}");
            }
            TouchReset::None => {}
        }
        if tc.int_pin >= 0 && matches!(tc.reset, TouchReset::None | TouchReset::Pin { .. }) {
            let _ = writeln!(s, "PIN_TOUCH_INT = {}", tc.int_pin);
        }
        let _ = writeln!(
            s,
            "# Touches land in the wrong place (mirrored or swapped axes)? Set this to True: lvgl_micropython then asks for a few\n# taps on the first start and saves the result on the board.\nCALIBRATE_TOUCH = {}",
            bool_py(tc.needs_transform() || tc.driver == "xpt2046")
        );
    }
    s.push('\n');

    // ---- helpers ---------------------------------------------------------------------------------
    let touch_i2c = matches!(hw.touch.as_ref().map(|t| &t.bus), Some(TouchBus::I2c { .. }));
    s.push_str("_backlight = None\n_i2c_bus = None\n\n\n");
    s.push_str("def set_backlight(percent):\n    \"\"\"Brightness from 0 (off) to 100.\"\"\"\n");
    match &hw.backlight {
        Backlight::Gpio { .. } => {
            s.push_str("    if _backlight is not None:\n        _backlight.value((percent > 0) == BACKLIGHT_ACTIVE_HIGH)\n");
        }
        Backlight::Pwm { .. } => {
            s.push_str("    if _backlight is not None:\n        duty = int(max(0, min(100, percent)) * 65535 / 100)\n        _backlight.duty_u16(duty if BACKLIGHT_ACTIVE_HIGH else 65535 - duty)\n");
        }
        Backlight::I2cByte { .. } => {
            s.push_str("    if _i2c_bus is not None:\n        percent = max(0, min(100, percent))\n        # some chips count the other way round (0 = brightest)\n        value = BACKLIGHT_OFF if percent == 0 else BACKLIGHT_FULL + (100 - percent) * (BACKLIGHT_DIMMEST - BACKLIGHT_FULL) // 100\n        _i2c_bus.writeto(HELPER_ADDR, bytes([value]))\n");
        }
        _ => s.push_str("    pass  # this board has no backlight control\n"),
    }
    s.push_str("\n\n");

    if let Some(tc) = &hw.touch {
        match &tc.reset {
            TouchReset::Pin { .. } => {
                s.push_str("def _reset_touch():\n    rst = machine.Pin(PIN_TOUCH_RST, machine.Pin.OUT)\n    rst.value(0)\n    time.sleep_ms(10)\n    rst.value(1)\n    time.sleep_ms(120)\n\n\n");
            }
            TouchReset::I2cByte { .. } => {
                s.push_str(
                    "def _reset_touch():\n    # Wake the touch controller through the helper chip. If the chip or the controller does not answer yet, reset again.\n    for _ in range(20):\n        found = _i2c_bus.scan()\n        if HELPER_ADDR in found and TOUCH_ADDR in found:\n            break\n        _i2c_bus.writeto(HELPER_ADDR, bytes([HELPER_TOUCH_RESET]))\n        if PIN_TOUCH_INT >= 0:\n            # the interrupt pin low while the controller starts selects its I2C address\n            intr = machine.Pin(PIN_TOUCH_INT, machine.Pin.OUT)\n            intr.value(0)\n            time.sleep_ms(120)\n            machine.Pin(PIN_TOUCH_INT, machine.Pin.IN)\n        time.sleep_ms(100)\n\n\n",
                );
            }
            TouchReset::Pca9557 { .. } => {
                s.push_str("def _reset_touch():\n    # PCA9557 I/O expander: register 1 = output levels, register 3 = configuration (a 1 makes the pin an input)\n    _i2c_bus.writeto_mem(EXPANDER_ADDR, 3, b\"\\x00\")  # every pin is an output\n    _i2c_bus.writeto_mem(EXPANDER_ADDR, 1, b\"\\x00\")  # everything low\n    time.sleep_ms(20)\n    _i2c_bus.writeto_mem(EXPANDER_ADDR, 1, bytes([1 << EXPANDER_RESET_IO]))  # release the reset\n    time.sleep_ms(100)\n    _i2c_bus.writeto_mem(EXPANDER_ADDR, 3, bytes([1 << EXPANDER_INT_IO]))  # the interrupt pin becomes an input\n\n\n");
            }
            TouchReset::None => {}
        }
    }

    // ---- init() ----------------------------------------------------------------------------------
    s.push_str("def init():\n    \"\"\"Create the display and the touch driver. Returns (display, touch); touch is None when the board has none.\"\"\"\n    global _backlight, _i2c_bus\n\n");
    match &hw.backlight {
        Backlight::Gpio { .. } => s.push_str("    _backlight = machine.Pin(PIN_BACKLIGHT, machine.Pin.OUT)\n"),
        Backlight::Pwm { .. } => s.push_str("    _backlight = machine.PWM(machine.Pin(PIN_BACKLIGHT), freq=20000, duty_u16=0)\n"),
        _ => {}
    }
    if let Some(tc) = &hw.touch {
        if touch_i2c {
            s.push_str("    _i2c_bus = i2c.I2C.Bus(host=I2C_HOST, scl=PIN_SCL, sda=PIN_SDA, freq=I2C_HZ, use_locks=False)\n");
        }
        if !matches!(tc.reset, TouchReset::None) {
            s.push_str("    _reset_touch()\n");
        }
    }
    s.push('\n');
    // the bus
    match &hw.display.bus {
        Bus::Rgb16(b) => {
            if let Some(_) = &b.init_spi {
                s.push_str("    spi_3wire = spi3wire.Spi3Wire(scl=PIN_SPI3_SCLK, sda=PIN_SPI3_MOSI, cs=PIN_SPI3_CS, freq=500000)\n");
            }
            s.push_str("    bus = lcd_bus.RGBBus(\n        hsync=PIN_HSYNC,\n        vsync=PIN_VSYNC,\n        de=PIN_DE,\n        pclk=PIN_PCLK,\n");
            for i in 0..16 {
                let _ = writeln!(s, "        data{i}=PINS_DATA[{i}],");
            }
            s.push_str("        freq=PCLK_HZ,\n        hsync_pulse_width=HSYNC[0],\n        hsync_back_porch=HSYNC[1],\n        hsync_front_porch=HSYNC[2],\n        hsync_idle_low=HSYNC_IDLE_LOW,\n        vsync_pulse_width=VSYNC[0],\n        vsync_back_porch=VSYNC[1],\n        vsync_front_porch=VSYNC[2],\n        vsync_idle_low=VSYNC_IDLE_LOW,\n        de_idle_high=DE_IDLE_HIGH,\n        pclk_idle_high=PCLK_IDLE_HIGH,\n        pclk_active_low=PCLK_ACTIVE_LOW,\n    )\n");
        }
        Bus::Spi(b) => {
            let _ = writeln!(s, "    spi_bus = machine.SPI.Bus(host=SPI_HOST, mosi=PIN_MOSI, miso=PIN_MISO, sck=PIN_SCLK)");
            s.push_str("    bus = lcd_bus.SPIBus(spi_bus=spi_bus, freq=SPI_HZ, dc=PIN_DC");
            if b.cs >= 0 {
                s.push_str(", cs=PIN_CS");
            }
            s.push_str(")\n");
        }
        Bus::I80(b) => {
            s.push_str("    bus = lcd_bus.I80Bus(\n        dc=PIN_DC,\n        wr=PIN_WR,\n        freq=BUS_HZ,\n");
            if b.cs >= 0 {
                s.push_str("        cs=PIN_CS,\n");
            }
            for i in 0..b.data.len() {
                let _ = writeln!(s, "        data{i}=PINS_DATA[{i}],");
            }
            s.push_str("    )\n");
        }
        Bus::Qspi(_) => {}
    }
    s.push('\n');
    // The draw buffers are allocated here, not by the driver: the driver's own allocation fails on some chips (the ESP32-C6
    // raised "bad typecode" or crashed, depending on what ran before), the same buffers allocated first work every time.
    let own_buffers = matches!(hw.display.bus, Bus::Spi(_) | Bus::I80(_));
    if own_buffers {
        s.push_str("    # draw buffers of a tenth of the screen each, in internal memory the DMA can reach\n");
        s.push_str("    size = WIDTH * HEIGHT * 2 // 10\n    flags = lcd_bus.MEMORY_INTERNAL | lcd_bus.MEMORY_DMA\n");
        s.push_str("    buffer1 = bus.allocate_framebuffer(size, flags)\n    buffer2 = bus.allocate_framebuffer(size, flags)\n\n");
    }
    // the display
    let order = format!("{dmod}.BYTE_ORDER_BGR if BGR else {dmod}.BYTE_ORDER_RGB");
    let _ = writeln!(s, "    display = {dmod}.{dclass}(");
    s.push_str("        data_bus=bus,\n");
    if hw.display.driver == "st7701" {
        s.push_str("        spi_3wire=spi_3wire,\n");
    }
    s.push_str("        display_width=WIDTH,\n        display_height=HEIGHT,\n");
    if own_buffers {
        s.push_str("        frame_buffer1=buffer1,\n        frame_buffer2=buffer2,\n");
    }
    let reset = match &hw.display.bus {
        Bus::Spi(b) => b.rst,
        Bus::I80(b) => b.rst,
        _ => -1,
    };
    if reset >= 0 {
        let _ = writeln!(s, "        reset_pin=PIN_RST,\n        reset_state={dmod}.STATE_LOW,");
    }
    if hw.display.gap_x > 0 || hw.display.gap_y > 0 {
        s.push_str("        offset_x=OFFSET_X,\n        offset_y=OFFSET_Y,\n");
    }
    let _ = writeln!(s, "        color_space=lv.COLOR_FORMAT.RGB565,\n        color_byte_order={order},");
    // a 16-bit parallel bus sends each pixel as one word; SPI and an 8-bit bus send the bytes in memory order
    let swap = match &hw.display.bus {
        Bus::I80(b) => b.data.len() == 8,
        Bus::Spi(_) => true,
        _ => false,
    };
    if swap {
        s.push_str("        rgb565_byte_swap=True,\n");
    }
    s.push_str("    )\n");
    if hw.display.driver == "st7701" {
        s.push_str("    display.init(INIT_TYPE)\n");
    } else {
        s.push_str("    display.init()\n");
    }
    if hw.display.invert {
        s.push_str("    if INVERT:\n        display.set_color_inversion(True)\n");
    }
    s.push_str("    set_backlight(100)\n\n");
    // touch
    if let Some(tc) = &hw.touch {
        let (_, tclass) = mp_touch_module(&tc.driver);
        let (tmod, _) = mp_touch_module(&tc.driver);
        // the touch driver is created after the display and before the rotation: it follows the rotation by itself
        match &tc.bus {
            TouchBus::I2c { .. } => {
                let _ = writeln!(s, "    touch_dev = i2c.I2C.Device(bus=_i2c_bus, dev_id=TOUCH_ADDR, reg_bits={tmod}.BITS)");
                let _ = writeln!(s, "    touch = {tmod}.{tclass}(touch_dev)");
            }
            TouchBus::Spi { .. } => {
                s.push_str("    touch_dev = machine.SPI.Device(spi_bus=spi_bus, freq=TOUCH_SPI_HZ, cs=PIN_TOUCH_CS)\n");
                let _ = writeln!(s, "    touch = {tmod}.{tclass}(touch_dev)");
            }
        }
        s.push_str("    if CALIBRATE_TOUCH and not touch.is_calibrated:\n        touch.calibrate()  # asks for a few taps, once\n");
    } else {
        s.push_str("    touch = None\n");
    }
    s.push_str("\n    display.set_rotation(ROTATION)\n    return display, touch\n");
    Ok(s)
}

/// The board's USB port goes straight to the chip (no USB-to-serial chip). The ESP32-C6 boards do this as a rule, so the
/// chip decides as well as the description.
fn uses_chip_usb(hw: &Hw, mcu: &McuDef) -> bool {
    hw.native_usb || mcu.arduino_usb_cdc_on_boot
}

fn mp_build_script(hw: &Hw) -> Result<String, String> {
    let mcu = mcu(&hw.mcu).ok_or("unknown microcontroller")?;
    let mut cmd = String::from("python3 make.py esp32");
    match mcu.id {
        "esp32c6" => cmd.push_str(" BOARD=ESP32_GENERIC_C6"),
        _ => {
            cmd.push_str(" BOARD=ESP32_GENERIC_S3");
            match hw.memory.psram.as_deref() {
                Some("octal") => cmd.push_str(" BOARD_VARIANT=SPIRAM_OCT"),
                Some(_) => cmd.push_str(" BOARD_VARIANT=SPIRAM"),
                None => {}
            }
        }
    }
    let _ = write!(cmd, " --flash-size={}", hw.memory.flash_mb);
    if uses_chip_usb(hw, mcu) {
        // the USB port is the chip's own (USB Serial/JTAG): the REPL has to be there, UART0's pins go nowhere
        cmd.push_str(" --enable-jtag-repl=y --enable-uart-repl=n --enable-cdc-repl=n");
    } else {
        cmd.push_str(" --enable-uart-repl=y --enable-cdc-repl=n --enable-jtag-repl=n");
    }
    let (dmod, _) = mp_module(&hw.display.driver);
    let _ = write!(cmd, " DISPLAY={dmod}");
    if let Some(tc) = &hw.touch {
        let (tmod, _) = mp_touch_module(&tc.driver);
        let _ = write!(cmd, " INDEV={tmod}");
    }
    Ok(format!(
        "#!/bin/sh\n# Builds MicroPython with LVGL and the display / touch drivers of this board (lvgl_micropython).\n# The first build downloads MicroPython, ESP-IDF and LVGL (several GB) and takes a while.\n# Add `deploy PORT=<your port>` to flash the board when it is done, e.g. sh build-firmware.sh deploy PORT=/dev/ttyACM0\n# (/dev/ttyUSB0 or /dev/ttyACM0 on Linux, COM3 on Windows, /dev/cu.usbmodem... on macOS; `ls /dev/tty*` before and after plugging the board in).\nset -e\nif [ ! -d lvgl_micropython ]; then\n    git clone https://github.com/lvgl-micropython/lvgl_micropython\nfi\ncd lvgl_micropython\n{cmd} \"$@\"\n"
    ))
}

/// The README section about the usual trouble with a board that is connected over USB.
fn trouble_connecting(port_hint: &str) -> String {
    format!(
        "## Trouble connecting\n\n\
* **`could not enter raw repl`, or the port exists but stays silent, on Linux.** ModemManager probes every new serial port and gets in the way. Stop it while you work: `sudo systemctl stop ModemManager` (it comes back after a reboot; `sudo systemctl disable --now ModemManager` keeps it off). Then unplug and replug the board, wait a few seconds and try again.\n\
* **The port.** {port_hint} `mpremote connect list` shows the ports it can see. When the chip resets, a port that is the chip's own USB disappears and comes back: a terminal program closing at that moment is normal, wait for `ls /dev/tty*` to show it again.\n\
* **Permission denied** on Linux: add yourself to the serial group (`sudo usermod -aG dialout $USER` on Fedora and Debian, `uucp` on Arch) and log in again.\n\
* **Nothing prints, and the port keeps disappearing and coming back** (`sudo dmesg -w`): the board restarts over and over. Flash again with the right flash size and PSRAM (see the build script).\n\
* On Windows the board is `COM<n>` (Device Manager); under WSL a USB device first has to be attached with `usbipd`.\n"
    )
}

fn mp_readme(ctx: &Ctx, t: &Target, slug: &str) -> Result<String, String> {
    let hw = ctx.hw;
    let (dmod, _) = mp_module(&hw.display.driver);
    let touch = hw.touch.as_ref().map(|tc| mp_touch_module(&tc.driver).0);
    let mut r = String::new();
    let _ = writeln!(r, "# {} — MicroPython starter project for {}\n", ctx.project.name, t.name);
    let _ = writeln!(r, "{}", super::summary(t, ctx.mcu));
    let _ = writeln!(
        r,
        "A MicroPython program that shows the UI designed in LV Studio on this board, using [lvgl_micropython](https://github.com/lvgl-micropython/lvgl_micropython) (MicroPython with LVGL {LVGL_MICROPYTHON} and display / touch drivers). The UI is in `src/` (`ui.py` and friends, exported by LV Studio, which writes them there every time you export). `src/board_setup.py` creates the display and the touch driver from the board's description, `src/main.py` starts everything.\n"
    );
    if !t.notes.is_empty() {
        let _ = writeln!(r, "{}\n", t.notes);
    }
    let _ = writeln!(
        r,
        "## 1. Build and flash the firmware\n\nlvgl_micropython compiles the drivers into the firmware: this one needs the display driver `{dmod}`{}. `build-firmware.sh` clones it and runs the right command:\n\n```bash\nsh build-firmware.sh deploy PORT=/dev/ttyACM0\n```\n\n(Use your board's port: `/dev/ttyUSB0` when the board has a USB-to-serial chip, `/dev/ttyACM0` when the USB port is the chip's own, `COM3` on Windows. `ls /dev/tty*` before and after plugging it in shows which.) The first build downloads MicroPython, ESP-IDF and LVGL and needs Python 3.10+, `cmake`, `ninja` and a C compiler (see lvgl_micropython's README). Without `deploy` it only builds; flash the result with `esptool` as usual. The flags (flash size{}, REPL on {}) come from the board's description: if your board differs, change them in the script. The REPL has to be where your USB cable goes: if `mpremote` says `could not enter raw repl` with nothing else, it is on the wrong one (see *Trouble connecting* below).\n",
        touch.map(|m| format!(" and the touch driver `{m}`")).unwrap_or_default(),
        if hw.memory.psram.is_some() { ", PSRAM" } else { "" },
        if uses_chip_usb(hw, ctx.mcu) { "the USB port of the chip (USB Serial/JTAG)" } else { "the UART, through the board's USB-to-serial chip" }
    );
    let _ = writeln!(
        r,
        "## 2. Copy the program\n\n```bash\nmpremote connect /dev/ttyACM0 fs cp -r src/. :\nmpremote connect /dev/ttyACM0 reset\n```\n\n(`pip install mpremote`; use your board's port, see *Trouble connecting* below; any tool that copies files to the board works.) `main.py` runs at start-up.\n"
    );
    let _ = writeln!(r, "## 3. Change the UI\n\nEdit the project in LV Studio (`{slug}.lvstudio`) and export: the files go to `src/` again. Copy `src/` to the board again. Put your own code in `src/ui_events.py` (never overwritten): the `Call function` actions call the functions of that name in it.\n");
    let _ = writeln!(r, "{}", trouble_connecting(if uses_chip_usb(hw, ctx.mcu) { "This board's USB port is the chip's own: it shows up as `/dev/ttyACM0` (Linux), `COM<n>` (Windows) or `/dev/cu.usbmodem...` (macOS)." } else { "This board has a USB-to-serial chip: it shows up as `/dev/ttyUSB0` (Linux), `COM<n>` (Windows) or `/dev/cu.usbserial...` (macOS); some chips show up as `/dev/ttyACM0`." }));
    let _ = writeln!(r, "## Things to know\n");
    let _ = writeln!(r, "* The pins, timings and flags are the numbers at the top of `src/board_setup.py`. They come from the vendor's documentation and example code; **this project has not been run on the real board**. If the picture is shifted, tears, has the wrong colours or is upside down, the first things to try are `PCLK_HZ` (lower it), `BGR`, `INVERT` and `ROTATION`.");
    if hw.touch.as_ref().map(|t| t.needs_transform() || t.driver == "xpt2046").unwrap_or(false) {
        let _ = writeln!(r, "* The first start asks you to tap a few targets to calibrate the touch panel (its axes are swapped or mirrored on this board); the result is saved on the board. To do it again, call `touch.calibrate()`.");
    }
    if matches!(hw.display.bus, Bus::Rgb16(_)) {
        let _ = writeln!(r, "* The RGB panel is refreshed by the chip continuously from PSRAM; lvgl_micropython draws into small buffers and copies them on the second core.");
    }
    let _ = writeln!(r, "* The UI is exported for LVGL {LVGL_MICROPYTHON}, the release lvgl_micropython bundles. Fonts: the exporter names `lv.font_montserrat_N` sizes through `ui_helpers.font()`; the build only has the sizes enabled in its `lv_conf.h` (the README next to the UI lists them), the nearest one is used for the rest.");
    let _ = writeln!(r, "* lvgl_micropython is a young, fast-moving project: if a driver's name or arguments changed, the error says which line of `board_setup.py` to adjust.");
    Ok(r)
}

// =============================================================================================
// CircuitPython (omnipython-lvgl + OmniPython)
// =============================================================================================

fn circuitpython(ctx: &Ctx, t: &Target, slug: &str) -> Result<Vec<GeneratedFile>, String> {
    let hw = ctx.hw;
    Ok(vec![
        file("CIRCUITPY/board_config.py", cp_board_config(hw, t, &t.board_id)?),
        file("CIRCUITPY/code.py", CP_CODE.to_string()),
        file("build-firmware.sh", cp_build_script(&t.board_id)),
        file("README.md", cp_readme(ctx, t, slug)?),
    ])
}

const CP_CODE: &str = r#"# code.py: CircuitPython runs it at start-up.
import appdev.lvgl

# wires LVGL to the display and the touch screen of board_config.py
app = appdev.lvgl.start()

import ui

ui.init()

# keeps LVGL (timers, animations, touch) running
app.run()
"#;

fn cp_pin(n: i32) -> String {
    format!("pin.GPIO{n}")
}

fn cp_board_config(hw: &Hw, t: &Target, board_id: &str) -> Result<String, String> {
    let Bus::Rgb16(b) = &hw.display.bus else { return Err("RGB".into()) };
    let firmware_display = CP_BOARDS.iter().any(|(id, _)| *id == board_id);
    let mut s = String::new();
    let _ = writeln!(s, "# board_config.py\n# {} ({} x {}), CircuitPython with LVGL. Generated by {GENERATOR} {} from the board's hardware description.\n# OmniPython's appdev.lvgl reads `display_drv`, `touch_read` and friends from this module.\n#\n# The pins and timings are numbers in this file: change one if your board is wired differently.\n", t.name, hw.display.width, hw.display.height, env!("CARGO_PKG_VERSION"));
    s.push_str("import time\n\nimport busio\nimport digitalio\nimport displayio\n");
    if matches!(hw.backlight, Backlight::Pwm { .. }) {
        s.push_str("import pwmio\n");
    }
    if firmware_display {
        s.push_str("import board\n");
    } else {
        s.push_str("import dotclockframebuffer\nimport framebufferio\n");
    }
    s.push_str("from microcontroller import pin\n\nfrom displaydev.fbdisplay import FBDisplay\n");
    if hw.touch.is_some() {
        s.push_str("from gt911 import GT911\n");
    }
    s.push_str("\n");
    let tc = hw.touch.as_ref();
    // ---- I2C ----
    if let Some(TouchHw { bus: TouchBus::I2c { sda, scl, freq_hz, .. }, .. }) = tc {
        let _ = writeln!(s, "# ---- I2C: the touch controller{} ----", if hw.helper_chips().is_empty() { "" } else { " and the helper chip" });
        let _ = writeln!(s, "i2c = busio.I2C({}, {}, frequency={freq_hz})  # scl, sda\n", cp_pin(*scl), cp_pin(*sda));
    }
    // ---- helper chip ----
    let helper_addr = hw.helper_chips().first().copied();
    if let Some(addr) = helper_addr {
        let _ = writeln!(s, "HELPER_ADDR = 0x{addr:02X}  # helper chip: backlight and touch reset");
        s.push_str("\n\ndef _helper_send(value):\n    while not i2c.try_lock():\n        pass\n    try:\n        i2c.writeto(HELPER_ADDR, bytes([value]))\n    finally:\n        i2c.unlock()\n\n\ndef _present(address):\n    while not i2c.try_lock():\n        pass\n    try:\n        return address in i2c.scan()\n    finally:\n        i2c.unlock()\n\n\n");
    }
    // ---- touch reset through the helper chip ----
    let mut touch_rst_pin = None;
    if let Some(TouchHw { reset, bus, .. }) = tc {
        match reset {
            TouchReset::I2cByte { value, int_pin, .. } => {
                let TouchBus::I2c { addr, .. } = bus else { return Err("touch bus".into()) };
                let _ = writeln!(s, "# Wake the touch controller through the helper chip; the interrupt pin low while it starts selects its I2C address.\nfor _ in range(20):\n    if _present(HELPER_ADDR) and _present(0x{addr:02X}):\n        break\n    _helper_send({value})");
                if *int_pin >= 0 {
                    let _ = writeln!(s, "    intr = digitalio.DigitalInOut({})\n    intr.switch_to_output(value=False)\n    time.sleep(0.12)\n    intr.deinit()", cp_pin(*int_pin));
                }
                s.push_str("    time.sleep(0.1)\n\n");
            }
            TouchReset::Pin { pin } => touch_rst_pin = Some(*pin),
            _ => {}
        }
    }
    // ---- backlight ----
    match &hw.backlight {
        Backlight::I2cByte { full, .. } => {
            let _ = writeln!(s, "_helper_send({full})  # backlight on (brightest)\n");
        }
        Backlight::Gpio { pin, active_high } => {
            let _ = writeln!(s, "backlight = digitalio.DigitalInOut({})  # kept as a module name so the pin stays driven\nbacklight.switch_to_output(value={})\n", cp_pin(*pin), bool_py(*active_high));
        }
        Backlight::Pwm { pin, active_high } => {
            let _ = writeln!(
                s,
                "backlight = pwmio.PWMOut({}, frequency=20000, duty_cycle={})  # full brightness\n",
                cp_pin(*pin),
                if *active_high { 65535 } else { 0 }
            );
        }
        _ => {}
    }
    // ---- display ----
    if firmware_display {
        s.push_str("# This firmware's board definition starts the panel (with timings that were tested); LVGL draws into it.\ndisplay = board.DISPLAY\nfb = display.framebuffer\n");
    } else {
        s.push_str("displayio.release_displays()\n\n");
        let blue: Vec<String> = (0..5).rev().map(|i| cp_pin(b.data[i])).collect();
        let green: Vec<String> = (5..11).rev().map(|i| cp_pin(b.data[i])).collect();
        let red: Vec<String> = (11..16).rev().map(|i| cp_pin(b.data[i])).collect();
        let _ = writeln!(s, "# The RGB panel (the data pins are listed most significant bit first)");
        let _ = writeln!(
            s,
            "fb = dotclockframebuffer.DotClockFramebuffer(\n    de={},\n    vsync={},\n    hsync={},\n    dclk={},\n    red=({}),\n    green=({}),\n    blue=({}),\n    frequency={},  # lower it (12 / 10 MHz) if the picture tears\n    width={},\n    height={},\n    hsync_pulse_width={},\n    hsync_back_porch={},\n    hsync_front_porch={},\n    hsync_idle_low={},\n    vsync_back_porch={},\n    vsync_front_porch={},\n    vsync_idle_low={},\n    de_idle_high={},\n    pclk_active_high={},\n    pclk_idle_high={},\n)\ndisplay = framebufferio.FramebufferDisplay(fb, auto_refresh=True)",
            cp_pin(b.de),
            cp_pin(b.vsync),
            cp_pin(b.hsync),
            cp_pin(b.pclk),
            red.join(", ") + ",",
            green.join(", ") + ",",
            blue.join(", ") + ",",
            b.pclk_hz,
            hw.display.width,
            hw.display.height,
            b.hsync_pulse,
            b.hsync_back,
            b.hsync_front,
            bool_py(b.hsync_idle_low),
            b.vsync_back,
            b.vsync_front,
            bool_py(b.vsync_idle_low),
            bool_py(b.de_idle_high),
            bool_py(!b.pclk_active_neg),
            bool_py(b.pclk_idle_high),
        );
    }
    s.push_str(
        "width, height = display.width, display.height\n\n# LVGL draws into a bitmap shown by the framebuffer display (the Adafruit Qualia way)\n_bitmap = displayio.Bitmap(width, height, 65535)\n_tile = displayio.TileGrid(\n    _bitmap,\n    pixel_shader=displayio.ColorConverter(input_colorspace=displayio.Colorspace.RGB565),\n)\n_group = displayio.Group()\n_group.append(_tile)\ndisplay.root_group = _group\n\ndisplay_drv = FBDisplay(fb, bitmap=_bitmap, display=display)\n",
    );
    // ---- touch ----
    if let Some(tc) = tc {
        let TouchBus::I2c { addr, .. } = &tc.bus else { return Err("touch bus".into()) };
        let rst = touch_rst_pin.map(|p| format!(", rst_pin={}", cp_pin(p))).unwrap_or_default();
        let _ = writeln!(s, "\n# ---- touch ----\ntouch = GT911(i2c, i2c_address=0x{addr:02X}{rst})\n\ntouch_rotation_table = (0, 0, 0, 0)\ntouch_read = touch.read_points\ntouch_fingers = 5  # fingers the panel reports at once");
    }
    Ok(s)
}

fn cp_build_script(board_id: &str) -> String {
    let cp_board = CP_BOARDS.iter().find(|(id, _)| *id == board_id).map(|(_, b)| *b).unwrap_or(CP_GENERIC_S3);
    format!(
        "#!/bin/sh\n# Builds CircuitPython with LVGL (the lvgl module of omnipython-lvgl) for this board. Stock CircuitPython has no LVGL.\n# Follows omnipython-lvgl's guide \"Flash LVGL CircuitPython on a Qualia\": the LVGL firmware is about 3 MB, so a 16 MB board\n# needs a partition table with a 4 MB app slot. The first build downloads CircuitPython and ESP-IDF and takes a while.\nset -e\nif [ ! -d omnipython-builds ]; then\n    git clone https://github.com/PyDevices/omnipython-builds\nfi\nif [ ! -d omnipython-lvgl ]; then\n    git clone --recurse-submodules --shallow-submodules https://github.com/PyDevices/omnipython-lvgl\nfi\ncd omnipython-builds\nLVCP=\"$(realpath ../omnipython-lvgl/ports/circuitpython)\"\nPARTS=\"$(pwd)/lvgl-partitions.defaults\"\nprintf 'CONFIG_PARTITION_TABLE_CUSTOM_FILENAME=\"%s\"\\nCONFIG_PARTITION_TABLE_FILENAME=\"%s\"\\n' \\\n    \"$LVCP/scripts/partitions-16MB-lvgl.csv\" \"$LVCP/scripts/partitions-16MB-lvgl.csv\" > \"$PARTS\"\n./build.py --interpreter circuitpython --port espressif --board {cp_board} --modules \"$LVCP\" CIRCUITPY_GIFIO=0 \\\n    \"FLASH_SIZE_SDKCONFIG=esp-idf-config/sdkconfig-flash-16MB.defaults;$PARTS\" \"$@\"\n"
    )
}

fn cp_readme(ctx: &Ctx, t: &Target, slug: &str) -> Result<String, String> {
    let hw = ctx.hw;
    let cp_board = CP_BOARDS.iter().find(|(id, _)| *id == t.board_id).map(|(_, b)| *b);
    let mut r = String::new();
    let _ = writeln!(r, "# {} — CircuitPython starter project for {}\n", ctx.project.name, t.name);
    let _ = writeln!(r, "{}", super::summary(t, ctx.mcu));
    let _ = writeln!(
        r,
        "A CircuitPython program that shows the UI designed in LV Studio on this board. **Stock CircuitPython has no LVGL**: this project uses the `lvgl` module of [omnipython-lvgl](https://github.com/PyDevices/omnipython-lvgl) (LVGL {LVGL_CIRCUITPYTHON}), which has to be built into the firmware, and [OmniPython](https://github.com/PyDevices/omnipython)'s `appdev.lvgl`, which connects LVGL to the display and the touch screen. The UI is in `CIRCUITPY/` (`ui.py` and friends, exported by LV Studio, which writes them there every time you export).\n"
    );
    if !t.notes.is_empty() {
        let _ = writeln!(r, "{}\n", t.notes);
    }
    let _ = writeln!(
        r,
        "## 1. Build and flash the firmware\n\n`build-firmware.sh` follows omnipython-lvgl's guide *Flash LVGL CircuitPython on a Qualia* (build with [omnipython-builds](https://github.com/PyDevices/omnipython-builds), then flash the result; read that guide for flashing with `esptool` and keeping the UF2 bootloader). It builds for the CircuitPython board `{}`{}.\n\n```bash\nsh build-firmware.sh\n```\n",
        cp_board.unwrap_or(CP_GENERIC_S3),
        if cp_board.is_some() {
            ": CircuitPython has a definition for exactly this board, which starts the panel (`board.DISPLAY`) with timings that were tested".to_string()
        } else {
            format!(": a generic ESP32-S3 board with 8 MB PSRAM, switched to {} MB of flash (there is no CircuitPython definition for this board, so `board_config.py` creates the display itself)", hw.memory.flash_mb)
        }
    );
    let _ = writeln!(
        r,
        "## 2. Install OmniPython's libraries\n\nOn the board, `appdev` / `displaydev` (the package `omnipython`) and the touch driver `gt911` are needed in `CIRCUITPY/lib`. OmniPython's `omip` installs them (see its [install guide](https://github.com/PyDevices/omnipython/blob/main/docs/get-started/install.md)):\n\n```python\nimport omip\nomip.install(\"omnipython\")\nomip.install(\"gt911\")\n```\n"
    );
    let _ = writeln!(r, "## 3. Copy the program\n\nCopy everything in `CIRCUITPY/` to the `CIRCUITPY` drive (`code.py`, `board_config.py`, `ui.py`, `ui_helpers.py`, `ui_events.py`{}). `code.py` runs at start-up.\n", if ctx.project.assets.is_empty() { "" } else { " and the `assets` folder" });
    let _ = writeln!(r, "## 4. Change the UI\n\nEdit the project in LV Studio (`{slug}.lvstudio`) and export: the files go to `CIRCUITPY/` again. Put your own code in `ui_events.py` (never overwritten).\n");
    let _ = writeln!(r, "{}", trouble_connecting("CircuitPython shows up as a `CIRCUITPY` drive and a serial port (`/dev/ttyACM0` on Linux, `COM<n>` on Windows, `/dev/cu.usbmodem...` on macOS) for the REPL."));
    let _ = writeln!(r, "## Things to know\n");
    let _ = writeln!(r, "* **This project has not been run on the real board.** The wiring comes from the vendor's documentation and example code. If the picture is shifted, tears or has the wrong colours, change the numbers at the top of `board_config.py` (the pixel clock first).");
    let _ = writeln!(r, "* omnipython-lvgl's default build has the Montserrat fonts 14, 16, 24, 32 and 40; the README next to the UI says which others your UI uses and how to load them from `.bin` files.");
    let _ = writeln!(r, "* OmniPython and omnipython-lvgl are young projects: if a name changed, the error says which line to adjust.");
    Ok(r)
}

// =============================================================================================
// MicroPython on the Raspberry Pi Pico (official lv_micropython and its generic drivers)
// =============================================================================================

const RP2_MAIN: &str = r#"# main.py: runs after boot.
import board_setup

# the display driver also starts LVGL's event loop (timers, animations, touch)
display, touch = board_setup.init()

import ui

ui.init()
"#;

const RP2_BUILD: &str = r#"#!/bin/sh
# Builds MicroPython with LVGL for the Raspberry Pi Pico (the official lv_micropython).
# The result is ports/rp2/build-PICO/firmware.uf2: hold BOOTSEL while plugging the Pico in, then copy it to the RPI-RP2 drive.
set -e
if [ ! -d lv_micropython ]; then
    git clone https://github.com/lvgl/lv_micropython.git
fi
cd lv_micropython
git submodule update --init --recursive user_modules/lv_binding_micropython
make -C ports/rp2 BOARD=PICO submodules
make -j -C mpy-cross
make -j -C ports/rp2 BOARD=PICO USER_C_MODULES=../../user_modules/lv_binding_micropython/bindings.cmake "$@"
"#;

fn rp2_board(hw: &Hw, t: &Target) -> Result<String, String> {
    let Bus::Spi(b) = &hw.display.bus else { return Err("SPI".into()) };
    let (class, module) = match hw.display.driver.as_str() {
        "st7789" => ("St7789", "st77xx"),
        _ => ("Ili9341", "ili9xxx"),
    };
    let (pw, ph) = physical_size(hw);
    let mut s = banner("board_setup.py", &format!("Display and touch set-up for {} with lv_micropython's generic drivers.", t.name));
    s.push_str("import machine
import lvgl as lv
");
    let _ = writeln!(s, "import {module}");
    if hw.touch.is_some() {
        s.push_str("import xpt2046
");
    }
    s.push('\n');
    let _ = writeln!(s, "# ---- display ({}) ----", display_driver(&hw.display.driver).map(|d| d.name).unwrap_or(""));
    let _ = writeln!(s, "RESOLUTION = ({pw}, {ph})  # the controller's own orientation
SPI_ID = {}
PIN_SCLK = {}
PIN_MOSI = {}
PIN_MISO = {}
PIN_CS = {}
PIN_DC = {}
PIN_RST = {}
SPI_HZ = {}", b.host, b.sclk, b.mosi, b.miso, b.cs, b.dc, b.rst, b.freq_hz);
    let pin_bl = match &hw.backlight {
        Backlight::Gpio { pin, .. } | Backlight::Pwm { pin, .. } => *pin,
        _ => -1,
    };
    let _ = writeln!(s, "PIN_BACKLIGHT = {pin_bl}  # driven with PWM (brightness 0..100); -1: none");
    if module == "st77xx" {
        let _ = writeln!(s, "BGR = {}  # red and blue swapped", bool_py(hw.display.bgr));
    }
    if hw.display.invert {
        s.push_str("INVERT = True  # the panel needs inverted colours\n");
    }
    let landscape = hw.display.width > hw.display.height;
    let rot = match (landscape, hw.display.flip) {
        (true, false) => "LANDSCAPE",
        (true, true) => "INV_LANDSCAPE",
        (false, false) => "PORTRAIT",
        (false, true) => "INV_PORTRAIT",
    };
    let _ = writeln!(s, "ROTATION = {module}.{}_{rot}  # INV_ turns the picture upside down
DMA_FACTOR = 8  # the display buffer is 1/8 of the screen", if module == "ili9xxx" { "ILI9XXX" } else { "ST77XX" });
    if let Some(tc) = &hw.touch {
        let TouchBus::Spi { cs, .. } = &tc.bus else { return Err("touch bus".into()) };
        let _ = writeln!(s, "\n# ---- touch (XPT2046, on the display's SPI bus) ----\nPIN_TOUCH_CS = {cs}");
        let (r, reading) = match &tc.calibration {
            Some(c) => (format!("(({}, {}), ({}, {}))", c[0], c[1], c[2], c[3]), "from the vendor's calibration"),
            None => ("((100, 1900), (200, 1950))".to_string(), "the driver's defaults"),
        };
        let _ = writeln!(s, "# raw readings at the edges of the panel ({reading}); touches in the wrong place? Change TOUCH_ROTATION (0..3) first
TOUCH_RANGES = {r}
TOUCH_ROTATION = {}", if hw.display.flip { 3 } else { 1 });
    }
    let _ = writeln!(s, "\n\ndef init():\n    \"\"\"Create the display and the touch driver. Returns (display, touch); touch is None when the board has none.\"\"\"");
    s.push_str("    spi = machine.SPI(
        SPI_ID,
        baudrate=SPI_HZ,
        polarity=0,
        phase=0,
        sck=machine.Pin(PIN_SCLK, machine.Pin.OUT),
        mosi=machine.Pin(PIN_MOSI, machine.Pin.OUT),
        miso=machine.Pin(PIN_MISO, machine.Pin.IN),
    )
    lv.init()
");
    let _ = writeln!(
        s,
        "    display = {module}.{class}(
        rot=ROTATION,
        res=RESOLUTION,
        spi=spi,
        cs=PIN_CS,
        dc=PIN_DC,
        bl=PIN_BACKLIGHT if PIN_BACKLIGHT >= 0 else None,
        rst=PIN_RST if PIN_RST >= 0 else None,
        factor=DMA_FACTOR,{}
    )
    display.set_backlight(100)",
        if module == "st77xx" { "\n        bgr=BGR," } else { "" }
    );
    if hw.display.invert {
        s.push_str("    if INVERT:\n        display.write_register(0x21)  # INVON\n");
    }
    if hw.touch.is_some() {
        let _ = writeln!(
            s,
            "    touch = xpt2046.Xpt2046(
        spi=spi,
        cs=PIN_TOUCH_CS,
        spiRate=SPI_HZ,  # the driver slows the bus down to read the touch controller, then switches back
        spiPrereadCb=display.rp2_wait_dma,
        rot=TOUCH_ROTATION,
        ranges=TOUCH_RANGES,
        width=RESOLUTION[0],
        height=RESOLUTION[1],
    )"
        );
    } else {
        s.push_str("    touch = None
");
    }
    s.push_str("    return display, touch
");
    Ok(s)
}

fn rp2_readme(ctx: &Ctx, t: &Target, slug: &str) -> Result<String, String> {
    let hw = ctx.hw;
    let module = if hw.display.driver == "st7789" { "st77xx" } else { "ili9xxx" };
    let mut r = String::new();
    let _ = writeln!(r, "# {} — MicroPython starter project for {}\n", ctx.project.name, t.name);
    let _ = writeln!(r, "{}", super::summary(t, ctx.mcu));
    let _ = writeln!(
        r,
        "A MicroPython program that shows the UI designed in LV Studio on this board, using the official [lv_micropython](https://github.com/lvgl/lv_micropython) (MicroPython with LVGL {LVGL_LV_MICROPYTHON}) and its generic display and touch drivers. The UI is in `src/` (`ui.py` and friends, exported by LV Studio, which writes them there every time you export). `src/board_setup.py` creates the display and the touch driver, `src/main.py` starts everything.\n"
    );
    if !t.notes.is_empty() {
        let _ = writeln!(r, "{}\n", t.notes);
    }
    let _ = writeln!(r, "## 1. Build and flash the firmware\n\n`build-firmware.sh` clones lv_micropython and builds the Pico firmware (needs `git`, `cmake`, `gcc-arm-none-eabi` and Python):\n\n```bash\nsh build-firmware.sh\n```\n\nHold BOOTSEL while plugging the Pico in, and copy `lv_micropython/ports/rp2/build-PICO/firmware.uf2` to the `RPI-RP2` drive.\n");
    let _ = writeln!(
        r,
        "## 2. Copy the program and the drivers\n\nThe display and touch drivers are plain Python files of lv_micropython's binding. Copy them with the program:\n\n```bash\nD=lv_micropython/user_modules/lv_binding_micropython/driver/generic\nmpremote cp $D/st77xx.py $D/{module}.py{} :\nmpremote cp -r src/. :\nmpremote reset\n```\n\n(`pip install mpremote`.) `main.py` runs at start-up.\n",
        if hw.touch.is_some() { format!(" $D/xpt2046.py") } else { String::new() }
    );
    let _ = writeln!(r, "## 3. Change the UI\n\nEdit the project in LV Studio (`{slug}.lvstudio`) and export: the files go to `src/` again. Copy `src/` to the board again. Put your own code in `src/ui_events.py` (never overwritten).\n");
    let _ = writeln!(r, "{}", trouble_connecting("A Pico running MicroPython shows up as `/dev/ttyACM0` (Linux), `COM<n>` (Windows) or `/dev/cu.usbmodem...` (macOS)."));
    let _ = writeln!(r, "## Things to know\n");
    let _ = writeln!(r, "* The wiring comes from the vendor's example code; **this project has not been run on the real board**. If the colours are wrong or the picture is upside down, change `ROTATION` (INV_...) in `src/board_setup.py`; if touches land in the wrong place, `TOUCH_ROTATION` (0..3) and `TOUCH_RANGES`.");
    let _ = writeln!(r, "* The Pico has 264 KB of RAM: a big UI may run out of memory. `DMA_FACTOR` sets how much of the screen the draw buffer covers (a bigger number is smaller and slower).");
    let _ = writeln!(r, "* The UI is exported for LVGL {LVGL_LV_MICROPYTHON}, the release lv_micropython bundles. The lv_micropython build only binds some widgets: the export warns about the others.");
    Ok(r)
}
