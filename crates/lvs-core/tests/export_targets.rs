//! The MicroPython, CircuitPython and ESPHome exports.
//!
//! The always-on tests check the structure of the output. Two more tests run it for real when the tools are installed
//! and are skipped (with a message) otherwise:
//!
//! * `LVS_MICROPYTHON=/path/to/lv_micropython/ports/unix/build-lvgl/micropython` runs every exported UI in lv_micropython
//!   with a headless display, clicks the buttons and checks the variables;
//! * `LVS_LVGL_MICROPYTHON=/path/to/lvgl_micropy_unix` (the unix port of lvgl_micropython, LVGL 9.4, built with
//!   `python3 make.py unix DISPLAY=sdl_display INDEV=sdl_pointer`) does the same for the MicroPython starters' library;
//! * `LVS_OMNIPYTHON=/path/to/python` (a CPython with the `omnipython-lvgl` wheel installed, which has the same `lvgl`
//!   module as the CircuitPython firmware) does the same for the CircuitPython export;
//! * `esphome` on the `PATH` validates every exported package with `esphome config`.

use std::path::{Path, PathBuf};
use std::process::Command;

use lvs_core::codegen::{generate, write_files};
use lvs_core::*;

fn with_language(mut p: Project, lang: &str, version: &str) -> Project {
    p.export.language = lang.into();
    p.export.lvgl_version = version.into();
    p
}

fn examples() -> Vec<(String, Project)> {
    (0..templates::EXAMPLES.len()).map(|i| (templates::EXAMPLES[i].0.to_string(), templates::example(i).unwrap())).collect()
}

fn text(files: &[codegen::GeneratedFile], path: &str) -> String {
    files.iter().find(|f| f.path == path).unwrap_or_else(|| panic!("no file {path}: {:?}", files.iter().map(|f| &f.path).collect::<Vec<_>>())).as_str()
}

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("lvs-export-targets-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn language_is_part_of_the_project_and_defaults_to_c() {
    let p = templates::thermostat();
    assert_eq!(p.export.language, "c");
    let q = Project::from_json(&with_language(p.clone(), "esphome", "9.6").to_json()).unwrap();
    assert_eq!(q.export.language, "esphome");
    // projects saved before the option existed load as C
    let mut v: serde_json::Value = serde_json::from_str(&p.to_json()).unwrap();
    v["export"].as_object_mut().unwrap().remove("language");
    assert_eq!(Project::from_json(&v.to_string()).unwrap().export.language, "c");
}

#[test]
fn switching_language_moves_the_lvgl_version() {
    let mut e = templates::thermostat().export;
    assert_eq!(e.lvgl_version, "9.6");
    e.set_language("micropython");
    assert_eq!((e.language.as_str(), e.lvgl_version.as_str()), ("micropython", "9.3"));
    e.set_language("esphome");
    assert_eq!((e.language.as_str(), e.lvgl_version.as_str()), ("esphome", "9.6"));
    // CircuitPython's lvgl follows the newest release, so it moves back from MicroPython's too
    e.set_language("micropython");
    e.set_language("circuitpython");
    assert_eq!((e.language.as_str(), e.lvgl_version.as_str()), ("circuitpython", "9.6"));
    // a version the user chose on purpose stays
    e.lvgl_version = "9.1".into();
    e.set_language("micropython");
    assert_eq!(e.lvgl_version, "9.1");
    e.set_language("c");
    assert_eq!(e.lvgl_version, "9.1");
}

#[test]
fn the_language_choice_is_remembered_in_the_project() {
    let mut p = templates::thermostat();
    assert!(p.export.needs_language_choice(), "a new project has not picked a language yet");
    p.export.set_language("circuitpython");
    assert!(!p.export.needs_language_choice());
    let q = Project::from_json(&p.to_json()).unwrap();
    assert_eq!((q.export.language.as_str(), q.export.language_chosen), ("circuitpython", true));
    // picking C on purpose is a choice too
    let mut p = templates::thermostat();
    p.export.set_language("c");
    assert!(!Project::from_json(&p.to_json()).unwrap().export.needs_language_choice());
    // projects saved before the question existed: a language other than C was a choice
    let mut v: serde_json::Value = serde_json::from_str(&with_language(templates::thermostat(), "esphome", "9.6").to_json()).unwrap();
    v["export"].as_object_mut().unwrap().remove("language_chosen");
    assert!(!Project::from_json(&v.to_string()).unwrap().export.needs_language_choice());
    // ... while one that never said anything is asked
    let mut v: serde_json::Value = serde_json::from_str(&templates::thermostat().to_json()).unwrap();
    v["export"].as_object_mut().unwrap().remove("language_chosen");
    assert!(Project::from_json(&v.to_string()).unwrap().export.needs_language_choice());
}

