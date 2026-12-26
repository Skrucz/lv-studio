//! Hardware description of a display board, used to generate starter projects (`board_project.rs`).
//!
//! A [`Hw`] says *what the board is made of*: the microcontroller, the display (driver chip + bus + pins), the touch
//! controller (driver chip + bus + pins), how the backlight is switched and how the touch controller is reset. It is
//! plain serialisable data, so catalog boards (`boards.rs`) and custom projects (`display.hw` in the project file,
//! `lv-studio starter --hw FILE.json`) use the same description.
//!
//! The driver tables below ([`MCUS`], [`DISPLAY_DRIVERS`], [`TOUCH_DRIVERS`]) say how each part is handled by each
//! library the generator can target. Adding support is a data change plus, for a new *kind* of bus or library, a
//! generator arm: see "Hardware descriptions" in `AGENTS.md`.

use serde::{Deserialize, Serialize};

/// Which software stack a starter project uses.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Framework {
    EspIdf,
    Arduino,
    /// MicroPython with LVGL (lvgl_micropython).
    MicroPython,
    /// CircuitPython with LVGL (omnipython-lvgl).
    CircuitPython,
}

impl Framework {
    pub const ALL: [Framework; 4] = [Framework::EspIdf, Framework::Arduino, Framework::MicroPython, Framework::CircuitPython];

    pub fn label(self) -> &'static str {
        match self {
            Framework::EspIdf => "ESP-IDF",
            Framework::Arduino => "Arduino",
            Framework::MicroPython => "MicroPython",
            Framework::CircuitPython => "CircuitPython",
        }
    }

    /// The export language the UI of a project made with this framework is written in (`export.language`).
    pub fn language(self) -> &'static str {
        match self {
            Framework::EspIdf | Framework::Arduino => "c",
            Framework::MicroPython => "micropython",
            Framework::CircuitPython => "circuitpython",
        }
    }

    /// The id used on the command line (`lv-studio starter --framework ...`).
    pub fn id(self) -> &'static str {
        match self {
            Framework::EspIdf => "espidf",
            Framework::Arduino => "arduino",
            Framework::MicroPython => "micropython",
            Framework::CircuitPython => "circuitpython",
        }
    }

    pub fn from_id(id: &str) -> Option<Framework> {
        Framework::ALL.into_iter().find(|f| f.id() == id || (*f == Framework::EspIdf && id == "esp-idf"))
    }

    /// A Python project: no build step for the program, the interpreter runs the files.
    pub fn is_python(self) -> bool {
        matches!(self, Framework::MicroPython | Framework::CircuitPython)
    }
}

/// The library that talks to the display and touch controller in a generated project.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Library {
    /// ESP-IDF's own `esp_lcd` (+ `esp_lcd_touch_*` components).
    EspLcd,
    /// LovyanGFX (Arduino).
    LovyanGfx,
    /// TFT_eSPI (Arduino).
    TftEspi,
    /// "GFX Library for Arduino" by Moon On Our Nation (Arduino): the controllers the other libraries lack (ST7701 over
    /// an RGB panel, SH8601 AMOLED over QSPI).
    ArduinoGfx,
}

