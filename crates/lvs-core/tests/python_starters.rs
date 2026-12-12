//! MicroPython and CircuitPython starter projects (`board_project::python`).
//!
//! The always-on tests check which boards get a starter project (and why the others do not), the generated files, that
//! the Python is valid, and that a starter written to disk exports its UI into the right place. One more test checks the
//! generated `board_setup.py` / `board_config.py` against the real libraries; it runs when their sources are given and is
//! skipped (with a message) otherwise:
//!
//! * `LVS_LVGL_MICROPYTHON_SRC=<a clone of lvgl-micropython/lvgl_micropython>`
//! * `LVS_LV_MICROPYTHON_SRC=<a clone of lvgl/lv_micropython>` (with its `user_modules/lv_binding_micropython`)
//! * `LVS_OMNIPYTHON_SRC=<a clone of PyDevices/omnipython>` and `LVS_CP_STUBS=<the unpacked circuitpython-stubs>`
//!
//! It parses the generated file and compares every keyword argument of every call to the library's own signature.

use std::path::{Path, PathBuf};
use std::process::Command;

use lvs_core::hw::Framework;
use lvs_core::{board_project, boards, templates, Display, Project};

fn target(id: &str) -> board_project::Target {
    board_project::target(id, &Display::default()).unwrap_or_else(|| panic!("no board {id}"))
}

fn starter(id: &str, fw: Framework) -> board_project::StarterOutput {
    let t = target(id);
    let mut p = templates::blank("Demo", t.hw.display.width, t.hw.display.height);
    board_project::configure(&mut p, &t, fw);
    board_project::generate(&t, fw, &p).unwrap_or_else(|e| panic!("{id} {}: {e}", fw.label()))
}

