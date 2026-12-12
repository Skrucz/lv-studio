//! Starter projects: a ready-to-build ESP-IDF or Arduino project for a display board, with the display and touch
//! working and the exported UI wired in.
//!
//! The project is *composed* from a hardware description ([`crate::hw::Hw`]): a skeleton folder per framework
//! (`crates/lvs-core/hw_templates/<espidf|arduino>/`, real files that hold everything that does not depend on the
//! board) plus the board-specific parts, generated from the data by [`idf`] (ESP-IDF, `esp_lcd`) or [`arduino`]
//! (LovyanGFX). In skeleton files and file names `{{KEY}}` is replaced by the values listed in [`generate`].
//!
//! Adding a board needs data only. Adding a bus, a driver library or a backlight kind needs a new arm in the
//! generators; every place that has to change returns a clear "not supported yet" error until then. See
//! "Hardware descriptions" in `AGENTS.md`.

mod arduino;
mod idf;
pub mod python;

use include_dir::{include_dir, Dir};

use crate::boards;
use crate::codegen::GeneratedFile;
use crate::hw::*;
use crate::model::{Display, Project};

static TEMPLATES: Dir<'static> = include_dir!("$CARGO_MANIFEST_DIR/hw_templates");

/// The LVGL release the starter projects build against; the UI is exported for it.
pub const STARTER_LVGL: &str = "9.1";

/// What a starter project is made for.
pub struct Target {
    pub hw: Hw,
    /// Catalog board id, empty for a custom hardware description.
    pub board_id: String,
    pub name: String,
    /// Markdown for the README (revisions, quirks).
    pub notes: String,
}

/// The hardware for a project: its own `display.hw` if it has one, else the catalog board (`board_id`, or the
/// project's `display.board` when `board_id` is empty).
pub fn target(board_id: &str, display: &Display) -> Option<Target> {
    if board_id.is_empty() {
        if let Some(hw) = &display.hw {
            // the project's display is the truth for the size
            let mut hw = hw.clone();
            hw.display.width = display.width;
            hw.display.height = display.height;
            let name = if display.device.is_empty() { "Custom hardware".to_string() } else { display.device.clone() };
            return Some(Target { hw, board_id: String::new(), name, notes: String::new() });
        }
    }
    let id = if board_id.is_empty() { display.board.as_str() } else { board_id };
    let b = boards::board(id)?;
    let hw = (b.hardware?)();
    Some(Target { hw, board_id: b.id.to_string(), name: b.name.to_string(), notes: b.starter_notes.to_string() })
}

/// Where a generated project keeps things; also how the project's export settings are pointed at it.
pub struct Manifest {
    /// Where the exported UI goes, relative to the project root.
    pub ui_dir: &'static str,
    /// `export.build_system` for that folder.
    pub build_system: &'static str,
    pub lvgl_component: &'static str,
    pub lvgl_version: &'static str,
}

pub fn manifest(fw: Framework, hw: &Hw) -> Manifest {
    match fw {
        Framework::EspIdf => Manifest { ui_dir: "components/ui", build_system: "esp_idf", lvgl_component: "lvgl__lvgl", lvgl_version: STARTER_LVGL },
        Framework::Arduino => Manifest { ui_dir: "src/ui", build_system: "none", lvgl_component: "", lvgl_version: STARTER_LVGL },
        // the program is the folder you copy to the board, the UI goes into it
        Framework::MicroPython => Manifest { ui_dir: "src", build_system: "none", lvgl_component: "", lvgl_version: python::micropython_lvgl(hw) },
        Framework::CircuitPython => Manifest { ui_dir: "CIRCUITPY", build_system: "none", lvgl_component: "", lvgl_version: python::LVGL_CIRCUITPYTHON },
    }
}

pub struct StarterOutput {
    /// Project files with everything filled in, relative to the project root. Never contains the UI export.
    pub files: Vec<GeneratedFile>,
    /// Where the project file goes, relative to the root.
    pub project_file: String,
    pub manifest: Manifest,
}