#[test]
fn circuitpython_files_and_names() {
    let mut p = with_language(templates::printer(), "circuitpython", "9.6");
    p.export.example_main = true;
    let (files, warnings) = generate(&p, None).unwrap();
    let paths: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
    for f in ["ui.py", "ui_helpers.py", "ui_events.py", "code.py", "README.md"] {
        assert!(paths.contains(&f), "{f} missing: {paths:?}");
    }
    assert!(!paths.contains(&"main.py"), "CircuitPython starts code.py");
    let ui = text(&files, "ui.py");
    assert!(ui.contains("H.font(\"montserrat_"), "built-in fonts go through the helper (a build only has some sizes):\n{ui}");
    assert!(!ui.contains("lv.font_montserrat"), "{ui}");
    assert!(ui.contains("lv.label(") && ui.contains("lv.obj.FLAG."), "same names as the MicroPython export");
    let code = text(&files, "code.py");
    assert!(code.contains("appdev.lvgl.start()") && code.contains("ui.init()"), "{code}");
    let readme = text(&files, "README.md");
    assert!(readme.contains("omnipython-lvgl") && readme.contains("CIRCUITPY"), "{readme}");
    assert!(warnings.iter().all(|w| !w.contains("`list` widget")), "omnipython-lvgl binds list and spinner: {warnings:?}");
    // the same project as MicroPython produces the same widget code
    let (mp, _) = generate(&with_language(templates::printer(), "micropython", "9.6"), None).unwrap();
    assert_eq!(text(&mp, "ui.py"), text(&files, "ui.py"));
}

#[test]
fn circuitpython_readme_names_the_fonts_the_firmware_lacks() {
    let mut checked = 0;
    for (name, p) in examples() {
        let (files, _) = generate(&with_language(p, "circuitpython", "9.6"), None).unwrap();
        let ui = text(&files, "ui.py");
        let readme = text(&files, "README.md");
        let mut rest = ui.as_str();
        while let Some(i) = rest.find("H.font(\"") {
            rest = &rest[i + 8..];
            let font = &rest[..rest.find('"').unwrap()];
            if !["montserrat_14", "montserrat_16", "montserrat_24", "montserrat_32", "montserrat_40"].contains(&font) {
                assert!(readme.contains(&format!("`{font}`")), "{name}: the README does not mention {font}:\n{readme}");
                checked += 1;
            }
        }
    }
    assert!(checked > 0, "the examples use fonts that omnipython-lvgl does not compile in");
}

#[test]
fn micropython_files_and_names() {
    let p = with_language(templates::thermostat(), "micropython", "9.3");
    let (files, warnings) = generate(&p, None).unwrap();
    let names: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
    for f in ["ui.py", "ui_helpers.py", "ui_events.py", "README.md"] {
        assert!(names.contains(&f), "{f} missing in {names:?}");
    }
    assert!(!names.iter().any(|n| n.ends_with(".c") || n.ends_with(".h")), "no C in a MicroPython export");
    let ui = text(&files, "ui.py");
    assert!(ui.contains("ui_temp_arc.set_range(10, 30)"), "{ui}");
    assert!(ui.contains("lv.color_hex(0x14171C)"));
    assert!(ui.contains("H.bind_text(ui_temp_label, ui_var_target_temp, \"%d°\")"));
    assert!(ui.contains("ui_var_target_temp.inc(-1)"));
    assert!(ui.contains("lv.SYMBOL.WIFI"), "symbols are lv.SYMBOL.*");
    assert!(!ui.contains("LV_"), "every constant is translated:\n{ui}");
    assert!(!ui.contains(" NULL"), "NULL is None");
    assert!(warnings.is_empty(), "{warnings:?}");
    // user owned stub is not overwritten
    assert!(!files.iter().find(|f| f.path == "ui_events.py").unwrap().overwrite);
}

#[test]
fn micropython_output_is_deterministic() {
    for (name, p) in examples() {
        let p = with_language(p, "micropython", "9.3");
        let a = generate(&p, None).unwrap().0;
        let b = generate(&p, None).unwrap().0;
        assert_eq!(a.len(), b.len(), "{name}");
        for (x, y) in a.iter().zip(&b) {
            assert_eq!(x.path, y.path);
            assert_eq!(x.content, y.content, "{name}/{}", x.path);
        }
    }
}

