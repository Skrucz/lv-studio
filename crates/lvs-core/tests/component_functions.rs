//! Components exported as C functions (`Component::export_function`).

use std::path::Path;

use lvs_core::codegen::GeneratedFile;
use lvs_core::*;
use serde_json::json;

const INTER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/fonts/Inter.ttf");

/// A project whose component `zone_row` (labels `name` and `value`) has no instance on any screen.
fn project() -> Project {
    let mut p = templates::blank("Demo", 320, 240);
    add_component(&mut p, "zone_row", &[("label", "name"), ("label", "value")]);
    p
}

/// Make a component out of a container with these children (kind, name) and take it off the screen again.
fn add_component(p: &mut Project, name: &str, children: &[(&str, &str)]) {
    let screen = p.screens[0].id;
    let id = ops::add_widget(p, screen, "container", None).unwrap();
    for (kind, child) in children {
        let c = ops::add_widget(p, id, kind, None).unwrap();
        ops::rename_widget(p, c, child).unwrap();
    }
    ops::make_component(p, id, name).unwrap();
    ops::remove_widget(p, id).unwrap();
}

/// Id of a widget in a component's definition.
fn inner(p: &Project, component: &str, name: &str) -> Id {
    let mut id = None;
    p.component(component).unwrap().root.walk(&mut |w, _| {
        if w.name == name {
            id = Some(w.id);
        }
    });
    id.unwrap()
}

fn generate(p: &Project) -> (Vec<GeneratedFile>, Vec<String>) {
    codegen::generate(p, None).unwrap()
}

fn file(files: &[GeneratedFile], path: &str) -> String {
    files.iter().find(|f| f.path == path).unwrap_or_else(|| panic!("no {path}")).as_str()
}

fn has(files: &[GeneratedFile], path: &str) -> bool {
    files.iter().any(|f| f.path == path)
}

fn contents(files: &[GeneratedFile]) -> Vec<(String, Vec<u8>)> {
    files.iter().map(|f| (f.path.clone(), f.content.clone())).collect()
}

#[test]
fn flag_off_changes_nothing() {
    let mut p = project();
    let screen = p.screens[0].id;
    ops::instantiate_component(&mut p, screen, "zone_row", None).unwrap();
    let json = p.to_json();
    assert!(!json.contains("export_function"));
    let before = generate(&p);
    assert!(!before.0.iter().any(|f| f.path.contains("ui_components")));
    for f in before.0.iter().filter(|f| f.path != "ui_events.c") {
        assert!(!f.as_str().contains("ui_components"), "{}", f.path);
    }

    ops::set_component_function(&mut p, "zone_row", true).unwrap();
    assert!(p.to_json().contains("\"export_function\": true"));
    let on = generate(&p).0;
    let screen_c = &before.0.iter().find(|f| f.path.starts_with("screens/")).unwrap().path;
    assert_eq!(file(&on, screen_c), file(&before.0, screen_c), "instances are exported as before");

    ops::set_component_function(&mut p, "zone_row", false).unwrap();
    assert_eq!(p.to_json(), json);
    let after = generate(&p);
    assert_eq!(contents(&after.0), contents(&before.0));
    assert_eq!(after.1, before.1);
    // a file written before the field existed
    assert!(!Project::from_json(&json).unwrap().components[0].export_function);
}

#[test]
fn flag_on_writes_struct_and_function() {
    let mut p = project();
    ops::set_component_function(&mut p, "zone_row", true).unwrap();
    let (files, warnings) = generate(&p);
    assert!(warnings.is_empty(), "{warnings:?}");
    let h = file(&files, "ui_components.h");
    assert!(h.contains("typedef struct { lv_obj_t * root; lv_obj_t * name; lv_obj_t * value; } ui_zone_row_t;\n"), "{h}");
    assert!(h.contains("void ui_zone_row_create(lv_obj_t * parent, ui_zone_row_t * out);\n"), "{h}");
    let c = file(&files, "ui_components.c");
    assert!(c.contains("out->root = lv_obj_create(parent);"), "{c}");
    assert!(c.contains("out->name = lv_label_create(out->root);"), "{c}");
    assert!(c.contains("lv_label_set_text(out->value, "), "{c}");
    assert!(!c.contains("ui_name") && !c.contains("ui_value"), "no widget globals: {c}");
    assert!(file(&files, "ui.h").contains("#include \"ui_components.h\"\n"));
    let readme = file(&files, "README.md");
    for part in ["ui_init()", "ui_zone_row_create(", "lv_obj_delete(row.root)", "keep_chars"] {
        assert!(readme.contains(part), "{part}: {readme}");
    }

    p.export.build_system = "esp_idf".into();
    assert!(file(&generate(&p).0, "CMakeLists.txt").contains("\"ui_components.c\""));
}