/// Can a starter project be generated for this hardware with this framework? `Err` says why not.
pub fn supported(hw: &Hw, fw: Framework) -> Result<(), String> {
    let problems = hw.problems();
    if !problems.is_empty() {
        return Err(problems.join("; "));
    }
    let mcu = mcu(&hw.mcu).ok_or("unknown microcontroller")?;
    if hw.helper_chips().len() > 1 {
        return Err("two different helper chips are not supported yet".into());
    }
    if let Some(kind) = python::Kind::of(fw) {
        return python::check(hw, kind);
    }
    if !mcu.frameworks.contains(&fw) {
        return Err(format!("{} cannot be built with {} here", mcu.name, fw.label()));
    }
    match fw {
        Framework::EspIdf => idf::check(hw),
        Framework::Arduino => arduino::check(hw).map(|_| ()),
        Framework::MicroPython | Framework::CircuitPython => unreachable!("handled above"),
    }
}

/// Frameworks a starter project can be generated for.
pub fn available(hw: &Hw) -> Vec<Framework> {
    Framework::ALL.into_iter().filter(|&f| supported(hw, f).is_ok()).collect()
}

/// A project name as a safe folder / sketch / file name: lower-case letters, digits and `_`, not starting with a digit.
pub fn slug(name: &str) -> String {
    let mut s: String = name.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' }).collect();
    while s.contains("__") {
        s = s.replace("__", "_");
    }
    let s = s.trim_matches('_').to_string();
    if s.is_empty() {
        "my_ui".into()
    } else if s.starts_with(|c: char| c.is_ascii_digit()) {
        format!("ui_{s}")
    } else {
        s
    }
}

/// Make the project's display (and its screens) this size.
pub fn set_size(p: &mut Project, width: u32, height: u32) {
    p.display.width = width;
    p.display.height = height;
    for s in p.screens.iter_mut() {
        s.w = crate::model::Dim::Px(width as i32);
        s.h = crate::model::Dim::Px(height as i32);
    }
}

/// Make the project's display (and its screens) the size the hardware has.
pub fn sync_size(p: &mut Project, hw: &Hw) {
    set_size(p, hw.display.width, hw.display.height);
}

/// Point the project's export settings at the starter project: the folder the UI goes into, build system, LVGL version.
pub fn configure(p: &mut Project, t: &Target, fw: Framework) {
    let m = manifest(fw, &t.hw);
    if p.display.hw.is_none() {
        p.display.board = t.board_id.clone();
    }
    p.export.out_dir = m.ui_dir.to_string();
    p.export.build_system = m.build_system.to_string();
    p.export.lvgl_version = m.lvgl_version.to_string();
    p.export.language = fw.language().into();
    // the project says what it exports, no need to ask on the first export
    p.export.language_chosen = true;
    // the starter has its own `main.py` / `code.py`: the UI export must not write an example next to it
    p.export.example_main = false;
    if !m.lvgl_component.is_empty() {
        p.export.lvgl_component = m.lvgl_component.to_string();
    }
}

/// Replace `{{KEY}}` with its value. One pass: inserted text is not scanned again, unknown keys stay as they are.
/// A line that starts with `{{?FLAG}}` is only kept (without the marker) when the variable `FLAG` is not empty.
pub(crate) fn fill(s: &str, vars: &[(String, String)]) -> String {
    let conditional;
    let s = if s.contains("{{?") {
        let mut kept = String::with_capacity(s.len());
        for line in s.split_inclusive('\n') {
            if let Some(rest) = line.strip_prefix("{{?") {
                if let Some(j) = rest.find("}}") {
                    let on = vars.iter().any(|(k, v)| k == &rest[..j] && !v.is_empty());
                    if on {
                        kept.push_str(&rest[j + 2..]);
                    }
                    continue;
                }
            }
            kept.push_str(line);
        }
        conditional = kept;
        conditional.as_str()
    } else {
        s
    };
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find("{{") {
        out.push_str(&rest[..i]);
        let after = &rest[i + 2..];
        if let Some(j) = after.find("}}") {
            if let Some((_, v)) = vars.iter().find(|(k, _)| k == &after[..j]) {
                out.push_str(v);
                rest = &after[j + 2..];
                continue;
            }
        }
        out.push_str("{{");
        rest = after;
    }
    out.push_str(rest);
    out
}

