//! The display / board catalog shown on the "New project" screen.
//!
//! Adding a display: append a [`Board`] to [`BOARDS`] (and a [`Vendor`] to [`VENDORS`] when it is the first from
//! that manufacturer), put its photo in `crates/lv-studio/assets/boards/` and register it in
//! `crates/lv-studio/src/boardimg.rs`. Everything the dialog offers (resolution, colour format, DPI, the LVGL version
//! the exported code targets) comes from the entry, so a new display needs no GUI code. Boards that carry a
//! [`Board::hardware`] description (`hw.rs`: microcontroller, display and touch drivers, pins) can also create a
//! ready-to-build ESP-IDF / Arduino project (see `board_project/`).

use crate::hw::*;
use crate::model::{Dim, Project};

pub use crate::hw::Framework;

/// A manufacturer, shown as a tab.
pub struct Vendor {
    pub id: &'static str,
    pub name: &'static str,
}

pub const VENDORS: &[Vendor] = &[
    Vendor { id: "custom", name: "Custom" },
    Vendor { id: "elecrow", name: "Elecrow" },
    Vendor { id: "makerfabs", name: "Makerfabs" },
    Vendor { id: "waveshare", name: "Waveshare" },
];

/// A display or display board.
pub struct Board {
    /// Stable id, stored in the project file (`display.board`).
    pub id: &'static str,
    pub vendor: &'static str,
    pub name: &'static str,
    /// One or two sentences for the details panel.
    pub summary: &'static str,
    /// Key of the photo (see `crates/lv-studio/src/boardimg.rs`).
    pub image: &'static str,
    pub width: u32,
    pub height: u32,
    pub round: bool,
    /// `true` for the "Custom display" entry: the user types the resolution.
    pub custom_size: bool,
    /// Colour formats the panel / framebuffer can use. The first one is the default.
    pub color_formats: &'static [&'static str],
    pub dpi: u32,
    /// The LVGL release the exported C targets by default (the starter projects pin this release).
    pub lvgl_version: &'static str,
    /// Label / value pairs for the details panel.
    pub specs: &'static [(&'static str, &'static str)],
    pub url: &'static str,
    /// What the board is made of; enables starter projects. `None`: no starter project for this board.
    pub hardware: Option<fn() -> Hw>,
    /// Markdown for the starter project's README: revisions, quirks, anything a beginner should know about this board.
    pub starter_notes: &'static str,
}

pub const CUSTOM: &str = "custom";

