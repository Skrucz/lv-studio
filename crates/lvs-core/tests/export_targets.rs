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

/// The bundled examples, and a project with a shared layer (no example has one).
fn examples() -> Vec<(String, Project)> {
    let mut all: Vec<(String, Project)> = (0..templates::EXAMPLES.len()).map(|i| (templates::EXAMPLES[i].0.to_string(), templates::example(i).unwrap())).collect();
    all.push(("Shared layer".into(), shared_layer_project()));
    all
}

fn shared_layer_project() -> Project {
    let mut p = templates::blank("Bar", 320, 240);
    let home = p.screens[0].id;
    ops::rename_widget(&mut p, home, "home").unwrap();
    let layer = ops::add_shared_layer(&mut p).unwrap();
    let other = ops::add_screen(&mut p, Some("other")).unwrap();
    ops::patch_widget(&mut p, other, &serde_json::json!({"hide_shared_layer": true})).unwrap();
    let b = ops::add_widget(&mut p, layer, "button", None).unwrap();
    ops::patch_widget(&mut p, b, &serde_json::json!({"y": 190, "current_on": "home"})).unwrap();
    ops::add_event(&mut p, b, "clicked", "change_screen", serde_json::json!({"screen": "other"})).unwrap();
    p
}

fn text(files: &[codegen::GeneratedFile], path: &str) -> String {
    files.iter().find(|f| f.path == path).or_else(|| in_folder(files, path)).unwrap_or_else(|| panic!("no file {path}: {:?}", files.iter().map(|f| &f.path).collect::<Vec<_>>())).as_str()
}

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("lvs-export-targets-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// An ESPHome export's file by the name it has inside the hidden device folder.
fn in_folder<'a>(files: &'a [codegen::GeneratedFile], path: &str) -> Option<&'a codegen::GeneratedFile> {
    files.iter().find(|f| f.path.split_once('/').is_some_and(|(dir, rest)| dir.starts_with('.') && rest == path))
}

/// Trimmed lines nested inside the first `<key>:` block in `yaml`.
fn nested_yaml<'a>(yaml: &'a str, key: &str) -> Vec<&'a str> {
    let needle = format!("{key}:");
    let mut out = vec![];
    let mut parent_indent = None;
    for line in yaml.lines() {
        let trimmed = line.trim_start();
        let indent = line.len() - trimmed.len();
        match parent_indent {
            Some(p) => {
                if trimmed.is_empty() {
                    continue;
                }
                if indent <= p {
                    break;
                }
                out.push(trimmed);
            }
            None => {
                if trimmed == needle {
                    parent_indent = Some(indent);
                }
            }
        }
    }
    out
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
    assert!(ui.contains("lv.color_hex(0x0A0C11)"));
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
fn esphome_button_taps_are_opt_in_and_keep_local_actions() {
    let mut p = templates::thermostat();
    let id = p.find_by_name("btn_plus").unwrap().id;
    assert!(!p.to_json().contains("esphome_tap"));
    let baseline = p.clone();
    p.find_mut(id).unwrap().esphome_tap = true;
    let p = Project::from_json(&p.to_json()).unwrap();
    for lang in ["c", "micropython", "circuitpython", "esphome"] {
        let export = |project: Project| generate(&with_language(project, lang, "9.6"), None).unwrap().0;
        let before = export(baseline.clone());
        let after = export(p.clone());
        if lang != "esphome" {
            assert_eq!(before.len(), after.len());
            for f in &before {
                assert_eq!(f.content, after.iter().find(|a| a.path == f.path).unwrap().content);
            }
            continue;
        }
        let old = text(&before, "ui.yaml");
        let ui = text(&after, "ui.yaml");
        assert!(!old.contains("\nevent:"));
        assert_eq!(ui.matches("on_click:").count(), old.matches("on_click:").count());
        assert_eq!(ui.matches("event.trigger:").count(), 1);
        assert_eq!(ui.matches("id: lvs_tap_ui_btn_plus").count(), 2);
        assert!(ui.contains("btn_plus tap") && ui.contains("event_type: tap"));
        let dir = scratch("tap");
        write_files(&after, &dir).unwrap();
        std::fs::write(dir.join("thermostat.yaml"), "api:\n").unwrap();
        write_files(&before, &dir).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("thermostat.yaml")).unwrap(), "api:\n");
        assert_eq!(std::fs::read_to_string(dir.join(".thermostat/ui.yaml")).unwrap(), old);
        std::fs::remove_dir_all(dir).unwrap();
    }
}

/// Issue 28: a screen that shows while Home Assistant is not connected.
#[test]
fn esphome_offline_screen_leads_until_home_assistant_connects() {
    let mut p = templates::thermostat();
    assert!(!p.to_json().contains("esphome_offline_screen"));
    let home = p.pages().next().unwrap().name.clone();
    let boot = lvs_core::ops::add_screen(&mut p, Some("boot")).unwrap();
    p.export.esphome_offline_screen = "boot".into();
    lvs_core::ops::rename_widget(&mut p, boot, "waiting").unwrap();
    assert_eq!(p.export.esphome_offline_screen, "waiting", "renaming the screen keeps the setting");
    let p = Project::from_json(&p.to_json()).unwrap();

    let (files, warnings) = generate(&with_language(p.clone(), "esphome", "9.6"), None).unwrap();
    assert!(!warnings.iter().any(|w| w.contains("offline screen")), "{warnings:?}");
    let ui = text(&files, "ui.yaml");
    // ESPHome shows the first page at start-up
    let pages = &ui[ui.find("\n  pages:").unwrap()..];
    assert!(pages.contains("pages:\n    - id: ui_waiting\n      skip: true\n"), "{pages}");
    assert!(ui.contains("\ninterval:\n  - interval: 500ms\n"), "{ui}");
    for part in ["state_subscription_only: true", "lvgl.page.is_showing: ui_waiting", "lvgl.page.show: ui_waiting", "\napi:"] {
        assert!(ui.contains(part), "ui.yaml is missing `{part}`:\n{ui}");
    }
    assert!(ui.contains(&format!("lvgl.page.show: ui_{home}\n")), "{ui}");

    // the preview on the computer has no Home Assistant: it starts on the first other screen and never leaves it
    let preview = text(&files, "preview-ui.yaml");
    assert!(!preview.contains("\napi:") && !preview.contains("\ninterval:") && !preview.contains("skip: true"), "{preview}");
    let at = |id: &str| preview.find(&format!("\n    - id: ui_{id}\n")).unwrap_or_else(|| panic!("no page {id}:\n{preview}"));
    assert!(at(&home) < at("waiting"));

    // a screen that no longer exists is reported, not written
    let mut gone = p.clone();
    gone.export.esphome_offline_screen = "nope".into();
    let (files, warnings) = generate(&with_language(gone, "esphome", "9.6"), None).unwrap();
    assert!(warnings.iter().any(|w| w.contains("`nope` is not a screen")), "{warnings:?}");
    assert!(!text(&files, "ui.yaml").contains("\ninterval:"));
}

#[test]
fn esphome_files_and_structure() {
    let p = with_language(templates::thermostat(), "esphome", "9.6");
    let (files, warnings) = generate(&p, None).unwrap();
    let names: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
    for f in ["thermostat.yaml", ".thermostat/ui.yaml", ".thermostat/preview.yaml", ".thermostat/preview-ui.yaml", ".thermostat/README.md", ".thermostat/ui_helpers.h"] {
        assert!(names.contains(&f), "{f} missing in {names:?}");
    }
    // the ESPHome dashboard lists every YAML file at the top of its folder: only the device file may be there
    assert_eq!(names.iter().filter(|n| !n.starts_with(".thermostat/")).collect::<Vec<_>>(), [&"thermostat.yaml"]);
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
    assert!(!files.iter().find(|f| f.path == "thermostat.yaml").unwrap().overwrite);
    assert!(text(&files, "preview.yaml").contains("platform: sdl"));
    assert!(text(&files, "thermostat.yaml").contains("!include .thermostat/ui.yaml"));
    // paths are relative to the folder of the configuration being run
    assert!(ui.contains("- .thermostat/ui_helpers.h"), "{ui}");
    assert!(text(&files, "preview-ui.yaml").contains("- ui_helpers.h"));
}

fn board_4848(sleep_s: u32) -> Project {
    let b = boards::board("esp32-4848s040").expect("no 4848S040 board");
    let mut p = templates::blank("Panel 4848", 480, 480);
    boards::apply_board(&mut p, b, &boards::Choices::for_board(b));
    p.export.set_language("esphome");
    p.export.esphome_sleep_s = sleep_s;
    p
}

/// A project with two image assets in `dir/assets`: one opaque RGB565 PNG and one with transparency, each used by
/// an image widget.
fn esphome_image_project(dir: &Path) -> Project {
    std::fs::create_dir_all(dir.join("assets")).unwrap();
    image::RgbaImage::from_pixel(2, 2, image::Rgba([255, 0, 0, 255])).save(dir.join("assets/opaque.png")).unwrap();
    image::RgbaImage::from_pixel(2, 2, image::Rgba([0, 255, 0, 128])).save(dir.join("assets/alpha.png")).unwrap();
    let mut p = templates::blank("Images", 320, 240);
    p.assets.push(Asset::new(100, "opaque", "image", "assets/opaque.png", "rgb565"));
    p.assets.push(Asset::new(101, "alpha", "image", "assets/alpha.png", "auto"));
    let s = p.screens[0].id;
    for name in ["opaque", "alpha"] {
        let id = ops::add_widget(&mut p, s, "image", None).unwrap();
        p.find_mut(id).unwrap().props.insert("src".into(), name.into());
    }
    with_language(p, "esphome", "9.6")
}