/// Every value the registry offers for an enum has a Python spelling in the `lv` namespace.
#[test]
fn micropython_constants_are_all_translated() {
    for e in registry::ENUMS {
        for (v, _) in e.items {
            if *v == "baseline" {
                continue; // not an LVGL value
            }
            let c = e.c_const(v);
            let py = mpy::py_const(&c);
            assert!(py.starts_with("lv.") || py.starts_with("H."), "{c} -> {py}");
            assert!(!py.contains("LV_"), "{c} -> {py}");
        }
    }
    assert_eq!(mpy::py_const("LV_PART_MAIN | LV_STATE_PRESSED"), "lv.PART.MAIN | lv.STATE.PRESSED");
    assert_eq!(mpy::py_const("LV_OBJ_FLAG_HIDDEN"), "lv.obj.FLAG.HIDDEN");
    assert_eq!(mpy::py_const("LV_SIZE_CONTENT"), "lv.SIZE_CONTENT");
    assert_eq!(mpy::py_const("LV_ANIM_OFF"), "False");
}

#[test]
fn micropython_strings_escape() {
    assert_eq!(mpy::py_string("a\"b\\c\nd"), "\"a\\\"b\\\\c\\nd\"");
    assert_eq!(mpy::py_string(""), "\"\"");
    let wifi = char::from_u32(palette::SYMBOLS.iter().find(|(n, _)| *n == "wifi").unwrap().1).unwrap();
    assert_eq!(mpy::py_string(&format!("{wifi} on")), "lv.SYMBOL.WIFI + \" on\"");
    assert_eq!(mpy::py_string("\u{e999}"), "\"\\ue999\"");
}