fn collect(d: &Dir<'static>, root: &str, vars: &[(String, String)], out: &mut Vec<GeneratedFile>) {
    for f in d.files() {
        let rel = f.path().to_string_lossy().replace('\\', "/");
        let rel = rel.strip_prefix(root).unwrap_or(&rel).trim_start_matches('/').to_string();
        let content = match std::str::from_utf8(f.contents()) {
            Ok(t) => fill(t, vars).into_bytes(),
            Err(_) => f.contents().to_vec(),
        };
        out.push(GeneratedFile { path: fill(&rel, vars), content, overwrite: true });
    }
    for sub in d.dirs() {
        collect(sub, root, vars, out);
    }
}

/// What a flavor generator hands back.
pub(crate) struct Built {
    /// Values for the skeleton's `{{KEY}}` placeholders (in addition to the common ones).
    pub vars: Vec<(String, String)>,
    /// A second skeleton folder whose files replace the base skeleton's files of the same path (a flavor's own glue).
    pub overlay: Option<&'static str>,
    /// Files that exist only because of the hardware (pin header, driver configuration).
    pub files: Vec<GeneratedFile>,
}

pub(crate) struct Ctx<'a> {
    pub hw: &'a Hw,
    pub mcu: &'static McuDef,
    pub project: &'a Project,
}

fn size_label(mb: u32) -> String {
    format!("{mb} MB")
}

/// A markdown table summarising the hardware, for the README.
fn summary(t: &Target, mcu: &McuDef) -> String {
    let hw = &t.hw;
    let mut mem = format!("{} flash", size_label(hw.memory.flash_mb));
    if let Some(p) = &hw.memory.psram {
        mem.push_str(&format!(", {} PSRAM", if p == "octal" { "8 MB octal".to_string() } else { format!("{p}") }));
    }
    let dd = display_driver(&hw.display.driver).map(|d| d.name).unwrap_or("?");
    let touch = match &hw.touch {
        Some(tc) => touch_driver(&tc.driver).map(|d| d.name.to_string()).unwrap_or_else(|| tc.driver.clone()),
        None => "none".to_string(),
    };
    let backlight = match &hw.backlight {
        Backlight::None => "always on".to_string(),
        Backlight::Gpio { .. } => "on/off with a GPIO pin".to_string(),
        Backlight::Pwm { .. } => "brightness set with PWM on a GPIO pin".to_string(),
        Backlight::I2cByte { .. } => "brightness set through a helper chip over I2C".to_string(),
        Backlight::Controller { .. } => "AMOLED: brightness set in the display controller".to_string(),
    };
    format!(
        "| | |\n|---|---|\n| Microcontroller | {} ({mem}) |\n| Display | {} × {}, {dd} |\n| Touch | {touch} |\n| Backlight | {backlight} |\n",
        mcu.name, hw.display.width, hw.display.height
    )
}