pub const BOARDS: &[Board] = &[
    Board {
        id: CUSTOM,
        vendor: "custom",
        name: "Custom display",
        summary: "Any display. Type the resolution, pick a colour format and start designing.",
        image: "custom",
        width: 480,
        height: 320,
        round: false,
        custom_size: true,
        color_formats: &["RGB565", "RGB888", "ARGB8888"],
        dpi: 130,
        lvgl_version: "9.6",
        specs: &[],
        url: "",
        hardware: None,
        starter_notes: "",
    },
    Board {
        id: "elecrow-crowpanel-advance-7",
        vendor: "elecrow",
        name: "CrowPanel Advance 7.0\" HMI",
        summary: "7-inch 800 × 480 IPS capacitive touch display with an ESP32-S3 (16 MB flash, 8 MB PSRAM).",
        image: "elecrow-crowpanel-advance-7",
        width: 800,
        height: 480,
        round: false,
        custom_size: false,
        color_formats: &["RGB565"],
        dpi: 133,
        lvgl_version: "9.1",
        specs: &[
            ("Display", "7.0\" IPS, 800 × 480, capacitive touch"),
            ("Colours", "RGB565 (16-bit RGB interface)"),
            ("Chip", "ESP32-S3-WROOM-1, 240 MHz dual core"),
            ("Memory", "16 MB flash, 8 MB octal PSRAM"),
            ("Revision", "V1.3 to V1.5 (printed on the back)"),
            ("Starter", "ESP-IDF and Arduino projects"),
        ],
        url: "https://www.elecrow.com/crowpanel-advance-7-hmi-esp32-ai-display-800x480-ai-ips-touch-screen.html",
        hardware: Some(crowpanel_advance_7),
        starter_notes: "This project is for the CrowPanel Advance 7.0\" **hardware version V1.3, V1.4 or V1.5** (the version is printed on the back of the board; V1.4 is the one being sold now). Older V1.0 and V1.2 boards drive the backlight and touch reset differently (V1.0: an I2C expander at address 0x18; V1.2: other command codes to the helper chip at 0x30). If you have one, change the `power-up` code in the display folder; Elecrow's GitHub examples show the sequence for each version.",
    },
    Board {
        id: "elecrow-crowpanel-5",
        vendor: "elecrow",
        name: "CrowPanel ESP32 Display 5.0\" HMI",
        summary: "5-inch 800 × 480 capacitive touch display with an ESP32-S3 (4 MB flash, 8 MB PSRAM). SKU DIS07050H.",
        image: "elecrow-crowpanel-5",
        width: 800,
        height: 480,
        round: false,
        custom_size: false,
        color_formats: &["RGB565"],
        dpi: 187,
        lvgl_version: "9.1",
        specs: &[
            ("Display", "5.0\" TFT, 800 × 480, capacitive touch (GT911)"),
            ("Colours", "RGB565 (16-bit RGB interface)"),
            ("Chip", "ESP32-S3-WROOM-1-N4R8, 240 MHz dual core"),
            ("Memory", "4 MB flash, 8 MB octal PSRAM"),
            ("Revision", "V3.0 (printed on the back)"),
            ("Starter", "ESP-IDF and Arduino projects"),
        ],
        url: "https://www.elecrow.com/esp32-display-5-inch-hmi-display-rgb-tft-lcd-touch-screen-support-lvgl.html",
        hardware: Some(crowpanel_5),
        starter_notes: "This project is for the CrowPanel ESP32 Display 5.0\" **hardware version V3.0** (printed on the back). The touch controller's reset goes through a PCA9557 I/O expander on the I2C bus; older V1.0 / V2.0 boards wire the touch reset differently, so touch may not work on them until you change the `power-up` code in the display folder. The backlight is switched on and off only (no dimming). GPIO 0 is both the screen's pixel clock and the BOOT button: if uploading fails, hold BOOT while pressing RESET. The touch panel reports its coordinates mirrored in both directions; the project already corrects that (`TOUCH_MIRROR_X` / `TOUCH_MIRROR_Y` in the pin file).",
    },
    Board {
        id: "elecrow-esp-terminal-35",
        vendor: "elecrow",
        name: "CrowPanel ESP Terminal 3.5\" (parallel)",
        summary: "3.5-inch 480 × 320 capacitive touch display (ILI9488, 16-bit parallel) with an ESP32-S3 (16 MB flash, 8 MB PSRAM). SKU DLC35010R.",
        image: "elecrow-esp-terminal-35",
        width: 480,
        height: 320,
        round: false,
        custom_size: false,
        color_formats: &["RGB565"],
        dpi: 165,
        lvgl_version: "9.1",
        specs: &[
            ("Display", "3.5\" TFT, 480 × 320, ILI9488 on a 16-bit 8080 parallel bus"),
            ("Touch", "capacitive, FT6236 (I2C)"),
            ("Colours", "RGB565"),
            ("Chip", "ESP32-S3, 240 MHz dual core, Wi-Fi, Bluetooth 5 LE"),
            ("Memory", "16 MB flash, 8 MB PSRAM"),
            ("Also on board", "4 Crowtail connectors, TF card slot, buzzer, LiPo charger"),
            ("Starter", "Arduino project"),
        ],
        url: "https://www.elecrow.com/esp-terminal-with-esp32-3-5-inch-parallel-480x320-tft-capacitive-touch-display-rgb-by-chip-ili9488.html",
        hardware: Some(esp_terminal_35),
        starter_notes: "This is the **parallel** ESP Terminal 3.5\" (Elecrow calls it \"RGB\"; SKU DLC35010R), not the SPI version, which is a different board. The screen is driven through the ESP32-S3's 8080 parallel interface at 20 MHz. The backlight is switched on and off only (no dimming).",
    },
    Board {
        id: "elecrow-pico-display-24",
        vendor: "elecrow",
        name: "CrowPanel Pico Display 2.4\"",
        summary: "2.4-inch 320 × 240 resistive touch display on a Raspberry Pi RP2040 (2 MB flash, 264 KB RAM). SKU DIS09024P.",
        image: "elecrow-pico-display-24",
        width: 320,
        height: 240,
        round: false,
        custom_size: false,
        color_formats: &["RGB565"],
        dpi: 167,
        lvgl_version: "9.1",
        specs: &[
            ("Display", "2.4\" TN TFT, 320 × 240, ILI9341 over SPI"),
            ("Touch", "resistive, XPT2046 (SPI)"),
            ("Colours", "RGB565"),
            ("Chip", "RP2040, dual Cortex-M0+ at 133 MHz (no Wi-Fi)"),
            ("Memory", "2 MB flash, 264 KB SRAM"),
            ("Also on board", "TF card slot, I2C and UART connectors, battery connector"),
            ("Starter", "Arduino project"),
        ],
        url: "https://www.elecrow.com/crowpanel-pico-display-2-4-inch-320-240-tft-lcd-touchscreen-with-rp2040-support-lvgl-c-c-micropython.html",
        hardware: Some(crowpanel_pico_24),
        starter_notes: "The touch panel is resistive: every panel is a little different, so the **touch calibration numbers** in `src/display/board_pins.h` are the ones Elecrow measured on their sample. If touches land in the wrong place, run the *Touch_calibrate* example of the TFT_eSPI library once and paste its numbers there. Press **BOOTSEL** while plugging in the USB cable for the first upload. The RP2040 has only 264 KB of RAM: keep the UI modest.",
    },
    Board {
        id: "elecrow-pico-display-35",
        vendor: "elecrow",
        name: "CrowPanel Pico Display 3.5\"",
        summary: "3.5-inch 480 × 320 resistive touch display on a Raspberry Pi RP2040 (2 MB flash, 264 KB RAM). SKU DIS01135P.",
        image: "elecrow-pico-display-35",
        width: 480,
        height: 320,
        round: false,
        custom_size: false,
        color_formats: &["RGB565"],
        dpi: 165,
        lvgl_version: "9.1",
        specs: &[
            ("Display", "3.5\" TN TFT, 480 × 320, ILI9488 over SPI"),
            ("Touch", "resistive, XPT2046 (SPI)"),
            ("Colours", "RGB565"),
            ("Chip", "RP2040, dual Cortex-M0+ at 133 MHz (no Wi-Fi)"),
            ("Memory", "2 MB flash, 264 KB SRAM"),
            ("Also on board", "TF card slot, I2C and UART connectors, battery connector"),
            ("Starter", "Arduino project"),
        ],
        url: "https://www.elecrow.com/crowpanel-pico-display-3-5-inch-480-320-hmi-module-tft-lcd-touchscreen-with-rp2040-support-c-c-micropython-lvgl.html",
        hardware: Some(crowpanel_pico_35),
        starter_notes: "The touch panel is resistive: every panel is a little different, so the **touch calibration numbers** in `src/display/board_pins.h` are the ones Elecrow measured on their sample. If touches land in the wrong place, run the *Touch_calibrate* example of the TFT_eSPI library once and paste its numbers there. Press **BOOTSEL** while plugging in the USB cable for the first upload. The RP2040 has only 264 KB of RAM: keep the UI modest.",
    },
    Board {
        id: "makerfabs-matouch-35-parallel",
        vendor: "makerfabs",
        name: "MaTouch ESP32-S3 Parallel TFT 3.5\" ILI9488",
        summary: "3.5-inch 480 × 320 capacitive touch display (ILI9488, 16-bit parallel) with an ESP32-S3 (16 MB flash, 8 MB PSRAM). SKU ESP32S335D.",
        image: "makerfabs-matouch-35-parallel",
        width: 480,
        height: 320,
        round: false,
        custom_size: false,
        color_formats: &["RGB565"],
        dpi: 165,
        lvgl_version: "9.1",
        specs: &[
            ("Display", "3.5\" TFT, 480 × 320, ILI9488 on a 16-bit 8080 parallel bus"),
            ("Touch", "capacitive, FT6236 (I2C)"),
            ("Colours", "RGB565"),
            ("Chip", "ESP32-S3-WROOM-1-N16R8, Wi-Fi, Bluetooth 5 LE"),
            ("Memory", "16 MB flash, 8 MB PSRAM"),
            ("Also on board", "microSD slot, Mabee connectors, USB-to-UART and native USB"),
            ("Starter", "Arduino project"),
        ],
        url: "https://www.makerfabs.com/esp32-s3-parallel-tft-with-touch-ili9488.html",
        hardware: Some(matouch_35_parallel),
        starter_notes: "This is the **parallel** version of the Makerfabs 3.5\" display (ILI9488 on a 16-bit bus, ESP32S335D), not the SPI one. The screen is driven through the ESP32-S3's 8080 parallel interface at 20 MHz. The backlight is switched on and off only (no dimming). The microSD slot is not used by this project.",
    },
    Board {
        id: "makerfabs-matouch-7-parallel",
        vendor: "makerfabs",
        name: "MaTouch ESP32-S3 Parallel TFT 7.0\"",
        summary: "7-inch 800 × 480 IPS capacitive touch display with an ESP32-S3 (16 MB flash, 8 MB PSRAM). The 1024 × 600 version is not covered.",
        image: "makerfabs-matouch-7-parallel",
        width: 800,
        height: 480,
        round: false,
        custom_size: false,
        color_formats: &["RGB565"],
        dpi: 133,
        lvgl_version: "9.1",
        specs: &[
            ("Display", "7.0\" IPS, 800 × 480, capacitive touch (GT911)"),
            ("Colours", "RGB565 (16-bit RGB interface)"),
            ("Chip", "ESP32-S3-WROOM-1-N16R8, Wi-Fi, Bluetooth 5 LE"),
            ("Memory", "16 MB flash, 8 MB octal PSRAM"),
            ("Also on board", "microSD slot, Mabee connectors, USB-to-UART and native USB"),
            ("Starter", "ESP-IDF and Arduino projects"),
        ],
        url: "https://www.makerfabs.com/esp32-s3-parallel-tft-with-touch-7-inch.html",
        hardware: Some(matouch_7_parallel),
        starter_notes: "This project is for the **800 × 480** version. The backlight is dimmed with PWM on GPIO 10 (it switches on with a low level). Makerfabs warns that the touch coordinates of some units need a calibration; if touches land in the wrong place, adjust `TOUCH_RAW_X_MAX` / `TOUCH_RAW_Y_MAX` and the `TOUCH_MIRROR_*` switches in the pin file. The microSD slot is not used by this project.",
    },
    Board {
        id: "makerfabs-matouch-4-st7701",
        vendor: "makerfabs",
        name: "MaTouch ESP32-S3 Parallel TFT 4.0\" ST7701",
        summary: "4-inch 480 × 480 IPS capacitive touch display (ST7701S, RGB + 3-wire SPI) with an ESP32-S3 (16 MB flash, 8 MB PSRAM). SKU E32S3RGB40.",
        image: "makerfabs-matouch-4-st7701",
        width: 480,
        height: 480,
        round: false,
        custom_size: false,
        color_formats: &["RGB565"],
        dpi: 170,
        lvgl_version: "9.1",
        specs: &[
            ("Display", "4.0\" IPS, 480 × 480, ST7701S (RGB565 + 3-wire SPI set-up)"),
            ("Touch", "capacitive, GT911 (I2C), 5 points"),
            ("Colours", "RGB565"),
            ("Chip", "ESP32-S3-WROOM-1-N16R8, Wi-Fi, Bluetooth 5 LE"),
            ("Memory", "16 MB flash, 8 MB PSRAM"),
            ("Also on board", "microSD slot, speaker amplifier, LiPo charger, Mabee connectors"),
            ("Starter", "Arduino project (GFX Library for Arduino)"),
        ],
        url: "https://www.makerfabs.com/esp32-s3-parallel-tft-with-touch-4-inch.html",
        hardware: Some(matouch_4_st7701),
        starter_notes: "The screen's controller (ST7701S) is set up over a 3-wire SPI at start-up, then the RGB panel runs by itself; this is done by the **GFX Library for Arduino**, which this project uses instead of LovyanGFX. GPIO 0 is both a screen data line and the BOOT button: if uploading fails, hold BOOT while pressing RESET. The backlight is dimmed with PWM on GPIO 44. The microSD slot and the speaker amplifier are not used by this project.",
    },
    Board {
        id: "makerfabs-matouch-19-breakout",
        vendor: "makerfabs",
        name: "MaTouch 1.9\" TFT Breakout",
        summary: "1.9-inch 320 × 170 IPS capacitive touch display (ST7789V2, 8-bit parallel) with an ESP32-S3 and every pin broken out. SKU MA1989BRK.",
        image: "makerfabs-matouch-19-breakout",
        width: 320,
        height: 170,
        round: false,
        custom_size: false,
        color_formats: &["RGB565"],
        dpi: 191,
        lvgl_version: "9.1",
        specs: &[
            ("Display", "1.9\" IPS, 320 × 170, ST7789V2 on an 8-bit 8080 parallel bus"),
            ("Touch", "capacitive, CST816D (I2C)"),
            ("Colours", "RGB565"),
            ("Chip", "ESP32-S3, Wi-Fi, Bluetooth 5 LE"),
            ("Also on board", "microSD slot, USB-C, battery connector, BOOT and RESET buttons"),
            ("Starter", "Arduino project"),
        ],
        url: "https://www.makerfabs.com/matouch-1-9-inch-tft-breakout.html",
        hardware: Some(matouch_19_breakout),
        starter_notes: "Makerfabs does not print the memory size of this board on the product page; the project assumes the same ESP32-S3 module as the other MaTouch boards (**16 MB flash, 8 MB PSRAM**, hence *PSRAM: OPI PSRAM* below). Check the label on the module and change the *Flash Size* if it differs. The screen sits at an offset inside the ST7789's memory (35 pixels): this is already set. The backlight is dimmed with PWM on GPIO 38.",
    },
    Board {
        id: "makerfabs-matouch-rotary-21",
        vendor: "makerfabs",
        name: "MaTouch ESP32-S3 Rotary IPS 2.1\" ST7701",
        summary: "Round 2.1-inch 480 × 480 IPS capacitive touch display (ST7701S, RGB + 3-wire SPI) with a rotary encoder and an ESP32-S3 (16 MB flash, 8 MB PSRAM).",
        image: "makerfabs-matouch-rotary-21",
        width: 480,
        height: 480,
        round: true,
        custom_size: false,
        color_formats: &["RGB565"],
        dpi: 323,
        lvgl_version: "9.1",
        specs: &[
            ("Display", "2.1\" round IPS, 480 × 480, ST7701S (RGB565 + 3-wire SPI set-up)"),
            ("Touch", "capacitive, CST826 (I2C), 5 points"),
            ("Colours", "RGB565"),
            ("Chip", "ESP32-S3R8, Wi-Fi, Bluetooth 5 LE"),
            ("Memory", "16 MB flash, 8 MB PSRAM"),
            ("Also on board", "rotary encoder with push button, I2C and UART connectors"),
            ("Starter", "Arduino project (GFX Library for Arduino)"),
        ],
        url: "https://www.makerfabs.com/matouch-esp32-s3-rotary-ips-display-with-touch-2-1-st7701.html",
        hardware: Some(matouch_rotary_21),
        starter_notes: "The screen is round: the 480 × 480 picture is cut to a circle by the panel, so keep important things away from the corners. The screen's controller (ST7701S) is set up over a 3-wire SPI at start-up by the **GFX Library for Arduino**, which this project uses instead of LovyanGFX. The rotary encoder (GPIO 13 and 10) and its push button (GPIO 14) are not used by this project: read them from your own code. The backlight is switched on and off only (no dimming).",
    },
    Board {
        id: "makerfabs-matouch-amoled-18",
        vendor: "makerfabs",
        name: "MaTouch ESP32-S3 AMOLED 1.8\" FT3168",
        summary: "1.8-inch 368 × 448 AMOLED capacitive touch display (SH8601, QSPI) with an ESP32-S3.",
        image: "makerfabs-matouch-amoled-18",
        width: 368,
        height: 448,
        round: false,
        custom_size: false,
        color_formats: &["RGB565"],
        dpi: 322,
        lvgl_version: "9.1",
        specs: &[
            ("Display", "1.8\" AMOLED, 368 × 448, SH8601 over QSPI"),
            ("Touch", "capacitive, FT3168 (I2C)"),
            ("Colours", "RGB565 (16.7 million colours on the panel)"),
            ("Chip", "ESP32-S3R8, Wi-Fi, Bluetooth 5 LE"),
            ("Also on board", "WS2812 LED, RESET, BOOT and user buttons, 2 × 12 pin header"),
            ("Starter", "Arduino project (GFX Library for Arduino)"),
        ],
        url: "https://www.makerfabs.com/matouch-esp32-s3-amoled-with-touch-1-8-ft3168.html",
        hardware: Some(matouch_amoled_18),
        starter_notes: "The AMOLED has no backlight: `display_set_backlight(percent)` sets the brightness in the display controller. GPIO 9 powers the panel and is switched on at start-up. The memory size is not printed on the product page; the project assumes **16 MB flash and 8 MB PSRAM** like the other MaTouch boards: check the label on the module. The QSPI display is driven by the **GFX Library for Arduino** (this project does not use LovyanGFX). The touch panel is read directly over I2C.",
    },
    Board {
        id: "waveshare-esp32-c6-lcd-1-3",
        vendor: "waveshare",
        name: "ESP32-C6-LCD-1.3",
        summary: "1.3-inch 240 × 240 IPS display board with an ESP32-C6 (4 MB flash, Wi-Fi 6, Bluetooth LE). No touch panel.",
        image: "waveshare-esp32-c6-lcd-1-3",
        width: 240,
        height: 240,
        round: false,
        custom_size: false,
        color_formats: &["RGB565"],
        dpi: 261,
        lvgl_version: "9.1",
        specs: &[
            ("Display", "1.3\" IPS, 240 × 240, ST7789V2 over SPI"),
            ("Colours", "RGB565"),
            ("Chip", "ESP32-C6FH4, 160 MHz RISC-V, Wi-Fi 6, Bluetooth 5 LE"),
            ("Memory", "4 MB flash, 320 KB SRAM (no PSRAM)"),
            ("Touch", "none"),
            ("Also on board", "TF card slot, RGB LED, BOOT and RESET buttons"),
            ("Starter", "ESP-IDF and Arduino projects"),
        ],
        url: "https://www.waveshare.com/esp32-c6-lcd-1.3.htm",
        hardware: Some(waveshare_c6_lcd_13),
        starter_notes: "This board has **no touch panel**: the UI is display-only. Read the BOOT button (GPIO 9) or the pins on the header from your own code to control it. The TF card slot shares the screen's SPI pins (SCLK 7, MOSI 6, MISO 5); this starter project does not use the card or the RGB LED. The board has 4 MB of flash and no PSRAM, so keep the UI modest: LVGL draws into a small buffer in the chip's own memory.",
    },
];