#[test]
fn esphome_images_use_the_file_image_platform() {
    let dir = scratch("esphome-images");
    let p = esphome_image_project(&dir);
    let (files, warnings) = generate(&p, Some(&dir)).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let ui = text(&files, "preview-ui.yaml");
    let folder = lvs_core::esphome::device_name(&p);
    assert!(text(&files, "ui.yaml").contains(&format!("file: \".{folder}/assets/alpha.png\"")), "the panel's package names files from the folder above");
    assert!(
        ui.contains("image:\n  - platform: file\n    file: \"assets/alpha.png\"\n    id: ui_img_alpha\n    type: RGB565\n    transparency: alpha_channel\n  - platform: file\n    file: \"assets/opaque.png\"\n    id: ui_img_opaque\n    type: RGB565\n"),
        "image entries do not use platform: file:\n{ui}"
    );
    assert_eq!(ui.matches("- platform: file").count(), 2, "{ui}");
    assert_eq!(ui.matches("transparency: alpha_channel").count(), 1, "only the alpha image declares transparency:\n{ui}");
    assert!(!ui.contains("- file:"), "old image list-item shape without platform:\n{ui}");
    for name in ["opaque", "alpha"] {
        let path = format!("assets/{name}.png");
        let emitted = in_folder(&files, &path).unwrap_or_else(|| panic!("{path} not emitted"));
        assert_eq!(emitted.content, std::fs::read(dir.join(&path)).unwrap());
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// A project whose screen background, a widget style block, a shared style and an image widget all
/// use the image asset `bg`, and whose theme and a shared style use the font asset `brand`.
fn background_asset_project(dir: &Path) -> Project {
    std::fs::create_dir_all(dir.join("assets")).unwrap();
    image::RgbaImage::from_pixel(2, 2, image::Rgba([10, 20, 30, 255])).save(dir.join("assets/bg.png")).unwrap();
    let font = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts/Inter.ttf")).unwrap();
    std::fs::write(dir.join("assets/brand.ttf"), font).unwrap();
    let mut p = templates::blank("Background", 320, 240);
    p.assets.push(Asset::new(100, "bg", "image", "assets/bg.png", "rgb565"));
    p.assets.push(Asset::new(101, "brand", "font", "assets/brand.ttf", "auto"));
    p.theme.font = "ttf:brand:18".into();
    let s = p.screens[0].id;
    ops::patch_widget(&mut p, s, &serde_json::json!({"style": {"bg_image_src": "bg", "bg_color": "#101010"}})).unwrap();
    let btn = ops::add_widget(&mut p, s, "button", None).unwrap();
    ops::rename_widget(&mut p, btn, "go").unwrap();
    ops::set_local_style(p.find_mut(btn).unwrap(), "main:pressed", "bg_image_src", Some(serde_json::json!("bg"))).unwrap();
    let sid = ops::add_style(&mut p, "card").unwrap();
    let main: Props = serde_json::from_value(serde_json::json!({"bg_image_src": "bg", "bg_color": "#222222", "text_font": "ttf:brand:20"})).unwrap();
    ops::update_style_block(&mut p, sid, "main", main).unwrap();
    let block: Props = serde_json::from_value(serde_json::json!({"bg_image_src": "bg"})).unwrap();
    ops::update_style_block(&mut p, sid, "main:checked", block).unwrap();
    p.find_mut(btn).unwrap().style_refs.push(StyleRef { style: "card".into(), selector: "main".into() });
    let pic = ops::add_widget(&mut p, s, "image", None).unwrap();
    ops::rename_widget(&mut p, pic, "picture").unwrap();
    p.find_mut(pic).unwrap().props.insert("src".into(), serde_json::json!("bg"));
    p
}

#[test]
fn removed_and_dangling_assets_are_omitted_from_exports() {
    let dir = scratch("removed-asset");
    let src = background_asset_project(&dir);
    let mut clean = src.clone();
    ops::remove_asset(&mut clean, "bg").unwrap();
    ops::remove_asset(&mut clean, "brand").unwrap();
    assert!(validate::validate(&clean).iter().all(|i| i.level != validate::Level::Error));
    let mut dangling = src;
    dangling.assets.retain(|a| a.name != "bg" && a.name != "brand");
    let issues = validate::validate(&dangling);
    assert!(issues.iter().any(|i| i.level == validate::Level::Warning && i.message.contains("image `bg` is not an asset")), "{issues:?}");
    assert!(issues.iter().any(|i| i.level == validate::Level::Error && i.message.contains("font asset `brand` does not exist")), "{issues:?}");

    let no_asset_files = |files: &[codegen::GeneratedFile]| {
        let extra: Vec<&String> = files.iter().map(|f| &f.path).filter(|p| p.contains("bg") || p.contains("brand")).collect();
        assert!(extra.is_empty(), "orphaned asset files were emitted: {extra:?}");
    };
    for (label, p) in [("clean", clean), ("dangling", dangling)] {
        // ESPHome
        let (files, warnings) = generate(&with_language(p.clone(), "esphome", "9.6"), Some(&dir)).unwrap();
        let ui = text(&files, "ui.yaml");
        for needle in ["bg_image_src", "ui_img_bg", "ui_font_brand", "assets/bg", "assets/brand"] {
            assert!(!ui.contains(needle), "{label}: ESPHome still references `{needle}`:\n{ui}");
        }
        no_asset_files(&files);
        if label == "dangling" {
            assert!(
                warnings.iter().any(|w| w.contains("image `bg` is not an asset")) && warnings.iter().any(|w| w.contains("font asset `brand` does not exist")),
                "{label}: dangling references should be warned about: {warnings:?}"
            );
        }

        // C
        let (files, _) = generate(&with_language(p.clone(), "c", "9.6"), Some(&dir)).unwrap();
        let all: String = files.iter().filter(|f| f.path.ends_with(".c") || f.path.ends_with(".h")).map(|f| f.as_str()).collect();
        for needle in ["bg_image_src", "ui_img_bg", "ui_font_brand", "ttf:brand"] {
            assert!(!all.contains(needle), "{label}: C still references `{needle}`");
        }
        no_asset_files(&files);

        // MicroPython and CircuitPython
        for lang in ["micropython", "circuitpython"] {
            let (files, _) = generate(&with_language(p.clone(), lang, "9.6"), Some(&dir)).unwrap();
            let ui = text(&files, "ui.py");
            for needle in ["bg_image_src", "ui_img_bg", "ui_font_brand", "ttf:brand", "assets/bg", "assets/brand"] {
                assert!(!ui.contains(needle), "{label}/{lang} still references `{needle}`:\n{ui}");
            }
            no_asset_files(&files);
        }
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn esphome_hardware_package_and_sleep() {
    let (files, warnings) = generate(&board_4848(0), None).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let hw = text(&files, "hardware.yaml");
    for part in [
        "psram:\n  mode: octal\n  speed: 80MHz",
        "platform: ledc",
        "id: backlight_output",
        "pin: GPIO38",
        "id: display_backlight",
        "id: lcd_spi",
        "clk_pin: GPIO48",
        "mosi_pin: GPIO47",
        "id: touchscreen_bus",
        "sda: GPIO19",
        "number: GPIO45",
        "platform: st7701s",
        "id: tft_display",
        "spi_mode: MODE3",
        "data_rate: 2MHz",
        "color_order: RGB",
        "pclk_frequency: 12MHz",
        "hsync_pulse_width: 8",
        "vsync_back_porch: 10",
        "init_sequence:\n      - 1\n      - [0xFF, 0x77, 0x01, 0x00, 0x00, 0x10]\n      - [0xCD, 0x00]",
        "red:\n        - GPIO11",
        "blue:\n        - GPIO4",
        "platform: gt911",
        "id: tft_touch",
        "x_max: 480",
        "displays:\n    - tft_display",
        "touchscreens:\n    - tft_touch",
    ] {
        assert!(hw.contains(part), "hardware.yaml is missing `{part}`:\n{hw}");
    }
    for absent in ["on_idle", "lvgl.pause", "lvgl.is_paused", "lvgl.resume", "lvgl.widget.redraw", "light.turn_on", "light.turn_off"] {
        assert!(!hw.contains(absent), "sleep is off but hardware.yaml has `{absent}`:\n{hw}");
    }
    assert!(in_folder(&files, "hardware.yaml").unwrap().overwrite, "hardware.yaml follows the board settings on every export");
    let device = &files[0];
    let folder = format!(".{}", device.path.strip_suffix(".yaml").unwrap());
    let dev = device.as_str();
    assert!(dev.contains(&format!("  ui: !include {folder}/ui.yaml\n  hardware: !include {folder}/hardware.yaml\n")), "{dev}");
    assert!(!device.overwrite);
    let ui = text(&files, "ui.yaml");
    assert!(ui.contains("\nlvgl:\n") && !ui.contains("tft_display"), "the UI package stays hardware free:\n{ui}");
    let prev = text(&files, "preview.yaml");
    assert!(prev.contains("platform: sdl") && !prev.contains("hardware.yaml") && !prev.contains("tft_display"), "{prev}");

    let (files, _) = generate(&board_4848(5), None).unwrap();
    let hw = text(&files, "hardware.yaml");
    for part in [
        "on_idle:\n    timeout: 5s\n    then:\n      - light.turn_off: display_backlight\n      - lvgl.pause:\n          show_snow: false",
        "    on_release:\n      then:\n        - if:\n            condition:\n              lvgl.is_paused: {}\n            then:\n              - light.turn_on: display_backlight\n              - lvgl.resume: {}\n              - lvgl.widget.redraw: {}",
        "lvgl.is_paused: {}",
        "light.turn_on: display_backlight",
        "lvgl.resume: {}",
        "lvgl.widget.redraw: {}",
    ] {
        assert!(hw.contains(part), "sleep YAML is missing `{part}`:\n{hw}");
    }
    assert!(!hw.contains("on_touch"), "the wake touch trigger must be on_release:\n{hw}");
    let ui = text(&files, "ui.yaml");
    assert!(!ui.contains("on_idle") && !ui.contains("lvgl.pause"), "{ui}");
}

#[test]
fn esphome_sleep_without_backlight_never_references_a_missing_light() {
    let mut p = board_4848(5);
    let board = lvs_core::boards::board("esp32-4848s040").unwrap();
    let mut hw = (board.hardware.unwrap())();
    hw.backlight = lvs_core::hw::Backlight::None;
    p.display.hw = Some(hw);
    let (files, warnings) = generate(&p, None).unwrap();
    let yaml = text(&files, "hardware.yaml");
    assert!(yaml.contains("lvgl.pause:") && yaml.contains("lvgl.resume:"), "{yaml}");
    for absent in ["display_backlight", "backlight_output", "light.turn_on", "light.turn_off"] {
        assert!(!yaml.contains(absent), "no backlight but hardware.yaml has `{absent}`:\n{yaml}");
    }
    assert!(warnings.iter().any(|w| w.contains("no backlight")), "{warnings:?}");
}

#[test]
fn esphome_sleep_without_hardware_never_references_missing_ids() {
    let mut p = with_language(templates::blank("No board", 320, 240), "esphome", "9.6");
    p.export.esphome_sleep_s = 5;
    let (files, warnings) = generate(&p, None).unwrap();
    assert!(in_folder(&files, "hardware.yaml").is_none(), "no hardware description, no hardware.yaml");
    assert!(warnings.iter().any(|w| w.contains("sleep")), "the user is told why sleep is off: {warnings:?}");
    for f in &files {
        let text = f.as_str();
        for absent in ["on_idle", "display_backlight", "lvgl.pause", "lvgl.is_paused", "lvgl.resume", "lvgl.widget.redraw"] {
            assert!(!text.contains(absent), "{} has a dangling `{absent}`:\n{text}", f.path);
        }
    }
    assert!(!text(&files, "no-board.yaml").contains("hardware.yaml"));
}

#[test]
fn esphome_helpers_only_use_widgets_esphome_enabled() {
    // ESPHome writes `LV_USE_<WIDGET> 0` into lv_conf.h for every widget the YAML does not use, which removes the
    // class and its functions from the headers: the helpers must ask first (issue 6).
    let p = with_language(templates::thermostat(), "esphome", "9.6");
    let (files, _) = generate(&p, None).unwrap();
    let h = text(&files, "ui_helpers.h");
    for (call, flag) in [("lv_arc_class", "LV_USE_ARC"), ("lv_slider_class", "LV_USE_SLIDER"), ("lv_bar_class", "LV_USE_BAR"), ("lv_label_class", "LV_USE_LABEL")] {
        let at = h.find(call).unwrap_or_else(|| panic!("{call} not used"));
        let before = &h[..at];
        let open = before.rfind(&format!("#if {flag}")).unwrap_or_else(|| panic!("{call} is not guarded by {flag}:\n{h}"));
        assert!(!before[open..].contains("#endif"), "{call} sits outside its `#if {flag}`:\n{h}");
    }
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
fn esphome_icon_font_gets_only_used_glyphs_and_keeps_its_cmap() {
    // A font with no ASCII (like Material Design Icons) must get only its used/declared glyphs,
    // not the printable ASCII baseline, and its subset must keep a cmap.
    use lvs_core::fontsub;
    let mut p = templates::blank("icon", 200, 100);
    let dir = scratch("esphome-icon-glyphs");
    std::fs::create_dir_all(&dir).unwrap();
    let inter = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts/Inter.ttf")).unwrap();
    let only_l = fontsub::subset_ttf(&inter, &"ł".chars().collect()).unwrap();
    let icon_font = fontsub::subset_ttf(&only_l.bytes, &"ł".chars().collect()).unwrap();
    std::fs::write(dir.join("icon.ttf"), &icon_font.bytes).unwrap();
    let mut font = Asset::new(101, "icons", "font", "icon.ttf", "auto");
    font.glyphs.push(FontGlyph { name: "lstroke".into(), code: "U+0142".into() });
    p.assets.push(font);
    let s = p.screens[0].id;
    let lb = ops::add_widget(&mut p, s, "label", None).unwrap();
    ops::set_local_style(p.find_mut(lb).unwrap(), "main", "text_font", Some(serde_json::json!("ttf:icons:20"))).unwrap();
    p.find_mut(lb).unwrap().props.insert("text".into(), "\\N{lstroke}".into());
    let (files, warnings) = generate(&with_language(p, "esphome", "9.6"), Some(&dir)).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let ui = text(&files, "ui.yaml");
    let glyphs_line = ui.lines().find(|l| l.trim_start().starts_with("glyphs:")).unwrap_or_else(|| panic!("no glyphs:\n{ui}"));
    let glyphs = glyphs_line.split('"').nth(1).unwrap_or_else(|| panic!("no quoted glyph list: {glyphs_line}"));
    assert_eq!(glyphs, "ł", "icon font must get only its used/declared glyphs: {glyphs_line}");
    assert!(ui.contains("text: \"ł\""), "named glyph is resolved in YAML: {ui}");
    let ttf = in_folder(&files, "assets/icons.ttf").unwrap();
    assert!(fontsub::has_cmap(&ttf.content), "subset font lost its cmap");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn esphome_glyph_escapes_are_yaml_escaped_once() {
    let mut p = templates::blank("escapes", 200, 100);
    let s = p.screens[0].id;
    let lb = ops::add_widget(&mut p, s, "label", None).unwrap();
    p.find_mut(lb).unwrap().props.insert("text".into(), "\\U000F0643".into());
    let (files, _) = generate(&with_language(p, "esphome", "9.6"), None).unwrap();
    let ui = text(&files, "ui.yaml");
    assert!(ui.contains("text: \"\\U000F0643\""), "supplementary PUA is escaped once in YAML:\n{ui}");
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

#[test]
fn esphome_device_name_can_be_chosen() {
    let mut p = with_language(templates::blank("My Living Room: thermostat panel by the door", 320, 240), "esphome", "9.6");
    assert_eq!(esphome::device_name(&p), "my-living-room--thermostat-pane", "ESPHome allows 31 characters");
    assert!(!p.to_json().contains("esphome_name"), "unset is left out of the file");
    p.export.esphome_name = "Hall Panel".into();
    let p = Project::from_json(&p.to_json()).unwrap();
    let (files, _) = generate(&p, None).unwrap();
    assert_eq!(files[0].path, "hall-panel.yaml");
    assert!(files[1..].iter().all(|f| f.path.starts_with(".hall-panel/")));
    assert!(files[0].as_str().contains("name: hall-panel\n"));
    let mut secrets = p.clone();
    secrets.export.esphome_name = "secrets".into();
    assert_eq!(esphome::device_name(&secrets), "secrets-ui", "secrets.yaml is ESPHome's own");
}

#[test]
fn esphome_device_name_survives_a_project_rename() {
    let mut p = with_language(templates::thermostat(), "esphome", "9.6");
    assert!(esphome::keep_device_name(&mut p));
    p.name = "Bedroom".into();
    assert!(!esphome::keep_device_name(&mut p), "a stored name is not replaced");
    let (files, _) = generate(&Project::from_json(&p.to_json()).unwrap(), None).unwrap();
    assert_eq!(files[0].path, "thermostat.yaml");
    let mut c = templates::thermostat();
    assert!(!esphome::keep_device_name(&mut c) && c.export.esphome_name.is_empty(), "other targets are left alone");
}

#[test]
fn esphome_old_flat_export_is_carried_over() {
    let p = with_language(templates::thermostat(), "esphome", "9.6");
    let dir = scratch("old-layout");
    let old_device = "# device.yaml\n# Created once by LV Studio 0.8.0. This file is yours: it is never overwritten.\n\nwifi:\n  ssid: home\n\npackages:\n  ui: !include ui.yaml\n  hardware: !include hardware.yaml\n";
    std::fs::write(dir.join("device.yaml"), old_device).unwrap();
    std::fs::write(dir.join("ui.yaml"), "# ui.yaml\n# Generated by LV Studio 0.8.0.\n").unwrap();
    std::fs::write(dir.join("ui_events.h"), "// mine\n").unwrap();
    let export = || {
        let (mut files, _) = generate(&p, None).unwrap();
        // as if a `Call function` action had asked for it
        files.push(codegen::GeneratedFile { path: ".thermostat/ui_events.h".into(), content: b"// stub\n".to_vec(), overwrite: false });
        let notes = esphome::adopt_old_layout(&mut files, &dir);
        write_files(&files, &dir).unwrap();
        notes
    };
    let notes = export().join("\n");
    let read = |f: &str| std::fs::read_to_string(dir.join(f)).unwrap();
    let new = read("thermostat.yaml");
    assert!(new.contains("ssid: home") && new.contains("!include .thermostat/ui.yaml") && new.contains("!include .thermostat/hardware.yaml"), "{new}");
    assert_eq!(read(".thermostat/ui_events.h"), "// mine\n");
    assert_eq!(read("device.yaml"), old_device, "nothing of the user's is changed");
    assert!(notes.contains("copied to `thermostat.yaml`") && notes.contains("no longer updated"), "{notes}");

    // a device file of the user's own is left alone, with a note saying what to add
    std::fs::write(dir.join("thermostat.yaml"), "wifi:\n").unwrap();
    std::fs::remove_file(dir.join("ui.yaml")).unwrap();
    let notes = export().join("\n");
    assert_eq!(read("thermostat.yaml"), "wifi:\n");
    assert!(notes.contains("does not include the UI") && !notes.contains("no longer updated"), "{notes}");
    // and once it does, there is nothing to say
    std::fs::write(dir.join("thermostat.yaml"), "packages:\n  ui: !include .thermostat/ui.yaml\n").unwrap();
    assert!(export().is_empty());
    // other targets are not looked at
    let (mut c, _) = generate(&templates::thermostat(), None).unwrap();
    assert!(esphome::adopt_old_layout(&mut c, &dir).is_empty());
    let _ = std::fs::remove_dir_all(dir);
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
    if scr.get_parent() is not None:  # the shared layer
        continue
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
    if scr.get_parent() is not None:  # the shared layer
        continue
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
    if scr.get_parent() is not None:  # the shared layer
        continue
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

fn shared_style_blocks_project() -> Project {
    let mut p = templates::blank("shared-styles", 320, 240);
    let scr = p.screens[0].id;
    let go = ops::add_widget(&mut p, scr, "button", None).unwrap();
    ops::rename_widget(&mut p, go, "go").unwrap();
    let pad = ops::add_widget(&mut p, scr, "buttonmatrix", None).unwrap();
    ops::rename_widget(&mut p, pad, "pad").unwrap();
    let sid = ops::add_style(&mut p, "button").unwrap();
    ops::update_style_block(&mut p, sid, "main", serde_json::from_value(serde_json::json!({ "bg_color": "#333333", "radius": 8 })).unwrap()).unwrap();
    ops::update_style_block(&mut p, sid, "main:pressed", serde_json::from_value(serde_json::json!({ "bg_color": "#111111" })).unwrap()).unwrap();
    ops::update_style_block(&mut p, sid, "main:checked", serde_json::from_value(serde_json::json!({ "bg_color": "#111111", "text_color": "#F6FF00" })).unwrap()).unwrap();
    p.find_mut(go).unwrap().style_refs.push(StyleRef { style: "button".into(), selector: "main".into() });
    let kid = ops::add_style(&mut p, "keys").unwrap();
    ops::update_style_block(&mut p, kid, "items:pressed", serde_json::from_value(serde_json::json!({ "bg_color": "#555555" })).unwrap()).unwrap();
    ops::update_style_block(&mut p, kid, "items:checked", serde_json::from_value(serde_json::json!({ "bg_color": "#666666" })).unwrap()).unwrap();
    p.find_mut(pad).unwrap().style_refs.push(StyleRef { style: "keys".into(), selector: "main".into() });
    p
}

#[test]
fn shared_style_blocks_export_to_all_targets() {
    let p = shared_style_blocks_project();
    let (files, warnings) = generate(&p, None).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let ui_c = text(&files, "ui.c");
    let home_c = text(&files, "screens/ui_home.c");
    for name in ["ui_style_button", "ui_style_button_pressed", "ui_style_button_checked", "ui_style_keys_items_pressed", "ui_style_keys_items_checked"] {
        assert!(ui_c.contains(&format!("lv_style_t {name};")), "missing style {name}:\n{ui_c}");
    }
    assert!(!ui_c.contains("lv_style_t ui_style_keys;"), "the keys style has no main block:\n{ui_c}");
    assert!(home_c.contains("lv_obj_add_style(ui_go, &ui_style_button, LV_PART_MAIN | LV_STATE_DEFAULT)"), "{home_c}");
    assert!(home_c.contains("lv_obj_add_style(ui_go, &ui_style_button_pressed, LV_PART_MAIN | LV_STATE_PRESSED)"), "{home_c}");
    assert!(home_c.contains("lv_obj_add_style(ui_go, &ui_style_button_checked, LV_PART_MAIN | LV_STATE_CHECKED)"), "{home_c}");
    assert!(home_c.contains("lv_obj_add_style(ui_pad, &ui_style_keys_items_pressed, LV_PART_ITEMS | LV_STATE_PRESSED)"), "{home_c}");
    assert!(home_c.contains("lv_obj_add_style(ui_pad, &ui_style_keys_items_checked, LV_PART_ITEMS | LV_STATE_CHECKED)"), "{home_c}");

    for lang in ["micropython", "circuitpython"] {
        let (files, warnings) = generate(&with_language(p.clone(), lang, "9.6"), None).unwrap();
        assert!(warnings.is_empty(), "{lang}: {warnings:?}");
        let py = text(&files, "ui.py");
        for name in ["ui_style_button", "ui_style_button_pressed", "ui_style_button_checked", "ui_style_keys_items_pressed", "ui_style_keys_items_checked"] {
            assert!(py.contains(&format!("{name} = lv.style_t()")), "{lang} misses style {name}:\n{py}");
        }
        assert!(!py.contains("ui_style_keys = lv.style_t()"), "{lang}:\n{py}");
        assert!(py.contains("ui_go.add_style(ui_style_button, lv.PART.MAIN | lv.STATE.DEFAULT)"), "{lang}:\n{py}");
        assert!(py.contains("ui_go.add_style(ui_style_button_pressed, lv.PART.MAIN | lv.STATE.PRESSED)"), "{lang}:\n{py}");
        assert!(py.contains("ui_go.add_style(ui_style_button_checked, lv.PART.MAIN | lv.STATE.CHECKED)"), "{lang}:\n{py}");
        assert!(py.contains("ui_pad.add_style(ui_style_keys_items_pressed, lv.PART.ITEMS | lv.STATE.PRESSED)"), "{lang}:\n{py}");
        assert!(py.contains("ui_pad.add_style(ui_style_keys_items_checked, lv.PART.ITEMS | lv.STATE.CHECKED)"), "{lang}:\n{py}");
    }

    let (files, warnings) = generate(&with_language(p.clone(), "esphome", "9.6"), None).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let yaml = text(&files, "ui.yaml");
    assert!(yaml.contains("id: ui_style_button"), "base style definition missing:\n{yaml}");
    assert!(!yaml.contains("ui_style_button_pressed") && !yaml.contains("ui_style_button_checked"), "blocks are inlined, not style definitions:\n{yaml}");
    assert!(yaml.contains("styles:\n") && yaml.contains("- ui_style_button"), "button uses the base shared style:\n{yaml}");
    assert!(yaml.contains("bg_color: 0x333333"), "{yaml}");
    assert!(yaml.contains("pressed:\n") && yaml.contains("bg_color: 0x111111"), "{yaml}");
    assert!(yaml.contains("checked:\n") && yaml.contains("text_color: 0xF6FF00"), "{yaml}");
    assert!(yaml.contains("items:\n"), "button matrix items block missing:\n{yaml}");
    assert!(yaml.contains("bg_color: 0x555555") && yaml.contains("bg_color: 0x666666"), "{yaml}");
    assert!(!warnings.iter().any(|w| w.contains("only applies shared styles to the main part")), "{warnings:?}");
}

#[test]
fn legacy_shared_style_on_state_exports_in_esphome() {
    let mut p = templates::blank("legacy", 320, 240);
    let scr = p.screens[0].id;
    let go = ops::add_widget(&mut p, scr, "button", None).unwrap();
    ops::rename_widget(&mut p, go, "go").unwrap();
    let sid = ops::add_style(&mut p, "legacy").unwrap();
    ops::update_style_block(&mut p, sid, "main", serde_json::from_value(serde_json::json!({ "bg_color": "#123456", "radius": 6 })).unwrap()).unwrap();
    p.find_mut(go).unwrap().style_refs.push(StyleRef { style: "legacy".into(), selector: "main:pressed".into() });
    let (files, warnings) = generate(&with_language(p, "esphome", "9.6"), None).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let yaml = text(&files, "ui.yaml");
    let pages = &yaml[yaml.find("pages:").expect("pages section")..];
    let pressed = nested_yaml(pages, "pressed");
    assert!(!pressed.is_empty(), "pressed block missing:\n{yaml}");
    assert!(
        pressed.iter().any(|l| *l == "bg_color: 0x123456"),
        "the widget's inlined pressed block must set the style's bg colour: {pressed:?}\n{yaml}"
    );
    assert!(
        pressed.iter().any(|l| *l == "radius: 6"),
        "the widget's inlined pressed block must set the style's radius: {pressed:?}\n{yaml}"
    );
    assert!(yaml.contains("id: ui_style_legacy"), "the style definition stays valid:\n{yaml}");
}

fn single_style_ref_project(selector: &str) -> Project {
    let mut p = templates::blank("ref", 320, 240);
    let scr = p.screens[0].id;
    let go = ops::add_widget(&mut p, scr, "button", None).unwrap();
    ops::rename_widget(&mut p, go, "go").unwrap();
    let sid = ops::add_style(&mut p, "button").unwrap();
    let main: Props = serde_json::from_value(serde_json::json!({ "bg_color": "#333333", "radius": 8 })).unwrap();
    ops::update_style_block(&mut p, sid, "main", main).unwrap();
    let pressed: Props = serde_json::from_value(serde_json::json!({ "bg_color": "#111111" })).unwrap();
    ops::update_style_block(&mut p, sid, "main:pressed", pressed).unwrap();
    let checked: Props = serde_json::from_value(serde_json::json!({ "bg_color": "#111111", "text_color": "#F6FF00" })).unwrap();
    ops::update_style_block(&mut p, sid, "main:checked", checked).unwrap();
    p.find_mut(go).unwrap().style_refs.push(StyleRef { style: "button".into(), selector: selector.into() });
    p
}

#[test]
fn shared_style_non_main_ref_exact_block_and_fallback() {
    // exact block match: the main:pressed ref applies the pressed block once and the checked block,
    // without applying the base block under pressed
    let p = single_style_ref_project("main:pressed");
    let (files, warnings) = generate(&p, None).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let c = text(&files, "screens/ui_home.c");
    assert!(c.contains("lv_obj_add_style(ui_go, &ui_style_button_pressed, LV_PART_MAIN | LV_STATE_PRESSED)"), "{c}");
    assert!(c.contains("lv_obj_add_style(ui_go, &ui_style_button_checked, LV_PART_MAIN | LV_STATE_CHECKED)"), "{c}");
    assert!(!c.contains("lv_obj_add_style(ui_go, &ui_style_button,"), "exact match does not apply the base style:\n{c}");

    let (files, warnings) = generate(&with_language(p, "esphome", "9.6"), None).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let yaml = text(&files, "ui.yaml");
    let pages = &yaml[yaml.find("pages:").expect("pages section")..];
    assert!(!pages.contains("bg_color: 0x333333"), "exact match does not inline the base style:\n{pages}");
    let pressed = nested_yaml(pages, "pressed");
    assert!(pressed.iter().any(|l| *l == "bg_color: 0x111111"), "pressed block: {pressed:?}\n{pages}");
    let checked = nested_yaml(pages, "checked");
    assert!(
        checked.iter().any(|l| *l == "bg_color: 0x111111") && checked.iter().any(|l| *l == "text_color: 0xF6FF00"),
        "checked block: {checked:?}\n{pages}"
    );

    // fallback: a non-main ref with no matching block applies the base block under that selector,
    // plus every extra block under its own selector
    let p = single_style_ref_project("main:hovered");
    let (files, warnings) = generate(&p, None).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let c = text(&files, "screens/ui_home.c");
    assert!(c.contains("lv_obj_add_style(ui_go, &ui_style_button, LV_PART_MAIN | LV_STATE_HOVERED)"), "{c}");
    assert!(c.contains("lv_obj_add_style(ui_go, &ui_style_button_pressed, LV_PART_MAIN | LV_STATE_PRESSED)"), "{c}");
    assert!(c.contains("lv_obj_add_style(ui_go, &ui_style_button_checked, LV_PART_MAIN | LV_STATE_CHECKED)"), "{c}");

    let (files, warnings) = generate(&with_language(p, "esphome", "9.6"), None).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let yaml = text(&files, "ui.yaml");
    let pages = &yaml[yaml.find("pages:").expect("pages section")..];
    let hovered = nested_yaml(pages, "hovered");
    assert!(
        hovered.iter().any(|l| *l == "bg_color: 0x333333") && hovered.iter().any(|l| *l == "radius: 8"),
        "hovered fallback block: {hovered:?}\n{pages}"
    );
    let pressed = nested_yaml(pages, "pressed");
    assert!(pressed.iter().any(|l| *l == "bg_color: 0x111111"), "pressed block: {pressed:?}\n{pages}");
}

#[test]
fn esphome_local_style_overrides_shared_block_on_same_selector() {
    let mut p = templates::blank("override", 320, 240);
    let scr = p.screens[0].id;
    let go = ops::add_widget(&mut p, scr, "button", None).unwrap();
    ops::rename_widget(&mut p, go, "go").unwrap();
    let sid = ops::add_style(&mut p, "button").unwrap();
    ops::update_style_block(&mut p, sid, "main", serde_json::from_value(serde_json::json!({ "bg_color": "#333333" })).unwrap()).unwrap();
    ops::update_style_block(
        &mut p,
        sid,
        "main:pressed",
        serde_json::from_value(serde_json::json!({ "bg_color": "#111111", "radius": 5 })).unwrap(),
    )
    .unwrap();
    p.find_mut(go).unwrap().style_refs.push(StyleRef { style: "button".into(), selector: "main".into() });
    ops::set_local_style(p.find_mut(go).unwrap(), "main:pressed", "bg_color", Some(serde_json::json!("#222222"))).unwrap();
    let (files, warnings) = generate(&with_language(p, "esphome", "9.6"), None).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let yaml = text(&files, "ui.yaml");
    let pages = &yaml[yaml.find("pages:").expect("pages section")..];
    assert_eq!(pages.matches("pressed:\n").count(), 1, "one pressed block, not duplicated:\n{pages}");
    let pressed = nested_yaml(pages, "pressed");
    assert_eq!(pressed.iter().filter(|l| **l == "bg_color: 0x222222").count(), 1, "{pressed:?}\n{pages}");
    assert!(!pressed.iter().any(|l| *l == "bg_color: 0x111111"), "local value wins over the shared block: {pressed:?}");
    assert!(pressed.iter().any(|l| *l == "radius: 5"), "other shared block properties stay: {pressed:?}");
}

#[test]
fn esphome_warns_with_shared_style_name_for_multi_state_block() {
    let mut p = templates::blank("warn", 320, 240);
    let scr = p.screens[0].id;
    let go = ops::add_widget(&mut p, scr, "button", None).unwrap();
    ops::rename_widget(&mut p, go, "go").unwrap();
    let sid = ops::add_style(&mut p, "button").unwrap();
    ops::update_style_block(&mut p, sid, "main", serde_json::from_value(serde_json::json!({ "bg_color": "#333333" })).unwrap()).unwrap();
    ops::update_style_block(&mut p, sid, "main:pressed+focused", serde_json::from_value(serde_json::json!({ "bg_color": "#111111" })).unwrap()).unwrap();
    p.find_mut(go).unwrap().style_refs.push(StyleRef { style: "button".into(), selector: "main".into() });
    let (files, warnings) = generate(&with_language(p, "esphome", "9.6"), None).unwrap();
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("shared style `button`") && w.contains("several states at once") && w.contains("only `pressed` is kept")),
        "{warnings:?}"
    );
    assert!(!warnings.iter().any(|w| w.contains("button_pressed_focused")), "warnings should name the user's style:\n{warnings:?}");
    let yaml = text(&files, "ui.yaml");
    assert!(yaml.contains("pressed:\n") && yaml.contains("bg_color: 0x111111"), "{yaml}");
    assert!(!yaml.contains("focused:\n"), "{yaml}");
}

fn ha_action_panel(action: &str, entity: &str) -> Project {
    let mut p = templates::blank("Button action", 320, 240);
    p.export.set_language("esphome");
    let scr = p.screens[0].id;
    let lbl = ops::add_widget(&mut p, scr, "label", None).unwrap();
    ops::rename_widget(&mut p, lbl, "lbl").unwrap();
    let go = ops::add_widget(&mut p, scr, "button", None).unwrap();
    ops::rename_widget(&mut p, go, "go").unwrap();
    ops::add_event(&mut p, go, "clicked", "set_text", serde_json::json!({ "target": "lbl", "text": "pressed" })).unwrap();
    let w = p.find_mut(go).unwrap();
    w.esphome_tap = true;
    w.home_assistant_action = Some(HomeAssistantAction { action: action.into(), entity: entity.into() });
    p
}

#[test]
fn home_assistant_action_on_a_button_exports_guarded_service_call() {
    let p = ha_action_panel("scene.turn_on", "scene.movie_night");
    let (files, warnings) = generate(&p, None).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let yaml = text(&files, "ui.yaml");
    assert!(yaml.contains("\napi:") || yaml.starts_with("api:"), "scene-only project must enable the API:\n{yaml}");
    assert!(!yaml.contains("on_client_disconnected"), "no link disconnect handler is needed for an action-only project:\n{yaml}");
    let pages = &yaml[yaml.find("pages:").expect("pages section")..];
    assert_eq!(pages.matches("on_click:").count(), 1, "one on_click list:\n{pages}");
    assert!(pages.contains("api.connected: {}"), "plain connection guard (no state subscription required):\n{pages}");
    assert!(!pages.contains("state_subscription_only: true"), "{pages}");
    assert!(pages.contains("action: scene.turn_on") && pages.contains("entity_id: \"scene.movie_night\""), "{pages}");
    assert!(pages.contains("lvgl.label.update:") && pages.contains("text: \"pressed\""), "local click action stays:\n{pages}");
    assert!(pages.contains("event.trigger:") && pages.contains("event_type: tap"), "tap event stays:\n{pages}");
    // the guard wraps the action, not just the whole button
    let guard = pages.find("api.connected:").unwrap();
    let call = pages.find("homeassistant.action:").unwrap();
    assert!(guard < call, "homeassistant.action must be inside the api.connected branch:\n{pages}");

    let preview = text(&files, "preview.yaml");
    assert!(preview.contains("!include preview-ui.yaml"), "{preview}");
    let preview_ui = text(&files, "preview-ui.yaml");
    assert!(!preview_ui.contains("homeassistant.action") && !preview_ui.contains("scene.movie_night"), "{preview_ui}");
    assert!(!preview_ui.contains("\napi:") && !preview_ui.contains("on_client_disconnected"), "{preview_ui}");

    // other non-scene actions work too
    let other = ha_action_panel("script.turn_on", "script.morning");
    let (files, warnings) = generate(&other, None).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let yaml = text(&files, "ui.yaml");
    assert!(yaml.contains("action: script.turn_on") && yaml.contains("entity_id: \"script.morning\""), "{yaml}");
    assert_eq!(other.find_by_name("go").unwrap().home_assistant_action.as_ref().unwrap().problem(), None);

    // scene.activate is accepted as an alias and written as the real HA action scene.turn_on
    let alias = ha_action_panel("scene.activate", "scene.movie_night");
    assert_eq!(alias.find_by_name("go").unwrap().home_assistant_action.as_ref().unwrap().problem(), None);
    let (files, warnings) = generate(&alias, None).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let yaml = text(&files, "ui.yaml");
    assert!(yaml.contains("action: scene.turn_on") && !yaml.contains("scene.activate"), "{yaml}");
    let bad_alias = ha_action_panel("scene.activate", "light.desk");
    assert!(generate(&bad_alias, None).is_err(), "scene.activate needs a scene entity");

    // invalid action/entity fails generation and validation with the widget name
    for (action, entity) in [("scene", "scene.movie_night"), ("scene.turn_on", "light.desk"), ("scene.turn_on", "not an id")] {
        let bad = ha_action_panel(action, entity);
        let err = generate(&bad, None).err().expect("invalid action must fail");
        assert!(err.contains("Home Assistant · go:"), "{action} {entity}: {err}");
        let go_id = bad.find_by_name("go").map(|w| w.id);
        let issues = validate::validate(&bad);
        assert!(
            issues.iter().any(|i| i.level == validate::Level::Error && i.widget == go_id && i.message.contains("Home Assistant · go:")),
            "{action} {entity}: {issues:?}"
        );
    }

    // other export targets ignore the field completely
    let baseline = ha_action_panel("scene.turn_on", "scene.movie_night");
    let mut plain = baseline.clone();
    plain.find_mut(plain.find_by_name("go").unwrap().id).unwrap().home_assistant_action = None;
    for lang in ["c", "micropython", "circuitpython"] {
        let export = |q| generate(&with_language(q, lang, "9.6"), None).unwrap().0;
        let with_action = export(baseline.clone());
        let without = export(plain.clone());
        assert_eq!(with_action.len(), without.len());
        for (a, b) in with_action.iter().zip(&without) {
            assert_eq!(a.path, b.path);
            assert_eq!(a.content, b.content, "{lang} changed for a Home Assistant action");
        }
    }
}

#[test]
fn home_assistant_action_on_component_root_reaches_every_instance() {
    let mut p = templates::blank("Component action", 320, 240);
    p.export.set_language("esphome");
    let scr = p.screens[0].id;
    let btn = ops::add_widget(&mut p, scr, "button", None).unwrap();
    ops::rename_widget(&mut p, btn, "movie_button").unwrap();
    ops::make_component(&mut p, btn, "movie_button_comp").unwrap();
    p.components.iter_mut().find(|c| c.name == "movie_button_comp").unwrap().root.home_assistant_action =
        Some(HomeAssistantAction { action: "scene.turn_on".into(), entity: "scene.movie_night".into() });
    let inst = ops::instantiate_component(&mut p, scr, "movie_button_comp", None).unwrap();
    ops::rename_widget(&mut p, inst, "movie_button_second").unwrap();
    let inst2 = ops::instantiate_component(&mut p, scr, "movie_button_comp", None).unwrap();
    ops::rename_widget(&mut p, inst2, "movie_button_third").unwrap();
    p.find_mut(inst2).unwrap().home_assistant_action = Some(HomeAssistantAction { action: "script.turn_on".into(), entity: "script.morning".into() });

    let issues = validate::validate(&p);
    assert!(issues.iter().all(|i| i.level != validate::Level::Error), "{issues:?}");
    let (files, warnings) = generate(&p, None).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let yaml = text(&files, "ui.yaml");
    assert!(yaml.contains("\napi:") || yaml.starts_with("api:"), "component action must enable the API:\n{yaml}");
    let pages = &yaml[yaml.find("pages:").expect("pages section")..];
    assert_eq!(pages.matches("action: scene.turn_on").count(), 2, "component root action on the original and new instance:\n{pages}");
    assert_eq!(pages.matches("action: script.turn_on").count(), 1, "instance-level action overrides the component root:\n{pages}");
    assert_eq!(pages.matches("entity_id: \"scene.movie_night\"").count(), 2, "{pages}");
    assert_eq!(pages.matches("api.connected:").count(), 3, "{pages}");
    let preview = text(&files, "preview.yaml");
    assert!(preview.contains("!include preview-ui.yaml"), "{preview}");
    let preview_ui = text(&files, "preview-ui.yaml");
    assert!(
        !preview_ui.contains("homeassistant.action") && !preview_ui.contains("scene.movie_night") && !preview_ui.contains("script.morning"),
        "{preview_ui}"
    );
}

#[test]
fn home_assistant_action_combines_with_variable_links() {
    let mut p = linked_switch("switch.kerstboom", "int", true);
    let scr = p.screens[0].id;
    let btn = ops::add_widget(&mut p, scr, "button", None).unwrap();
    ops::rename_widget(&mut p, btn, "scene_button").unwrap();
    p.find_mut(btn).unwrap().home_assistant_action = Some(HomeAssistantAction { action: "scene.turn_on".into(), entity: "scene.movie_night".into() });

    let (files, warnings) = generate(&p, None).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let ui = text(&files, "ui.yaml");
    assert!(ui.contains("on_client_disconnected") && ui.contains("id(ui_ready_lamp) = false;"), "link disconnect handler stays:\n{ui}");
    let pages = &ui[ui.find("pages:").expect("pages section")..];
    assert!(pages.contains("action: scene.turn_on") && pages.contains("entity_id: \"scene.movie_night\""), "{pages}");
    let guard = pages.find("api.connected:").expect("guarded widget action");
    let call = pages.find("homeassistant.action:").expect("widget action");
    assert!(guard < call, "widget action inside api.connected:\n{pages}");

    let preview = text(&files, "preview.yaml");
    assert!(preview.contains("!include preview-ui.yaml"), "{preview}");
    let preview_ui = text(&files, "preview-ui.yaml");
    assert!(!preview_ui.contains("homeassistant.action") && !preview_ui.contains("scene.movie_night"), "{preview_ui}");
    assert!(!preview_ui.contains("on_client_disconnected") && !preview_ui.contains("platform: homeassistant"), "{preview_ui}");
}

#[test]
fn esphome_packages_validate() {
    if Command::new("esphome").arg("version").output().map(|o| !o.status.success()).unwrap_or(true) {
        eprintln!("skipped: esphome is not installed");
        return;
    }
    let work = scratch("esphome");
    let mut panel = templates::thermostat();
    let id = panel.find_by_name("btn_plus").unwrap().id;
    panel.find_mut(id).unwrap().esphome_tap = true;
    let mut thermostat = templates::thermostat();
    templates::connect_thermostat(&mut thermostat, "climate.study").unwrap();
    let image_dir = work.join("image-panel");
    let image_panel = esphome_image_project(&image_dir);
    let bg_dir = work.join("background-panel");
    let bg_panel = background_asset_project(&bg_dir);
    let mut removed_bg = bg_panel.clone();
    ops::remove_asset(&mut removed_bg, "bg").unwrap();
    let mut dangling_bg = bg_panel;
    dangling_bg.assets.retain(|a| a.name != "bg");
    let mut fixtures: Vec<(String, Project, Option<PathBuf>)> = examples().into_iter().map(|(n, p)| (n, p, None)).collect();
    fixtures.extend([
        ("button-tap".into(), panel, None),
        ("custom-panel".into(), custom_panel(), None),
        ("linked-thermostat".into(), thermostat, None),
        ("switch-panel".into(), linked_switch("switch.kerstboom", "int", true), None),
        ("brightness-panel".into(), linked_brightness("light.desk_lamp", true), None),
        ("4848-sleep".into(), board_4848(5), None),
        ("shared-style-blocks".into(), shared_style_blocks_project(), None),
        ("ha-action-panel".into(), ha_action_panel("scene.turn_on", "scene.movie_night"), None),
        ("image-panel".into(), image_panel, Some(image_dir)),
        ("removed-background".into(), removed_bg, Some(bg_dir.clone())),
        ("dangling-background".into(), dangling_bg, Some(bg_dir)),
    ]);
    for (name, p, project_dir) in fixtures {
        let p = with_language(p, "esphome", "9.6");
        let (files, _) = generate(&p, project_dir.as_deref()).unwrap();
        let dir = work.join(&name);
        write_files(&files, &dir).unwrap();
        let device = files[0].path.clone();
        let folder = format!(".{}", device.strip_suffix(".yaml").unwrap());
        let mut configs = vec![format!("{folder}/preview.yaml")];
        if in_folder(&files, "hardware.yaml").is_some() {
            configs.push(device);
        }
        // Also validate the live package (the panel's, run from the top folder) with the SDL host hardware fixture.
        let live = text(&files, "preview.yaml").replace("!include preview-ui.yaml", &format!("!include {folder}/ui.yaml"));
        std::fs::write(dir.join("live.yaml"), live).unwrap();
        configs.push("live.yaml".into());
        for config in configs {
            let out = Command::new("esphome").current_dir(&dir).args(["config", &config]).output().expect("run esphome");
            let log = String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
            assert!(out.status.success() && log.contains("Configuration is valid"), "{name}/{config}: esphome rejected the package:\n{}", log.lines().rev().take(40).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n"));
        }
    }
    let _ = std::fs::remove_dir_all(work);
}

fn custom_panel() -> Project {
    let mut p = templates::blank("Panel", 480, 320);
    p.export.set_language("esphome");
    ops::add_variable(&mut p, "room", "string", serde_json::json!("waiting")).unwrap();
    ops::add_variable(&mut p, "level", "int", serde_json::json!(0)).unwrap();
    p.variables[0].home_assistant = Some(HomeAssistant { entity: "sensor.deck_temperature".into(), ..Default::default() });
    p.variables[1].home_assistant = Some(HomeAssistant { entity: "input_number.brightness".into(), write: true, ..Default::default() });
    let root = p.screens[0].id;
    for (kind, name) in [("label", "room"), ("label", "level"), ("slider", "level"), ("spinbox", "level")] {
        let id = ops::add_widget(&mut p, root, kind, None).unwrap();
        p.find_mut(id).unwrap().bindings.push(Binding {
            prop: if kind == "label" { "text" } else { "value" }.into(),
            variable: name.into(),
            format: String::new(),
            value: 0,
        });
    }
    p
}

#[test]
fn home_assistant_is_shared_and_only_local_edits_write() {
    let p = Project::from_json(&custom_panel().to_json()).unwrap();
    let (files, warnings) = generate(&p, None).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let ui = text(&files, "ui.yaml");
    assert_eq!(ui.matches("platform: homeassistant").count(), 2);
    assert_eq!(ui.matches("action: input_number.set_value").count(), 1);
    assert_eq!(ui.matches("script.execute: ui_send_level").count(), 2);
    let (sync, widgets) = ui.split_once("\nlvgl:").unwrap();
    assert!(!sync.contains("script.execute: ui_send_"));
    assert!(sync.contains("mode: restart") && sync.contains("delay: 450ms"));
    assert!(!sync.contains("trigger_on_initial_state"), "numeric links do not use binary_sensor initial-state");
    assert!(sync.contains("std::isfinite") && sync.contains("unavailable"));
    assert!(sync.contains("on_client_disconnected") && sync.contains("script.stop: ui_send_level"));
    assert!(sync.contains("state_subscription_only: true") && sync.contains("text: \"--\""));
    assert!(widgets.contains("lv_spinbox_get_value") && widgets.contains("lv_slider_get_value"));
    assert!(widgets.contains("!id(ui_update_level).is_running()"));
    assert!(text(&files, "preview.yaml").contains("!include preview-ui.yaml"));
    assert!(!text(&files, "preview-ui.yaml").contains("homeassistant"));
    assert!(!text(&files, "preview-ui.yaml").contains("api:"));
    let mut local = p.clone();
    for v in &mut local.variables {
        v.home_assistant = None;
    }
    let dir = scratch("panel-reexport");
    write_files(&files, &dir).unwrap();
    std::fs::write(dir.join("panel.yaml"), "# panel settings").unwrap();
    let (plain, _) = generate(&local, None).unwrap();
    write_files(&plain, &dir).unwrap();
    assert_eq!(std::fs::read_to_string(dir.join("panel.yaml")).unwrap(), "# panel settings");
    assert_eq!(std::fs::read_to_string(dir.join(".panel/ui.yaml")).unwrap(), text(&plain, "ui.yaml"));
    std::fs::remove_dir_all(dir).unwrap();
    for lang in ["c", "micropython", "circuitpython"] {
        let export = |q| generate(&with_language(q, lang, "9.6"), None).unwrap().0;
        let linked = export(p.clone());
        let unlinked = export(local.clone());
        assert_eq!(linked.len(), unlinked.len());
        for (a, b) in linked.iter().zip(&unlinked) {
            assert_eq!(a.path, b.path);
            assert_eq!(a.content, b.content);
        }
    }
}

#[test]
fn home_assistant_validates_before_writing_and_defaults_to_read_only() {
    let mut p = custom_panel();
    let h: HomeAssistant = serde_json::from_str(r#"{"entity":"sensor.room"}"#).unwrap();
    assert!(!h.write);
    p.variables[1].home_assistant = Some(h);
    let (files, _) = generate(&p, None).unwrap();
    assert!(!text(&files, "ui.yaml").contains("homeassistant.action"));
    for (entity, attribute, write) in [
        ("bad id", "", false), ("sensor.room", "not a key", false),
        ("sensor.room", "", true), ("climate.room", "current_temperature", true),
        ("input_number.test", "min", true),
    ] {
        p.variables[1].home_assistant = Some(HomeAssistant { entity: entity.into(), attribute: attribute.into(), write });
        assert!(generate(&p, None).is_err());
        assert!(validate::validate(&p).iter().any(|i| i.level == validate::Level::Error));
    }
    let mut t = templates::thermostat();
    assert!(templates::connect_thermostat(&mut t, "climate.office").is_ok());
    assert!(templates::connect_thermostat(&mut t, "climate.other").is_err());
    let (files, _) = generate(&with_language(t, "esphome", "9.6"), None).unwrap();
    let ui = text(&files, "ui.yaml");
    assert!(ui.contains("attribute: \"temperature\"") && ui.contains("attribute: \"hvac_action\""));
    assert_eq!(ui.matches("action: climate.set_temperature").count(), 1);
    // the arc, the − and + buttons and the three presets
    assert_eq!(ui.matches("script.execute: ui_send_target_temp").count(), 6);
}

fn linked_switch(entity: &str, kind: &str, write: bool) -> Project {
    let mut p = templates::blank("Switch panel", 320, 240);
    p.export.set_language("esphome");
    let initial = if kind == "string" { serde_json::json!("off") } else { serde_json::json!(0) };
    ops::add_variable(&mut p, "lamp", kind, initial).unwrap();
    p.variables[0].home_assistant = Some(HomeAssistant { entity: entity.into(), write, ..Default::default() });
    let root = p.screens[0].id;
    let id = ops::add_widget(&mut p, root, "switch", None).unwrap();
    p.find_mut(id).unwrap().bindings.push(Binding { prop: "checked".into(), variable: "lamp".into(), format: String::new(), value: 0 });
    p
}

#[test]
fn home_assistant_on_off_entities_read_as_binary_sensors() {
    for domain in ["switch", "light", "input_boolean", "fan", "binary_sensor"] {
        let entity = format!("{domain}.kerstboom");
        let p = linked_switch(&entity, "int", false);
        let (files, warnings) = generate(&p, None).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        let ui = text(&files, "ui.yaml");
        assert!(ui.contains("binary_sensor:\n  - platform: homeassistant\n"), "{domain}:\n{ui}");
        assert!(ui.contains("id: ui_source_lamp") && ui.contains("internal: true"));
        assert!(ui.contains(&format!("entity_id: \"{entity}\"")));
        assert!(ui.contains("trigger_on_initial_state: true\n    on_state:\n      then:\n"), "{domain} missing initial-state trigger:\n{ui}");
        assert!(ui.contains("on_state:\n      then:\n        - lambda: |-\n            id(ui_ready_lamp) = true;\n            id(ui_var_lamp) = x ? 1 : 0;"), "{ui}");
        assert!(ui.contains("        - script.execute: ui_update_lamp"));
        assert!(!ui.contains("\nsensor:") && !ui.contains("\ntext_sensor:"));
        assert!(!ui.contains("on_value:") && !ui.contains("homeassistant.action"));
        assert!(!ui.contains("ui_send_lamp"));
        assert!(ui.contains("on_client_disconnected") && ui.contains("id(ui_ready_lamp) = false;"));
        assert!(ui.contains("on_boot:") && ui.contains("script.execute: ui_update_lamp"));
    }
}

#[test]
fn home_assistant_on_off_entities_write_turn_on_and_off() {
    for (domain, on, off) in [
        ("switch", "switch.turn_on", "switch.turn_off"),
        ("light", "light.turn_on", "light.turn_off"),
        ("input_boolean", "input_boolean.turn_on", "input_boolean.turn_off"),
        ("fan", "fan.turn_on", "fan.turn_off"),
    ] {
        let entity = format!("{domain}.kerstboom");
        let p = linked_switch(&entity, "int", true);
        assert_eq!(p.variables[0].home_assistant.as_ref().unwrap().problem("int"), None);
        let (files, warnings) = generate(&p, None).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        let ui = text(&files, "ui.yaml");
        assert!(ui.contains(&format!("action: {on}")), "{domain}:\n{ui}");
        assert!(ui.contains(&format!("action: {off}")), "{domain}:\n{ui}");
        assert!(ui.contains(&format!("entity_id: \"{entity}\"")));
        assert!(ui.contains("mode: restart"));
        assert!(!ui.contains("delay: 450ms"), "{domain}: on/off writes should send straight away:\n{ui}");
        assert!(ui.contains("return id(ui_ready_lamp) && id(ui_var_lamp) != (id(ui_source_lamp).state ? 1 : 0);"), "{ui}");
        assert!(!ui.contains("lroundf(id(ui_source_lamp).state)"));
        assert!(ui.contains("return id(ui_var_lamp) != 0;"));
        let (sync, widgets) = ui.split_once("\nlvgl:").unwrap();
        assert!(!sync.contains("script.execute: ui_send_lamp"), "{domain}: incoming updates must not send:\n{sync}");
        assert!(sync.contains("script.stop: ui_send_lamp"));
        assert!(widgets.contains("script.execute: ui_send_lamp"));
        assert!(sync.contains("binary_sensor:") && sync.contains("trigger_on_initial_state: true"));
        assert!(!sync.contains("\nsensor:") && !sync.contains("\ntext_sensor:"));
    }
}

#[test]
fn home_assistant_rejects_writes_that_cannot_be_actions() {
    let message = "To send changes, use an Integer with input_number state, climate temperature, light brightness, or a switch/light/input_boolean/fan state.";
    let p = linked_switch("binary_sensor.door", "int", true);
    assert_eq!(p.variables[0].home_assistant.as_ref().unwrap().problem("int"), Some(message));
    assert!(generate(&p, None).is_err());
    assert!(validate::validate(&p).iter().any(|i| i.level == validate::Level::Error));
    for (entity, attribute) in [("light.desk", "color_temp"), ("switch.kerstboom", "icon"), ("fan.kitchen", "speed")] {
        let h = HomeAssistant { entity: entity.into(), attribute: attribute.into(), write: true };
        assert_eq!(h.problem("int"), Some(message));
        let mut p = linked_switch(entity, "int", true);
        p.variables[0].home_assistant = Some(h);
        assert!(generate(&p, None).is_err());
        assert!(validate::validate(&p).iter().any(|i| i.level == validate::Level::Error));
    }
    // light brightness write is valid for Integer, but not for String.
    let brightness_write = HomeAssistant { entity: "light.desk".into(), attribute: "brightness".into(), write: true };
    assert_eq!(brightness_write.problem("string"), Some(message));
    assert_eq!(brightness_write.problem("int"), None);
    let string_write = HomeAssistant { entity: "switch.kerstboom".into(), write: true, ..Default::default() };
    assert_eq!(string_write.problem("string"), Some(message));
    let p = linked_switch("switch.kerstboom", "string", true);
    assert!(generate(&p, None).is_err());
    assert!(validate::validate(&p).iter().any(|i| i.level == validate::Level::Error));
    assert_eq!(
        HomeAssistant { entity: "bad id".into(), ..Default::default() }.problem("int"),
        Some("Paste an entity ID like sensor.living_room, without spaces.")
    );
}

#[test]
fn home_assistant_keeps_numeric_and_string_paths() {
    for (entity, attribute) in [
        ("sensor.deck_temperature", ""),
        ("input_number.brightness", ""),
        ("climate.study", "temperature"),
        ("light.desk", "color_temp"),
    ] {
        let mut p = linked_switch(entity, "int", false);
        p.variables[0].home_assistant.as_mut().unwrap().attribute = attribute.into();
        let (files, _) = generate(&p, None).unwrap();
        let ui = text(&files, "ui.yaml");
        assert!(ui.contains("\nsensor:\n  - platform: homeassistant\n"), "{entity} {attribute}:\n{ui}");
        assert!(ui.contains("on_value:"));
        assert!(!ui.contains("trigger_on_initial_state"), "numeric sensor must not use binary_sensor initial-state");
        assert!(!ui.contains("binary_sensor:"), "{entity} {attribute}");
        if !attribute.is_empty() {
            assert!(ui.contains(&format!("attribute: \"{attribute}\"")));
        }
    }
    let mut p = linked_switch("light.desk", "int", true);
    p.variables[0].home_assistant.as_mut().unwrap().attribute = "color_temp".into();
    assert!(generate(&p, None).is_err());

    let mut p = templates::blank("String panel", 320, 240);
    p.export.set_language("esphome");
    ops::add_variable(&mut p, "status", "string", serde_json::json!("off")).unwrap();
    p.variables[0].home_assistant = Some(HomeAssistant { entity: "switch.kerstboom".into(), ..Default::default() });
    let (files, _) = generate(&p, None).unwrap();
    let ui = text(&files, "ui.yaml");
    assert!(ui.contains("\ntext_sensor:\n  - platform: homeassistant\n"), "{ui}");
    assert!(ui.contains("on_value:") && !ui.contains("binary_sensor:") && !ui.contains("homeassistant.action"));
    assert!(!ui.contains("trigger_on_initial_state"), "text_sensor must not use binary_sensor initial-state");
}

fn linked_brightness(entity: &str, write: bool) -> Project {
    let mut p = templates::blank("Brightness panel", 320, 240);
    p.export.set_language("esphome");
    ops::add_variable(&mut p, "lamp", "int", serde_json::json!(0)).unwrap();
    p.variables[0].home_assistant = Some(HomeAssistant { entity: entity.into(), attribute: "brightness".into(), write });
    let root = p.screens[0].id;
    let id = ops::add_widget(&mut p, root, "slider", None).unwrap();
    let w = p.find_mut(id).unwrap();
    w.props.insert("min".into(), serde_json::json!(0));
    w.props.insert("max".into(), serde_json::json!(100));
    w.bindings.push(Binding { prop: "value".into(), variable: "lamp".into(), format: String::new(), value: 0 });
    p
}

#[test]
fn home_assistant_brightness_reads_percent_and_state() {
    let p = linked_brightness("light.lamp_truus", false);
    let (files, warnings) = generate(&p, None).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let ui = text(&files, "ui.yaml");
    // brightness sensor
    assert!(ui.contains("sensor:\n  - platform: homeassistant\n"));
    assert!(ui.contains("id: ui_source_lamp"));
    assert!(ui.contains("entity_id: \"light.lamp_truus\""));
    assert!(ui.contains("attribute: \"brightness\""));
    assert!(ui.contains("std::isfinite(x) && x >= 0.0f && x <= 255.0f && id(ui_source_lamp_state).state"));
    assert!(ui.contains("id(ui_ready_lamp) = true;"));
    assert!(ui.contains("id(ui_var_lamp) = lroundf(x * 100.0f / 255.0f);"));
    assert!(ui.contains("- script.execute: ui_update_lamp"));
    // state binary sensor
    assert!(ui.contains("binary_sensor:\n  - platform: homeassistant\n"));
    assert!(ui.contains("id: ui_source_lamp_state"));
    assert!(ui.contains("trigger_on_initial_state: true"));
    assert!(ui.contains("id(ui_ready_lamp) = true;"));
    assert!(ui.contains("if (!x) {"));
    assert!(ui.contains("id(ui_var_lamp) = 0;"));
    assert!(ui.contains("} else if (std::isfinite(id(ui_source_lamp).state)) {"));
    assert!(ui.contains("id(ui_var_lamp) = lroundf(id(ui_source_lamp).state * 100.0f / 255.0f);"));
    // read-only: no actions or send script
    assert!(!ui.contains("homeassistant.action"));
    assert!(!ui.contains("ui_send_lamp"));
    // no raw non-scaled assignment
    assert!(!ui.contains("id(ui_var_lamp) = lroundf(x);"));
}

#[test]
fn home_assistant_brightness_writes_turn_on_off_with_percent() {
    let p = linked_brightness("light.lamp_truus", true);
    assert_eq!(p.variables[0].home_assistant.as_ref().unwrap().problem("int"), None);
    let (files, warnings) = generate(&p, None).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let ui = text(&files, "ui.yaml");
    assert!(ui.contains("action: light.turn_on"));
    assert!(ui.contains("action: light.turn_off"));
    assert!(ui.contains("brightness_pct: !lambda |-"));
    assert!(ui.contains("return std::to_string(id(ui_var_lamp));"));
    assert!(ui.contains("mode: restart"));
    assert!(ui.contains("delay: 450ms"));
    assert!(ui.contains("return id(ui_ready_lamp) && (id(ui_source_lamp_state).state ? (!std::isfinite(id(ui_source_lamp).state) || id(ui_var_lamp) != lroundf(id(ui_source_lamp).state * 100.0f / 255.0f)) : id(ui_var_lamp) != 0);"));
    assert!(ui.contains("return id(ui_var_lamp) != 0;"));
    // inbound callbacks stop send and never execute it
    let (sync, widgets) = ui.split_once("\nlvgl:").unwrap();
    assert!(!sync.contains("script.execute: ui_send_lamp"), "incoming updates must not send:\n{sync}");
    // two inbound callbacks (brightness sensor + state binary sensor) should stop the send script
    assert_eq!(sync.matches("script.stop: ui_send_lamp").count(), 3, "two inbound callbacks + disconnect should stop send:\n{sync}");
    assert!(widgets.contains("script.execute: ui_send_lamp"));
    assert!(sync.contains("id(ui_ready_lamp) = false;"));
    // turn_off has no brightness_pct: brightness_pct appears only once (in turn_on)
    assert_eq!(ui.matches("brightness_pct:").count(), 1, "brightness_pct should appear only for turn_on:\n{ui}");
}

#[test]
fn home_assistant_brightness_validation() {
    let brightness = HomeAssistant { entity: "light.desk".into(), attribute: "brightness".into(), write: true };
    assert_eq!(brightness.problem("int"), None);
    let mut s = brightness.clone();
    s.write = false;
    assert_eq!(s.problem("int"), None);
    let message = "To send changes, use an Integer with input_number state, climate temperature, light brightness, or a switch/light/input_boolean/fan state.";
    let bad = HomeAssistant { entity: "light.desk".into(), attribute: "brightness".into(), write: true };
    assert_eq!(bad.problem("string"), Some(message));
    let other = HomeAssistant { entity: "light.desk".into(), attribute: "color_temp".into(), write: true };
    assert_eq!(other.problem("int"), Some(message));
}

#[test]
fn every_style_state_exports_to_all_targets() {
    let states = ["alt", "checked", "focused", "focus_key", "edited", "hovered", "pressed", "scrolled", "disabled", "user_1", "user_2", "user_3", "user_4"];
    let mut p = templates::blank("t", 320, 240);
    let scr = p.screens[0].id;
    let go = ops::add_widget(&mut p, scr, "button", None).unwrap();
    ops::rename_widget(&mut p, go, "go").unwrap();
    let multi = ops::add_widget(&mut p, scr, "button", None).unwrap();
    ops::rename_widget(&mut p, multi, "multi").unwrap();
    for st in states {
        ops::set_local_style(p.find_mut(go).unwrap(), &format!("main:{st}"), "bg_color", Some(serde_json::json!("#112233"))).unwrap();
    }
    p.find_mut(go).unwrap().states = vec!["alt".into(), "user_4".into()];
    ops::set_local_style(p.find_mut(multi).unwrap(), "main:pressed+focused", "bg_color", Some(serde_json::json!("#445566"))).unwrap();

    let (files, warnings) = generate(&p, None).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let c = text(&files, "screens/ui_home.c");
    for st in states {
        assert!(c.contains(&format!("LV_STATE_{}", st.to_uppercase())), "C misses {st}:\n{c}");
    }
    assert!(c.contains("LV_STATE_PRESSED | LV_STATE_FOCUSED"), "{c}");
    assert!(c.contains("lv_obj_add_state(ui_go, LV_STATE_ALT)") && c.contains("lv_obj_add_state(ui_go, LV_STATE_USER_4)"), "{c}");

    for lang in ["micropython", "circuitpython"] {
        let (files, warnings) = generate(&with_language(p.clone(), lang, "9.6"), None).unwrap();
        assert!(warnings.is_empty(), "{lang}: {warnings:?}");
        let py = text(&files, "ui.py");
        for st in states {
            assert!(py.contains(&format!("lv.STATE.{}", st.to_uppercase())), "{lang} misses {st}:\n{py}");
        }
        assert!(py.contains("lv.STATE.PRESSED | lv.STATE.FOCUSED"), "{lang}:\n{py}");
    }

    let (files, warnings) = generate(&with_language(p.clone(), "esphome", "9.6"), None).unwrap();
    assert!(
        warnings.iter().any(|w| w.contains("`multi`") && w.contains("several states at once") && w.contains("only `pressed` is kept")),
        "{warnings:?}"
    );
    let yaml = text(&files, "ui.yaml");
    for st in states {
        assert!(yaml.contains(&format!("{st}:\n")), "ESPHome misses {st}:\n{yaml}");
    }
    assert!(yaml.contains("bg_color: 0x445566"), "the multi-state selector keeps its first state:\n{yaml}");
    assert_eq!(yaml.matches("focused:\n").count(), 1, "the multi-state selector is not exported as focused too:\n{yaml}");
    assert!(yaml.contains("alt: true") && yaml.contains("user_4: true"), "initial states reach ESPHome:\n{yaml}");
}

#[test]
fn shared_style_blocks_after_apply_style_overrides_local_blocks_all_targets() {
    // Reporter-like project: the button had local copies of the shared style's main/checked/pressed
    // entries. Applying the shared style removes them so its blocks drive the widget everywhere.
    let mut p = templates::blank("merged", 320, 240);
    let scr = p.screens[0].id;
    let go = ops::add_widget(&mut p, scr, "button", None).unwrap();
    ops::rename_widget(&mut p, go, "go").unwrap();
    let sid = ops::add_style(&mut p, "style2").unwrap();
    ops::update_style_block(&mut p, sid, "main", serde_json::from_value(serde_json::json!({ "bg_color": "#333333", "radius": 8 })).unwrap()).unwrap();
    ops::update_style_block(&mut p, sid, "main:pressed", serde_json::from_value(serde_json::json!({ "bg_color": "#111111" })).unwrap()).unwrap();
    ops::update_style_block(&mut p, sid, "main:checked", serde_json::from_value(serde_json::json!({ "bg_color": "#111111", "text_color": "#F6FF00" })).unwrap()).unwrap();
    let w = p.find_mut(go).unwrap();
    ops::set_local_style(w, "main", "bg_opa", Some(serde_json::json!(85))).unwrap();
    ops::set_local_style(w, "main:pressed", "bg_color", Some(serde_json::json!("#222222"))).unwrap();
    ops::set_local_style(w, "main:checked", "text_color", Some(serde_json::json!("#222222"))).unwrap();

    let removed = ops::apply_style(&mut p, go, "style2", "main").unwrap();
    assert_eq!(removed, vec!["main".to_string(), "main:checked".to_string(), "main:pressed".to_string()]);
    assert!(p.find(go).unwrap().styles.is_empty(), "local overrides are gone: {:?}", p.find(go).unwrap().styles);
    assert_eq!(p.find(go).unwrap().style_refs, vec![StyleRef { style: "style2".into(), selector: "main".into() }]);

    // The theme bundle keeps the shared style's state blocks too.
    let theme = lvs_core::transfer::export_theme_in(&p, None, true).unwrap();
    let ts = theme.styles.iter().find(|s| s.name == "style2").unwrap();
    assert_eq!(ts.blocks["main:pressed"]["bg_color"], "#111111");
    assert_eq!(ts.blocks["main:checked"]["text_color"], "#F6FF00");

    let (files, warnings) = generate(&p, None).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let c = text(&files, "screens/ui_home.c");
    assert!(c.contains("lv_obj_add_style(ui_go, &ui_style_style2, LV_PART_MAIN | LV_STATE_DEFAULT)"), "{c}");
    assert!(c.contains("lv_obj_add_style(ui_go, &ui_style_style2_pressed, LV_PART_MAIN | LV_STATE_PRESSED)"), "{c}");
    assert!(c.contains("lv_obj_add_style(ui_go, &ui_style_style2_checked, LV_PART_MAIN | LV_STATE_CHECKED)"), "{c}");
    assert!(!c.contains("lv_obj_set_style_bg_opa(ui_go"), "the overriding local entry must not be emitted:\n{c}");

    for lang in ["micropython", "circuitpython"] {
        let (files, warnings) = generate(&with_language(p.clone(), lang, "9.6"), None).unwrap();
        assert!(warnings.is_empty(), "{lang}: {warnings:?}");
        let py = text(&files, "ui.py");
        for name in ["ui_style_style2", "ui_style_style2_pressed", "ui_style_style2_checked"] {
            assert!(py.contains(&format!("{name} = lv.style_t()")), "{lang} misses {name}:\n{py}");
        }
        assert!(py.contains("ui_go.add_style(ui_style_style2, lv.PART.MAIN | lv.STATE.DEFAULT)"), "{lang}:\n{py}");
        assert!(py.contains("ui_go.add_style(ui_style_style2_pressed, lv.PART.MAIN | lv.STATE.PRESSED)"), "{lang}:\n{py}");
        assert!(py.contains("ui_go.add_style(ui_style_style2_checked, lv.PART.MAIN | lv.STATE.CHECKED)"), "{lang}:\n{py}");
    }

    let (files, warnings) = generate(&with_language(p, "esphome", "9.6"), None).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let yaml = text(&files, "ui.yaml");
    assert!(yaml.contains("id: ui_style_style2"), "{yaml}");
    assert!(!yaml.contains("ui_style_style2_pressed") && !yaml.contains("ui_style_style2_checked"), "blocks are inlined:\n{yaml}");
    let pages = &yaml[yaml.find("pages:").expect("pages section")..];
    assert!(pages.contains("styles:\n              - ui_style_style2"), "{pages}");
    let checked = nested_yaml(pages, "checked");
    assert!(checked.iter().any(|l| *l == "bg_color: 0x111111") && checked.iter().any(|l| *l == "text_color: 0xF6FF00"), "{checked:?}\n{pages}");
    let pressed = nested_yaml(pages, "pressed");
    assert!(pressed.iter().any(|l| *l == "bg_color: 0x111111"), "{pressed:?}\n{pages}");
    assert!(!pages.contains("0x222222") && !pages.contains("bg_opa:"), "stale local values are gone:\n{pages}");
}