/// The project files for `fw`, named after the project. Common placeholders: `{{NAME}}` project name, `{{SLUG}}` its
/// folder-safe form, `{{LVGL_VERSION}}`, `{{BOARD}}` board name, `{{BOARD_NOTES}}` the board's README notes,
/// `{{HW_SUMMARY}}` hardware table, `{{DPI}}` the project's pixel density, `{{WIDTH}}` / `{{HEIGHT}}`; the flavor
/// adds its own.
pub fn generate(t: &Target, fw: Framework, p: &Project) -> Result<StarterOutput, String> {
    supported(&t.hw, fw)?;
    let mcu = mcu(&t.hw.mcu).ok_or("unknown microcontroller")?;
    let ctx = Ctx { hw: &t.hw, mcu, project: p };
    let (dir, built) = match fw {
        Framework::EspIdf => (Some("espidf"), idf::build(&ctx)?),
        Framework::Arduino => (Some("arduino"), arduino::build(&ctx)?),
        // Python projects are a handful of generated files, no skeleton folder
        Framework::MicroPython => (None, python::build(&ctx, python::Kind::MicroPython, t)?),
        Framework::CircuitPython => (None, python::build(&ctx, python::Kind::CircuitPython, t)?),
    };
    let slug = slug(&p.name);
    let mut vars: Vec<(String, String)> = vec![
        ("NAME".into(), p.name.clone()),
        ("SLUG".into(), slug.clone()),
        ("LVGL_VERSION".into(), STARTER_LVGL.into()),
        ("BOARD".into(), t.name.clone()),
        ("BOARD_NOTES".into(), t.notes.clone()),
        ("HW_SUMMARY".into(), summary(t, mcu)),
        ("DPI".into(), p.display.dpi.to_string()),
        ("WIDTH".into(), t.hw.display.width.to_string()),
        ("HEIGHT".into(), t.hw.display.height.to_string()),
        // switches for `{{?FLAG}}` lines (and a few README phrases) that depend on the hardware
        ("HAS_TOUCH".into(), if t.hw.touch.is_some() { "1" } else { "" }.into()),
        ("TOUCH_INTRO".into(), if t.hw.touch.is_some() { " and touch panel already work" } else { " already works" }.into()),
        ("TOUCH_TRY".into(), if t.hw.touch.is_some() { " Touch it: buttons react." } else { "" }.into()),
        ("RGB_PANEL".into(), if matches!(t.hw.display.bus, Bus::Rgb16(_)) { "1" } else { "" }.into()),
        ("SPI_PANEL".into(), if matches!(t.hw.display.bus, Bus::Spi(_)) { "1" } else { "" }.into()),
        ("PARALLEL_PANEL".into(), if matches!(t.hw.display.bus, Bus::I80(_)) { "1" } else { "" }.into()),
        ("COLOUR_PANEL".into(), if matches!(t.hw.display.bus, Bus::Spi(_) | Bus::I80(_)) { "1" } else { "" }.into()),
        ("TOUCH_TRANSFORM".into(), if t.hw.touch.as_ref().map(|x| x.needs_transform()).unwrap_or(false) { "1" } else { "" }.into()),
        ("TOUCH_CALIBRATE".into(), if matches!(t.hw.touch.as_ref().map(|x| &x.bus), Some(TouchBus::Spi { .. })) { "1" } else { "" }.into()),
    ];
    vars.extend(built.vars);
    let mut files = vec![];
    if let Some(dir) = dir {
        let d = TEMPLATES.get_dir(dir).ok_or_else(|| format!("template folder `{dir}` is missing"))?;
        collect(d, dir, &vars, &mut files);
    }
    if let Some(over) = built.overlay {
        let od = TEMPLATES.get_dir(over).ok_or_else(|| format!("template folder `{over}` is missing"))?;
        let mut extra = vec![];
        collect(od, over, &vars, &mut extra);
        for f in extra {
            files.retain(|x| x.path != f.path);
            files.push(f);
        }
    }
    for f in built.files {
        files.retain(|x| x.path != f.path);
        files.push(f);
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(StarterOutput { files, project_file: format!("{slug}.lvstudio"), manifest: manifest(fw, &t.hw) })
}

/// What [`create_on_disk`] made.
pub struct Created {
    /// The new project folder (`<parent>/<slug>`).
    pub dir: std::path::PathBuf,
    /// The project file inside it.
    pub project_path: std::path::PathBuf,
    /// Where the UI was exported.
    pub ui_dir: std::path::PathBuf,
    pub template_files: usize,
    pub ui_files: usize,
    pub warnings: Vec<String>,
}

/// Create the starter project in a new folder `<parent>/<slug of the project name>`: the generated project, the
/// project file (the session now points at it) and the exported UI. Refuses to touch an existing, non-empty folder.
pub fn create_on_disk(session: &mut crate::session::Session, t: &Target, fw: Framework, parent: &std::path::Path) -> Result<Created, String> {
    let dir = parent.join(slug(&session.project.name));
    if crate::vfs::dir_has_entries(&dir) {
        return Err(format!("{} already exists and is not empty. Rename the project or choose another location.", dir.display()));
    }
    // generate first: nothing is written when the hardware is not supported
    let mut project = session.project.clone();
    configure(&mut project, t, fw);
    let out = generate(t, fw, &project)?;
    configure(&mut session.project, t, fw);
    let template_files = crate::codegen::write_files(&out.files, &dir)?.len();
    let project_path = dir.join(&out.project_file);
    let old_dir = session.project_dir();
    let failed = crate::assets::relocate(&mut session.project, old_dir.as_deref(), &dir);
    session.save_as(&project_path)?;
    let ui_dir = session.project.export.resolved_dir(Some(&dir)).unwrap_or_else(|| dir.join(out.manifest.ui_dir));
    let (files, mut warnings) = crate::codegen::generate(&session.project, Some(&dir))?;
    let ui_files = crate::codegen::write_files(&files, &ui_dir)?.len();
    for n in failed {
        warnings.push(format!("could not copy asset `{n}` into the new project"));
    }
    Ok(Created { dir, project_path, ui_dir, template_files, ui_files, warnings })
}

/// The pin / timing header both flavors include (`board_pins.h`): every number a user may want to adjust.
pub(crate) fn pins_header(hw: &Hw) -> String {
    let mut s = String::new();
    s.push_str("/*\n * Wiring and timing of the display and touch panel. Generated by LV Studio from the board's hardware description.\n * Change a number here if your board is wired differently.\n */\n#pragma once\n\n");
    match &hw.display.bus {
        Bus::Rgb16(b) => {
            s.push_str("/* ---- RGB parallel LCD (16 bit, RGB565) ---- */\n");
            s.push_str(&format!("#define LCD_PIN_DE      {}\n#define LCD_PIN_VSYNC   {}\n#define LCD_PIN_HSYNC   {}\n#define LCD_PIN_PCLK    {}\n", b.de, b.vsync, b.hsync, b.pclk));
            s.push_str("/* Data lines: B0..B4, G0..G5, R0..R4 */\n");
            for (i, p) in b.data.iter().enumerate() {
                s.push_str(&format!("#define LCD_PIN_D{i:<2}    {p}\n"));
            }
            let list: Vec<String> = b.data.iter().map(|p| p.to_string()).collect();
            s.push_str(&format!("#define LCD_PINS_DATA   {}\n\n", list.join(", ")));
            s.push_str(&format!(
                "#define LCD_PIXEL_CLOCK_HZ   ({}UL)\n#define LCD_HSYNC_PULSE      {}\n#define LCD_HSYNC_BACK       {}\n#define LCD_HSYNC_FRONT      {}\n#define LCD_VSYNC_PULSE      {}\n#define LCD_VSYNC_BACK       {}\n#define LCD_VSYNC_FRONT      {}\n#define LCD_PCLK_ACTIVE_NEG  {}\n#define LCD_PCLK_IDLE_HIGH   {}\n#define LCD_DE_IDLE_HIGH     {}\n#define LCD_HSYNC_IDLE_LOW   {}\n#define LCD_VSYNC_IDLE_LOW   {}\n",
                b.pclk_hz, b.hsync_pulse, b.hsync_back, b.hsync_front, b.vsync_pulse, b.vsync_back, b.vsync_front, b.pclk_active_neg as u8, b.pclk_idle_high as u8, b.de_idle_high as u8, b.hsync_idle_low as u8, b.vsync_idle_low as u8
            ));
            if let Some(sp) = &b.init_spi {
                s.push_str(&format!(
                    "\n/* The panel's controller is set up over a 3-wire SPI before the picture starts */\n#define LCD_SPI3_CS     {}\n#define LCD_SPI3_SCLK   {}\n#define LCD_SPI3_MOSI   {}\n#define LCD_FLIP        {}  /* 1: the screen is turned by 180 degrees (picture upside down? flip this) */\n",
                    sp.cs, sp.sclk, sp.mosi, hw.display.flip as u8
                ));
            }
        }
        Bus::Qspi(b) => {
            s.push_str("/* ---- QSPI display (one clock, four data lines) ---- */\n");
            s.push_str(&format!(
                "#define LCD_PIN_CS     {}\n#define LCD_PIN_SCLK   {}\n#define LCD_PIN_D0     {}  /* also called SDIO0 */\n#define LCD_PIN_D1     {}\n#define LCD_PIN_D2     {}\n#define LCD_PIN_D3     {}\n#define LCD_PIN_RST    {}\n#define LCD_BUS_HZ     ({}UL)  /* 0: the library's default speed */\n#define LCD_FLIP       {}  /* 1: the screen is turned by 180 degrees (picture upside down? flip this) */\n",
                b.cs, b.sclk, b.data[0], b.data[1], b.data[2], b.data[3], b.rst, b.freq_hz, hw.display.flip as u8
            ));
        }
        Bus::I80(b) => {
            s.push_str(&format!("/* ---- 8080 parallel display ({} data lines) ---- */\n", b.data.len()));
            s.push_str(&format!("#define LCD_PIN_WR     {}\n#define LCD_PIN_RD     {}\n#define LCD_PIN_DC     {}  /* also called RS */\n#define LCD_PIN_CS     {}\n#define LCD_PIN_RST    {}\n", b.wr, b.rd, b.dc, b.cs, b.rst));
            for (i, p) in b.data.iter().enumerate() {
                s.push_str(&format!("#define LCD_PIN_D{i:<2}    {p}\n"));
            }
            s.push_str(&format!("#define LCD_BUS_HZ     ({}UL)  /* write clock */\n", b.freq_hz));
            display_flags(&mut s, hw);
        }
        Bus::Spi(b) => {
            s.push_str("/* ---- SPI display ---- */\n");
            s.push_str(&format!(
                "#define LCD_SPI_HOST   {}  /* 0 = the first SPI controller you may use (SPI2 on the ESP32 family) */\n#define LCD_PIN_SCLK   {}\n#define LCD_PIN_MOSI   {}\n#define LCD_PIN_MISO   {}\n#define LCD_PIN_CS     {}\n#define LCD_PIN_DC     {}\n#define LCD_PIN_RST    {}\n#define LCD_SPI_HZ     ({}UL)\n",
                b.host, b.sclk, b.mosi, b.miso, b.cs, b.dc, b.rst, b.freq_hz
            ));
            display_flags(&mut s, hw);
        }
    }
    if let Some(t) = &hw.touch {
        s.push_str("\n/* ---- touch controller ---- */\n");
        match &t.bus {
            TouchBus::I2c { port, sda, scl, freq_hz, addr } => {
                s.push_str(&format!("#define I2C_PORT        {port}\n#define I2C_PIN_SDA     {sda}\n#define I2C_PIN_SCL     {scl}\n#define I2C_SPEED_HZ    {freq_hz}\n#define TOUCH_I2C_ADDR  0x{addr:02X}\n"));
            }
            TouchBus::Spi { cs, freq_hz } => {
                s.push_str(&format!("#define TOUCH_PIN_CS    {cs}\n#define TOUCH_SPI_HZ    {freq_hz}\n"));
            }
        }
        s.push_str(&format!("#define TOUCH_PIN_INT   {}\n", t.int_pin));
        if let TouchReset::Pin { pin } = &t.reset {
            s.push_str(&format!("#define TOUCH_PIN_RST   {pin}\n"));
        }
        if let TouchReset::Pca9557 { addr, reset_io, int_io } = &t.reset {
            s.push_str(&format!(
                "\n/* PCA9557 I/O expander on the I2C bus: it resets the touch controller */\n#define EXPANDER_I2C_ADDR   0x{addr:02X}\n#define EXPANDER_TOUCH_RESET_IO  {reset_io}  /* expander pin wired to the touch controller's reset */\n#define EXPANDER_TOUCH_INT_IO    {int_io}  /* expander pin wired to its interrupt output */\n"
            ));
        }
        if t.needs_transform() {
            s.push_str(&format!(
                "\n/* The controller's coordinates are converted to screen coordinates like this: first X and Y are swapped (if\n * TOUCH_SWAP_XY), then the raw range is stretched to the screen, then an axis is mirrored (if TOUCH_MIRROR_*).\n * Touching the wrong place on the screen? Try flipping these. */\n#define TOUCH_SWAP_XY      {}\n#define TOUCH_MIRROR_X     {}\n#define TOUCH_MIRROR_Y     {}\n#define TOUCH_RAW_X_MAX    {}  /* range of the controller's X values, before the swap */\n#define TOUCH_RAW_Y_MAX    {}\n",
                t.swap_xy as u8,
                t.mirror_x as u8,
                t.mirror_y as u8,
                if t.raw_x_max != 0 { t.raw_x_max } else if t.swap_xy { hw.display.height } else { hw.display.width },
                if t.raw_y_max != 0 { t.raw_y_max } else if t.swap_xy { hw.display.width } else { hw.display.height },
            ));
        }
    }
    let helper = hw.helper_chips();
    if let Some(addr) = helper.first() {
        s.push_str("\n/* ---- helper chip on the I2C bus (backlight and/or touch reset) ---- */\n");
        s.push_str(&format!("#define HELPER_I2C_ADDR  0x{addr:02X}\n"));
        if let Backlight::I2cByte { full, dimmest, off, .. } = &hw.backlight {
            s.push_str(&format!("#define BACKLIGHT_FULL     {full}  /* byte for full brightness */\n#define BACKLIGHT_DIMMEST  {dimmest}  /* byte for the dimmest setting */\n#define BACKLIGHT_OFF      {off}  /* byte that switches the backlight off */\n"));
        }
        if let Some(TouchHw { reset: TouchReset::I2cByte { value, int_pin, .. }, .. }) = &hw.touch {
            s.push_str(&format!("#define HELPER_TOUCH_RESET_VALUE    {value}  /* byte that resets the touch controller */\n#define HELPER_TOUCH_RESET_INT_PIN  {int_pin}  /* pin held low during the reset (-1: none) */\n"));
        }
    }
    if let Backlight::Controller { enable_pin } = &hw.backlight {
        s.push_str(&format!("\n/* ---- display power ---- */\n#define DISPLAY_ENABLE_PIN  {enable_pin}  /* held high while the display is used (-1: none); brightness is set through the controller */\n"));
    }
    if let Backlight::Gpio { pin, active_high } | Backlight::Pwm { pin, active_high } = &hw.backlight {
        s.push_str(&format!("\n/* ---- backlight ---- */\n#define BACKLIGHT_PIN          {pin}\n#define BACKLIGHT_ACTIVE_HIGH  {}\n", *active_high as u8));
    }
    s
}

/// Colour and orientation switches of a non-RGB display, for `board_pins.h`.
fn display_flags(s: &mut String, hw: &Hw) {
    s.push_str(&format!(
        "#define LCD_INVERT     {}  /* 1: the panel shows inverted colours unless told otherwise (wrong colours? flip this) */\n#define LCD_BGR        {}  /* 1: red and blue are swapped (blue where red should be? flip this) */\n#define LCD_FLIP       {}  /* 1: the screen is turned by 180 degrees (picture upside down? flip this) */\n#define LCD_GAP_X      {}  /* where the visible area starts inside the controller's memory */\n#define LCD_GAP_Y      {}\n",
        hw.display.invert as u8, hw.display.bgr as u8, hw.display.flip as u8, hw.display.gap_x, hw.display.gap_y
    ));
}

/// C code that converts the touch controller's raw coordinates `x`, `y` (variables of type `int32_t` that already
/// hold them) to screen coordinates, using the `TOUCH_*` switches of `board_pins.h`. Empty when no conversion is needed.
pub(crate) fn touch_transform_code(hw: &Hw, indent: &str) -> String {
    let Some(t) = &hw.touch else { return String::new() };
    if !t.needs_transform() {
        return String::new();
    }
    let lines = [
        "#if TOUCH_SWAP_XY",
        "{ int32_t t = x; x = y; y = t; }",
        "x = x * DISPLAY_WIDTH / TOUCH_RAW_Y_MAX;",
        "y = y * DISPLAY_HEIGHT / TOUCH_RAW_X_MAX;",
        "#else",
        "x = x * DISPLAY_WIDTH / TOUCH_RAW_X_MAX;",
        "y = y * DISPLAY_HEIGHT / TOUCH_RAW_Y_MAX;",
        "#endif",
        "#if TOUCH_MIRROR_X",
        "x = DISPLAY_WIDTH - 1 - x;",
        "#endif",
        "#if TOUCH_MIRROR_Y",
        "y = DISPLAY_HEIGHT - 1 - y;",
        "#endif",
        "if (x < 0) {",
        "    x = 0;",
        "} else if (x >= DISPLAY_WIDTH) {",
        "    x = DISPLAY_WIDTH - 1;",
        "}",
        "if (y < 0) {",
        "    y = 0;",
        "} else if (y >= DISPLAY_HEIGHT) {",
        "    y = DISPLAY_HEIGHT - 1;",
        "}",
    ];
    lines.iter().map(|l| if l.starts_with('#') { format!("{l}\n") } else { format!("{indent}{l}\n") }).collect()
}

/// Checks shared by the flavors: helper chips live on the touch controller's I2C bus.
pub(crate) fn check_helper_bus(hw: &Hw) -> Result<(), String> {
    let touch_i2c = matches!(hw.touch.as_ref().map(|t| &t.bus), Some(TouchBus::I2c { .. }));
    if !hw.helper_chips().is_empty() && !touch_i2c {
        return Err("a helper chip is reached over the touch controller's I2C bus, so the board needs an I2C touch controller (not supported otherwise yet)".into());
    }
    if matches!(hw.touch.as_ref().map(|t| &t.reset), Some(TouchReset::Pca9557 { .. })) && !touch_i2c {
        return Err("the PCA9557 expander is reached over the touch controller's I2C bus, so the board needs an I2C touch controller".into());
    }
    Ok(())
}

/// Used by tests: every catalog board that has hardware generates for every framework it supports.
pub fn check_all() -> Result<(), String> {
    for b in boards::BOARDS {
        let Some(hw) = b.hardware else { continue };
        let hw = hw();
        let probs = hw.problems();
        if !probs.is_empty() {
            return Err(format!("{}: {}", b.id, probs.join("; ")));
        }
        let t = target(b.id, &Display::default()).ok_or("target")?;
        let avail = available(&t.hw);
        if avail.is_empty() {
            return Err(format!("{}: no framework can generate a starter project", b.id));
        }
        for fw in avail {
            let mut p = crate::templates::blank("Check", t.hw.display.width, t.hw.display.height);
            configure(&mut p, &t, fw);
            let out = generate(&t, fw, &p)?;
            if !out.files.iter().any(|f| f.path.eq_ignore_ascii_case("readme.md")) {
                return Err(format!("{} / {}: README.md is missing", b.id, fw.label()));
            }
        }
    }
    Ok(())
}