#[test]
fn font_used_only_by_component_is_exported() {
    let mut p = project();
    let id = p.alloc_id();
    p.assets.push(Asset::new(id, "inter", "font", INTER, "auto"));
    let name = inner(&p, "zone_row", "name");
    ops::patch_widget(&mut p, name, &json!({"props": {"text": "Żółw"}, "style": {"text_font": "ttf:inter:20"}})).unwrap();
    assert!(!has(&generate(&p).0, "fonts/ui_font_data_inter.c"));

    ops::set_component_function(&mut p, "zone_row", true).unwrap();
    let (files, warnings) = generate(&p);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(has(&files, "fonts/ui_font_data_inter.c"));
    assert!(file(&files, "ui.c").contains("ui_font_inter_20 = lv_tiny_ttf_create_data("));
    assert!(file(&files, "ui_components.c").contains("lv_obj_set_style_text_font(out->name, ui_font_inter_20,"));
    let used = emit::build_program(&p).used_chars();
    assert!("Żółw".chars().all(|c| used.contains(&c)), "the subset keeps the component's characters");
}

#[test]
fn icon_fallback_reaches_component_fonts() {
    let mut p = project();
    let id = p.alloc_id();
    let lucide = Path::new(env!("CARGO_MANIFEST_DIR")).join("../lv-studio/assets/fonts/lucide.ttf");
    let mut icons = Asset::new(id, "icons", "font", &lucide.to_string_lossy(), "auto");
    icons.glyphs.push(model::FontGlyph { name: "lamp".into(), code: "U+E1C1".into() });
    p.assets.push(icons);
    let name = inner(&p, "zone_row", "name");
    ops::patch_widget(&mut p, name, &json!({"props": {"text": "\\N{lamp} lamp"}, "style": {"text_font": "montserrat_28"}})).unwrap();
    ops::set_component_function(&mut p, "zone_row", true).unwrap();
    let (files, _) = generate(&p);
    assert!(file(&files, "ui_components.c").contains("&ui_fontcopy_montserrat_28"));
    assert!(file(&files, "ui.c").contains("ui_fontcopy_montserrat_28.fallback = "));
}

#[test]
fn qrcode_in_component_is_listed_in_required_options() {
    let mut p = project();
    add_component(&mut p, "code", &[("qrcode", "qr")]);
    assert!(!codegen::required_options(&p).contains(&"LV_USE_QRCODE".to_string()));
    ops::set_component_function(&mut p, "code", true).unwrap();
    assert!(codegen::required_options(&p).contains(&"LV_USE_QRCODE".to_string()));
}

#[test]
fn chart_series_is_a_field() {
    let mut p = project();
    // the label has the name the chart's series would get
    add_component(&mut p, "trend", &[("chart", "plot"), ("label", "plot_series1")]);
    let plot = inner(&p, "trend", "plot");
    ops::patch_widget(&mut p, plot, &json!({"props": {"series": [{"color": "#ff0000", "values": [1, 2, 3]}]}})).unwrap();
    ops::set_component_function(&mut p, "trend", true).unwrap();
    let (files, warnings) = generate(&p);
    assert!(warnings.is_empty(), "{warnings:?}");
    let h = file(&files, "ui_components.h");
    assert!(h.contains("{ lv_obj_t * root; lv_obj_t * plot; lv_chart_series_t * plot_series1; lv_obj_t * plot_series1_2; } ui_trend_t;"), "{h}");
    let c = file(&files, "ui_components.c");
    assert!(c.contains("out->plot_series1 = lv_chart_add_series(out->plot, "), "{c}");
    assert!(c.contains("lv_chart_set_series_values(out->plot, out->plot_series1, "), "{c}");
    assert!(c.contains("lv_label_set_text(out->plot_series1_2, "), "{c}");

    // the series of a root chart are named after `root`
    let screen = p.screens[0].id;
    let id = ops::add_widget(&mut p, screen, "chart", None).unwrap();
    ops::patch_widget(&mut p, id, &json!({"props": {"series": [{"color": "#ff0000", "values": [1]}]}})).unwrap();
    ops::make_component(&mut p, id, "only_chart").unwrap();
    ops::set_component_function(&mut p, "only_chart", true).unwrap();
    let h = file(&generate(&p).0, "ui_components.h");
    assert!(h.contains("{ lv_obj_t * root; lv_chart_series_t * root_series1; } ui_only_chart_t;"), "{h}");
}