fn file(out: &board_project::StarterOutput, path: &str) -> String {
    out.files.iter().find(|f| f.path == path).unwrap_or_else(|| panic!("no {path}: {:?}", out.files.iter().map(|f| &f.path).collect::<Vec<_>>())).as_str()
}

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("lvs-python-starters-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// (board id, MicroPython offered, CircuitPython offered)
const EXPECTED: &[(&str, bool, bool)] = &[
    ("elecrow-crowpanel-advance-7", true, true),
    ("elecrow-crowpanel-5", true, false),
    ("elecrow-esp-terminal-35", true, false),
    ("elecrow-pico-display-24", true, false),
    ("elecrow-pico-display-35", false, false),
    ("makerfabs-matouch-35-parallel", true, false),
    ("makerfabs-matouch-7-parallel", true, true),
    ("makerfabs-matouch-4-st7701", true, false),
    ("makerfabs-matouch-19-breakout", true, false),
    ("makerfabs-matouch-rotary-21", true, false),
    ("makerfabs-matouch-amoled-18", false, false),
    ("waveshare-esp32-c6-lcd-1-3", true, false),
];

#[test]
fn python_starters_follow_the_libraries() {
    for (id, mp, cp) in EXPECTED {
        let hw = target(id).hw;
        assert_eq!(board_project::supported(&hw, Framework::MicroPython).is_ok(), *mp, "{id} MicroPython: {:?}", board_project::supported(&hw, Framework::MicroPython));
        assert_eq!(board_project::supported(&hw, Framework::CircuitPython).is_ok(), *cp, "{id} CircuitPython: {:?}", board_project::supported(&hw, Framework::CircuitPython));
    }
    // every catalog board is in the table
    for b in boards::BOARDS.iter().filter(|b| b.hardware.is_some()) {
        assert!(EXPECTED.iter().any(|(id, _, _)| *id == b.id), "{} is missing from the table", b.id);
    }
}

#[test]
fn a_board_without_a_library_says_why() {
    let why = |id: &str, fw: Framework| board_project::supported(&target(id).hw, fw).unwrap_err();
    assert!(why("makerfabs-matouch-amoled-18", Framework::MicroPython).contains("SH8601"), "{}", why("makerfabs-matouch-amoled-18", Framework::MicroPython));
    assert!(why("elecrow-pico-display-35", Framework::MicroPython).contains("ILI9488"));
    assert!(why("elecrow-crowpanel-5", Framework::CircuitPython).contains("16 MB"));
    assert!(why("elecrow-esp-terminal-35", Framework::CircuitPython).contains("8 bits"));
    assert!(why("waveshare-esp32-c6-lcd-1-3", Framework::CircuitPython).contains("ESP32-S3"));
    assert!(why("makerfabs-matouch-4-st7701", Framework::CircuitPython).contains("ST7701"));
}

#[test]
fn micropython_starter_files() {
    let out = starter("makerfabs-matouch-7-parallel", Framework::MicroPython);
    let paths: Vec<&str> = out.files.iter().map(|f| f.path.as_str()).collect();
    for f in ["src/board_setup.py", "src/main.py", "build-firmware.sh", "README.md"] {
        assert!(paths.contains(&f), "{f}: {paths:?}");
    }
    assert_eq!(out.manifest.ui_dir, "src");
    assert_eq!(out.manifest.lvgl_version, "9.4");
    let board = file(&out, "src/board_setup.py");
    assert!(board.contains("lcd_bus.RGBBus(") && board.contains("rgb_display.RGBDisplay(") && board.contains("gt911.GT911("), "{board}");
    assert!(board.contains("PIN_TOUCH_RST = 38"), "the touch reset pin comes from the description:\n{board}");
    // an active-low PWM backlight is inverted by the program, not left to the library
    assert!(board.contains("BACKLIGHT_ACTIVE_HIGH = False") && board.contains("65535 - duty"));
    let build = file(&out, "build-firmware.sh");
    assert!(build.contains("DISPLAY=rgb_display") && build.contains("INDEV=gt911") && build.contains("BOARD_VARIANT=SPIRAM_OCT") && build.contains("--flash-size=16"), "{build}");
    assert!(file(&out, "src/main.py").contains("TaskHandler"));
    assert!(file(&out, "README.md").contains("lvgl_micropython") && file(&out, "README.md").contains("not been run on the real board"));
    // a pin in the description reaches the Python
    let mut t = target("makerfabs-matouch-7-parallel");
    if let lvs_core::hw::Bus::Rgb16(b) = &mut t.hw.display.bus {
        b.de = 5;
    }
    let mut p = templates::blank("Demo", 800, 480);
    board_project::configure(&mut p, &t, Framework::MicroPython);
    let out = board_project::generate(&t, Framework::MicroPython, &p).unwrap();
    assert!(file(&out, "src/board_setup.py").contains("PIN_DE = 5\n"));
}

#[test]
fn micropython_starter_rotates_a_portrait_panel() {
    // ILI9488 on a 16-bit 8080 bus: the controller is 320 x 480, the UI 480 x 320
    let out = starter("elecrow-esp-terminal-35", Framework::MicroPython);
    let board = file(&out, "src/board_setup.py");
    assert!(board.contains("WIDTH = 320") && board.contains("HEIGHT = 480"), "{board}");
    assert!(board.contains("ROTATION = lv.DISPLAY_ROTATION._270"), "the terminal's panel is mounted flipped:\n{board}");
    assert!(board.contains("lcd_bus.I80Bus(") && board.contains("data15=PINS_DATA[15]"));
    // a 16-bit bus sends whole words: no byte swap
    assert!(!board.contains("rgb565_byte_swap"), "{board}");
    assert!(file(&out, "build-firmware.sh").contains("INDEV=ft6x36"));
    // an SPI panel swaps the bytes, and counts its SPI host from the first free one
    let spi = starter("waveshare-esp32-c6-lcd-1-3", Framework::MicroPython);
    let board = file(&spi, "src/board_setup.py");
    assert!(board.contains("rgb565_byte_swap=True") && board.contains("SPI_HOST = 1"), "{board}");
    assert!(file(&spi, "build-firmware.sh").contains("BOARD=ESP32_GENERIC_C6"));
    // the C6 board's only USB port is the chip's own: the REPL goes there, not to UART pins nothing is connected to
    let sh = file(&spi, "build-firmware.sh");
    assert!(sh.contains("--enable-jtag-repl=y") && sh.contains("--enable-uart-repl=n"), "{sh}");
    // a board with a USB-to-serial chip keeps its REPL on the UART
    let uart = file(&starter("makerfabs-matouch-7-parallel", Framework::MicroPython), "build-firmware.sh");
    assert!(uart.contains("--enable-uart-repl=y") && uart.contains("--enable-jtag-repl=n"), "{uart}");
    // the README says what to do when the port stays silent (ModemManager, the port names, permissions)
    let readme = file(&spi, "README.md");
    assert!(readme.contains("Trouble connecting") && readme.contains("ModemManager") && readme.contains("/dev/ttyACM0"), "{readme}");
    assert!(!file(&spi, "README.md").contains("PORT=/dev/ttyUSB0"));
    assert!(board.contains("touch = None"));
    // The draw buffers are allocated by the program, before the driver: on the real C6 the driver's own allocation raised
    // "bad typecode" or crashed (found on hardware), while buffers allocated first worked every time.
    assert!(board.contains("buffer1 = bus.allocate_framebuffer(size, flags)") && board.contains("frame_buffer1=buffer1,"), "{board}");
    assert!(board.contains("frame_buffer2=buffer2,"), "{board}");
    let first = |needle: &str| board.find(needle).unwrap_or_else(|| panic!("{needle} missing:\n{board}"));
    assert!(first("allocate_framebuffer") < first("st7789.ST7789("), "{board}");
    // inverted colours go through the library's own method (there is no `invert_colors`)
    assert!(board.contains("display.set_color_inversion(True)") && !board.contains("invert_colors"), "{board}");
}

#[test]
fn micropython_starter_for_the_pico_uses_the_official_drivers() {
    let out = starter("elecrow-pico-display-24", Framework::MicroPython);
    assert_eq!(out.manifest.lvgl_version, "9.3", "lv_micropython bundles LVGL 9.3");
    let board = file(&out, "src/board_setup.py");
    assert!(board.contains("ili9xxx.Ili9341(") && board.contains("xpt2046.Xpt2046(") && board.contains("SPI_ID = 1"), "{board}");
    assert!(board.contains("TOUCH_RANGES = ((412, 3388), (380, 3303))"), "the vendor's calibration is used:\n{board}");
    assert!(file(&out, "build-firmware.sh").contains("lvgl/lv_micropython"));
    let readme = file(&out, "README.md");
    assert!(readme.contains("st77xx.py") && readme.contains("xpt2046.py"), "{readme}");
    assert!(!out.files.iter().any(|f| f.path == "src/main.py" && f.as_str().contains("TaskHandler")), "the display driver starts the event loop");
}

#[test]
fn circuitpython_starter_files() {
    // a board CircuitPython has a definition for: the firmware provides the display
    let out = starter("makerfabs-matouch-7-parallel", Framework::CircuitPython);
    assert_eq!((out.manifest.ui_dir, out.manifest.lvgl_version), ("CIRCUITPY", "9.6"));
    let cfg = file(&out, "CIRCUITPY/board_config.py");
    assert!(cfg.contains("board.DISPLAY") && !cfg.contains("DotClockFramebuffer("), "{cfg}");
    assert!(!cfg.contains("release_displays"), "that would drop the firmware's display:\n{cfg}");
    assert!(cfg.contains("GT911(i2c, i2c_address=0x5D, rst_pin=pin.GPIO38)") && cfg.contains("touch_read = touch.read_points"), "{cfg}");
    assert!(file(&out, "build-firmware.sh").contains("--board makerfabs_tft7"));
    assert!(file(&out, "CIRCUITPY/code.py").contains("appdev.lvgl.start()"));
    // any other board: the display is made in Python, from the description
    let out = starter("elecrow-crowpanel-advance-7", Framework::CircuitPython);
    let cfg = file(&out, "CIRCUITPY/board_config.py");
    assert!(cfg.contains("dotclockframebuffer.DotClockFramebuffer(") && cfg.contains("displayio.release_displays()"), "{cfg}");
    // the pins are listed most significant bit first: red 4..0 = 46, 3, 18, 17, 7
    assert!(cfg.contains("red=(pin.GPIO46, pin.GPIO3, pin.GPIO18, pin.GPIO17, pin.GPIO7,)"), "{cfg}");
    assert!(cfg.contains("blue=(pin.GPIO38, pin.GPIO45, pin.GPIO48, pin.GPIO47, pin.GPIO21,)"), "{cfg}");
    assert!(cfg.contains("_helper_send(250)") && cfg.contains("HELPER_ADDR = 0x30"));
    assert!(file(&out, "build-firmware.sh").contains("--board espressif_esp32s3_devkitc_1_n8r8") && file(&out, "build-firmware.sh").contains("sdkconfig-flash-16MB"));
    assert!(file(&out, "README.md").contains("Stock CircuitPython has no LVGL"));
}

fn python3() -> Option<&'static str> {
    ["python3", "python"].into_iter().find(|p| Command::new(p).arg("--version").output().map(|o| o.status.success()).unwrap_or(false))
}