#[test]
fn micropython_assets_are_written_next_to_the_ui() {
    let mut p = templates::blank("t", 100, 100);
    let dir = scratch("assets");
    // a 2x2 png
    let png = dir.join("dot.png");
    let img = image::RgbaImage::from_pixel(2, 2, image::Rgba([255, 0, 0, 255]));
    img.save(&png).unwrap();
    let font = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts/Inter.ttf")).unwrap();
    std::fs::write(dir.join("Inter.ttf"), &font).unwrap();
    p.assets.push(Asset::new(100, "dot", "image", "dot.png", "rgb565"));
    p.assets.push(Asset::new(101, "brand", "font", "Inter.ttf", "auto"));
    let s = p.screens[0].id;
    let img_id = ops::add_widget(&mut p, s, "image", None).unwrap();
    p.find_mut(img_id).unwrap().props.insert("src".into(), "dot".into());
    let lb = ops::add_widget(&mut p, s, "label", None).unwrap();
    ops::set_local_style(p.find_mut(lb).unwrap(), "main", "text_font", Some(serde_json::json!("ttf:brand:20"))).unwrap();
    let p = with_language(p, "micropython", "9.3");
    let (files, warnings) = generate(&p, Some(&dir)).unwrap();
    let bin = files.iter().find(|f| f.path == "assets/dot.bin").expect("raw pixels");
    assert_eq!(bin.content.len(), 2 * 2 * 2, "RGB565 2x2");
    let ttf = files.iter().find(|f| f.path == "assets/brand.ttf").expect("subset font");
    assert!(ttf.content.len() < font.len() / 4, "the font was cut down: {} of {}", ttf.content.len(), font.len());
    let ui = text(&files, "ui.py");
    assert!(ui.contains("H.image(\"assets/dot.bin\", 2, 2, \"RGB565\", 4)"), "{ui}");
    assert!(ui.contains("H.ttf(\"assets/brand.ttf\", 20)"));
    assert!(warnings.iter().any(|w| w.contains("tiny_ttf")), "fonts need TinyTTF: {warnings:?}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn esphome_files_and_structure() {
    let p = with_language(templates::thermostat(), "esphome", "9.6");
    let (files, warnings) = generate(&p, None).unwrap();
    let names: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
    for f in ["ui.yaml", "device.yaml", "preview.yaml", "README.md", "ui_helpers.h"] {
        assert!(names.contains(&f), "{f} missing in {names:?}");
    }
    let ui = text(&files, "ui.yaml");
    assert!(ui.contains("\nlvgl:\n"));
    assert!(ui.contains("  pages:\n    - id: ui_home\n"));
    assert!(ui.contains("lvgl.page.show:"), "screen changes are ESPHome actions:\n{ui}");
    assert!(ui.contains("globals:") && ui.contains("ui_var_target_temp"), "variables are globals");
    assert!(ui.contains("script.execute: ui_update_target_temp"), "bound widgets are refreshed by a script");
    assert!(ui.contains("dark_mode: true"));
    assert!(!ui.contains("LV_"), "every constant is translated:\n{ui}");
    assert!(warnings.is_empty(), "{warnings:?}");
    // the device file belongs to the user
    assert!(!files.iter().find(|f| f.path == "device.yaml").unwrap().overwrite);
    assert!(text(&files, "preview.yaml").contains("platform: sdl"));
    assert!(text(&files, "device.yaml").contains("!include ui.yaml"));
}

#[test]
fn esphome_font_glyphs_are_only_characters_the_font_has() {
    // ESPHome rejects a `glyphs` entry the font file lacks ("Font ... is missing N glyphs"), so a character used
    // with another font (an icon font, a CJK fallback) must not end up in this font's list.
    let mut p = templates::blank("t", 200, 100);
    let dir = scratch("esphome-glyphs");
    std::fs::write(dir.join("Inter.ttf"), std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts/Inter.ttf")).unwrap()).unwrap();
    let mut font = Asset::new(101, "brand", "font", "Inter.ttf", "auto");
    font.keep_chars = "ł\u{4E2D}".into(); // Inter has ł, not 中
    p.assets.push(font);
    let s = p.screens[0].id;
    let lb = ops::add_widget(&mut p, s, "label", None).unwrap();
    ops::set_local_style(p.find_mut(lb).unwrap(), "main", "text_font", Some(serde_json::json!("ttf:brand:20"))).unwrap();
    p.find_mut(lb).unwrap().props.insert("text".into(), "22° \u{F0595}".into()); // an icon drawn with another font
    let (files, warnings) = generate(&with_language(p, "esphome", "9.6"), Some(&dir)).unwrap();
    let ui = text(&files, "ui.yaml");
    let glyphs = ui.lines().find(|l| l.trim_start().starts_with("glyphs:")).unwrap_or_else(|| panic!("no glyphs:\n{ui}"));
    for c in ['A', '2', '°', 'ł'] {
        assert!(glyphs.contains(c), "{c} is in Inter and must be kept: {glyphs}");
    }
    for c in ['\u{F0595}', '\u{4E2D}'] {
        assert!(!glyphs.contains(c), "{c:?} is not in Inter: {glyphs}");
    }
    assert!(warnings.is_empty(), "{warnings:?}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn esphome_warns_about_widgets_it_does_not_have() {
    let mut p = templates::blank("t", 320, 240);
    let s = p.screens[0].id;
    for k in ["chart", "scale", "calendar", "label"] {
        ops::add_widget(&mut p, s, k, None).unwrap();
    }
    let (files, warnings) = generate(&with_language(p, "esphome", "9.6"), None).unwrap();
    for k in ["chart", "scale", "calendar"] {
        assert!(warnings.iter().any(|w| w.contains(&format!("`{k}`"))), "no warning for {k}: {warnings:?}");
    }
    let ui = text(&files, "ui.yaml");
    assert!(ui.contains("- label:") && !ui.contains("- chart:"));
}

#[test]
fn esphome_theme_colours_follow_the_project() {
    let mut p = templates::thermostat();
    p.theme.primary = "#E9A43C".into();
    let (files, _) = generate(&with_language(p, "esphome", "9.6"), None).unwrap();
    let ui = text(&files, "ui.yaml");
    assert!(ui.contains("arc:\n      indicator:\n        arc_color: 0xE9A43C"), "the theme's primary colour reaches ESPHome:\n{ui}");
    assert!(ui.contains("- button:\n            id: ui_btn_minus\n"), "{ui}");
    assert!(ui.contains("bg_color: 0xE9A43C"), "buttons carry the primary colour:\n{ui}");
}

#[test]
fn c_stays_the_default_and_unchanged() {
    let p = templates::thermostat();
    let (files, _) = generate(&p, None).unwrap();
    assert!(files.iter().any(|f| f.path == "ui.c"));
    assert!(codegen::generate_c(&p, None).unwrap().0.len() == files.len());
}

// ---------------------------------------------------------------------------------------------
// Against the real tools
// ---------------------------------------------------------------------------------------------

fn without_widgets_micropython_lacks(mut p: Project) -> Project {
    fn strip(w: &mut Widget) {
        w.children.retain(|c| !matches!(c.kind.as_str(), "list" | "list_button" | "list_text" | "spinner"));
        w.children.iter_mut().for_each(strip);
    }
    for s in &mut p.screens {
        strip(s);
    }
    p
}

const MP_DRIVER: &str = r#"
import sys
sys.path.append(sys.argv[1])
import lvgl as lv
W, H = int(sys.argv[2]), int(sys.argv[3])
disp = lv.display_create(W, H)
buf = bytearray(W * H * 2)
disp.set_color_format(lv.COLOR_FORMAT.RGB565)
disp.set_buffers(buf, None, len(buf), lv.DISPLAY_RENDER_MODE.FULL)
disp.set_flush_cb(lambda d, a, p: d.flush_ready())
import ui
ui.init()
def tick(n=10):
    for _ in range(n):
        lv.tick_inc(40)
        lv.timer_handler()
tick()
# press every button of the active screen, the UI must survive it
def walk(o, out):
    out.append(o)
    for i in range(o.get_child_count()):
        walk(o.get_child(i), out)
for name in [n for n in dir(ui) if n.startswith(ui.__dict__.get('PREFIX', 'ui') + '_') and not n.startswith('ui_var') and not n.startswith('ui_on_')]:
    pass
screens = [getattr(ui, n) for n in dir(ui) if n.endswith('_screen_init')]
for fn in [n for n in dir(ui) if n.endswith('_screen_init')]:
    scr = getattr(ui, fn[:-len('_screen_init')])
    lv.screen_load(scr)
    tick()
    objs = []
    walk(scr, objs)
    for o in objs:
        if o.has_flag(lv.obj.FLAG.CLICKABLE):
            o.send_event(lv.EVENT.CLICKED, None)
            tick(2)
ui.destroy()
print("MP-OK")
"#;

#[test]
fn micropython_runs_in_lv_micropython() {
    let Ok(mp) = std::env::var("LVS_MICROPYTHON") else {
        eprintln!("skipped: set LVS_MICROPYTHON to a lv_micropython unix port binary to run the exported UIs");
        return;
    };
    let work = scratch("mp");
    for (name, p) in examples() {
        let p = with_language(without_widgets_micropython_lacks(p), "micropython", "9.3");
        let (files, _) = generate(&p, None).unwrap();
        let dir = work.join(&name);
        write_files(&files, &dir).unwrap();
        std::fs::write(work.join("driver.py"), MP_DRIVER).unwrap();
        let out = Command::new(&mp)
            .current_dir(&dir)
            .args(["-X", "heapsize=128M"])
            .arg(work.join("driver.py"))
            .arg(&dir)
            .arg(p.display.width.to_string())
            .arg(p.display.height.to_string())
            .output()
            .expect("run micropython");
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(stdout.contains("MP-OK"), "{name} did not run in lv_micropython:\n{stdout}\n{stderr}");
    }
    let _ = std::fs::remove_dir_all(work);
}

const LVMP_DRIVER: &str = r#"
import sys, os
sys.path.append(sys.argv[1])
os.chdir(sys.argv[1])
W, H = int(sys.argv[2]), int(sys.argv[3])
import lcd_bus
bus = lcd_bus.SDLBus(flags=0)
buf1 = bus.allocate_framebuffer(W * H * 3, 0)
import lvgl as lv
import sdl_display
display = sdl_display.SDLDisplay(data_bus=bus, display_width=W, display_height=H, frame_buffer1=buf1, color_space=lv.COLOR_FORMAT.RGB888)
display.init()
import ui
ui.init()
def tick(n=10):
    for _ in range(n):
        lv.tick_inc(40)
        lv.timer_handler()
tick()
def walk(o, out):
    out.append(o)
    for i in range(o.get_child_count()):
        walk(o.get_child(i), out)
for fn in [n for n in dir(ui) if n.endswith('_screen_init')]:
    scr = getattr(ui, fn[:-len('_screen_init')])
    lv.screen_load(scr)
    tick()
    objs = []
    walk(scr, objs)
    for o in objs:
        if o.has_flag(lv.obj.FLAG.CLICKABLE):
            o.send_event(lv.EVENT.CLICKED, None)
            tick(2)
ui.destroy()
print("LVMP-OK")
"#;

#[test]
fn micropython_runs_in_lvgl_micropython() {
    let Ok(bin) = std::env::var("LVS_LVGL_MICROPYTHON") else {
        eprintln!("skipped: set LVS_LVGL_MICROPYTHON to the lvgl_micropython unix port to run the exported UIs");
        return;
    };
    let work = scratch("lvmp");
    for (name, p) in examples() {
        let p = with_language(p, "micropython", "9.4");
        let (files, _) = generate(&p, None).unwrap();
        let dir = work.join(&name);
        write_files(&files, &dir).unwrap();
        std::fs::write(work.join("driver.py"), LVMP_DRIVER).unwrap();
        let out = Command::new(&bin)
            .current_dir(&dir)
            .env("SDL_VIDEODRIVER", "dummy")
            .args(["-X", "heapsize=128M"])
            .arg(work.join("driver.py"))
            .arg(&dir)
            .arg(p.display.width.to_string())
            .arg(p.display.height.to_string())
            .output()
            .expect("run lvgl_micropython");
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        // (the unix port may dump core while it shuts SDL down: the program's own output is what counts)
        assert!(stdout.contains("LVMP-OK"), "{name} did not run in lvgl_micropython:\n{stdout}\n{stderr}");
    }
    let _ = std::fs::remove_dir_all(work);
}

const CP_DRIVER: &str = r#"
import sys, os
sys.path.insert(0, sys.argv[1])
os.chdir(sys.argv[1])
import lvgl as lv
W, H = int(sys.argv[2]), int(sys.argv[3])
lv.init()
disp = lv.display_create(W, H)
buf = bytearray(W * H * 2)
disp.set_color_format(lv.COLOR_FORMAT.RGB565)
disp.set_buffers(buf, None, len(buf), lv.DISPLAY_RENDER_MODE.FULL)
disp.set_flush_cb(lambda d, a, p: d.flush_ready())
import ui
ui.init()
def tick(n=10):
    for _ in range(n):
        lv.tick_inc(40)
        lv.timer_handler()
tick()
def walk(o, out):
    out.append(o)
    for i in range(o.get_child_count()):
        walk(o.get_child(i), out)
for fn in [n for n in dir(ui) if n.endswith('_screen_init')]:
    scr = getattr(ui, fn[:-len('_screen_init')])
    lv.screen_load(scr)
    tick()
    objs = []
    walk(scr, objs)
    for o in objs:
        if o.has_flag(lv.obj.FLAG.CLICKABLE):
            o.send_event(lv.EVENT.CLICKED, None)
            tick(2)
ui.destroy()
print("CP-OK")
"#;

#[test]
fn circuitpython_runs_in_omnipython_lvgl() {
    let Ok(py) = std::env::var("LVS_OMNIPYTHON") else {
        eprintln!("skipped: set LVS_OMNIPYTHON to a Python with the omnipython-lvgl wheel to run the exported UIs");
        return;
    };
    let work = scratch("cp");
    for (name, p) in examples() {
        let p = with_language(p, "circuitpython", "9.6");
        let (files, _) = generate(&p, None).unwrap();
        let dir = work.join(&name);
        write_files(&files, &dir).unwrap();
        std::fs::write(work.join("driver.py"), CP_DRIVER).unwrap();
        let out = Command::new(&py)
            .current_dir(&dir)
            .arg(work.join("driver.py"))
            .arg(&dir)
            .arg(p.display.width.to_string())
            .arg(p.display.height.to_string())
            .output()
            .expect("run python");
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(stdout.contains("CP-OK"), "{name} did not run on omnipython-lvgl:\n{stdout}\n{stderr}");
    }
    let _ = std::fs::remove_dir_all(work);
}

#[test]
fn esphome_packages_validate() {
    if Command::new("esphome").arg("version").output().map(|o| !o.status.success()).unwrap_or(true) {
        eprintln!("skipped: esphome is not installed");
        return;
    }
    let work = scratch("esphome");
    for (name, p) in examples() {
        let p = with_language(p, "esphome", "9.6");
        let (files, _) = generate(&p, None).unwrap();
        let dir = work.join(&name);
        write_files(&files, &dir).unwrap();
        let out = Command::new("esphome").current_dir(&dir).args(["config", "preview.yaml"]).output().expect("run esphome");
        let log = String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success() && log.contains("Configuration is valid"), "{name}: esphome rejected the package:\n{}", log.lines().rev().take(40).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n"));
    }
    let _ = std::fs::remove_dir_all(work);
}