#[test]
fn nested_component_and_root_named_widget() {
    let mut p = project();
    add_component(&mut p, "card", &[("label", "root"), ("label", "default"), ("label", "class"), ("label", "line_name")]);
    let card = p.component("card").unwrap().root.id;
    let nested = ops::instantiate_component(&mut p, card, "zone_row", None).unwrap();
    ops::rename_widget(&mut p, nested, "line").unwrap();
    ops::set_component_function(&mut p, "card", true).unwrap();
    let (files, warnings) = generate(&p);
    assert!(warnings.is_empty(), "{warnings:?}");
    let h = file(&files, "ui_components.h");
    assert!(
        h.contains("{ lv_obj_t * root; lv_obj_t * root_2; lv_obj_t * default_2; lv_obj_t * class_2; lv_obj_t * line_name; lv_obj_t * line; lv_obj_t * line_name_2; lv_obj_t * line_value; } ui_card_t;"),
        "{h}"
    );
    let c = file(&files, "ui_components.c");
    assert!(c.contains("out->root_2 = lv_label_create(out->root);"), "{c}");
    assert!(c.contains("out->line = lv_obj_create(out->root);"), "{c}");
    assert!(c.contains("out->line_name_2 = lv_label_create(out->line);"), "{c}");
    assert!(!c.contains('\u{1}') && !c.contains('\u{2}'));
    assert!(!h.contains("ui_zone_row_t"), "only flagged components are exported");
}

#[test]
fn component_inside_itself_is_left_out() {
    let mut p = project();
    let root = p.component("zone_row").unwrap().root.id;
    ops::instantiate_component(&mut p, root, "zone_row", None).unwrap();
    ops::set_component_function(&mut p, "zone_row", true).unwrap();
    let (files, warnings) = generate(&p);
    assert!(!has(&files, "ui_components.c"));
    assert!(warnings.iter().any(|w| w.contains("`zone_row`") && w.contains("contains itself")), "{warnings:?}");
}

#[test]
fn links_stay_inside_the_component() {
    let mut p = project();
    let screen = p.screens[0].id;
    let outside = ops::add_widget(&mut p, screen, "textarea", None).unwrap();
    ops::rename_widget(&mut p, outside, "outside").unwrap();
    add_component(&mut p, "form", &[("textarea", "field"), ("keyboard", "keys"), ("keyboard", "other_keys")]);
    for (kb, ta) in [("keys", "field"), ("other_keys", "outside")] {
        let id = inner(&p, "form", kb);
        p.find_mut(id).unwrap().props.insert("textarea".into(), json!(ta));
    }
    ops::set_component_function(&mut p, "form", true).unwrap();
    let (files, warnings) = generate(&p);
    let c = file(&files, "ui_components.c");
    assert!(c.contains("lv_keyboard_set_textarea(out->keys, out->field);"), "{c}");
    assert!(!c.contains("ui_outside"), "{c}");
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains("`form`") && warnings[0].contains("`outside`"), "{warnings:?}");
}

#[test]
fn actions_warn() {
    let mut p = project();
    let name = inner(&p, "zone_row", "name");
    ops::add_event(&mut p, name, "clicked", "call_function", json!({"name": "on_row"})).unwrap();
    ops::set_component_function(&mut p, "zone_row", true).unwrap();
    let (files, warnings) = generate(&p);
    assert_eq!(warnings, ["component `zone_row`: the actions on `name` are not part of ui_zone_row_create; add them in your code"]);
    assert!(!file(&files, "ui_components.c").contains("lv_obj_add_event_cb"));
    assert!(!file(&files, "ui_events.h").contains("on_row"));
}

#[test]
fn python_and_esphome_warn() {
    for language in ["micropython", "circuitpython", "esphome"] {
        let mut p = project();
        p.export.language = language.into();
        let before = generate(&p);
        ops::set_component_function(&mut p, "zone_row", true).unwrap();
        let after = generate(&p);
        assert_eq!(contents(&after.0), contents(&before.0), "{language}");
        let new: Vec<&String> = after.1.iter().filter(|w| !before.1.contains(w)).collect();
        assert_eq!(new, ["component `zone_row`: export as a function works in C only"], "{language}");
        // starter projects use the C sources whatever the language is
        assert!(has(&codegen::generate_c(&p, None).unwrap().0, "ui_components.c"));
    }
}