pub fn vendor(id: &str) -> Option<&'static Vendor> {
    VENDORS.iter().find(|v| v.id == id)
}

pub fn board(id: &str) -> Option<&'static Board> {
    BOARDS.iter().find(|b| b.id == id)
}

pub fn boards_of(vendor: &str) -> impl Iterator<Item = &'static Board> + '_ {
    BOARDS.iter().filter(move |b| b.vendor == vendor)
}

/// Boards that can create a starter project.
pub fn with_templates() -> impl Iterator<Item = &'static Board> {
    BOARDS.iter().filter(|b| b.hardware.is_some())
}

/// Elecrow CrowPanel Advance 7.0" (hardware revisions V1.3 - V1.5): ESP32-S3, 16-bit RGB panel, GT911 touch on I2C.
/// The backlight and the touch reset go through a helper chip (STC8H1K28) at I2C address 0x30.
/// Source: Elecrow's schematics and example code (github.com/Elecrow-RD).
fn crowpanel_advance_7() -> Hw {
    Hw {
        mcu: "esp32s3".into(),
        display: DisplayHw {
            driver: "rgb16".into(),
            width: 800,
            height: 480,
            bus: Bus::Rgb16(RgbBus {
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
            invert: false,
            bgr: false,
            flip: false,
            gap_x: 0,
            gap_y: 0,
            init: String::new(),
        },
        touch: Some(TouchHw::new("gt911", TouchBus::I2c { port: 0, sda: 15, scl: 16, freq_hz: 400_000, addr: 0x5D }, 1, TouchReset::I2cByte { helper_addr: 0x30, value: 250, int_pin: 1 })),
        backlight: Backlight::I2cByte { helper_addr: 0x30, full: 0, dimmest: 244, off: 245 },
        native_usb: false,
        memory: Memory { flash_mb: 16, psram: Some("octal".into()) },
    }
}

/// Waveshare ESP32-C6-LCD-1.3: ESP32-C6FH4 (4 MB flash, no PSRAM), 240 × 240 ST7789V2 on SPI, no touch.
/// The backlight is a PWM-capable GPIO. The TF card shares the SPI bus (MISO is GPIO 5).
/// Source: Waveshare's wiki and example code (github.com/waveshareteam/ESP32-C6-LCD-1.3). Red and blue are swapped unless
/// `bgr` is set: seen on the real board (MicroPython: a blue checkbox came out orange).
fn waveshare_c6_lcd_13() -> Hw {
    Hw {
        mcu: "esp32c6".into(),
        display: DisplayHw { invert: true, bgr: true, ..DisplayHw::new("st7789", 240, 240, Bus::Spi(SpiBus { sclk: 7, mosi: 6, miso: -1, cs: 14, dc: 15, rst: 21, freq_hz: 40_000_000, host: 0 })) },
        touch: None,
        backlight: Backlight::Pwm { pin: 22, active_high: true },
        native_usb: false,
        memory: Memory { flash_mb: 4, psram: None },
    }
}

/// Elecrow CrowPanel ESP32 Display 5.0" (DIS07050H), hardware version V3.0: ESP32-S3-WROOM-1-N4R8, 16-bit RGB panel,
/// GT911 touch on I2C. The touch reset goes through a PCA9557 I/O expander; the backlight is a plain GPIO.
/// Source: Elecrow's V3.0 example code and hardware guide (github.com/Elecrow-RD).
fn crowpanel_5() -> Hw {
    Hw {
        mcu: "esp32s3".into(),
        display: DisplayHw::new(
            "rgb16",
            800,
            480,
            Bus::Rgb16(RgbBus {
                de: 40,
                vsync: 41,
                hsync: 39,
                pclk: 0,
                data: [8, 3, 46, 9, 1, 5, 6, 7, 15, 16, 4, 45, 48, 47, 21, 14],
                pclk_hz: 15_000_000,
                hsync_pulse: 4,
                hsync_back: 43,
                hsync_front: 8,
                vsync_pulse: 4,
                vsync_back: 12,
                vsync_front: 8,
                pclk_active_neg: true,
                pclk_idle_high: false,
                de_idle_high: false,
                hsync_idle_low: false,
                vsync_idle_low: false,
                init_spi: None,
            }),
        ),
        // the controller counts from the opposite corner: both axes are mirrored
        touch: Some(TouchHw {
            mirror_x: true,
            mirror_y: true,
            ..TouchHw::new("gt911", TouchBus::I2c { port: 0, sda: 19, scl: 20, freq_hz: 400_000, addr: 0x5D }, -1, TouchReset::Pca9557 { addr: 0x18, reset_io: 0, int_io: 1 })
        }),
        backlight: Backlight::Gpio { pin: 2, active_high: true },
        native_usb: false,
        memory: Memory { flash_mb: 4, psram: Some("octal".into()) },
    }
}

/// The 16-bit data lines of the ESP32-S3 boards with a parallel ILI9488 (same on the Elecrow terminal and the Makerfabs board).
const ILI9488_PARALLEL_DATA: [i32; 16] = [47, 21, 14, 13, 12, 11, 10, 9, 3, 8, 16, 15, 7, 6, 5, 4];

/// Elecrow CrowPanel ESP Terminal 3.5" (DLC35010R, the parallel version): ESP32-S3, ILI9488 on a 16-bit 8080 bus, FT6236.
/// The controller reports portrait coordinates (320 × 480): swapped and mirrored to match the landscape screen.
/// Source: Elecrow's example code (github.com/Elecrow-RD/esp32-terminal).
fn esp_terminal_35() -> Hw {
    Hw {
        mcu: "esp32s3".into(),
        display: DisplayHw {
            flip: true,
            ..DisplayHw::new("ili9488", 480, 320, Bus::I80(I80Bus { wr: 18, rd: 48, dc: 45, cs: -1, rst: -1, data: ILI9488_PARALLEL_DATA.to_vec(), freq_hz: 20_000_000 }))
        },
        touch: Some(TouchHw { swap_xy: true, mirror_x: true, ..TouchHw::new("ft6236", TouchBus::I2c { port: 0, sda: 38, scl: 39, freq_hz: 400_000, addr: 0x38 }, -1, TouchReset::None) }),
        backlight: Backlight::Gpio { pin: 46, active_high: true },
        native_usb: false,
        memory: Memory { flash_mb: 16, psram: Some("octal".into()) },
    }
}

/// Makerfabs MaTouch ESP32-S3 Parallel TFT 3.5" (ESP32S335D): the same wiring as the Elecrow terminal, but the data/command
/// line is GPIO 17, the chip select GPIO 46 and the backlight GPIO 45.
/// Source: Makerfabs' example code (github.com/Makerfabs/Makerfabs-ESP32-S3-Parallel-TFT-with-Touch).
fn matouch_35_parallel() -> Hw {
    Hw {
        mcu: "esp32s3".into(),
        display: DisplayHw {
            flip: true,
            ..DisplayHw::new("ili9488", 480, 320, Bus::I80(I80Bus { wr: 18, rd: 48, dc: 17, cs: 46, rst: -1, data: ILI9488_PARALLEL_DATA.to_vec(), freq_hz: 20_000_000 }))
        },
        touch: Some(TouchHw { swap_xy: true, mirror_x: true, ..TouchHw::new("ft6236", TouchBus::I2c { port: 0, sda: 38, scl: 39, freq_hz: 400_000, addr: 0x38 }, -1, TouchReset::None) }),
        backlight: Backlight::Gpio { pin: 45, active_high: true },
        native_usb: false,
        memory: Memory { flash_mb: 16, psram: Some("octal".into()) },
    }
}

/// Makerfabs MaTouch ESP32-S3 Parallel TFT 7.0" (800 × 480): ESP32-S3, 16-bit RGB panel, GT911 touch with a reset pin on GPIO 38,
/// backlight dimmed with PWM on GPIO 10 (active low).
/// Source: Makerfabs' LovyanGFX example (github.com/Makerfabs/ESP32-S3-Parallel-TFT-with-Touch-7inch).
fn matouch_7_parallel() -> Hw {
    Hw {
        mcu: "esp32s3".into(),
        display: DisplayHw::new(
            "rgb16",
            800,
            480,
            Bus::Rgb16(RgbBus {
                de: 40,
                vsync: 41,
                hsync: 39,
                pclk: 42,
                data: [8, 3, 46, 9, 1, 5, 6, 7, 15, 16, 4, 45, 48, 47, 21, 14],
                pclk_hz: 16_000_000,
                hsync_pulse: 4,
                hsync_back: 16,
                hsync_front: 80,
                vsync_pulse: 4,
                vsync_back: 4,
                vsync_front: 22,
                pclk_active_neg: true,
                pclk_idle_high: true,
                de_idle_high: false,
                hsync_idle_low: false,
                vsync_idle_low: false,
                init_spi: None,
            }),
        ),
        touch: Some(TouchHw::new("gt911", TouchBus::I2c { port: 0, sda: 17, scl: 18, freq_hz: 400_000, addr: 0x5D }, -1, TouchReset::Pin { pin: 38 })),
        backlight: Backlight::Pwm { pin: 10, active_high: false },
        native_usb: false,
        memory: Memory { flash_mb: 16, psram: Some("octal".into()) },
    }
}

/// Makerfabs MaTouch 1.9" TFT Breakout (MA1989BRK): ESP32-S3, 170 × 320 ST7789V2 on an 8-bit 8080 bus (landscape: 320 × 170),
/// CST816D touch with its reset on GPIO 21, backlight on GPIO 38. The panel starts 35 pixels into the controller's memory.
/// Source: Makerfabs' example code (github.com/Makerfabs/MaTouch-1.9inch-TFT-Breakout).
fn matouch_19_breakout() -> Hw {
    Hw {
        mcu: "esp32s3".into(),
        display: DisplayHw {
            invert: true,
            gap_x: 35,
            ..DisplayHw::new("st7789", 320, 170, Bus::I80(I80Bus { wr: 8, rd: 9, dc: 7, cs: 6, rst: 1, data: vec![39, 40, 41, 42, 45, 46, 47, 48], freq_hz: 16_000_000 }))
        },
        // the controller's X axis (150 steps) runs across the short side of the screen, its Y axis (320 steps) along the long one
        touch: Some(TouchHw {
            swap_xy: true,
            mirror_y: true,
            raw_x_max: 150,
            raw_y_max: 320,
            ..TouchHw::new("cst816", TouchBus::I2c { port: 0, sda: 18, scl: 17, freq_hz: 400_000, addr: 0x15 }, 16, TouchReset::Pin { pin: 21 })
        }),
        backlight: Backlight::Pwm { pin: 38, active_high: true },
        native_usb: true,
        memory: Memory { flash_mb: 16, psram: Some("octal".into()) },
    }
}

/// Makerfabs MaTouch ESP32-S3 Parallel TFT 4.0" (E32S3RGB40): ESP32-S3, 480 × 480 ST7701S RGB panel set up over a 3-wire SPI,
/// GT911 touch (reset on GPIO 38), backlight with PWM on GPIO 44. Start-up sequence: type 1 of the GFX Library for Arduino.
/// Source: Makerfabs' example code and the GFX Library for Arduino's device list.
fn matouch_4_st7701() -> Hw {
    Hw {
        mcu: "esp32s3".into(),
        display: DisplayHw {
            init: "type1".into(),
            ..DisplayHw::new(
                "st7701",
                480,
                480,
                Bus::Rgb16(RgbBus {
                    de: 45,
                    vsync: 4,
                    hsync: 5,
                    pclk: 21,
                    data: [6, 7, 15, 16, 8, 0, 9, 14, 47, 48, 3, 39, 40, 41, 42, 2],
                    pclk_hz: 12_000_000,
                    hsync_pulse: 8,
                    hsync_back: 50,
                    hsync_front: 10,
                    vsync_pulse: 8,
                    vsync_back: 20,
                    vsync_front: 10,
                    pclk_active_neg: false,
                    pclk_idle_high: false,
                    de_idle_high: false,
                    hsync_idle_low: false,
                    vsync_idle_low: false,
                    init_spi: Some(ThreeWireSpi { cs: 1, sclk: 12, mosi: 11 }),
                }),
            )
        },
        touch: Some(TouchHw::new("gt911", TouchBus::I2c { port: 0, sda: 17, scl: 18, freq_hz: 400_000, addr: 0x5D }, -1, TouchReset::Pin { pin: 38 })),
        backlight: Backlight::Pwm { pin: 44, active_high: true },
        native_usb: false,
        memory: Memory { flash_mb: 16, psram: Some("octal".into()) },
    }
}

/// Makerfabs MaTouch ESP32-S3 Rotary IPS 2.1" (ST7701): round 480 × 480 ST7701S RGB panel set up over a 3-wire SPI (start-up
/// sequence type 5, BGR), CST826 touch at 0x15, backlight GPIO 38.
/// Source: Makerfabs' example code (github.com/Makerfabs/MaTouch-ESP32-S3-Rotary-IPS-Display-with-Touch-2.1-ST7701).
fn matouch_rotary_21() -> Hw {
    Hw {
        mcu: "esp32s3".into(),
        display: DisplayHw {
            init: "type5".into(),
            ..DisplayHw::new(
                "st7701",
                480,
                480,
                Bus::Rgb16(RgbBus {
                    de: 2,
                    vsync: 42,
                    hsync: 3,
                    pclk: 45,
                    data: [4, 41, 5, 40, 6, 39, 7, 47, 8, 48, 9, 11, 15, 12, 16, 21],
                    pclk_hz: 12_000_000,
                    hsync_pulse: 8,
                    hsync_back: 50,
                    hsync_front: 10,
                    vsync_pulse: 8,
                    vsync_back: 20,
                    vsync_front: 10,
                    pclk_active_neg: false,
                    pclk_idle_high: false,
                    de_idle_high: false,
                    hsync_idle_low: false,
                    vsync_idle_low: false,
                    init_spi: Some(ThreeWireSpi { cs: 1, sclk: 46, mosi: 0 }),
                }),
            )
        },
        touch: Some(TouchHw::new("cst816", TouchBus::I2c { port: 0, sda: 17, scl: 18, freq_hz: 400_000, addr: 0x15 }, -1, TouchReset::None)),
        backlight: Backlight::Gpio { pin: 38, active_high: true },
        native_usb: true,
        memory: Memory { flash_mb: 16, psram: Some("octal".into()) },
    }
}

/// Makerfabs MaTouch ESP32-S3 AMOLED 1.8" (FT3168): 368 × 448 SH8601 over QSPI, FT3168 touch, panel power on GPIO 9, brightness
/// set through the display controller.
/// Source: Makerfabs' example code (github.com/Makerfabs/MaTouch-ESP32-S3-AMOLED-with-Touch-1.8-FT3168).
fn matouch_amoled_18() -> Hw {
    Hw {
        mcu: "esp32s3".into(),
        display: DisplayHw::new("sh8601", 368, 448, Bus::Qspi(QspiBus { cs: 4, sclk: 5, data: [7, 10, 11, 12], rst: 40, freq_hz: 0 })),
        touch: Some(TouchHw::new("ft6236", TouchBus::I2c { port: 0, sda: 2, scl: 1, freq_hz: 400_000, addr: 0x38 }, 13, TouchReset::None)),
        backlight: Backlight::Controller { enable_pin: 9 },
        native_usb: true,
        memory: Memory { flash_mb: 16, psram: Some("octal".into()) },
    }
}

/// The wiring of both CrowPanel Pico displays: the display and the XPT2046 touch controller share SPI1; the backlight is GP18.
fn crowpanel_pico(driver: &str, w: u32, h: u32, spi_hz: u32, calibration: [u16; 5]) -> Hw {
    Hw {
        mcu: "rp2040".into(),
        display: DisplayHw::new(driver, w, h, Bus::Spi(SpiBus { sclk: 10, mosi: 11, miso: 12, cs: 9, dc: 8, rst: 15, freq_hz: spi_hz, host: 1 })),
        touch: Some(TouchHw { calibration: Some(calibration), ..TouchHw::new("xpt2046", TouchBus::Spi { cs: 16, freq_hz: 2_500_000 }, -1, TouchReset::None) }),
        backlight: Backlight::Gpio { pin: 18, active_high: true },
        native_usb: false,
        memory: Memory { flash_mb: 2, psram: None },
    }
}

/// Elecrow CrowPanel Pico Display 2.4" (DIS09024P): RP2040, ILI9341 on SPI1, XPT2046 resistive touch.
/// Source: Elecrow's course files (github.com/Elecrow-RD/CrowPanel-Pico-Display-Course-File).
fn crowpanel_pico_24() -> Hw {
    crowpanel_pico("ili9341", 320, 240, 27_000_000, [412, 3388, 380, 3303, 3])
}

/// Elecrow CrowPanel Pico Display 3.5" (DIS01135P): RP2040, ILI9488 on SPI1, XPT2046 resistive touch.
/// Source: Elecrow's course files (github.com/Elecrow-RD/CrowPanel-Pico-Display-Course-File).
fn crowpanel_pico_35() -> Hw {
    crowpanel_pico("ili9488", 480, 320, 80_000_000, [192, 3590, 335, 3362, 1])
}

/// What the user can adjust on the "New project" screen. Starts from [`Choices::for_board`].
#[derive(Clone, PartialEq, Debug)]
pub struct Choices {
    pub width: u32,
    pub height: u32,
    pub round: bool,
    pub color_format: String,
    pub dpi: u32,
}

impl Choices {
    /// The best defaults for a board.
    pub fn for_board(b: &Board) -> Choices {
        Choices { width: b.width, height: b.height, round: b.round, color_format: b.color_formats[0].to_string(), dpi: b.dpi }
    }
}

/// Apply a board and the user's choices to a project: display settings, screen sizes, export target version.
pub fn apply_board(p: &mut Project, b: &Board, c: &Choices) {
    let (w, h) = if b.custom_size { (c.width.clamp(16, 4096), c.height.clamp(16, 4096)) } else { (b.width, b.height) };
    p.display.width = w;
    p.display.height = h;
    p.display.round = c.round;
    p.display.color_format = c.color_format.clone();
    p.display.dpi = c.dpi.clamp(40, 600);
    p.display.board = if b.custom_size { String::new() } else { b.id.to_string() };
    p.display.device = if b.custom_size { format!("Custom {w}x{h}") } else { b.name.to_string() };
    if !b.custom_size {
        p.export.lvgl_version = b.lvgl_version.to_string();
    }
    for s in p.screens.iter_mut() {
        s.w = Dim::Px(w as i32);
        s.h = Dim::Px(h as i32);
    }
}