#[test]
fn python_starters_are_valid_python() {
    let Some(py) = python3() else {
        eprintln!("skipped: python3 is not installed");
        return;
    };
    let dir = scratch("syntax");
    let mut n = 0;
    for (id, mp, cp) in EXPECTED {
        for (fw, on) in [(Framework::MicroPython, *mp), (Framework::CircuitPython, *cp)] {
            if !on {
                continue;
            }
            let out = starter(id, fw);
            for f in out.files.iter().filter(|f| f.path.ends_with(".py")) {
                let path = dir.join(format!("{n}.py"));
                n += 1;
                std::fs::write(&path, &f.content).unwrap();
                let r = Command::new(py).args(["-c", "import sys; compile(open(sys.argv[1]).read(), sys.argv[2], 'exec')"]).arg(&path).arg(&f.path).output().unwrap();
                assert!(r.status.success(), "{id} {}: {}\n{}", f.path, String::from_utf8_lossy(&r.stderr), f.as_str());
            }
            let sh = file(&out, "build-firmware.sh");
            assert!(sh.starts_with("#!/bin/sh") && !sh.contains("{{"), "{id}: {sh}");
        }
    }
    assert!(n > 20, "only {n} files were checked");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_python_starter_on_disk_gets_its_ui() {
    for (id, fw, ui_dir, version) in [
        ("elecrow-crowpanel-advance-7", Framework::MicroPython, "src", "9.4"),
        ("elecrow-crowpanel-advance-7", Framework::CircuitPython, "CIRCUITPY", "9.6"),
        ("elecrow-pico-display-24", Framework::MicroPython, "src", "9.3"),
    ] {
        let parent = scratch(&format!("disk-{id}-{}", fw.id()));
        let t = target(id);
        let mut p: Project = templates::thermostat();
        p.name = "Demo".into();
        board_project::sync_size(&mut p, &t.hw);
        let mut session = lvs_core::session::Session::new(p);
        let made = board_project::create_on_disk(&mut session, &t, fw, &parent).unwrap_or_else(|e| panic!("{id} {}: {e}", fw.label()));
        assert!(made.dir.join("README.md").is_file() && made.dir.join("build-firmware.sh").is_file());
        // the UI is in the folder you copy to the board, next to the program (which the export did not touch)
        let ui = made.dir.join(ui_dir);
        for f in ["ui.py", "ui_helpers.py", "ui_events.py"] {
            assert!(ui.join(f).is_file(), "{id}: {f} is not in {}", ui.display());
        }
        let entry = if fw == Framework::CircuitPython { "code.py" } else { "main.py" };
        let entry_text = std::fs::read_to_string(ui.join(entry)).unwrap();
        assert!(entry_text.contains("import ui"), "{entry_text}");
        assert!(!entry_text.contains("sdl"), "the export's example main must not replace the starter's: {entry_text}");
        // the project file remembers what it exports, so the first Export does not ask
        let saved = Project::from_json(&std::fs::read_to_string(&made.project_path).unwrap()).unwrap();
        assert_eq!((saved.export.language.as_str(), saved.export.lvgl_version.as_str(), saved.export.language_chosen), (fw.language(), version, true));
        assert_eq!(saved.export.out_dir, ui_dir);
        assert!(!saved.export.needs_language_choice());
        // the UI export uses the right LVGL names for the library
        let ui_py = std::fs::read_to_string(ui.join("ui.py")).unwrap();
        assert!(ui_py.contains("import lvgl as lv"));
        let _ = std::fs::remove_dir_all(parent);
    }
}

#[test]
fn custom_hardware_gets_python_starters_too() {
    use lvs_core::hw::{self, Backlight, TouchReset};
    let py = python3();
    let compile = |name: &str, text: &str| {
        let Some(py) = py else { return };
        let dir = scratch(&format!("custom-{name}"));
        let f = dir.join("x.py");
        std::fs::write(&f, text).unwrap();
        let r = Command::new(py).args(["-c", "import sys; compile(open(sys.argv[1]).read(), 'x.py', 'exec')"]).arg(&f).output().unwrap();
        assert!(r.status.success(), "{name}: {}\n{text}", String::from_utf8_lossy(&r.stderr));
        let _ = std::fs::remove_dir_all(dir);
    };
    let make = |hw: hw::Hw| -> board_project::Target { board_project::Target { hw, board_id: String::new(), name: "Custom".into(), notes: String::new() } };
    // an SPI display with resistive touch on an ESP32-S3
    let mut hw = hw::default_hw("esp32s3").unwrap();
    hw::set_display_driver(&mut hw, "ili9341");
    hw.touch = Some(hw::TouchHw::new("xpt2046", hw::TouchBus::Spi { cs: 5, freq_hz: 2_000_000 }, -1, TouchReset::None));
    hw.backlight = Backlight::Gpio { pin: 45, active_high: true };
    let t = make(hw);
    let mut p = templates::blank("Custom", t.hw.display.width, t.hw.display.height);
    board_project::configure(&mut p, &t, Framework::MicroPython);
    let out = board_project::generate(&t, Framework::MicroPython, &p).expect("SPI + XPT2046");
    let board = file(&out, "src/board_setup.py");
    assert!(board.contains("machine.SPI.Device(spi_bus=spi_bus") && board.contains("xpt2046.XPT2046(touch_dev)") && board.contains("CALIBRATE_TOUCH = True"), "{board}");
    compile("spi-xpt", &board);
    // the same description on the Pico uses the other library
    let mut hw = hw::default_hw("rp2040").unwrap();
    hw::set_display_driver(&mut hw, "ili9341");
    let t = make(hw);
    let mut p = templates::blank("Custom", t.hw.display.width, t.hw.display.height);
    board_project::configure(&mut p, &t, Framework::MicroPython);
    let out = board_project::generate(&t, Framework::MicroPython, &p).expect("Pico without touch");
    let board = file(&out, "src/board_setup.py");
    assert!(board.contains("touch = None") && board.contains("ili9xxx.Ili9341("), "{board}");
    compile("rp2", &board);
    // colour order and inversion reach the Pico's driver too (the ST7789 has a `bgr` option, both have INVON)
    let mut hw = hw::default_hw("rp2040").unwrap();
    hw::set_display_driver(&mut hw, "st7789");
    hw.display.bgr = true;
    hw.display.invert = true;
    let t = make(hw);
    let mut p = templates::blank("Custom", t.hw.display.width, t.hw.display.height);
    board_project::configure(&mut p, &t, Framework::MicroPython);
    let out = board_project::generate(&t, Framework::MicroPython, &p).expect("Pico ST7789");
    let board = file(&out, "src/board_setup.py");
    assert!(board.contains("BGR = True") && board.contains("bgr=BGR,") && board.contains("write_register(0x21)"), "{board}");
    compile("rp2-st7789", &board);
    // the ILI9xxx driver has no colour order option: say so instead of ignoring the flag
    let mut hw = hw::default_hw("rp2040").unwrap();
    hw::set_display_driver(&mut hw, "ili9341");
    hw.display.bgr = true;
    let err = board_project::supported(&hw, Framework::MicroPython).unwrap_err();
    assert!(err.contains("colour order"), "{err}");
    // an RGB panel without touch, on the 16 MB default board: CircuitPython works too
    let mut hw = hw::default_hw("esp32s3").unwrap();
    hw.memory.flash_mb = 16;
    let t = make(hw);
    let mut p = templates::blank("Custom", t.hw.display.width, t.hw.display.height);
    board_project::configure(&mut p, &t, Framework::CircuitPython);
    let out = board_project::generate(&t, Framework::CircuitPython, &p).expect("RGB, no touch");
    let cfg = file(&out, "CIRCUITPY/board_config.py");
    assert!(!cfg.contains("GT911") && !cfg.contains("touch_read ="), "{cfg}");
    compile("cp-notouch", &cfg);
    // a helper chip needs the touch controller's I2C bus
    let mut hw = hw::default_hw("esp32s3").unwrap();
    hw.backlight = Backlight::I2cByte { helper_addr: 0x30, full: 0, dimmest: 244, off: 245 };
    let err = board_project::supported(&hw, Framework::MicroPython).unwrap_err();
    assert!(err.contains("I2C bus"), "{err}");
}

// ---------------------------------------------------------------------------------------------
// Against the real libraries
// ---------------------------------------------------------------------------------------------

const CHECK_CALLS: &str = r#"
import ast, json, sys

spec = json.load(open(sys.argv[1]))
problems = []


def params(path, cls):
    """(names, accepts anything) of the __init__ of class `cls` in `path`."""
    tree = ast.parse(open(path, encoding="utf-8").read())
    for node in ast.walk(tree):
        if isinstance(node, ast.ClassDef) and node.name == cls:
            for item in node.body:
                if isinstance(item, ast.FunctionDef) and item.name == "__init__":
                    a = item.args
                    names = [x.arg for x in a.args + a.kwonlyargs if x.arg != "self"]
                    return set(names), a.kwarg is not None
            return set(), False
    raise SystemExit("class %s not found in %s" % (cls, path))


def dotted(node):
    parts = []
    while isinstance(node, ast.Attribute):
        parts.append(node.attr)
        node = node.value
    if isinstance(node, ast.Name):
        parts.append(node.id)
        return ".".join(reversed(parts))
    return None


for path in spec["generated"]:
    tree = ast.parse(open(path, encoding="utf-8").read())
    for node in ast.walk(tree):
        if not isinstance(node, ast.Call):
            continue
        name = dotted(node.func)
        if name not in spec["registry"]:
            continue
        names, anything = set(), False
        for src in spec["registry"][name]:
            n, k = params(src["file"], src["class"])
            names |= n
            anything |= k
        for kw in node.keywords:
            if kw.arg is not None and kw.arg not in names and not anything:
                problems.append("%s: %s has no parameter `%s` (line %d); it takes %s" % (path, name, kw.arg, node.lineno, ", ".join(sorted(names))))
        spec["seen"][name] = spec["seen"].get(name, 0) + 1

print(json.dumps({"problems": problems, "seen": spec["seen"]}))
"#;

fn env_dir(name: &str) -> Option<PathBuf> {
    std::env::var(name).ok().map(PathBuf::from).filter(|p| p.is_dir())
}

fn src(base: &Path, file: &str, class: &str) -> serde_json::Value {
    let path = base.join(file);
    assert!(path.is_file(), "{} does not exist", path.display());
    serde_json::json!({"file": path.to_string_lossy(), "class": class})
}

/// Every method a MicroPython starter calls on `display` must exist in the library's driver code (the keyword arguments of the
/// constructors are checked below; a method name that does not exist, `invert_colors`, got through once).
#[test]
fn display_methods_called_by_the_starters_exist() {
    let Some(base) = env_dir("LVS_LVGL_MICROPYTHON_SRC") else {
        return eprintln!("skipped: set LVS_LVGL_MICROPYTHON_SRC to check the methods the starters call");
    };
    let mut known = String::new();
    for dir in ["api_drivers/py_api_drivers/frozen/display", "api_drivers/common_api_drivers/display"] {
        let mut stack = vec![base.join(dir)];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                } else if p.extension().is_some_and(|x| x == "py") {
                    known.push_str(&std::fs::read_to_string(&p).unwrap_or_default());
                }
            }
        }
    }
    assert!(known.contains("def set_backlight"), "the driver sources were not found under {}", base.display());
    let mut checked = 0;
    for (id, mp, _) in EXPECTED {
        if !*mp || target(id).hw.mcu == "rp2040" {
            continue;
        }
        let board = file(&starter(id, Framework::MicroPython), "src/board_setup.py");
        for line in board.lines() {
            let code = line.split('#').next().unwrap_or("");
            let mut rest = code;
            while let Some(i) = rest.find("display.") {
                let after = &rest[i + "display.".len()..];
                let name: String = after.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
                let own = !rest[..i].ends_with(|c: char| c.is_alphanumeric() || c == '_');
                if own && after[name.len()..].starts_with('(') {
                    assert!(known.contains(&format!("def {name}(")), "{id}: display.{name}() is not defined by the library");
                    checked += 1;
                }
                rest = &after[name.len()..];
            }
        }
    }
    assert!(checked >= 10, "only {checked} calls were checked");
}