impl Library {
    pub fn label(self) -> &'static str {
        match self {
            Library::EspLcd => "esp_lcd",
            Library::LovyanGfx => "LovyanGFX",
            Library::TftEspi => "TFT_eSPI",
            Library::ArduinoGfx => "Arduino_GFX",
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The board
// ---------------------------------------------------------------------------------------------

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Hw {
    /// Id of an entry in [`MCUS`].
    pub mcu: String,
    pub display: DisplayHw,
    #[serde(default)]
    pub touch: Option<TouchHw>,
    #[serde(default)]
    pub backlight: Backlight,
    #[serde(default)]
    pub memory: Memory,
    /// The board's only USB port is the chip's own (no USB-to-serial chip): the Arduino *Tools > USB CDC On Boot*
    /// setting must be enabled for `Serial` to reach the computer.
    #[serde(default)]
    pub native_usb: bool,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct DisplayHw {
    /// Id of an entry in [`DISPLAY_DRIVERS`].
    pub driver: String,
    pub width: u32,
    pub height: u32,
    pub bus: Bus,
    /// The panel needs its colours inverted (many IPS panels on ST7789 / ILI9341 controllers do).
    #[serde(default)]
    pub invert: bool,
    /// The panel's red and blue are swapped (BGR order).
    #[serde(default)]
    pub bgr: bool,
    /// The panel is mounted upside down: turn the picture by 180 degrees.
    #[serde(default)]
    pub flip: bool,
    /// Where the visible area starts inside the controller's memory, in pixels, measured in the controller's own
    /// (portrait) orientation. Small panels on a bigger controller (a 170 × 320 panel on a 240 × 320 ST7789) need it.
    #[serde(default)]
    pub gap_x: u32,
    #[serde(default)]
    pub gap_y: u32,
    /// The controller's start-up sequence, for controllers that come with several (one of the driver's `init_variants`,
    /// empty for the first). Different panels on the same controller need different register settings.
    #[serde(default)]
    pub init: String,
    /// ESPHome's `init_sequence:` for the panel: one command per entry, each byte written as a number. Only panels with
    /// a byte-wise start-up table (ST7701S and friends) need it; the Arduino starters use [`DisplayHw::init`] instead.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub esphome_init_sequence: Vec<Vec<u8>>,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Bus {
    /// 16-bit RGB565 parallel interface with sync signals (ESP32-S3 LCD peripheral).
    Rgb16(RgbBus),
    /// 4-wire SPI with a data/command pin.
    Spi(SpiBus),
    /// Intel 8080 style parallel interface (8 or 16 data lines, a write strobe and a data/command pin).
    I80(I80Bus),
    /// Quad SPI: one clock, four data lines (AMOLED panels).
    Qspi(QspiBus),
}

impl Bus {
    pub fn kind(&self) -> BusKind {
        match self {
            Bus::Rgb16(_) => BusKind::Rgb16,
            Bus::Spi(_) => BusKind::Spi,
            Bus::I80(_) => BusKind::I80,
            Bus::Qspi(_) => BusKind::Qspi,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BusKind {
    Rgb16,
    Spi,
    I80,
    Qspi,
}

impl BusKind {
    pub fn label(self) -> &'static str {
        match self {
            BusKind::Rgb16 => "RGB parallel",
            BusKind::Spi => "SPI",
            BusKind::I80 => "8080 parallel",
            BusKind::Qspi => "QSPI",
        }
    }
}

/// GPIO numbers; `-1` = not connected.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct RgbBus {
    pub de: i32,
    pub vsync: i32,
    pub hsync: i32,
    pub pclk: i32,
    /// B0..B4, G0..G5, R0..R4 (the order `esp_lcd` and LovyanGFX want).
    pub data: [i32; 16],
    pub pclk_hz: u32,
    pub hsync_pulse: u32,
    pub hsync_back: u32,
    pub hsync_front: u32,
    pub vsync_pulse: u32,
    pub vsync_back: u32,
    pub vsync_front: u32,
    /// Data changes on the falling edge of the pixel clock.
    #[serde(default)]
    pub pclk_active_neg: bool,
    /// The pixel clock rests high between pixels / the data-enable line rests high between lines (most panels: no).
    #[serde(default)]
    pub pclk_idle_high: bool,
    #[serde(default)]
    pub de_idle_high: bool,
    /// The sync pulses are active high (the lines rest low). Used by esp_lcd and Arduino_GFX; LovyanGFX does not need it.
    #[serde(default)]
    pub hsync_idle_low: bool,
    #[serde(default)]
    pub vsync_idle_low: bool,
    /// Controllers that are set up over a 3-wire SPI before the RGB data starts (ST7701 ...); `None` for panels that
    /// need no set-up.
    #[serde(default)]
    pub init_spi: Option<ThreeWireSpi>,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct SpiBus {
    pub sclk: i32,
    pub mosi: i32,
    #[serde(default = "minus_one")]
    pub miso: i32,
    pub cs: i32,
    pub dc: i32,
    #[serde(default = "minus_one")]
    pub rst: i32,
    pub freq_hz: u32,
    /// SPI controller number (0, 1 ...), meaning depends on the chip.
    #[serde(default)]
    pub host: u8,
}

/// Quad SPI bus of an AMOLED controller.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct QspiBus {
    pub cs: i32,
    pub sclk: i32,
    /// D0..D3 (also called SDIO0..SDIO3).
    pub data: [i32; 4],
    #[serde(default = "minus_one")]
    pub rst: i32,
    pub freq_hz: u32,
}

/// The 3-wire SPI some RGB panels are configured over (chip select, clock, data in one direction).
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct ThreeWireSpi {
    pub cs: i32,
    pub sclk: i32,
    pub mosi: i32,
}

/// An 8080 parallel bus. `data` has 8 or 16 entries (D0 first).
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct I80Bus {
    pub wr: i32,
    /// Read strobe (`-1` = not wired; most boards never read from the screen).
    #[serde(default = "minus_one")]
    pub rd: i32,
    /// Data / command (also called RS).
    pub dc: i32,
    #[serde(default = "minus_one")]
    pub cs: i32,
    #[serde(default = "minus_one")]
    pub rst: i32,
    pub data: Vec<i32>,
    pub freq_hz: u32,
}

fn minus_one() -> i32 {
    -1
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct TouchHw {
    /// Id of an entry in [`TOUCH_DRIVERS`].
    pub driver: String,
    pub bus: TouchBus,
    /// Interrupt pin (`-1` = not wired or not used).
    #[serde(default = "minus_one")]
    pub int_pin: i32,
    #[serde(default)]
    pub reset: TouchReset,
    /// The controller's X and Y axes are the other way round compared with the screen (applied first).
    #[serde(default)]
    pub swap_xy: bool,
    /// Mirror the (swapped) X or Y axis.
    #[serde(default)]
    pub mirror_x: bool,
    #[serde(default)]
    pub mirror_y: bool,
    /// The range of the controller's raw X and Y values, when it is not the size of the screen (0 = the screen's size).
    /// Measured before `swap_xy`.
    #[serde(default)]
    pub raw_x_max: u32,
    #[serde(default)]
    pub raw_y_max: u32,
    /// Calibration of a resistive panel (TFT_eSPI's `setTouch` numbers: x min, x max, y min, y max, flags).
    /// Differs from unit to unit: run TFT_eSPI's `Touch_calibrate` example and put your own numbers here.
    #[serde(default)]
    pub calibration: Option<[u16; 5]>,
}

impl DisplayHw {
    /// A display with the usual colours and orientation: not inverted, RGB order, not flipped, no gap.
    pub fn new(driver: &str, width: u32, height: u32, bus: Bus) -> DisplayHw {
        DisplayHw {
            driver: driver.to_string(),
            width,
            height,
            bus,
            invert: false,
            bgr: false,
            flip: false,
            gap_x: 0,
            gap_y: 0,
            init: String::new(),
            esphome_init_sequence: Vec::new(),
        }
    }
}

/// Read an ESPHome `init_sequence:` table from the hardware editor: one command per line, bytes separated by spaces or
/// tabs, each byte decimal (`1`) or hex (`0xFF`). Blank lines are ignored. The error names the first bad line.
pub fn parse_esphome_init_sequence(text: &str) -> Result<Vec<Vec<u8>>, String> {
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let mut cmd = Vec::new();
        for tok in line.split_whitespace() {
            let byte = if let Some(hex) = tok.strip_prefix("0x").or_else(|| tok.strip_prefix("0X")) {
                u8::from_str_radix(hex, 16).map_err(|_| format!("line {}: `{tok}` is not a byte in hex", i + 1))?
            } else {
                tok.parse::<u8>().map_err(|_| format!("line {}: `{tok}` is not a byte in decimal or hex", i + 1))?
            };
            cmd.push(byte);
        }
        out.push(cmd);
    }
    Ok(out)
}

/// The numbers of the start-up tables built into ESPHome's `st7701s` driver.
const ESPHOME_INIT_TABLES: &[u8] = &[1];

/// The built-in table an `init_sequence:` entry stands for: only the first entry, and only a lone table number. Anywhere
/// else a single byte is a command without data.
pub fn builtin_init_table(index: usize, cmd: &[u8]) -> Option<u8> {
    match cmd {
        [n] if index == 0 && ESPHOME_INIT_TABLES.contains(n) => Some(*n),
        _ => None,
    }
}

/// Write an `init_sequence:` table back into the editor, one command per line, bytes in hex (a built-in table number in
/// decimal, as ESPHome's configuration writes it).
pub fn format_esphome_init_sequence(seq: &[Vec<u8>]) -> String {
    seq.iter()
        .enumerate()
        .map(|(i, cmd)| match builtin_init_table(i, cmd) {
            Some(n) => n.to_string(),
            None => cmd.iter().map(|b| format!("0x{b:02X}")).collect::<Vec<_>>().join(" "),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// One frame of the ESPHome init-sequence editor. `draft` is the text shown in the field and `seq` the stored
/// table: while `focused` the draft is kept exactly as typed (including invalid or partial lines), and a valid edit
/// updates `seq` (blank lines are ignored). When the field is not focused, or just lost focus, `draft` is reset to the
/// canonical text of `seq`, so invalid drafts are never stored and never linger. Returns whether `seq` changed.
pub fn esphome_init_editor_frame(draft: &mut String, seq: &mut Vec<Vec<u8>>, focused: bool, edited: bool, lost_focus: bool) -> bool {
    if !focused && !lost_focus {
        *draft = format_esphome_init_sequence(seq);
    }
    let mut changed = false;
    if edited {
        if let Ok(parsed) = parse_esphome_init_sequence(draft) {
            if *seq != parsed {
                *seq = parsed;
                changed = true;
            }
        }
    }
    if !focused || lost_focus {
        *draft = format_esphome_init_sequence(seq);
    }
    changed
}

impl TouchHw {
    /// A controller whose axes need no swapping, mirroring or scaling.
    pub fn new(driver: &str, bus: TouchBus, int_pin: i32, reset: TouchReset) -> TouchHw {
        TouchHw { driver: driver.to_string(), bus, int_pin, reset, swap_xy: false, mirror_x: false, mirror_y: false, raw_x_max: 0, raw_y_max: 0, calibration: None }
    }

    /// The generated code has to convert the controller's coordinates (anything other than "already screen coordinates").
    pub fn needs_transform(&self) -> bool {
        self.swap_xy || self.mirror_x || self.mirror_y || self.raw_x_max != 0 || self.raw_y_max != 0
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TouchBus {
    I2c { port: u8, sda: i32, scl: i32, freq_hz: u32, addr: u8 },
    Spi { cs: i32, freq_hz: u32 },
}

impl TouchBus {
    pub fn kind(&self) -> TouchBusKind {
        match self {
            TouchBus::I2c { .. } => TouchBusKind::I2c,
            TouchBus::Spi { .. } => TouchBusKind::Spi,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TouchBusKind {
    I2c,
    Spi,
}

/// How the touch controller is reset at start-up.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TouchReset {
    /// No reset line (or the library handles it).
    #[default]
    None,
    /// The controller's reset pin is a GPIO of the microcontroller.
    Pin { pin: i32 },
    /// A helper chip on the touch I2C bus resets it when it receives one byte. `int_pin` (if >= 0) is held low during
    /// the reset: that is how some controllers (GT911) pick their I2C address.
    I2cByte { helper_addr: u8, value: u8, int_pin: i32 },
    /// The reset (and interrupt) lines go through a PCA9557 I/O expander on the touch I2C bus: all pins become outputs,
    /// the reset and interrupt pins of the expander are held low for 20 ms, the reset pin is released (100 ms), then the
    /// interrupt pin becomes an input.
    Pca9557 { addr: u8, reset_io: u8, int_io: u8 },
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Backlight {
    /// Always on (or not controlled by the program).
    #[default]
    None,
    /// A GPIO switches it on and off.
    Gpio { pin: i32, active_high: bool },
    /// A GPIO driven with PWM: the brightness can be set from 0 to 100 %.
    Pwm { pin: i32, active_high: bool },
    /// The display controller has its own brightness register (AMOLED panels have no backlight). `enable_pin` is a GPIO
    /// that powers the panel and must be driven high (`-1`: none).
    Controller { enable_pin: i32 },
    /// A helper chip on the I2C bus takes one byte: `full` = brightest ... `dimmest`, `off` = switched off. (`full` may be
    /// larger than `dimmest`: some chips count the other way round.)
    I2cByte { helper_addr: u8, full: u8, dimmest: u8, off: u8 },
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Memory {
    pub flash_mb: u32,
    /// `None`, `"quad"` or `"octal"`.
    #[serde(default)]
    pub psram: Option<String>,
}

impl Default for Memory {
    fn default() -> Self {
        Memory { flash_mb: 4, psram: None }
    }
}

// ---------------------------------------------------------------------------------------------
// Tables: what each part is and how each library handles it
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Family {
    Esp32,
    Rp2040,
}

pub struct McuDef {
    pub id: &'static str,
    pub name: &'static str,
    pub family: Family,
    /// The C frameworks that can build for it (the Python starters are decided in `board_project::python`).
    pub frameworks: &'static [Framework],
    /// ESP-IDF `idf.py set-target` name (empty when ESP-IDF does not apply).
    pub idf_target: &'static str,
    /// The *Tools > Board* entry and the fully qualified board name for arduino-cli.
    pub arduino_board: &'static str,
    pub arduino_fqbn: &'static str,
    /// The Arduino board package to install: its name in the Boards Manager, a version that was checked, and the
    /// "Additional boards manager URL" it needs (none for the ESP32 package, which is in the default list).
    pub arduino_core_name: &'static str,
    pub arduino_core_version: &'static str,
    pub arduino_core_url: Option<&'static str>,
    /// Highest GPIO number (for the pin editor).
    pub max_gpio: i32,
    pub default_flash_mb: u32,
    pub default_psram: Option<&'static str>,
    /// CPU clock the starter projects run at (the *Tools > CPU Frequency* entry, `CONFIG_ESP_DEFAULT_CPU_FREQ_MHZ`).
    pub cpu_mhz: u32,
    /// Chips whose Arduino *Tools* menu has a PSRAM entry (no entry on chips that never have PSRAM).
    pub arduino_psram_menu: bool,
    /// Chips whose USB port is the chip's own (USB Serial/JTAG): *Tools > USB CDC On Boot* must be enabled for `Serial`.
    pub arduino_usb_cdc_on_boot: bool,
}

pub const MCUS: &[McuDef] = &[
    McuDef {
        id: "esp32s3",
        name: "ESP32-S3",
        family: Family::Esp32,
        frameworks: &[Framework::EspIdf, Framework::Arduino],
        idf_target: "esp32s3",
        arduino_board: "ESP32S3 Dev Module",
        arduino_fqbn: "esp32:esp32:esp32s3",
        arduino_core_name: "esp32 (by Espressif Systems)",
        arduino_core_version: "3.3.12",
        arduino_core_url: None,
        max_gpio: 48,
        default_flash_mb: 16,
        default_psram: Some("octal"),
        cpu_mhz: 240,
        arduino_psram_menu: true,
        arduino_usb_cdc_on_boot: false,
    },
    McuDef {
        id: "esp32c6",
        name: "ESP32-C6",
        family: Family::Esp32,
        frameworks: &[Framework::EspIdf, Framework::Arduino],
        idf_target: "esp32c6",
        arduino_board: "ESP32C6 Dev Module",
        arduino_fqbn: "esp32:esp32:esp32c6",
        arduino_core_name: "esp32 (by Espressif Systems)",
        arduino_core_version: "3.3.12",
        arduino_core_url: None,
        max_gpio: 30,
        default_flash_mb: 4,
        default_psram: None,
        cpu_mhz: 160,
        arduino_psram_menu: false,
        arduino_usb_cdc_on_boot: true,
    },
    McuDef {
        id: "rp2040",
        name: "Raspberry Pi Pico (RP2040)",
        family: Family::Rp2040,
        frameworks: &[Framework::Arduino],
        idf_target: "",
        arduino_board: "Raspberry Pi Pico",
        arduino_fqbn: "rp2040:rp2040:rpipico",
        arduino_core_name: "Raspberry Pi Pico/RP2040/RP2350 (by Earle F. Philhower, III)",
        arduino_core_version: "6.1.1",
        arduino_core_url: Some("https://github.com/earlephilhower/arduino-pico/releases/download/global/package_rp2040_index.json"),
        max_gpio: 28,
        default_flash_mb: 2,
        default_psram: None,
        cpu_mhz: 133,
        arduino_psram_menu: false,
        arduino_usb_cdc_on_boot: false,
    },
];

pub fn mcu(id: &str) -> Option<&'static McuDef> {
    MCUS.iter().find(|m| m.id == id)
}

/// How a display controller is driven by `esp_lcd`.
pub struct EspLcdDisplay {
    /// Header and function that create the panel for a non-RGB controller (`esp_lcd_panel_st7789.h`,
    /// `esp_lcd_new_panel_st7789`). `None` for the built-in RGB panel.
    pub header: Option<&'static str>,
    pub new_fn: Option<&'static str>,
    /// Managed component the function comes from (`None`: part of ESP-IDF itself).
    pub component: Option<&'static str>,
}

pub struct DisplayDriverDef {
    pub id: &'static str,
    pub name: &'static str,
    /// The kinds of bus the controller can be wired with. The first is the default.
    pub buses: &'static [BusKind],
    /// Microcontrollers it works with (empty: any).
    pub only_mcus: &'static [&'static str],
    /// Panel size in pixels (portrait) when the controller only comes in one size.
    pub native_size: Option<(u32, u32)>,
    /// The names of the controller's start-up sequences (see [`DisplayHw::init`]); empty when it has only one.
    pub init_variants: &'static [&'static str],
    /// The panel is configured over a 3-wire SPI next to its RGB bus (see [`RgbBus::init_spi`]).
    pub rgb_init_spi: bool,
    /// Class of the "GFX Library for Arduino" that drives it (used when LovyanGFX has no driver).
    pub arduino_gfx: Option<&'static str>,
    /// LovyanGFX panel class (`Panel_RGB`, `Panel_ST7789` ...).
    pub lovyan: Option<&'static str>,
    /// TFT_eSPI driver define (`ST7789_DRIVER` ...).
    pub tft_espi: Option<&'static str>,
    pub esp_lcd: Option<EspLcdDisplay>,
}

pub const DISPLAY_DRIVERS: &[DisplayDriverDef] = &[
    DisplayDriverDef {
        id: "rgb16",
        name: "RGB parallel panel (16-bit)",
        buses: &[BusKind::Rgb16],
        only_mcus: &["esp32s3"],
        native_size: None,
        init_variants: &[],
        rgb_init_spi: false,
        arduino_gfx: None,
        lovyan: Some("Panel_RGB"),
        tft_espi: None,
        esp_lcd: Some(EspLcdDisplay { header: None, new_fn: None, component: None }),
    },
    DisplayDriverDef {
        id: "ili9225",
        name: "ILI9225 (176 × 220, SPI)",
        buses: &[BusKind::Spi],
        only_mcus: &[],
        native_size: Some((176, 220)),
        init_variants: &[],
        rgb_init_spi: false,
        arduino_gfx: None,
        lovyan: None,
        tft_espi: Some("ILI9225_DRIVER"),
        esp_lcd: None,
    },
    DisplayDriverDef {
        id: "st7789",
        name: "ST7789 (up to 240 × 320, SPI or 8080 parallel)",
        buses: &[BusKind::Spi, BusKind::I80],
        only_mcus: &[],
        native_size: None,
        init_variants: &[],
        rgb_init_spi: false,
        arduino_gfx: None,
        lovyan: Some("Panel_ST7789"),
        tft_espi: Some("ST7789_DRIVER"),
        esp_lcd: Some(EspLcdDisplay { header: Some("esp_lcd_panel_st7789.h"), new_fn: Some("esp_lcd_new_panel_st7789"), component: None }),
    },
    DisplayDriverDef {
        id: "st7701",
        name: "ST7701 (RGB panel set up over 3-wire SPI, up to 480 × 480)",
        buses: &[BusKind::Rgb16],
        only_mcus: &["esp32s3"],
        native_size: None,
        init_variants: &["type1", "type2", "type3", "type4", "type5", "type6", "type7", "type8", "type9"],
        rgb_init_spi: true,
        arduino_gfx: Some("Arduino_RGB_Display"),
        lovyan: None,
        tft_espi: None,
        esp_lcd: None,
    },
    DisplayDriverDef {
        id: "sh8601",
        name: "SH8601 (AMOLED over QSPI)",
        buses: &[BusKind::Qspi],
        only_mcus: &["esp32s3"],
        native_size: None,
        init_variants: &[],
        rgb_init_spi: false,
        arduino_gfx: Some("Arduino_SH8601"),
        lovyan: None,
        tft_espi: None,
        esp_lcd: None,
    },
    DisplayDriverDef {
        id: "ili9341",
        name: "ILI9341 (240 × 320, SPI)",
        buses: &[BusKind::Spi],
        only_mcus: &[],
        native_size: Some((240, 320)),
        init_variants: &[],
        rgb_init_spi: false,
        arduino_gfx: None,
        lovyan: Some("Panel_ILI9341"),
        tft_espi: Some("ILI9341_DRIVER"),
        esp_lcd: None,
    },
    DisplayDriverDef {
        id: "ili9488",
        name: "ILI9488 (320 × 480, SPI or 8080 parallel)",
        buses: &[BusKind::Spi, BusKind::I80],
        only_mcus: &[],
        native_size: Some((320, 480)),
        init_variants: &[],
        rgb_init_spi: false,
        arduino_gfx: None,
        lovyan: Some("Panel_ILI9488"),
        tft_espi: Some("ILI9488_DRIVER"),
        esp_lcd: None,
    },
];

pub fn display_driver(id: &str) -> Option<&'static DisplayDriverDef> {
    DISPLAY_DRIVERS.iter().find(|d| d.id == id)
}

/// How a touch controller is driven by `esp_lcd_touch`.
pub struct EspLcdTouch {
    /// Managed component (`espressif/esp_lcd_touch_gt911`) and version range.
    pub component: &'static str,
    pub version: &'static str,
    /// Header, creation function and the macro that fills the panel-IO config.
    pub header: &'static str,
    pub new_fn: &'static str,
    pub io_config: &'static str,
}

pub struct TouchDriverDef {
    pub id: &'static str,
    pub name: &'static str,
    pub bus: TouchBusKind,
    /// I2C address the controller normally answers on.
    pub default_addr: u8,
    /// LovyanGFX touch class (`Touch_GT911` ...).
    pub lovyan: Option<&'static str>,
    pub tft_espi: Option<&'static str>,
    pub esp_lcd: Option<EspLcdTouch>,
}

pub const TOUCH_DRIVERS: &[TouchDriverDef] = &[
    TouchDriverDef {
        id: "gt911",
        name: "GT911 (capacitive, I2C)",
        bus: TouchBusKind::I2c,
        default_addr: 0x5D,
        lovyan: Some("Touch_GT911"),
        tft_espi: None,
        esp_lcd: Some(EspLcdTouch {
            component: "espressif/esp_lcd_touch_gt911",
            version: "^1.2",
            header: "esp_lcd_touch_gt911.h",
            new_fn: "esp_lcd_touch_new_i2c_gt911",
            io_config: "ESP_LCD_TOUCH_IO_I2C_GT911_CONFIG",
        }),
    },
    TouchDriverDef {
        id: "ft6236",
        name: "FT6236 / FT3168 (FocalTech, capacitive, I2C)",
        bus: TouchBusKind::I2c,
        default_addr: 0x38,
        lovyan: Some("Touch_FT5x06"),
        tft_espi: None,
        esp_lcd: Some(EspLcdTouch {
            component: "espressif/esp_lcd_touch_ft5x06",
            version: "^1.0",
            header: "esp_lcd_touch_ft5x06.h",
            new_fn: "esp_lcd_touch_new_i2c_ft5x06",
            io_config: "ESP_LCD_TOUCH_IO_I2C_FT5x06_CONFIG",
        }),
    },
    TouchDriverDef {
        id: "cst816",
        name: "CST816 / CST826 (Hynitron, capacitive, I2C)",
        bus: TouchBusKind::I2c,
        default_addr: 0x15,
        lovyan: Some("Touch_CST816S"),
        tft_espi: None,
        esp_lcd: Some(EspLcdTouch {
            component: "espressif/esp_lcd_touch_cst816s",
            version: "^1.0",
            header: "esp_lcd_touch_cst816s.h",
            new_fn: "esp_lcd_touch_new_i2c_cst816s",
            io_config: "ESP_LCD_TOUCH_IO_I2C_CST816S_CONFIG",
        }),
    },
    TouchDriverDef {
        id: "xpt2046",
        name: "XPT2046 (resistive, SPI)",
        bus: TouchBusKind::Spi,
        default_addr: 0,
        lovyan: Some("Touch_XPT2046"),
        tft_espi: Some("TOUCH_CS"),
        esp_lcd: None,
    },
];

pub fn touch_driver(id: &str) -> Option<&'static TouchDriverDef> {
    TOUCH_DRIVERS.iter().find(|d| d.id == id)
}

impl Hw {
    /// Checks the description against the tables: known parts, matching buses. Returns what is wrong.
    pub fn problems(&self) -> Vec<String> {
        let mut out = vec![];
        if mcu(&self.mcu).is_none() {
            out.push(format!("unknown microcontroller `{}` (known: {})", self.mcu, MCUS.iter().map(|m| m.id).collect::<Vec<_>>().join(", ")));
        }
        match display_driver(&self.display.driver) {
            None => out.push(format!("unknown display driver `{}` (known: {})", self.display.driver, DISPLAY_DRIVERS.iter().map(|d| d.id).collect::<Vec<_>>().join(", "))),
            Some(d) if !d.buses.contains(&self.display.bus.kind()) => {
                out.push(format!("display driver `{}` is wired with {}, not {}", d.id, d.buses.iter().map(|b| b.label()).collect::<Vec<_>>().join(" or "), self.display.bus.kind().label()))
            }
            _ => {}
        }
        if let Some(d) = display_driver(&self.display.driver) {
            if !d.init_variants.is_empty() && !d.init_variants.contains(&self.display.init.as_str()) {
                out.push(format!("{} needs a start-up sequence: one of {} (not `{}`)", d.name, d.init_variants.join(", "), self.display.init));
            }
            if d.rgb_init_spi && !matches!(&self.display.bus, Bus::Rgb16(b) if b.init_spi.is_some()) {
                out.push(format!("{} is set up over a 3-wire SPI: give its chip select, clock and data pins", d.name));
            }
        }
        if matches!(self.display.bus, Bus::Qspi(_)) && self.mcu != "esp32s3" {
            out.push("the QSPI display interface is only implemented for the ESP32-S3".into());
        }
        if let Bus::I80(b) = &self.display.bus {
            if b.data.len() != 8 && b.data.len() != 16 {
                out.push(format!("an 8080 parallel bus has 8 or 16 data lines, not {}", b.data.len()));
            }
            if self.mcu != "esp32s3" {
                out.push("the 8080 parallel interface is only implemented for the ESP32-S3".into());
            }
        }
        if let Some(t) = &self.touch {
            match touch_driver(&t.driver) {
                None => out.push(format!("unknown touch driver `{}` (known: {})", t.driver, TOUCH_DRIVERS.iter().map(|d| d.id).collect::<Vec<_>>().join(", "))),
                Some(d) if d.bus != t.bus.kind() => out.push(format!("touch driver `{}` needs a {:?} bus", d.id, d.bus)),
                _ => {}
            }
        }
        if let (Some(d), Some(_)) = (display_driver(&self.display.driver), mcu(&self.mcu)) {
            if !d.only_mcus.is_empty() && !d.only_mcus.contains(&self.mcu.as_str()) {
                out.push(format!("{} needs one of: {}", d.name, d.only_mcus.join(", ")));
            }
            if let Some((w, h)) = d.native_size {
                let (dw, dh) = (self.display.width, self.display.height);
                if (dw, dh) != (w, h) && (dw, dh) != (h, w) {
                    out.push(format!("{} is {w} × {h} (or {h} × {w} turned sideways), not {dw} × {dh}", d.name));
                }
            }
        }
        if self.display.width == 0 || self.display.height == 0 {
            out.push("display size must be non-zero".into());
        }
        out
    }

    /// The I2C address of a helper chip, if the board uses one (for the backlight and/or the touch reset).
    pub fn helper_chips(&self) -> Vec<u8> {
        let mut v = vec![];
        if let Backlight::I2cByte { helper_addr, .. } = &self.backlight {
            v.push(*helper_addr);
        }
        if let Some(TouchHw { reset: TouchReset::I2cByte { helper_addr, .. }, .. }) = &self.touch {
            if !v.contains(helper_addr) {
                v.push(*helper_addr);
            }
        }
        v
    }
}

// ---------------------------------------------------------------------------------------------
// Defaults for custom hardware (the editor starts from these)
// ---------------------------------------------------------------------------------------------

/// A sensible starting bus for a display driver on a microcontroller. The pins are the chip's usual defaults for that
/// kind of bus, not a promise about any particular board: the user edits them.
pub fn default_bus(mcu: &McuDef, kind: BusKind) -> Bus {
    match (kind, mcu.family) {
        (BusKind::Rgb16, _) => Bus::Rgb16(RgbBus {
            de: 42,
            vsync: 41,
            hsync: 40,
            pclk: 39,
            data: [21, 47, 48, 45, 38, 9, 10, 11, 12, 13, 14, 7, 17, 18, 3, 46],
            pclk_hz: 16_000_000,
            hsync_pulse: 4,
            hsync_back: 8,
            hsync_front: 8,
            vsync_pulse: 4,
            vsync_back: 8,
            vsync_front: 8,
            pclk_active_neg: true,
            pclk_idle_high: false,
            de_idle_high: false,
            hsync_idle_low: false,
            vsync_idle_low: false,
            init_spi: None,
        }),
        (BusKind::Qspi, _) => Bus::Qspi(QspiBus { cs: 4, sclk: 5, data: [7, 10, 11, 12], rst: 40, freq_hz: 40_000_000 }),
        // ESP32-S3: the 16-bit 8080 bus of the Makerfabs / Elecrow ILI9488 boards
        (BusKind::I80, _) => Bus::I80(I80Bus {
            wr: 18,
            rd: 48,
            dc: 45,
            cs: -1,
            rst: -1,
            data: vec![47, 21, 14, 13, 12, 11, 10, 9, 3, 8, 16, 15, 7, 6, 5, 4],
            freq_hz: 20_000_000,
        }),
        // Pico: SPI0 on GP18 (SCK) / GP19 (MOSI)
        (BusKind::Spi, Family::Rp2040) => Bus::Spi(SpiBus { sclk: 18, mosi: 19, miso: -1, cs: 17, dc: 20, rst: 21, freq_hz: 20_000_000, host: 0 }),
        // ESP32-C6: the pins of the Arduino core's default SPI
        (BusKind::Spi, Family::Esp32) if mcu.id == "esp32c6" => Bus::Spi(SpiBus { sclk: 21, mosi: 19, miso: -1, cs: 18, dc: 15, rst: 14, freq_hz: 40_000_000, host: 0 }),
        // ESP32-S3: the default FSPI pins
        (BusKind::Spi, Family::Esp32) => Bus::Spi(SpiBus { sclk: 12, mosi: 11, miso: -1, cs: 10, dc: 9, rst: 8, freq_hz: 40_000_000, host: 0 }),
    }
}

pub fn default_touch(mcu: &McuDef, driver: &TouchDriverDef) -> TouchHw {
    let bus = match (driver.bus, mcu.family) {
        (TouchBusKind::I2c, Family::Rp2040) => TouchBus::I2c { port: 0, sda: 4, scl: 5, freq_hz: 400_000, addr: driver.default_addr },
        (TouchBusKind::I2c, Family::Esp32) if mcu.id == "esp32c6" => TouchBus::I2c { port: 0, sda: 6, scl: 7, freq_hz: 400_000, addr: driver.default_addr },
        (TouchBusKind::I2c, Family::Esp32) => TouchBus::I2c { port: 0, sda: 8, scl: 9, freq_hz: 400_000, addr: driver.default_addr },
        (TouchBusKind::Spi, Family::Rp2040) => TouchBus::Spi { cs: 16, freq_hz: 2_000_000 },
        (TouchBusKind::Spi, Family::Esp32) => TouchBus::Spi { cs: 7, freq_hz: 2_000_000 },
    };
    let mut t = TouchHw::new(driver.id, bus, -1, TouchReset::None);
    if driver.id == "xpt2046" {
        // a rough guess that at least reacts; every resistive panel needs its own numbers
        t.calibration = Some([300, 3600, 300, 3600, 1]);
    }
    t
}

/// The display drivers that work with a microcontroller.
pub fn display_drivers_for(mcu_id: &str) -> Vec<&'static DisplayDriverDef> {
    DISPLAY_DRIVERS.iter().filter(|d| d.only_mcus.is_empty() || d.only_mcus.contains(&mcu_id)).collect()
}

/// A complete starting description for a microcontroller: its first compatible display driver, no touch, no backlight
/// control, the chip's usual memory.
pub fn default_hw(mcu_id: &str) -> Option<Hw> {
    let m = mcu(mcu_id)?;
    let d = *display_drivers_for(mcu_id).first()?;
    let (width, height) = d.native_size.unwrap_or((800, 480));
    Some(Hw {
        mcu: m.id.to_string(),
        display: DisplayHw::new(d.id, width, height, default_bus(m, d.buses[0])),
        touch: None,
        backlight: Backlight::None,
        native_usb: false,
        memory: Memory { flash_mb: m.default_flash_mb, psram: m.default_psram.map(|s| s.to_string()) },
    })
}

/// Switch a description to another display driver: a new bus (with defaults) if the bus kind changes, the driver's
/// native size if it has one. Returns the size the project's display should have afterwards, if the driver dictates it.
pub fn set_display_driver(hw: &mut Hw, driver_id: &str) -> Option<(u32, u32)> {
    let d = display_driver(driver_id)?;
    let m = mcu(&hw.mcu)?;
    if !d.buses.contains(&hw.display.bus.kind()) {
        hw.display.bus = default_bus(m, d.buses[0]);
    }
    hw.display.driver = d.id.to_string();
    if !d.init_variants.contains(&hw.display.init.as_str()) {
        hw.display.init = d.init_variants.first().map(|v| v.to_string()).unwrap_or_default();
    }
    if let Bus::Rgb16(b) = &mut hw.display.bus {
        if d.rgb_init_spi && b.init_spi.is_none() {
            b.init_spi = Some(ThreeWireSpi { cs: 1, sclk: 12, mosi: 11 });
        } else if !d.rgb_init_spi {
            b.init_spi = None;
        }
    }
    if let Some((w, h)) = d.native_size {
        let landscape = hw.display.width > hw.display.height;
        let (nw, nh) = if landscape { (h, w) } else { (w, h) };
        hw.display.width = nw;
        hw.display.height = nh;
        return Some((nw, nh));
    }
    None
}

/// Switch microcontroller: keeps the choices that still make sense, resets pins and memory to the new chip's defaults.
pub fn set_mcu(hw: &mut Hw, mcu_id: &str) {
    let Some(m) = mcu(mcu_id) else { return };
    let drivers = display_drivers_for(mcu_id);
    let keep = drivers.iter().any(|d| d.id == hw.display.driver);
    hw.mcu = m.id.to_string();
    if !keep {
        if let Some(d) = drivers.first() {
            set_display_driver(hw, d.id);
        }
    }
    let mut kind = hw.display.bus.kind();
    if matches!(kind, BusKind::I80 | BusKind::Qspi) && m.id != "esp32s3" {
        // only the ESP32-S3 has the 8080 interface: fall back to the driver's other bus
        kind = display_driver(&hw.display.driver).and_then(|d| d.buses.iter().copied().find(|k| *k != BusKind::I80)).unwrap_or(BusKind::Spi);
    }
    hw.display.bus = default_bus(m, kind);
    if let Some(t) = &hw.touch {
        if let Some(td) = touch_driver(&t.driver) {
            hw.touch = Some(default_touch(m, td));
        }
    }
    hw.memory = Memory { flash_mb: m.default_flash_mb, psram: m.default_psram.map(|s| s.to_string()) };
}