#[test]
fn set_unknown_component_fails() {
    let mut p = project();
    assert_eq!(ops::set_component_function(&mut p, "x", true).unwrap_err(), "unknown component `x`");
}

#[test]
fn macro_names_get_a_suffix() {
    let mut p = project();
    let names = ["NULL", "linux", "unix", "errno", "stdin", "stdout", "stderr", "_Bool", "__LINE__"];
    add_component(&mut p, "macros", &names.map(|n| ("label", n)));
    ops::set_component_function(&mut p, "macros", true).unwrap();
    let h = file(&generate(&p).0, "ui_components.h");
    for n in names {
        assert!(h.contains(&format!("lv_obj_t * {n}_2; ")), "{n}: {h}");
        assert!(!h.contains(&format!("lv_obj_t * {n}; ")), "{n}: {h}");
    }
}

#[test]
fn component_named_like_a_helper_type_is_not_exported() {
    let mut p = project();
    add_component(&mut p, "anim_prop", &[("label", "text")]);
    ops::set_component_function(&mut p, "anim_prop", true).unwrap();
    let (files, warnings) = generate(&p);
    assert!(!has(&files, "ui_components.h"));
    assert_eq!(warnings, ["component `anim_prop`: `ui_anim_prop_t` is a type of ui_helpers.h, it is not exported as a function; rename the component"]);

    // with another prefix there is no clash
    p.export.prefix = "gui".into();
    let (files, warnings) = generate(&p);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(file(&files, "ui_components.h").contains("} gui_anim_prop_t;"));
}

#[test]
fn screen_files_do_not_overwrite_other_files() {
    let mut p = project();
    p.export.split_screens = false;
    for name in ["helpers", "events", "components", "components_screen"] {
        ops::add_screen(&mut p, Some(name)).unwrap();
    }
    // without a function there is no ui_components.c, so the screen keeps its name
    let (files, warnings) = generate(&p);
    assert!(file(&files, "ui_components.c").contains("void ui_components_screen_init(void)"));
    assert_eq!(warnings.len(), 2, "{warnings:?}");

    ops::set_component_function(&mut p, "zone_row", true).unwrap();
    let (files, warnings) = generate(&p);
    let mut paths: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
    paths.sort_unstable();
    let count = paths.len();
    paths.dedup();
    assert_eq!(paths.len(), count, "{paths:?}");
    for (path, part) in [
        ("ui_helpers.c", "void ui_state_toggle("),
        ("ui_helpers_screen.c", "void ui_helpers_screen_init(void)"),
        ("ui_events.c", "This file is yours"),
        ("ui_events_screen.c", "void ui_events_screen_init(void)"),
        ("ui_components.c", "void ui_zone_row_create("),
        ("ui_components_screen.c", "void ui_components_screen_screen_init(void)"),
        ("ui_components_screen_2.c", "void ui_components_screen_init(void)"),
    ] {
        assert!(file(&files, path).contains(part), "{path}: {part}");
        assert!(file(&files, "CMakeLists.txt").contains("GLOB_RECURSE"));
    }
    assert!(warnings.iter().any(|w| w.contains("`components`") && w.contains("ui_components_screen_2.c")), "{warnings:?}");
    assert_eq!(warnings.len(), 3, "{warnings:?}");
}

#[test]
fn component_source_includes_its_header() {
    let mut p = project();
    ops::set_component_function(&mut p, "zone_row", true).unwrap();
    // a file left over after the last flag is turned off is still built, and ui.h no longer declares its types
    assert!(file(&generate(&p).0, "ui_components.c").contains("#include \"ui.h\"\n#include \"ui_components.h\"\n"));
}

#[test]
fn readme_describes_the_function() {
    let mut p = project();
    ops::set_component_function(&mut p, "zone_row", true).unwrap();
    let readme = file(&generate(&p).0, "README.md");
    for part in ["chart series", "drop-down's list", "message box", "component's definition", "shared by all copies", "must not be NULL", "invalid once"] {
        assert!(readme.contains(part), "{part}: {readme}");
    }
}