#[test]
fn python_starters_call_the_libraries_correctly() {
    let Some(py) = python3() else { return eprintln!("skipped: python3 is not installed") };
    let lvmp = env_dir("LVS_LVGL_MICROPYTHON_SRC");
    let lvm = env_dir("LVS_LV_MICROPYTHON_SRC");
    let omni = env_dir("LVS_OMNIPYTHON_SRC");
    let stubs = env_dir("LVS_CP_STUBS");
    if lvmp.is_none() && lvm.is_none() && (omni.is_none() || stubs.is_none()) {
        eprintln!("skipped: set LVS_LVGL_MICROPYTHON_SRC, LVS_LV_MICROPYTHON_SRC or LVS_OMNIPYTHON_SRC + LVS_CP_STUBS to check the starters against the libraries");
        return;
    }
    let work = scratch("calls");
    let mut registry = serde_json::Map::new();
    let mut reg = |name: &str, srcs: Vec<serde_json::Value>| {
        registry.insert(name.to_string(), serde_json::Value::Array(srcs));
    };
    if let Some(b) = &lvmp {
        let stub = b.join("stubs");
        let display = b.join("api_drivers/common_api_drivers/display");
        let indev = b.join("api_drivers/common_api_drivers/indev");
        let framework = src(&stub, "display_driver_framework.pyi", "DisplayDriver");
        reg("lcd_bus.RGBBus", vec![src(&stub, "lcd_bus.pyi", "RGBBus")]);
        reg("lcd_bus.I80Bus", vec![src(&stub, "lcd_bus.pyi", "I80Bus")]);
        reg("lcd_bus.SPIBus", vec![src(&stub, "lcd_bus.pyi", "SPIBus")]);
        reg("machine.SPI.Bus", vec![src(&stub, "machine.pyi.back", "Bus")]);
        reg("spi3wire.Spi3Wire", vec![src(&stub, "spi3wire.pyi", "Spi3Wire")]);
        reg("rgb_display.RGBDisplay", vec![src(&display, "rgb_display/rgb_display.py", "RGBDisplay")]);
        reg("st7701.ST7701", vec![src(&display, "st7701/st7701.py", "ST7701")]);
        for (m, c) in [("st7789", "ST7789"), ("ili9341", "ILI9341"), ("ili9488", "ILI9488")] {
            reg(&format!("{m}.{c}"), vec![framework.clone()]);
        }
        reg("i2c.I2C.Bus", vec![src(&b.join("api_drivers/common_api_drivers/frozen/other"), "i2c.py", "Bus")]);
        reg("i2c.I2C.Device", vec![src(&b.join("api_drivers/common_api_drivers/frozen/other"), "i2c.py", "Device")]);
        reg("gt911.GT911", vec![src(&indev, "gt911.py", "GT911")]);
        reg("cst816s.CST816S", vec![src(&indev, "cst816s.py", "CST816S")]);
        // the FT6x36 takes its arguments through the FocalTech base class
        reg("ft6x36.FT6x36", vec![src(&indev, "ft6x36.py", "FT6x36")]);
    }
    if let Some(b) = &lvm {
        let g = b.join("user_modules/lv_binding_micropython/driver/generic");
        reg("ili9xxx.Ili9341", vec![src(&g, "ili9xxx.py", "Ili9341"), src(&g, "st77xx.py", "St77xx_hw"), src(&g, "st77xx.py", "St77xx_lvgl")]);
        reg("st77xx.St7789", vec![src(&g, "st77xx.py", "St7789"), src(&g, "st77xx.py", "St77xx_hw"), src(&g, "st77xx.py", "St77xx_lvgl")]);
        reg("xpt2046.Xpt2046", vec![src(&g, "xpt2046.py", "Xpt2046"), src(&g, "xpt2046.py", "Xpt2046_hw")]);
    }
    if let (Some(o), Some(s)) = (&omni, &stubs) {
        reg("dotclockframebuffer.DotClockFramebuffer", vec![src(&s.join("dotclockframebuffer-stubs"), "__init__.pyi", "DotClockFramebuffer")]);
        reg("busio.I2C", vec![src(&s.join("busio-stubs"), "__init__.pyi", "I2C")]);
        reg("pwmio.PWMOut", vec![src(&s.join("pwmio-stubs"), "__init__.pyi", "PWMOut")]);
        reg("framebufferio.FramebufferDisplay", vec![src(&s.join("framebufferio-stubs"), "__init__.pyi", "FramebufferDisplay")]);
        reg("displayio.Bitmap", vec![src(&s.join("displayio-stubs"), "__init__.pyi", "Bitmap")]);
        reg("displayio.TileGrid", vec![src(&s.join("displayio-stubs"), "__init__.pyi", "TileGrid")]);
        reg("displayio.ColorConverter", vec![src(&s.join("displayio-stubs"), "__init__.pyi", "ColorConverter")]);
        reg("FBDisplay", vec![src(&o.join("lib/displaydev"), "fbdisplay.py", "FBDisplay")]);
        reg("GT911", vec![src(&o.join("drivers/touch/circuitpython"), "gt911.py", "GT911")]);
    }
    // every starter the libraries are given for
    let mut generated = vec![];
    for (id, mp, cp) in EXPECTED {
        for (fw, on) in [(Framework::MicroPython, *mp), (Framework::CircuitPython, *cp)] {
            if !on {
                continue;
            }
            let rp2 = target(id).hw.mcu == "rp2040";
            let relevant = match (fw, rp2) {
                (Framework::MicroPython, true) => lvm.is_some(),
                (Framework::MicroPython, false) => lvmp.is_some(),
                _ => omni.is_some() && stubs.is_some(),
            };
            if !relevant {
                continue;
            }
            let out = starter(id, fw);
            for f in out.files.iter().filter(|f| f.path.ends_with("board_setup.py") || f.path.ends_with("board_config.py")) {
                let path = work.join(format!("{id}-{}.py", fw.id()));
                std::fs::write(&path, &f.content).unwrap();
                generated.push(path.to_string_lossy().to_string());
            }
        }
    }
    assert!(!generated.is_empty());
    let spec = serde_json::json!({"generated": generated, "registry": registry, "seen": {}});
    std::fs::write(work.join("spec.json"), spec.to_string()).unwrap();
    std::fs::write(work.join("check.py"), CHECK_CALLS).unwrap();
    let r = Command::new(py).arg("-I").arg(work.join("check.py")).arg(work.join("spec.json")).output().unwrap();
    assert!(r.status.success(), "{}{}", String::from_utf8_lossy(&r.stdout), String::from_utf8_lossy(&r.stderr));
    let report: serde_json::Value = serde_json::from_slice(&r.stdout).unwrap();
    let problems = report["problems"].as_array().unwrap();
    assert!(problems.is_empty(), "the starters call the libraries wrongly:\n{}", problems.iter().map(|p| p.as_str().unwrap()).collect::<Vec<_>>().join("\n"));
    // the check really looked at the calls
    let seen = report["seen"].as_object().unwrap();
    assert!(!seen.is_empty(), "no call was checked: {report}");
    eprintln!("checked calls: {seen:?}");
    let _ = std::fs::remove_dir_all(work);
}
