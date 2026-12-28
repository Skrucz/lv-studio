use lvs_core::*;
use serde_json::json;

fn project() -> Project {
    templates::thermostat()
}

#[test]
fn json_roundtrip_is_lossless() {
    let p = project();
    let text = p.to_json();
    let q = Project::from_json(&text).unwrap();
    assert_eq!(p, q);
}

#[test]
fn ids_and_names_stay_unique() {
    let mut p = templates::blank("t", 320, 240);
    let s = p.screens[0].id;
    let mut ids = std::collections::HashSet::new();
    let mut names = std::collections::HashSet::new();
    for _ in 0..4 {
        for k in ["label", "button", "tabview", "list"] {
            ops::add_widget(&mut p, s, k, None).unwrap();
        }
    }
    p.screens[0].walk(&mut |w, _| {
        assert!(ids.insert(w.id), "duplicate id {}", w.id);
        assert!(names.insert(w.name.clone()), "duplicate name {}", w.name);
    });
    assert!(validate::validate(&p).iter().all(|i| i.level != validate::Level::Error));
}

#[test]
fn containment_rules() {
    assert!(registry::can_contain("container", "label"));
    assert!(registry::can_contain("button", "label"));
    assert!(!registry::can_contain("label", "label"));
    assert!(registry::can_contain("tabview", "tab"));
    assert!(!registry::can_contain("tabview", "label"));
    assert!(!registry::can_contain("container", "tab"));
    assert!(registry::can_contain("list", "list_button"));
    assert!(!registry::can_contain("screen", "screen"));
}

#[test]
fn patch_validates_values() {
    let mut p = templates::blank("t", 320, 240);
    let s = p.screens[0].id;
    let id = ops::add_widget(&mut p, s, "slider", None).unwrap();
    ops::patch_widget(&mut p, id, &json!({"props": {"value": 500}})).unwrap();
    // clamped to the allowed range rather than rejected
    assert_eq!(p.find(id).unwrap().prop_i64("value"), Some(100000.min(500)));
    assert!(ops::patch_widget(&mut p, id, &json!({"props": {"nope": 1}})).is_err());
    assert!(ops::patch_widget(&mut p, id, &json!({"style": {"bg_color": "red"}})).is_err());
    assert!(ops::patch_widget(&mut p, id, &json!({"align": "somewhere"})).is_err());
    ops::patch_widget(&mut p, id, &json!({"align": "Bottom Mid", "style": {"indicator:checked": {"bg_color": "#00ff00"}}})).unwrap();
    let w = p.find(id).unwrap();
    assert_eq!(w.align, "bottom_mid");
    assert_eq!(w.styles["indicator:checked"]["bg_color"], "#00FF00");
}

#[test]
fn rename_updates_references() {
    let mut p = project();
    let id = p.find_by_name("btn_settings").unwrap().id;
    let sid = p.find_by_name("settings").unwrap().id;
    ops::rename_widget(&mut p, sid, "prefs").unwrap();
    let w = p.find(id).unwrap();
    assert_eq!(w.events[0].args["screen"], "prefs");
    assert!(ops::rename_widget(&mut p, id, "not valid").is_err());
    assert!(ops::rename_widget(&mut p, id, "home").is_err());
}

#[test]
fn move_and_duplicate() {
    let mut p = project();
    let foot = p.find_by_name("footer").unwrap().id;
    let top = p.find_by_name("top_bar").unwrap().id;
    let b = p.find_by_name("btn_comfort").unwrap().id;
    ops::move_widget(&mut p, b, top, Some(0)).unwrap();
    assert_eq!(p.parent_of(b), Some(top));
    assert!(ops::move_widget(&mut p, top, b, None).is_err(), "cannot move into own descendant");
    let copy = ops::duplicate_widget(&mut p, foot).unwrap();
    let n = p.find(copy).unwrap().count();
    assert_eq!(n, p.find(foot).unwrap().count());
    assert!(validate::validate(&p).iter().all(|i| i.level != validate::Level::Error));
}

#[test]
fn components_expand_and_detach() {
    let mut p = project();
    let foot = p.find_by_name("footer").unwrap().id;
    ops::make_component(&mut p, foot, "footer_bar").unwrap();
    assert!(p.find(foot).unwrap().children.is_empty());
    let prog = emit::build_program(&p);
    assert!(prog.warnings.is_empty(), "{:?}", prog.warnings);
    // component children are generated under the instance name
    assert!(prog.screens[0].widgets.iter().any(|w| w.name == "footer_btn_comfort"));
    ops::detach_component(&mut p, foot).unwrap();
    assert_eq!(p.find(foot).unwrap().children.len(), 3);
    assert!(p.find(foot).unwrap().component.is_none());
}

#[test]
fn renaming_a_component_keeps_its_instances() {
    let mut p = project();
    let foot = p.find_by_name("footer").unwrap().id;
    ops::make_component(&mut p, foot, "footer_bar").unwrap();
    let screen = p.screens[0].id;
    let second = ops::instantiate_component(&mut p, screen, "footer_bar", None).unwrap();
    assert!(ops::rename_component(&mut p, "footer_bar", " ").is_err());
    assert!(ops::rename_component(&mut p, "footer_bar", "footer").is_err(), "a widget's name is taken");
    assert_eq!(ops::rename_component(&mut p, "footer_bar", "nav bar").unwrap(), "nav_bar");
    assert!(p.component("footer_bar").is_none());
    assert_eq!(p.component("nav_bar").unwrap().root.name, "nav_bar");
    for id in [foot, second] {
        assert_eq!(p.find(id).unwrap().component.as_deref(), Some("nav_bar"));
    }
    assert_eq!(p.find(foot).unwrap().name, "footer", "instances keep their names");
    assert!(emit::build_program(&p).warnings.is_empty());
}

#[test]
fn float_variables_reach_c_in_thousandths() {
    let mut p = templates::thermostat();
    let without = codegen::generate(&p, None).unwrap().0;
    let helpers = |files: &[codegen::GeneratedFile]| files.iter().find(|f| f.path == "ui_helpers.c").unwrap().as_str().to_string();
    assert!(!helpers(&without).contains("ui_format_float"), "only projects with a float get the float helpers");

    ops::add_variable(&mut p, "level", "float", json!(21.5004)).unwrap();
    assert_eq!(p.variable("level").unwrap().value, json!(21.5));
    assert!(ops::add_variable(&mut p, "huge", "float", json!(1e12)).is_err());
    let screen = p.screens[0].id;
    let button = ops::add_widget(&mut p, screen, "button", None).unwrap();
    ops::add_event(&mut p, button, "clicked", "increment_variable", json!({"variable": "level", "delta": -0.2})).unwrap();
    let (files, warnings) = codegen::generate(&p, None).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let all: String = files.iter().filter(|f| f.path.ends_with(".c")).map(|f| f.as_str()).collect();
    assert!(all.contains("lv_subject_set_int(ui_var_level, 21500);"), "initial value in thousandths");
    assert!(all.contains("ui_subject_inc(ui_var_level, -200);"));
    assert!(helpers(&files).contains("ui_format_float"));

    // a whole-number variable cannot take a fraction: the export says so
    ops::add_event(&mut p, button, "clicked", "increment_variable", json!({"variable": "target_temp", "delta": 0.5})).unwrap();
    let warnings = codegen::generate(&p, None).unwrap().1;
    assert!(warnings.iter().any(|w| w.contains("target_temp") && w.contains("float")), "{warnings:?}");
}

#[test]
fn labels_follow_a_change_of_variable_type() {
    use lvs_core::ops::fit_format;
    assert_eq!(fit_format("%d°", "float"), "%g°");
    assert_eq!(fit_format("%g°", "int"), "%d°");
    assert_eq!(fit_format("%.1f of %ld", "int"), "%d of %ld");
    assert_eq!(fit_format("%03d / %.2f", "float"), "%03d / %.2f", "hand-written precision is kept");
    assert_eq!(fit_format("Now %d", "string"), "Now %s");
    assert_eq!(fit_format("100%% %d", "float"), "100%% %g");

    // the thermostat's label was bound while target_temp was an integer, so it stores "%d°"
    let mut p = templates::thermostat();
    let v = p.variables.iter_mut().find(|v| v.name == "target_temp").unwrap();
    (v.kind, v.value) = ("float".into(), json!(21.5));
    let all: String = codegen::generate(&p, None).unwrap().0.iter().filter(|f| f.path.ends_with(".c")).map(|f| f.as_str()).collect();
    let bound: Vec<&str> = all.lines().filter(|l| l.contains("ui_label_bind_float(") && l.contains("ui_var_target_temp")).collect();
    assert!(bound.iter().any(|l| l.contains("\"%g")), "{bound:?}");
    assert!(!all.contains("%.0f"), "nothing rounds the value");
}

#[test]
fn a_container_knows_whether_it_is_transparent() {
    let mut p = templates::blank("t", 320, 240);
    let screen = p.screens[0].id;
    let id = ops::add_widget(&mut p, screen, "container", None).unwrap();
    let on = |p: &lvs_core::model::Project| ops::is_transparent(p, p.find(id).unwrap());
    assert!(!on(&p));
    let before = p.find(id).unwrap().clone();
    ops::make_transparent(&mut p, id).unwrap();
    assert!(on(&p));
    ops::remove_transparency(&mut p, id).unwrap();
    assert_eq!(p.find(id).unwrap(), &before, "ticking and unticking leaves no trace");

    // a value changed while transparent is kept
    ops::make_transparent(&mut p, id).unwrap();
    ops::patch_widget(&mut p, id, &json!({"style": {"pad_top": 8}})).unwrap();
    ops::remove_transparency(&mut p, id).unwrap();
    assert_eq!(p.find(id).unwrap().styles["main"].len(), 1);

    // no background is not enough while the theme still draws a border
    ops::patch_widget(&mut p, id, &json!({"style": {"bg_opa": 0}})).unwrap();
    assert!(!on(&p));
    p.theme.kind = "simple".into();
    assert!(on(&p), "the simple theme has no border");
    p.theme.kind = "none".into();
    ops::remove_transparency(&mut p, id).unwrap();
    assert!(on(&p), "without a theme there is nothing to draw");
    ops::patch_widget(&mut p, id, &json!({"style": {"border_width": 2}})).unwrap();
    assert!(!on(&p));
}

#[test]
fn undo_redo_and_sync() {
    let mut s = Session::new(templates::blank("t", 320, 240));
    let sc = s.project.screens[0].id;
    s.edit("add", |p| ops::add_widget(p, sc, "label", None)).unwrap();
    // direct mutation (as the GUI does) is picked up and becomes one undo step
    s.project.screens[0].children[0].x = 42;
    s.sync(false);
    assert_eq!(s.undo_label(), Some("Edit"));
    s.undo().unwrap();
    assert_eq!(s.project.screens[0].children[0].x, 0);
    s.undo().unwrap();
    assert!(s.project.screens[0].children.is_empty());
    s.redo().unwrap();
    s.redo().unwrap();
    assert_eq!(s.project.screens[0].children[0].x, 42);
    // failed edits leave no trace
    let before = s.project.clone();
    assert!(s.edit("bad", |p| {
        ops::add_widget(p, sc, "label", None)?;
        ops::add_widget(p, sc, "nonexistent", None)
    }).is_err());
    assert_eq!(s.project, before);
}

#[test]
fn symbols_roundtrip() {
    let t = "{home}  Home {wifi}";
    let real = palette::tokens_to_symbols(t);
    assert_ne!(real, t);
    assert_eq!(palette::symbols_to_tokens(&real), t);
    assert_eq!(codegen::c_string(&real), "LV_SYMBOL_HOME \"  Home \" LV_SYMBOL_WIFI");
    assert_eq!(codegen::c_string("a\"b\n"), "\"a\\\"b\\n\"");
}

#[test]
fn codegen_is_deterministic_and_complete() {
    let p = project();
    let (a, wa) = codegen::generate(&p, None).unwrap();
    let (b, _) = codegen::generate(&p, None).unwrap();
    assert!(wa.is_empty(), "{wa:?}");
    assert_eq!(a.len(), b.len());
    for (x, y) in a.iter().zip(&b) {
        assert_eq!(x.path, y.path);
        assert_eq!(x.content, y.content);
    }
    let home = a.iter().find(|f| f.path == "screens/ui_home.c").unwrap().as_str();
    assert!(home.contains("lv_arc_bind_value(ui_temp_arc, ui_var_target_temp)"));
    assert!(home.contains("ui_subject_inc(ui_var_target_temp, 1)"));
    assert!(home.contains("lv_screen_load_anim(ui_settings, LV_SCREEN_LOAD_ANIM_MOVE_LEFT, 300, 0, false)"));
    let ui_c = a.iter().find(|f| f.path == "ui.c").unwrap().as_str();
    assert!(ui_c.contains("lv_theme_default_init"));
    assert!(ui_c.contains("lv_subject_set_string_buffer_static(ui_var_status"));
    assert!(a.iter().any(|f| f.path == "ui_events.c" && !f.overwrite));
}

#[test]
fn image_conversion_formats() {
    let px = assets::Pixels { w: 2, h: 1, rgba: vec![255, 0, 0, 255, 0, 255, 0, 128] };
    let argb = assets::convert(&px, "argb8888", "RGB565");
    assert_eq!(argb.data, vec![0, 0, 255, 255, 0, 255, 0, 128]); // BGRA
    let r565 = assets::convert(&px, "rgb565", "RGB565");
    assert_eq!(r565.data, vec![0x00, 0xF8, 0xE0, 0x07]);
    let auto = assets::convert(&px, "auto", "RGB565");
    assert_eq!(auto.cf, "LV_COLOR_FORMAT_RGB565A8"); // has alpha + 16 bit display
    assert_eq!(auto.data.len(), 2 * 2 + 2);
}

#[test]
fn catalog_is_self_consistent() {
    for w in registry::widget_defs() {
        for p in &w.props {
            // every default must satisfy its own definition
            let v = p.default_value();
            ops::coerce_prop(&p.kind, &v).unwrap_or_else(|e| panic!("{}.{}: {e}", w.kind, p.key));
        }
        for c in w.child_kinds.unwrap_or(&[]) {
            assert!(registry::widget_def(c).is_some(), "{} lists unknown child {}", w.kind, c);
        }
        for part in w.parts {
            assert!(registry::PARTS.iter().any(|(k, _)| k == part), "{} has unknown part {}", w.kind, part);
        }
    }
    for s in registry::style_props() {
        ops::coerce_prop(&s.kind, &s.default_value()).unwrap_or_else(|e| panic!("style {}: {e}", s.key));
    }
}

#[test]
fn event_stubs_can_be_disabled() {
    let mut p = project();
    let sc = p.screens[0].id;
    let btn = ops::add_widget(&mut p, sc, "button", None).unwrap();
    p.find_mut(btn).unwrap().events.push(EventHandler {
        trigger: "clicked".into(),
        action: "call_function".into(),
        args: [("name".to_string(), serde_json::json!("on_my_click"))].into_iter().collect(),
    });
    let (on, _) = codegen::generate(&p, None).unwrap();
    assert!(on.iter().any(|f| f.path == "ui_events.c" && f.as_str().contains("void on_my_click(lv_event_t * e)") && f.as_str().contains("Add your code here")));
    p.export.event_stubs = false;
    let (off, _) = codegen::generate(&p, None).unwrap();
    assert!(!off.iter().any(|f| f.path == "ui_events.c"));
    let h = off.iter().find(|f| f.path == "ui_events.h").unwrap().as_str();
    assert!(h.contains("void on_my_click(lv_event_t * e);"));
}

#[test]
fn text_binding_templates_roundtrip() {
    use lvs_core::ops::{format_to_template, template_to_format};
    assert_eq!(format_to_template("Target: %d°C"), "Target: {value}°C");
    assert_eq!(format_to_template("%s"), "{value}");
    assert_eq!(format_to_template("50%% of %d"), "50% of {value}");
    assert_eq!(format_to_template("%.1f"), "%.1f");
    assert_eq!(template_to_format("Target: {value}°C", "int"), "Target: %d°C");
    assert_eq!(template_to_format("Hi {value}", "string"), "Hi %s");
    assert_eq!(template_to_format("50% of {value}", "int"), "50%% of %d");
    assert_eq!(template_to_format("{value}%", "int"), "%d%%");
    for f in ["Target: %d°C", "%s", "50%% of %d", "%d%%"] {
        assert_eq!(template_to_format(&format_to_template(f), if f.contains('s') && !f.contains("of") { "string" } else { "int" }), f);
    }
}

/// Every LV_SYMBOL_* in the palette must have the code point LVGL really defines.
#[test]
fn symbol_table_matches_lvgl_header() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../third_party/lvgl/include/lvgl/font/lv_symbol_def.h");
    let header = std::fs::read_to_string(path).expect("lv_symbol_def.h");
    for (name, cp) in palette::SYMBOLS {
        let needle = format!("#define LV_SYMBOL_{} ", name.to_uppercase());
        let line = header.lines().find(|l| l.starts_with(&needle)).unwrap_or_else(|| panic!("LV_SYMBOL_{} not in LVGL", name.to_uppercase()));
        let bytes: Vec<u8> = line
            .split("\\x")
            .skip(1)
            .map(|h| u8::from_str_radix(&h[..2], 16).unwrap())
            .collect();
        let ch = std::str::from_utf8(&bytes).unwrap().chars().next().unwrap();
        assert_eq!(ch as u32, *cp, "{name}");
    }
}

#[test]
fn layout_box_preset_and_make_transparent() {
    let mut p = project();
    let sc = p.screens[0].id;
    assert!(registry::can_contain("screen", "layout_box"));
    assert_eq!(registry::base_kind("layout_box"), "container");
    let id = ops::add_widget(&mut p, sc, registry::base_kind("layout_box"), None).unwrap();
    ops::apply_preset(&mut p, id, "layout_box").unwrap();
    let w = p.find(id).unwrap();
    assert_eq!(w.kind, "container");
    assert!(w.name.starts_with("box"), "{}", w.name);
    assert_eq!(w.layout.kind, "flex");
    assert_eq!(w.layout.track, "center");
    let main = &w.styles["main"];
    for k in ["bg_opa", "border_width", "pad_left", "pad_top", "radius", "outline_width", "shadow_width"] {
        assert_eq!(main[k], serde_json::json!(0), "{k}");
    }
    assert_eq!(w.flags.get("scrollable"), Some(&false));
    assert!(ops::apply_preset(&mut p, id, "nope").is_err());
}

#[test]
fn part_size_style_properties_exist() {
    for k in ["width", "height"] {
        let sp = registry::style_prop(k).unwrap();
        assert_eq!(sp.group, "Size");
    }
}

#[test]
fn bundled_examples_load() {
    for i in 0..templates::EXAMPLES.len() {
        let p = templates::example(i).expect("example parses");
        assert!(!p.screens.is_empty());
    }
    assert!(templates::example(99).is_err());
}

fn c_of(p: &Project, file: &str) -> String {
    let (files, _) = codegen::generate(p, None).unwrap();
    String::from_utf8(files.iter().find(|f| f.path.ends_with(file)).unwrap().content.clone()).unwrap()
}

#[test]
fn keyboard_link_does_not_leave_text_areas_focused() {
    let mut p = templates::blank("t", 480, 320);
    let s = p.screens[0].id;
    let ta = ops::add_widget(&mut p, s, "textarea", None).unwrap();
    let kb = ops::add_widget(&mut p, s, "keyboard", None).unwrap();
    let ta_name = p.find(ta).unwrap().name.clone();
    let kb_name = p.find(kb).unwrap().name.clone();
    {
        let k = p.find_mut(kb).unwrap();
        k.props.insert("textarea".into(), json!(ta_name));
        k.flags.insert("hidden".into(), true);
        let t = p.find_mut(ta).unwrap();
        t.props.insert("one_line".into(), json!(true));
    }
    let btn = ops::add_widget(&mut p, s, "button", None).unwrap();
    ops::add_event(&mut p, btn, "clicked", "show", json!({"target": kb_name})).unwrap();
    ops::add_event(&mut p, btn, "long_pressed", "hide", json!({"target": kb_name})).unwrap();
    let c = c_of(&p, "ui_home.c");
    let set = c.find("lv_keyboard_set_textarea").expect("link emitted");
    assert!(c[set..].contains(&format!("lv_obj_remove_state(ui_{ta_name}, LV_STATE_FOCUSED)")), "focus cleared right after linking while the keyboard is hidden");
    assert!(c.contains(&format!("lv_obj_add_state(ui_{ta_name}, LV_STATE_FOCUSED)")), "show focuses the text area");
    assert!(c.matches(&format!("lv_obj_remove_state(ui_{ta_name}, LV_STATE_FOCUSED)")).count() >= 2, "hide unfocuses it");
    assert!(c.contains("lv_obj_set_scrollbar_mode(ui_") && c.contains("LV_SCROLLBAR_MODE_OFF"), "one-line text areas have no scrollbar");
}

#[test]
fn chart_last_grid_line_and_markers() {
    let mut p = templates::blank("t", 480, 320);
    let s = p.screens[0].id;
    let ch = ops::add_widget(&mut p, s, "chart", None).unwrap();
    let w = p.find_mut(ch).unwrap();
    w.props.insert("h_div".into(), json!(3));
    w.props.insert("show_points".into(), json!(false));
    w.styles.insert("main".into(), serde_json::from_value(json!({"pad_bottom": 0, "border_width": 0})).unwrap());
    let c = c_of(&p, "ui_home.c");
    assert!(c.contains("lv_obj_set_style_pad_bottom(ui_chart, 1, LV_PART_MAIN"), "bottom grid line would be clipped");
    assert!(c.contains("lv_obj_set_style_width(ui_chart, 0, LV_PART_INDICATOR") && c.contains("lv_obj_set_style_height(ui_chart, 0, LV_PART_INDICATOR"));
    // a border draws that line itself: nothing to add
    let w = p.find_mut(ch).unwrap();
    w.styles.insert("main".into(), serde_json::from_value(json!({"pad_bottom": 0, "border_width": 2})).unwrap());
    assert!(!c_of(&p, "ui_home.c").contains("lv_obj_set_style_pad_bottom(ui_chart, 1"));
}

#[test]
fn flex_track_follows_cross_and_baseline_helper() {
    let mut p = templates::blank("t", 480, 320);
    let s = p.screens[0].id;
    let row = ops::add_widget(&mut p, s, "container", None).unwrap();
    ops::patch_widget(&mut p, row, &json!({"layout": json!({"kind": "flex", "flow": "row", "cross": "center"})})).unwrap();
    assert_eq!(p.find(row).unwrap().layout.track, "auto");
    let c = c_of(&p, "ui_home.c");
    assert!(c.contains("LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER"), "{c}");
    // wrapped flows keep the tracks at the start
    ops::patch_widget(&mut p, row, &json!({"layout": json!({"flow": "row_wrap"})})).unwrap();
    assert!(c_of(&p, "ui_home.c").contains("LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_START"));
    // baseline alignment is emulated by a helper
    ops::patch_widget(&mut p, row, &json!({"layout": json!({"flow": "row", "cross": "baseline"})})).unwrap();
    let c = c_of(&p, "ui_home.c");
    assert!(c.contains("LV_FLEX_ALIGN_END") && c.contains("ui_flex_baseline(ui_"), "{c}");
    assert!(c_of(&p, "ui_helpers.c").contains("void ui_flex_baseline"));
}

#[test]
fn arc_display_only_and_hidden_indicator() {
    let mut p = templates::blank("t", 480, 320);
    let s = p.screens[0].id;
    let a = ops::add_widget(&mut p, s, "arc", None).unwrap();
    let w = p.find_mut(a).unwrap();
    w.props.insert("display_only".into(), json!(true));
    w.props.insert("show_indicator".into(), json!(false));
    let c = c_of(&p, "ui_home.c");
    assert!(c.contains("lv_obj_set_clickable(ui_arc, false)"));
    assert!(c.contains("lv_obj_set_style_bg_opa(ui_arc, 0, LV_PART_KNOB"));
    assert!(c.contains("lv_obj_set_style_arc_opa(ui_arc, 0, LV_PART_INDICATOR"));
}

fn file_of(p: &Project, path: &str) -> String {
    let (files, _) = codegen::generate(p, None).unwrap();
    files.iter().find(|f| f.path == path).unwrap_or_else(|| panic!("no {path}")).as_str()
}

#[test]
fn esp_idf_export_writes_a_component() {
    let mut p = templates::thermostat();
    // default: plain CMake
    let plain = file_of(&p, "CMakeLists.txt");
    assert!(plain.contains("add_library(ui STATIC"));
    p.export.build_system = "esp_idf".into();
    let cm = file_of(&p, "CMakeLists.txt");
    assert!(cm.contains("idf_component_register(") && cm.contains("INCLUDE_DIRS \".\"") && cm.contains("REQUIRES lvgl__lvgl"), "{cm}");
    assert!(!cm.contains("GLOB") && !cm.contains("add_library"), "{cm}");
    assert!(cm.contains("\"ui.c\"") && cm.contains("\"ui_helpers.c\"") && cm.contains("\"ui_events.c\"") && cm.contains("\"screens/ui_home.c\""), "{cm}");
    p.export.lvgl_component = "lvgl".into();
    assert!(file_of(&p, "CMakeLists.txt").contains("REQUIRES lvgl\n"));
    p.export.build_system = "none".into();
    let (files, _) = codegen::generate(&p, None).unwrap();
    assert!(!files.iter().any(|f| f.path == "CMakeLists.txt"));
}

#[test]
fn generated_code_follows_the_target_lvgl_version() {
    let mut p = templates::thermostat();
    let home = p.screens[0].id;
    let b = ops::add_widget(&mut p, home, "button", None).unwrap();
    ops::patch_widget(&mut p, b, &json!({"name": "go"})).unwrap();
    ops::add_event(&mut p, b, "clicked", "toggle_visibility", json!({"target": "go"})).unwrap();
    ops::add_event(&mut p, b, "clicked", "hide", json!({"target": "go"})).unwrap();
    p.find_mut(b).unwrap().flags.insert("hidden".into(), true);
    let all = |p: &Project| codegen::generate(p, None).unwrap().0.iter().filter(|f| f.path.ends_with(".c") || f.path.ends_with(".h")).map(|f| f.as_str()).collect::<String>();

    // 9.6 (default): per-flag setters and subjects created with lv_subject_create
    assert_eq!(p.export.lvgl_version, "9.6");
    let c = all(&p);
    assert!(c.contains("lv_obj_set_hidden(ui_go, true)") && c.contains("lv_obj_set_hidden(ui_go, !lv_obj_is_hidden(ui_go))"), "{c}");
    for bad in ["lv_obj_add_flag(", "lv_obj_remove_flag(", "lv_obj_has_flag(", "lv_subject_init_", "ui_flag_"] {
        assert!(!c.contains(bad), "9.6 output still has {bad}");
    }
    assert!(c.contains("lv_subject_t * ui_var_") && c.contains("lv_subject_create(LV_SUBJECT_TYPE_INT)"), "{c}");
    assert!(c.contains("lv_subject_set_string(") || !c.contains("subject_copy_string"));
    assert!(!c.contains("&ui_var_"), "subjects are pointers on 9.6");

    // 9.5: the generic flag functions, subject structs
    p.export.lvgl_version = "9.5".into();
    let c = all(&p);
    assert!(c.contains("lv_obj_add_flag(ui_go, LV_OBJ_FLAG_HIDDEN)") && c.contains("lv_obj_has_flag(ui_go, LV_OBJ_FLAG_HIDDEN)"), "{c}");
    assert!(c.contains("lv_subject_init_int(&ui_var_") && !c.contains("lv_subject_create"), "{c}");
    assert!(!c.contains("lv_obj_set_hidden("));

    // 9.1: renamed functions and constants of that release, chart values one by one
    let mut q = templates::example(0).unwrap();
    q.export.lvgl_version = "9.1".into();
    let c = all(&q);
    assert!(c.contains("lv_chart_set_axis_range") == false && c.contains("lv_chart_set_range("), "{c}");
    assert!(c.contains("LV_SCR_LOAD_ANIM_") && !c.contains("LV_SCREEN_LOAD_ANIM_"), "{c}");
    assert!(c.contains("lv_chart_set_value_by_id(") && !c.contains("lv_chart_set_series_values"), "{c}");
    assert!(c.contains("lv_anim_set_playback_duration") && !c.contains("lv_anim_set_reverse_duration"), "{c}");
    q.export.lvgl_version = "9.6".into();
    let c = all(&q);
    assert!(c.contains("lv_chart_set_axis_range(") && c.contains("LV_SCREEN_LOAD_ANIM_") && c.contains("lv_chart_set_series_values("), "{c}");

    // 9.0 has no observer: variables are left out with a warning
    p.export.lvgl_version = "9.0".into();
    let (files, warnings) = codegen::generate(&p, None).unwrap();
    assert!(warnings.iter().any(|w| w.contains("variables need LVGL 9.1")), "{warnings:?}");
    let c: String = files.iter().flat_map(|f| f.as_str().lines().map(str::to_string).collect::<Vec<_>>()).filter(|l| !l.trim_start().starts_with("/*")).collect::<Vec<_>>().join("\n");
    assert!(!c.contains("lv_subject_") && !c.contains("ui_subject_inc") && !c.contains("_bind_"), "{c}");
    assert!(files.iter().any(|f| f.as_str().contains("skipped `lv_label_bind_text`")));

    // unknown versions fall back to the newest with a warning
    p.export.lvgl_version = "8.3".into();
    let (_, warnings) = codegen::generate(&p, None).unwrap();
    assert!(warnings.iter().any(|w| w.contains("unknown LVGL version")), "{warnings:?}");
}

#[test]
fn readme_lists_required_lv_conf() {
    let mut p = templates::thermostat();
    let r = file_of(&p, "README.md");
    assert!(r.contains("LV_USE_OBSERVER") && r.contains("LV_COLOR_FORMAT_DEFAULT") && r.contains("LV_COLOR_FORMAT_RGB565") && !r.contains("LV_COLOR_DEPTH"), "{r}");
    p.export.lvgl_version = "9.4".into();
    let r = file_of(&p, "README.md");
    assert!(r.contains("LV_COLOR_DEPTH") && !r.contains("LV_COLOR_FORMAT_DEFAULT"), "{r}");
    p.export.lvgl_version = "9.6".into();
    assert!(r.contains("LV_FONT_MONTSERRAT_"), "{r}");
    assert!(!r.contains("LV_USE_TINY_TTF"), "no custom fonts here:\n{r}");
    p.display.color_format = "ARGB8888".into();
    let r = file_of(&p, "README.md");
    assert!(r.contains("LV_COLOR_FORMAT_ARGB8888"), "{r}");
    // every built-in font the generated code names is listed
    let (files, _) = codegen::generate(&p, None).unwrap();
    for f in files.iter().filter(|f| f.path.ends_with(".c")) {
        for (i, _) in f.as_str().match_indices("lv_font_montserrat_") {
            let s = f.as_str();
            let id: String = s[i..].chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
            assert!(r.contains(&id.to_ascii_uppercase()), "{id} missing from README");
        }
    }
}

#[test]
fn export_folder_setting() {
    use lvs_core::model::ExportCfg;
    use std::path::Path;
    let mut e = ExportCfg::default();
    assert!(e.out_dir.is_empty(), "a new project has no export folder chosen yet");
    // unset falls back to `ui` next to the project; no project file means nothing to resolve against
    assert_eq!(e.resolved_dir(Some(Path::new("/p"))).unwrap(), Path::new("/p/ui"));
    assert!(e.resolved_dir(None).is_none());
    e.out_dir = "firmware/gen".into();
    assert_eq!(e.resolved_dir(Some(Path::new("/p"))).unwrap(), Path::new("/p/firmware/gen"));
    e.out_dir = "/abs/out".into();
    assert_eq!(e.resolved_dir(None).unwrap(), Path::new("/abs/out"));
    // folders inside the project are stored relative, others absolute
    assert_eq!(ExportCfg::store_dir(Path::new("/p/firmware/gen"), Some(Path::new("/p"))), "firmware/gen");
    assert_eq!(ExportCfg::store_dir(Path::new("/p"), Some(Path::new("/p"))), ".");
    assert_eq!(ExportCfg::store_dir(Path::new("/other/x"), Some(Path::new("/p"))), "/other/x");
    assert_eq!(ExportCfg::store_dir(Path::new("/other/x"), None), "/other/x");
}

#[test]
fn esphome_sleep_setting_is_backwards_compatible() {
    let p = project();
    assert_eq!(p.export.esphome_sleep_s, 0, "a new project never sleeps");
    let mut v: serde_json::Value = serde_json::from_str(&p.to_json()).unwrap();
    assert!(v["export"].get("esphome_sleep_s").is_none(), "zero is omitted from the file");
    v["export"].as_object_mut().unwrap().remove("esphome_sleep_s");
    assert_eq!(Project::from_json(&v.to_string()).unwrap().export.esphome_sleep_s, 0);
    let mut p = p;
    p.export.esphome_sleep_s = 5;
    assert_eq!(Project::from_json(&p.to_json()).unwrap().export.esphome_sleep_s, 5);
}

#[test]
fn esphome_init_sequence_parses_decimal_hex_and_mixed_bytes() {
    use lvs_core::hw::{format_esphome_init_sequence, parse_esphome_init_sequence};
    let seq = parse_esphome_init_sequence("1\n0xFF 0x77 0x01 0x00 0x00 0x10\n\n0xcd\t205\n").unwrap();
    assert_eq!(seq, vec![vec![1], vec![255, 119, 1, 0, 0, 16], vec![205, 205]]);
    assert_eq!(parse_esphome_init_sequence("  \n\t\n").unwrap(), Vec::<Vec<u8>>::new());
    assert_eq!(
        format_esphome_init_sequence(&seq),
        "1\n0xFF 0x77 0x01 0x00 0x00 0x10\n0xCD 0xCD"
    );
    assert_eq!(parse_esphome_init_sequence(&format_esphome_init_sequence(&seq)).unwrap(), seq);
    for bad in ["0x100", "256", "hello", "0xZZ", "0x01 nope", "-1"] {
        assert!(parse_esphome_init_sequence(bad).is_err(), "{bad} should be rejected");
    }
    assert!(parse_esphome_init_sequence("0x01\n0xFF 0xZZ").unwrap_err().contains("line 2"));
}

#[test]
fn esphome_init_editor_keeps_invalid_drafts_while_focused() {
    use lvs_core::hw::{esphome_init_editor_frame, format_esphome_init_sequence};
    let mut seq = vec![vec![1]];
    let mut draft = String::new();
    // not focused: the draft follows the stored sequence
    assert!(!esphome_init_editor_frame(&mut draft, &mut seq, false, false, false));
    assert_eq!(draft, "1", "a first line naming ESPHome's table stays as written (issue 26)");

    // focused: multiple lines are kept as typed and a valid draft updates the stored sequence
    draft = "1\n0xFF 0x77\n\n0x02".into();
    assert!(esphome_init_editor_frame(&mut draft, &mut seq, true, true, false));
    assert_eq!(seq, vec![vec![1], vec![0xFF, 0x77], vec![2]]);
    assert_eq!(draft, "1\n0xFF 0x77\n\n0x02", "the focused draft is not reformatted");

    // an invalid partial line stays visible while focused and never changes the stored sequence
    draft.push_str("\n0x");
    assert!(!esphome_init_editor_frame(&mut draft, &mut seq, true, true, false));
    assert_eq!(seq, vec![vec![1], vec![0xFF, 0x77], vec![2]]);
    assert_eq!(draft, "1\n0xFF 0x77\n\n0x02\n0x");
    assert!(!esphome_init_editor_frame(&mut draft, &mut seq, true, false, false));
    assert_eq!(draft, "1\n0xFF 0x77\n\n0x02\n0x", "still focused, still editing");

    // losing focus drops the invalid draft and shows the canonical stored sequence
    assert!(!esphome_init_editor_frame(&mut draft, &mut seq, true, false, true));
    assert_eq!(draft, format_esphome_init_sequence(&seq));
    assert_eq!(seq, vec![vec![1], vec![0xFF, 0x77], vec![2]]);

    // a valid edit on the losing-focus frame is stored, then its canonical form is shown
    draft = "0x01\n0xCD 0x00".into();
    assert!(esphome_init_editor_frame(&mut draft, &mut seq, true, true, true));
    assert_eq!(seq, vec![vec![1], vec![0xCD, 0x00]]);
    assert_eq!(draft, "1\n0xCD 0x00");

    // unfocused with a stored value changed elsewhere: the draft is reset to the stored sequence
    seq = vec![vec![0xFF, 0x77]];
    assert!(!esphome_init_editor_frame(&mut draft, &mut seq, false, false, false));
    assert_eq!(draft, "0xFF 0x77");
}

#[test]
fn board_catalog_and_starter_projects() {
    use lvs_core::hw::*;
    use lvs_core::{board_project, boards};
    board_project::check_all().unwrap();
    let mut ids = std::collections::BTreeSet::new();
    for b in boards::BOARDS {
        assert!(ids.insert(b.id), "duplicate board id {}", b.id);
        assert!(boards::vendor(b.vendor).is_some(), "{}: unknown vendor {}", b.id, b.vendor);
        assert!(!b.color_formats.is_empty());
    }
    let b = boards::board("elecrow-crowpanel-advance-7").unwrap();
    let hw = (b.hardware.unwrap())();
    assert_eq!(board_project::available(&hw), vec![Framework::EspIdf, Framework::Arduino, Framework::MicroPython, Framework::CircuitPython]);
    // a starter project: files are named after the project, no placeholder is left over, the UI folder is not part of it
    let display = lvs_core::Display::default();
    for fw in Framework::ALL {
        let t = board_project::target(b.id, &display).unwrap();
        let mut p = lvs_core::templates::blank("My Cool UI!", 800, 480);
        board_project::configure(&mut p, &t, fw);
        assert_eq!(p.display.board, b.id);
        let out = board_project::generate(&t, fw, &p).unwrap();
        assert_eq!(out.project_file, "my_cool_ui.lvstudio");
        if fw.is_python() {
            // the pins are numbers at the top of the Python file that sets the display up
            let setup = out.files.iter().find(|f| f.path.ends_with("board_setup.py") || f.path.ends_with("board_config.py")).expect("board setup file");
            assert!(setup.as_str().contains("HELPER_ADDR = 0x30"), "{}", setup.as_str());
            assert_eq!(p.export.language, fw.language());
            assert!(p.export.language_chosen && !p.export.example_main);
        } else {
            let pins = out.files.iter().find(|f| f.path.ends_with("board_pins.h")).expect("pin header");
            assert!(pins.as_str().contains("#define LCD_PIN_DE      42"));
            assert!(pins.as_str().contains("#define HELPER_I2C_ADDR  0x30"));
        }
        for f in &out.files {
            assert!(!f.path.contains("{{"), "{}", f.path);
            if let Ok(t) = std::str::from_utf8(&f.content) {
                assert!(!t.contains("{{"), "placeholder left in {}", f.path);
            }
            // (a Python program is the folder the UI is exported into: its own files sit beside the UI's, none of the same name)
            if !fw.is_python() {
                assert!(!f.path.starts_with(out.manifest.ui_dir), "{} is inside the UI folder", f.path);
            }
        }
        // the exported UI lands in the manifest's folder and the export config follows the starter project
        assert_eq!(p.export.out_dir, out.manifest.ui_dir);
        assert_eq!(p.export.lvgl_version, out.manifest.lvgl_version);
    }
    let p = lvs_core::templates::blank("x", 800, 480);
    let t = board_project::target(b.id, &display).unwrap();
    assert_eq!(board_project::generate(&t, Framework::Arduino, &p).unwrap().files.iter().filter(|f| f.path == "x.ino").count(), 1);
    assert_eq!(board_project::slug("3D printer"), "ui_3d_printer");
    assert_eq!(board_project::slug("  "), "my_ui");

    // the hardware description is data: it round-trips through JSON, and a changed pin shows up in the output
    let json = serde_json::to_string(&hw).unwrap();
    let mut custom: Hw = serde_json::from_str(&json).unwrap();
    assert_eq!(custom, hw);
    if let Bus::Rgb16(b) = &mut custom.display.bus {
        b.de = 5;
    }
    custom.touch = None;
    custom.backlight = Backlight::Gpio { pin: 2, active_high: true };
    let mut dp = lvs_core::Display::default();
    dp.hw = Some(custom);
    let t = board_project::target("", &dp).expect("custom hardware");
    let out = board_project::generate(&t, Framework::EspIdf, &p).unwrap();
    let pins = out.files.iter().find(|f| f.path.ends_with("board_pins.h")).unwrap().as_str();
    assert!(pins.contains("#define LCD_PIN_DE      5"));
    assert!(pins.contains("#define BACKLIGHT_PIN          2"));
    assert!(!pins.contains("HELPER_I2C_ADDR"));
    let disp = out.files.iter().find(|f| f.path == "main/display/display.c").unwrap().as_str();
    assert!(disp.contains("touch: this board has none"));

    // unsupported combinations say why instead of generating something broken
    let mut spi = hw.clone();
    spi.display.driver = "rgb16".into();
    spi.display.bus = Bus::Spi(SpiBus { sclk: 1, mosi: 2, miso: -1, cs: 3, dc: 4, rst: 5, freq_hz: 40_000_000, host: 0 });
    assert!(board_project::supported(&spi, Framework::Arduino).is_err());
    let mut bad = hw.clone();
    bad.touch.as_mut().unwrap().driver = "nope".into();
    assert!(bad.problems().iter().any(|p| p.contains("unknown touch driver")));
    // helper chips need an I2C touch bus
    let mut nohelper = hw.clone();
    nohelper.touch = None;
    assert!(board_project::supported(&nohelper, Framework::EspIdf).is_err());

    // applying a board sets the display
    let mut p = lvs_core::templates::blank("x", 480, 320);
    boards::apply_board(&mut p, b, &boards::Choices::for_board(b));
    assert_eq!((p.display.width, p.display.height, p.display.color_format.as_str()), (800, 480, "RGB565"));
    assert_eq!(p.screens[0].w, lvs_core::Dim::Px(800));
    // the Sunton ESP32-4848S040 is in the Sunton group and carries the ESPHome start-up table
    let sunton: Vec<&str> = boards::boards_of("sunton").map(|b| b.id).collect();
    assert!(sunton.contains(&"esp32-4848s040"), "Sunton boards: {sunton:?}");
    let panel = boards::board("esp32-4848s040").unwrap();
    let panel_hw = (panel.hardware.unwrap())();
    assert_eq!(panel_hw.display.esphome_init_sequence, vec![vec![1], vec![0xFF, 0x77, 0x01, 0x00, 0x00, 0x10], vec![0xCD, 0x00]]);
}

#[test]
fn selecting_board_or_device_clears_stale_hardware() {
    use lvs_core::{boards, templates};
    let panel = boards::board("esp32-4848s040").unwrap();
    let mut p = templates::blank("Panel", 320, 240);
    // a leftover custom hardware description must not shadow the board preset
    p.display.hw = Some(lvs_core::hw::default_hw("rp2040").unwrap());
    boards::select_board(&mut p, "esp32-4848s040").unwrap();
    assert_eq!(p.display.board, panel.id);
    assert_eq!(p.display.device, panel.name);
    assert_eq!((p.display.width, p.display.height), (480, 480));
    assert_eq!(p.display.hw, None, "selecting a catalog board drops stale custom hardware");
    assert_eq!(p.export.lvgl_version, "9.1");
    let effective = boards::effective_hw(&p.display).unwrap();
    assert_eq!(effective.mcu, "esp32s3");
    assert_eq!(effective.display.esphome_init_sequence, vec![vec![1], vec![0xFF, 0x77, 0x01, 0x00, 0x00, 0x10], vec![0xCD, 0x00]]);

    // editing the hardware stores an explicit custom description that wins over the preset
    let mut custom = effective.clone();
    if let lvs_core::hw::Bus::Rgb16(b) = &mut custom.display.bus {
        b.de = 12;
    }
    p.display.hw = Some(custom.clone());
    assert_eq!(boards::effective_hw(&p.display).unwrap(), custom);

    // choosing the custom display keeps the size and starts from the board's hardware when it had none
    boards::select_board(&mut p, boards::CUSTOM).unwrap();
    assert_eq!(p.display.board, "");
    assert_eq!(p.display.device, "Custom 480x480");
    assert_eq!(p.display.hw.as_ref().unwrap().display.bus, custom.display.bus);
    assert_eq!((p.display.width, p.display.height), (480, 480));

    // from a project with no board and no hardware, custom starts from the default ESP32-S3 description
    let mut blank = templates::blank("Custom", 320, 240);
    boards::select_board(&mut blank, boards::CUSTOM).unwrap();
    assert_eq!(blank.display.board, "");
    assert!(blank.display.hw.is_some());
    assert_eq!((blank.display.width, blank.display.height), (320, 240));
    let hw = blank.display.hw.as_ref().unwrap();
    assert_eq!((hw.display.width, hw.display.height), (320, 240));
    assert_eq!(hw.mcu, "esp32s3");
    assert!(boards::select_board(&mut blank, "no-such-board").is_err());

    // a generic device preset clears both the catalog board and any custom hardware
    let mut p = templates::blank("Panel", 480, 480);
    boards::select_board(&mut p, "esp32-4848s040").unwrap();
    p.display.hw = Some(boards::effective_hw(&p.display).unwrap());
    templates::apply_device(&mut p, &templates::DEVICES[0]);
    assert_eq!(p.display.board, "");
    assert_eq!(p.display.hw, None);
    assert_eq!(p.display.device, templates::DEVICES[0].name);
    assert_eq!((p.display.width, p.display.height), (templates::DEVICES[0].width, templates::DEVICES[0].height));
    assert!(boards::effective_hw(&p.display).is_none());
}

#[test]
fn effective_hw_uses_display_size_and_reselecting_board_is_noop() {
    use lvs_core::hw::Bus;
    use lvs_core::{boards, templates};
    // the board preset's effective hardware follows the project's display size
    let mut p = templates::blank("Panel", 320, 240);
    boards::select_board(&mut p, "esp32-4848s040").unwrap();
    p.display.width = 400;
    p.display.height = 400;
    let hw = boards::effective_hw(&p.display).unwrap();
    assert_eq!((hw.display.width, hw.display.height), (400, 400));
    assert_eq!(hw.mcu, "esp32s3");

    // explicit custom hardware: same, and matches board_project::target
    let mut custom = hw.clone();
    custom.display.esphome_init_sequence = vec![vec![1]];
    p.display.hw = Some(custom);
    let eff = boards::effective_hw(&p.display).unwrap();
    assert_eq!((eff.display.width, eff.display.height), (400, 400));
    assert_eq!(lvs_core::board_project::target("", &p.display).unwrap().hw, eff);

    // the hardware editor copies the project size into the description: a size-only difference from the
    // preset is not an edit, while any other field is
    let preset = (boards::board("esp32-4848s040").unwrap().hardware.unwrap())();
    let mut resized = preset.clone();
    resized.display.width = 400;
    resized.display.height = 400;
    assert!(!boards::hardware_differs_from_preset(&resized, &preset));
    let mut edited = resized.clone();
    if let Bus::Rgb16(b) = &mut edited.display.bus {
        b.de = 12;
    }
    assert!(boards::hardware_differs_from_preset(&edited, &preset));

    // selecting the board already in use keeps a custom resolution, colour format, LVGL version and hardware
    let mut p = templates::blank("Panel", 320, 240);
    boards::select_board(&mut p, "esp32-4848s040").unwrap();
    p.display.width = 400;
    p.display.height = 400;
    p.display.color_format = "RGB888".into();
    p.display.device = "Custom 400x400".into();
    p.export.lvgl_version = "9.6".into();
    let mut mine = preset.clone();
    if let Bus::Rgb16(b) = &mut mine.display.bus {
        b.de = 12;
    }
    p.display.hw = Some(mine);
    let before = p.clone();
    boards::select_board(&mut p, "esp32-4848s040").unwrap();
    assert_eq!(p, before, "selecting the current board again is a no-op");

    // switching from a custom display to a catalog board still applies the preset and clears custom hardware
    boards::select_board(&mut p, boards::CUSTOM).unwrap();
    assert_eq!(p.display.board, "");
    boards::select_board(&mut p, "esp32-4848s040").unwrap();
    assert_eq!(p.display.board, "esp32-4848s040");
    assert_eq!(p.display.hw, None);
    assert_eq!((p.display.width, p.display.height), (480, 480));
    assert_eq!(p.display.color_format, "RGB565");
    assert_eq!(p.export.lvgl_version, "9.1");
}

#[test]
fn project_and_session_loading_keep_board_and_custom_hardware() {
    use lvs_core::{boards, templates, Session};
    // board project (hardware comes from the catalog preset)
    let mut panel = templates::blank("Panel", 320, 240);
    boards::select_board(&mut panel, "esp32-4848s040").unwrap();
    assert_eq!(Project::from_json(&panel.to_json()).unwrap(), panel);

    // custom hardware with a non-empty ESPHome init sequence survives save/load
    let mut custom = templates::blank("Custom", 320, 240);
    boards::select_board(&mut custom, boards::CUSTOM).unwrap();
    let hw = custom.display.hw.as_mut().unwrap();
    hw.display.driver = "st7701".into();
    hw.display.esphome_init_sequence = vec![vec![0x01], vec![0xFF, 0x77, 0x01]];
    let text = custom.to_json();
    assert!(text.contains("\"board\": \"\""));
    assert!(text.contains("esphome_init_sequence"));
    let loaded = Project::from_json(&text).unwrap();
    assert_eq!(loaded, custom);
    assert_eq!(loaded.display.hw.as_ref().unwrap().display.esphome_init_sequence, vec![vec![0x01], vec![0xFF, 0x77, 0x01]]);

    let dir = std::env::temp_dir().join(format!("lvs_hw_load_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for (file, project) in [("panel.lvstudio", panel), ("custom.lvstudio", custom)] {
        let path = dir.join(file);
        Session::new(project.clone()).save_as(&path).unwrap();
        let opened = Session::open(&path).unwrap();
        assert_eq!(opened.project, project, "{file}");
        assert!(opened.project.display.hw.is_some() || boards::effective_hw(&opened.project.display).is_some(), "{file}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn custom_hardware_pico_ili9225() {
    use lvs_core::hw::*;
    use lvs_core::{board_project, Display};
    // the editor's starting point for a microcontroller
    let mut hw = default_hw("rp2040").unwrap();
    assert_eq!(hw.display.driver, "ili9225");
    assert_eq!((hw.display.width, hw.display.height), (176, 220));
    assert!(hw.problems().is_empty());
    assert_eq!(board_project::available(&hw), vec![Framework::Arduino]);
    assert!(board_project::supported(&hw, Framework::EspIdf).is_err());

    // the generated sketch: TFT_eSPI setup file, pins from the data, README for the Pico core
    let mut p = lvs_core::templates::blank("Pico UI", 176, 220);
    p.display.hw = Some(hw.clone());
    let t = board_project::target("", &p.display).unwrap();
    board_project::configure(&mut p, &t, Framework::Arduino);
    let out = board_project::generate(&t, Framework::Arduino, &p).unwrap();
    let get = |path: &str| out.files.iter().find(|f| f.path == path).unwrap_or_else(|| panic!("{path} missing")).as_str();
    let setup = get("User_Setup.h");
    assert!(setup.contains("#define ILI9225_DRIVER") && setup.contains("#define TFT_SCLK 18") && setup.contains("#define TFT_SPI_PORT 0"));
    assert!(get("src/display/display.cpp").contains("TFT_eSPI") && get("src/display/display.cpp").contains("tft.setRotation(0 + (LCD_FLIP ? 2 : 0))"));
    assert!(get("README.md").contains("package_rp2040_index.json") && get("README.md").contains("User_Setup.h"));
    assert!(get("lv_conf.h").contains("#define LV_FONT_MONTSERRAT_16 1"));
    for f in &out.files {
        if let Ok(t) = std::str::from_utf8(&f.content) {
            assert!(!t.contains("{{"), "placeholder left in {}", f.path);
        }
    }

    // landscape: the project is 220 x 176, the display is turned with setRotation
    hw.display.width = 220;
    hw.display.height = 176;
    let mut d = Display::default();
    d.width = 220;
    d.height = 176;
    d.hw = Some(hw.clone());
    let t = board_project::target("", &d).unwrap();
    let p2 = lvs_core::templates::blank("Pico UI", 220, 176);
    let out = board_project::generate(&t, Framework::Arduino, &p2).unwrap();
    assert!(out.files.iter().find(|f| f.path == "src/display/display.cpp").unwrap().as_str().contains("tft.setRotation(1 + (LCD_FLIP ? 2 : 0))"));
    assert!(out.files.iter().find(|f| f.path == "User_Setup.h").unwrap().as_str().contains("#define TFT_WIDTH  176"));

    // a size the controller does not come in is reported
    hw.display.width = 320;
    hw.display.height = 240;
    assert!(hw.problems().iter().any(|p| p.contains("176")));

    // switching parts keeps the description consistent
    let mut esp = default_hw("esp32s3").unwrap();
    assert_eq!(esp.display.driver, "rgb16");
    assert_eq!(set_display_driver(&mut esp, "ili9225"), Some((220, 176)), "keeps the landscape orientation");
    assert!(matches!(esp.display.bus, Bus::Spi(_)));
    assert_eq!(board_project::available(&esp), vec![Framework::Arduino], "ILI9225 has no esp_lcd support yet, TFT_eSPI works on the ESP32 too");
    set_mcu(&mut esp, "rp2040");
    assert_eq!(esp.mcu, "rp2040");
    assert_eq!(esp.memory.flash_mb, 2);
    assert!(display_drivers_for("rp2040").iter().all(|d| d.id != "rgb16"));
    let touch = default_touch(mcu("rp2040").unwrap(), touch_driver("gt911").unwrap());
    assert!(matches!(touch.bus, TouchBus::I2c { sda: 4, scl: 5, addr: 0x5D, .. }));
    // GT911 has no TFT_eSPI support: the generator says so instead of guessing
    esp.touch = Some(touch);
    assert!(board_project::supported(&esp, Framework::Arduino).is_err());
}

#[test]
fn waveshare_c6_lcd_13_starter_projects() {
    use lvs_core::hw::*;
    use lvs_core::{board_project, boards, Display};
    let b = boards::board("waveshare-esp32-c6-lcd-1-3").unwrap();
    assert_eq!((b.width, b.height), (240, 240));
    let hw = (b.hardware.unwrap())();
    assert!(hw.problems().is_empty(), "{:?}", hw.problems());
    // an SPI panel without touch: both C frameworks work, and MicroPython (CircuitPython's LVGL build needs 16 MB of flash)
    assert_eq!(board_project::available(&hw), vec![Framework::EspIdf, Framework::Arduino, Framework::MicroPython]);
    let display = Display::default();
    let t = board_project::target(b.id, &display).unwrap();
    let file = |out: &board_project::StarterOutput, path: &str| -> String {
        out.files.iter().find(|f| f.path == path).unwrap_or_else(|| panic!("no {path}")).as_str().to_string()
    };

    // ESP-IDF: esp32c6 target, esp_lcd ST7789, PWM backlight, buffers in internal memory, byte swap + async flush
    let mut p = lvs_core::templates::blank("Wave", 240, 240);
    board_project::configure(&mut p, &t, Framework::EspIdf);
    let idf = board_project::generate(&t, Framework::EspIdf, &p).unwrap();
    let sdk = file(&idf, "sdkconfig.defaults");
    assert!(sdk.contains("CONFIG_IDF_TARGET=\"esp32c6\"") && sdk.contains("FLASHSIZE_4MB") && sdk.contains("CPU_FREQ_MHZ_160"));
    assert!(!sdk.contains("SPIRAM"), "this chip has no PSRAM");
    let pins = file(&idf, "main/display/board_pins.h");
    for line in ["LCD_PIN_SCLK   7", "LCD_PIN_MOSI   6", "LCD_PIN_CS     14", "LCD_PIN_DC     15", "LCD_PIN_RST    21", "LCD_INVERT     1", "BACKLIGHT_PIN          22"] {
        assert!(pins.contains(line), "missing {line} in\n{pins}");
    }
    let display_c = file(&idf, "main/display/display.c");
    assert!(display_c.contains("esp_lcd_new_panel_st7789") && display_c.contains("ledc_channel_config") && display_c.contains("lv_draw_sw_rgb565_swap"));
    assert!(display_c.contains("MALLOC_CAP_DMA | MALLOC_CAP_INTERNAL") && !display_c.contains("MALLOC_CAP_SPIRAM"));
    assert!(display_c.contains("tskNO_AFFINITY"));
    // the README does not talk about touch or PSRAM
    let readme = file(&idf, "README.md");
    assert!(!readme.contains("Touch does not respond") && !readme.contains("enough PSRAM") && !readme.contains("Touch it"), "{readme}");
    assert!(readme.contains("Colours look inverted"));

    // Arduino: LovyanGFX with an SPI bus and the ST7789 panel, no touch, the C6 board settings
    let mut p = lvs_core::templates::blank("Wave", 240, 240);
    board_project::configure(&mut p, &t, Framework::Arduino);
    let ino = board_project::generate(&t, Framework::Arduino, &p).unwrap();
    let lgfx = file(&ino, "src/display/lgfx_config.h");
    assert!(lgfx.contains("lgfx::Panel_ST7789") && lgfx.contains("lgfx::Bus_SPI") && !lgfx.contains("Bus_RGB") && !lgfx.contains("driver/i2c.h"));
    assert!(lgfx.contains("cfg.panel_width = 240;"));
    let cpp = file(&ino, "src/display/display.cpp");
    assert!(cpp.contains("analogWrite(BACKLIGHT_PIN") && cpp.contains("gfx.setRotation(0 + (LCD_FLIP ? 2 : 0))") && cpp.contains("static void touch_add() {}"));
    let readme = file(&ino, "README.md");
    for row in ["ESP32C6 Dev Module", "USB CDC On Boot | **Enabled**", "CPU Frequency | **160MHz (WiFi)**", "Flash Size | **4MB (32Mb)**", "3.3.12"] {
        assert!(readme.contains(row), "README lacks {row}");
    }
    assert!(!readme.contains("| PSRAM |") && !readme.contains("Touch does not respond") && !readme.contains("Not enough PSRAM"));

    // a landscape ST7789 turns the controller's portrait memory sideways
    let mut wide = hw.clone();
    wide.display.width = 320;
    wide.display.height = 240;
    let tw = board_project::Target { hw: wide, board_id: String::new(), name: "Wide".into(), notes: String::new() };
    let out = board_project::generate(&tw, Framework::Arduino, &lvs_core::templates::blank("W", 320, 240)).unwrap();
    assert!(file(&out, "src/display/display.cpp").contains("gfx.setRotation(1 + (LCD_FLIP ? 2 : 0))"));
    assert!(file(&out, "src/display/lgfx_config.h").contains("cfg.panel_width = 240;") && file(&out, "src/display/lgfx_config.h").contains("cfg.panel_height = 320;"));

    // an ILI9225 on the C6 has no library: LovyanGFX has no driver for it and TFT_eSPI does not run on the C6
    let mut ili = hw.clone();
    set_display_driver(&mut ili, "ili9225");
    assert!(board_project::supported(&ili, Framework::Arduino).unwrap_err().contains("TFT_eSPI does not support the ESP32-C6"));
    assert!(board_project::supported(&ili, Framework::EspIdf).is_err());
    // the Pico keeps using TFT_eSPI for SPI displays, even ones LovyanGFX knows
    let mut pico = default_hw("rp2040").unwrap();
    set_display_driver(&mut pico, "st7789");
    pico.display.width = 240;
    pico.display.height = 240;
    let out = board_project::generate(
        &board_project::Target { hw: pico, board_id: String::new(), name: "Pico".into(), notes: String::new() },
        Framework::Arduino,
        &lvs_core::templates::blank("P", 240, 240),
    )
    .unwrap();
    assert!(out.files.iter().any(|f| f.path == "User_Setup.h"));
    assert!(file(&out, "User_Setup.h").contains("#define ST7789_DRIVER"));
}

/// The starter project of a catalog board for one framework: path -> content.
fn board_starter(id: &str, fw: lvs_core::hw::Framework) -> std::collections::BTreeMap<String, String> {
    use lvs_core::{board_project, boards, Display};
    let b = boards::board(id).unwrap_or_else(|| panic!("no board {id}"));
    let t = board_project::target(b.id, &Display::default()).unwrap();
    let mut p = lvs_core::templates::blank("Board", b.width, b.height);
    board_project::configure(&mut p, &t, fw);
    let out = board_project::generate(&t, fw, &p).unwrap_or_else(|e| panic!("{id}: {e}"));
    for f in &out.files {
        if let Ok(text) = std::str::from_utf8(&f.content) {
            assert!(!text.contains("{{"), "{id}: placeholder left in {}", f.path);
        }
    }
    out.files.iter().map(|f| (f.path.clone(), f.as_str().to_string())).collect()
}

#[test]
fn esp32_4848s040_board_carries_esphome_hardware() {
    use lvs_core::boards;
    use lvs_core::hw::{Backlight, Bus, TouchBus};

    let b = boards::board("esp32-4848s040").expect("the board is in the catalog");
    assert_eq!((b.width, b.height), (480, 480));
    assert_eq!(b.vendor, "sunton");
    assert!(boards::vendor(b.vendor).is_some());
    assert!(!b.image.is_empty());
    let hw = (b.hardware.expect("board has hardware"))();
    assert!(hw.problems().is_empty(), "{:?}", hw.problems());
    assert_eq!(hw.mcu, "esp32s3");
    assert_eq!(hw.display.driver, "st7701");
    assert_eq!(hw.display.esphome_init_sequence, vec![vec![1], vec![0xFF, 0x77, 0x01, 0x00, 0x00, 0x10], vec![0xCD, 0x00]]);
    let Bus::Rgb16(rgb) = &hw.display.bus else { panic!("an RGB panel") };
    assert_eq!(rgb.data, [4, 5, 6, 7, 15, 8, 20, 3, 46, 9, 10, 11, 12, 13, 14, 0]);
    assert_eq!((rgb.de, rgb.hsync, rgb.vsync, rgb.pclk), (18, 16, 17, 21));
    assert_eq!(rgb.pclk_hz, 12_000_000);
    let spi = rgb.init_spi.as_ref().unwrap();
    assert_eq!((spi.cs, spi.sclk, spi.mosi), (39, 48, 47));
    let touch = hw.touch.as_ref().unwrap();
    assert_eq!(touch.driver, "gt911");
    assert!(matches!(touch.bus, TouchBus::I2c { sda: 19, scl: 45, .. }));
    assert_eq!(hw.backlight, Backlight::Pwm { pin: 38, active_high: true });
    assert_eq!(hw.memory.psram.as_deref(), Some("octal"));
    // the other boards keep their old defaults: no ESPHome byte sequence unless one was written for them
    let old = (boards::board("makerfabs-matouch-4-st7701").unwrap().hardware.unwrap())();
    assert!(old.display.esphome_init_sequence.is_empty());
    assert_eq!(old.display.init, "type1");
}

#[test]
fn catalog_boards_from_squareline_list() {
    use lvs_core::board_project;
    use lvs_core::hw::Framework;
    use lvs_core::boards;
    // (id, width, height, frameworks that must work)
    let expected: &[(&str, u32, u32, &[Framework])] = &[
        ("elecrow-pico-display-35", 480, 320, &[Framework::Arduino]),
        ("elecrow-crowpanel-5", 800, 480, &[Framework::EspIdf, Framework::Arduino, Framework::MicroPython]),
        ("elecrow-pico-display-24", 320, 240, &[Framework::Arduino, Framework::MicroPython]),
        ("elecrow-esp-terminal-35", 480, 320, &[Framework::Arduino, Framework::MicroPython]),
        ("makerfabs-matouch-4-st7701", 480, 480, &[Framework::Arduino, Framework::MicroPython]),
        ("makerfabs-matouch-35-parallel", 480, 320, &[Framework::Arduino, Framework::MicroPython]),
        ("makerfabs-matouch-19-breakout", 320, 170, &[Framework::Arduino, Framework::MicroPython]),
        ("makerfabs-matouch-rotary-21", 480, 480, &[Framework::Arduino, Framework::MicroPython]),
        ("makerfabs-matouch-amoled-18", 368, 448, &[Framework::Arduino]),
        ("makerfabs-matouch-7-parallel", 800, 480, &[Framework::EspIdf, Framework::Arduino, Framework::MicroPython, Framework::CircuitPython]),
    ];
    for (id, w, h, fws) in expected {
        let b = boards::board(id).unwrap_or_else(|| panic!("no board {id}"));
        assert_eq!((b.width, b.height), (*w, *h), "{id}");
        assert!(!b.url.is_empty() && !b.specs.is_empty() && !b.summary.is_empty(), "{id}");
        assert!(boards::vendor(b.vendor).is_some(), "{id}: vendor tab missing");
        match b.hardware {
            Some(hw) => {
                let hw = hw();
                assert!(hw.problems().is_empty(), "{id}: {:?}", hw.problems());
                assert_eq!(board_project::available(&hw), fws.to_vec(), "{id}");
                // the hardware description matches the catalog entry
                assert_eq!((hw.display.width, hw.display.height), (*w, *h), "{id}");
            }
            None => assert!(fws.is_empty(), "{id} should have a starter project"),
        }
    }
}

#[test]
fn crowpanel_5_starter_projects() {
    use lvs_core::hw::Framework;
    let ino = board_starter("elecrow-crowpanel-5", Framework::Arduino);
    let pins = &ino["src/display/board_pins.h"];
    for line in ["LCD_PIN_PCLK    0", "LCD_PIN_DE      40", "LCD_PIXEL_CLOCK_HZ   (15000000UL)", "LCD_HSYNC_BACK       43", "I2C_PIN_SDA     19", "I2C_PIN_SCL     20", "EXPANDER_I2C_ADDR   0x18", "TOUCH_MIRROR_X     1", "TOUCH_MIRROR_Y     1", "BACKLIGHT_PIN          2"] {
        assert!(pins.contains(line), "missing {line} in\n{pins}");
    }
    let cpp = &ino["src/display/display.cpp"];
    assert!(cpp.contains("expander_write(3, 0x00)") && cpp.contains("gfx.getTouchRaw") && cpp.contains("digitalWrite(BACKLIGHT_PIN"));
    let readme = &ino["README.md"];
    assert!(readme.contains("Flash Size | **4MB (32Mb)**") && readme.contains("OPI PSRAM") && readme.contains("Touches land in the wrong place (mirrored or turned)"));
    let idf = board_starter("elecrow-crowpanel-5", Framework::EspIdf);
    let c = &idf["main/display/display.c"];
    assert!(c.contains("s_expander_dev") && c.contains("TOUCH_MIRROR_X") && c.contains("esp_lcd_touch_new_i2c_gt911"));
    assert!(idf["sdkconfig.defaults"].contains("FLASHSIZE_4MB"));
}

#[test]
fn parallel_ili9488_and_st7789_starter_projects() {
    use lvs_core::hw::Framework;
    // Elecrow terminal and Makerfabs 3.5": 16-bit 8080 bus, FT6236 touch, rotated landscape
    for (id, dc, cs, bl) in [("elecrow-esp-terminal-35", "45", "-1", "46"), ("makerfabs-matouch-35-parallel", "17", "46", "45")] {
        let ino = board_starter(id, Framework::Arduino);
        let lgfx = &ino["src/display/lgfx_config.h"];
        assert!(lgfx.contains("lgfx::Bus_Parallel16") && lgfx.contains("lgfx::Panel_ILI9488") && lgfx.contains("lgfx::Touch_FT5x06"), "{id}");
        assert!(lgfx.contains("cfg.dlen_16bit = true;") && lgfx.contains("cfg.pin_d15 = LCD_PIN_D15;") && lgfx.contains("cfg.panel_width = 320;") && lgfx.contains("cfg.panel_height = 480;"), "{id}");
        let pins = &ino["src/display/board_pins.h"];
        for line in [format!("LCD_PIN_DC     {dc}"), format!("LCD_PIN_CS     {cs}"), format!("BACKLIGHT_PIN          {bl}"), "LCD_PIN_WR     18".to_string(), "LCD_PIN_D0     47".to_string(), "LCD_FLIP       1".to_string(), "TOUCH_SWAP_XY      1".to_string(), "TOUCH_MIRROR_X     1".to_string(), "TOUCH_MIRROR_Y     0".to_string(), "TOUCH_RAW_X_MAX    320".to_string(), "TOUCH_RAW_Y_MAX    480".to_string(), "TOUCH_I2C_ADDR  0x38".to_string()] {
            assert!(pins.contains(&line), "{id}: missing {line} in\n{pins}");
        }
        // landscape, turned by 180 degrees: rotation 3 as in the vendors' examples
        assert!(ino["src/display/display.cpp"].contains("gfx.setRotation(1 + (LCD_FLIP ? 2 : 0))"), "{id}");
        assert!(ino["README.md"].contains("Lower `LCD_BUS_HZ`") && !ino["README.md"].contains("Lower the pixel clock"), "{id}");
        // ESP-IDF cannot drive an 8080 bus yet
        assert!(lvs_core::board_project::supported(&lvs_core::boards::board(id).unwrap().hardware.unwrap()(), Framework::EspIdf).is_err());
    }
    // MaTouch 1.9": 8-bit bus, ST7789 on a 170-pixel panel with an offset, CST816D touch with a raw range of 150
    let ino = board_starter("makerfabs-matouch-19-breakout", Framework::Arduino);
    let lgfx = &ino["src/display/lgfx_config.h"];
    assert!(lgfx.contains("lgfx::Bus_Parallel8") && lgfx.contains("lgfx::Panel_ST7789") && lgfx.contains("lgfx::Touch_CST816S") && !lgfx.contains("pin_d8"));
    assert!(lgfx.contains("cfg.panel_width = 170;") && lgfx.contains("cfg.panel_height = 320;") && lgfx.contains("cfg.dlen_16bit = false;"));
    let pins = &ino["src/display/board_pins.h"];
    for line in ["LCD_GAP_X      35", "LCD_INVERT     1", "TOUCH_RAW_X_MAX    150", "TOUCH_RAW_Y_MAX    320", "TOUCH_PIN_RST   21", "TOUCH_I2C_ADDR  0x15", "BACKLIGHT_PIN          38"] {
        assert!(pins.contains(line), "missing {line} in\n{pins}");
    }
    assert!(ino["src/display/display.cpp"].contains("analogWrite(BACKLIGHT_PIN"));
}

#[test]
fn makerfabs_7_and_pico_starter_projects() {
    use lvs_core::hw::Framework;
    let ino = board_starter("makerfabs-matouch-7-parallel", Framework::Arduino);
    let pins = &ino["src/display/board_pins.h"];
    for line in ["LCD_PIN_PCLK    42", "LCD_HSYNC_FRONT      80", "LCD_VSYNC_FRONT      22", "LCD_PCLK_IDLE_HIGH   1", "TOUCH_PIN_RST   38", "BACKLIGHT_ACTIVE_HIGH  0", "BACKLIGHT_PIN          10"] {
        assert!(pins.contains(line), "missing {line} in\n{pins}");
    }
    assert!(ino["src/display/lgfx_config.h"].contains("cfg.pclk_idle_high = LCD_PCLK_IDLE_HIGH;"));
    assert!(ino["src/display/display.cpp"].contains("gfx.getTouch(") && !ino["src/display/display.cpp"].contains("getTouchRaw"));
    let idf = board_starter("makerfabs-matouch-7-parallel", Framework::EspIdf);
    assert!(idf["main/display/display.c"].contains(".flags.pclk_idle_high = LCD_PCLK_IDLE_HIGH") && idf["main/display/display.c"].contains("ledc_channel_config"));

    // Pico displays: TFT_eSPI with the XPT2046 touch panel, SPI1, the vendor's calibration
    for (id, driver, size, hz, cal) in [("elecrow-pico-display-24", "ILI9341_DRIVER", (240, 320), "27000000", "412, 3388, 380, 3303, 3"), ("elecrow-pico-display-35", "ILI9488_DRIVER", (320, 480), "80000000", "192, 3590, 335, 3362, 1")] {
        let ino = board_starter(id, Framework::Arduino);
        let setup = &ino["User_Setup.h"];
        assert!(setup.contains(&format!("#define {driver}")) && setup.contains(&format!("#define TFT_WIDTH  {}", size.0)) && setup.contains(&format!("#define TFT_HEIGHT {}", size.1)), "{id}\n{setup}");
        for line in ["#define TFT_MISO 12", "#define TFT_MOSI 11", "#define TFT_SCLK 10", "#define TFT_CS   9", "#define TFT_DC   8", "#define TFT_RST  15", "#define TFT_SPI_PORT 1", "#define TOUCH_CS 16", &format!("#define SPI_FREQUENCY  {hz}")] {
            assert!(setup.contains(line), "{id}: missing {line}");
        }
        assert!(ino["src/display/board_pins.h"].contains(&format!("#define TOUCH_CALIBRATION {{ {cal} }}")), "{id}");
        let cpp = &ino["src/display/display.cpp"];
        assert!(cpp.contains("tft.getTouch(") && cpp.contains("tft.setTouch(s_touch_calibration)") && cpp.contains("touch_add();") && cpp.contains("tft.setRotation(1 + (LCD_FLIP ? 2 : 0))"), "{id}");
        assert!(ino["README.md"].contains("Touch_calibrate") && ino["README.md"].contains("package_rp2040_index.json"), "{id}");
        assert!(lvs_core::board_project::supported(&lvs_core::boards::board(id).unwrap().hardware.unwrap()(), Framework::EspIdf).is_err());
    }
}

#[test]
fn hardware_description_new_fields_round_trip() {
    use lvs_core::hw::*;
    let hw = (lvs_core::boards::board("makerfabs-matouch-19-breakout").unwrap().hardware.unwrap())();
    let json = serde_json::to_string(&hw).unwrap();
    assert!(json.contains("\"kind\":\"i80\""), "{json}");
    assert!(!json.contains("esphome_init_sequence"), "an empty ESPHome table is omitted: {json}");
    let back: Hw = serde_json::from_str(&json).unwrap();
    assert_eq!(back, hw);
    let mut with_seq = hw.clone();
    with_seq.display.esphome_init_sequence = vec![vec![1], vec![0xFF, 0x77, 0x01, 0x00, 0x00, 0x10], vec![0xCD, 0x00]];
    let json = serde_json::to_string(&with_seq).unwrap();
    assert!(json.contains("\"esphome_init_sequence\":[[1],[255,119,1,0,0,16],[205,0]]"), "{json}");
    assert_eq!(serde_json::from_str::<Hw>(&json).unwrap(), with_seq);
    // old descriptions (without the new fields) still load
    let old = r#"{"mcu":"esp32s3","display":{"driver":"rgb16","width":800,"height":480,"bus":{"kind":"rgb16","de":42,"vsync":41,"hsync":40,"pclk":39,"data":[21,47,48,45,38,9,10,11,12,13,14,7,17,18,3,46],"pclk_hz":16000000,"hsync_pulse":4,"hsync_back":8,"hsync_front":8,"vsync_pulse":4,"vsync_back":8,"vsync_front":8}},"touch":{"driver":"gt911","bus":{"kind":"i2c","port":0,"sda":15,"scl":16,"freq_hz":400000,"addr":93}}}"#;
    let h: Hw = serde_json::from_str(old).unwrap();
    assert!(h.problems().is_empty() && !h.display.flip && !h.touch.as_ref().unwrap().needs_transform());
    // an 8080 bus needs the ESP32-S3 and 8 or 16 data lines
    let mut bad = hw.clone();
    bad.mcu = "esp32c6".into();
    assert!(bad.problems().iter().any(|p| p.contains("ESP32-S3")));
    let mut bad = hw.clone();
    if let Bus::I80(b) = &mut bad.display.bus {
        b.data.pop();
    }
    assert!(bad.problems().iter().any(|p| p.contains("8 or 16")));
    // switching the chip away from the S3 drops the parallel bus
    let mut h = hw.clone();
    set_mcu(&mut h, "esp32c6");
    assert!(matches!(h.display.bus, Bus::Spi(_)));
}

#[test]
fn arduino_gfx_starter_projects() {
    use lvs_core::hw::Framework;
    // ST7701 RGB panels set up over 3-wire SPI
    for (id, init, cs, sclk, mosi, de, bl) in [("makerfabs-matouch-4-st7701", "st7701_type1_init_operations", "1", "12", "11", "45", "BACKLIGHT_PIN          44"), ("makerfabs-matouch-rotary-21", "st7701_type5_init_operations", "1", "46", "0", "2", "BACKLIGHT_PIN          38")] {
        let ino = board_starter(id, Framework::Arduino);
        let cpp = &ino["src/display/display.cpp"];
        assert!(cpp.contains("Arduino_GFX_Library.h") && cpp.contains("new Arduino_ESP32RGBPanel(") && cpp.contains("new Arduino_SWSPI(") && cpp.contains(&format!("{init}, sizeof({init})")), "{id}");
        assert!(cpp.contains("gfx->draw16bitRGBBitmap") && cpp.contains("gfx->begin()") && !cpp.contains("LovyanGFX") && cpp.contains("gfx->setRotation(LCD_FLIP ? 2 : 0)"), "{id}");
        assert!(!ino.contains_key("src/display/lgfx_config.h"), "{id}");
        let pins = &ino["src/display/board_pins.h"];
        for line in [format!("LCD_SPI3_CS     {cs}"), format!("LCD_SPI3_SCLK   {sclk}"), format!("LCD_SPI3_MOSI   {mosi}"), format!("LCD_PIN_DE      {de}"), "LCD_PIXEL_CLOCK_HZ   (12000000UL)".to_string(), "LCD_HSYNC_BACK       50".to_string(), "LCD_VSYNC_BACK       20".to_string(), bl.to_string()] {
            assert!(pins.contains(&line), "{id}: missing {line} in\n{pins}");
        }
        let readme = &ino["README.md"];
        assert!(readme.contains("GFX Library for Arduino") && readme.contains("1.7.0") && readme.contains("OPI PSRAM"), "{id}");
        // ESP-IDF has neither the controller nor the library
        assert!(lvs_core::board_project::supported(&lvs_core::boards::board(id).unwrap().hardware.unwrap()(), Framework::EspIdf).is_err());
    }
    // the rotary board's touch controller (CST826) and native USB
    let rot = board_starter("makerfabs-matouch-rotary-21", Framework::Arduino);
    assert!(rot["src/display/display.cpp"].contains("FT6236 / FT3168 / CST816 / CST826") && rot["src/display/board_pins.h"].contains("TOUCH_I2C_ADDR  0x15"));
    assert!(rot["README.md"].contains("USB CDC On Boot | **Enabled**"));
    // the 4.0" board has a GT911 with its reset on a GPIO pin
    let four = board_starter("makerfabs-matouch-4-st7701", Framework::Arduino);
    assert!(four["src/display/display.cpp"].contains("gt911_read(0x814E") && four["src/display/display.cpp"].contains("digitalWrite(TOUCH_PIN_RST, LOW)") && four["src/display/board_pins.h"].contains("TOUCH_PIN_RST   38"));
    // AMOLED over QSPI: brightness through the controller, even-aligned drawing areas, power pin
    let amoled = board_starter("makerfabs-matouch-amoled-18", Framework::Arduino);
    let cpp = &amoled["src/display/display.cpp"];
    assert!(cpp.contains("new Arduino_ESP32QSPI(LCD_PIN_CS, LCD_PIN_SCLK, LCD_PIN_D0, LCD_PIN_D1, LCD_PIN_D2, LCD_PIN_D3)") && cpp.contains("new Arduino_SH8601(s_bus, LCD_PIN_RST, 0 /* rotation */, DISPLAY_WIDTH, DISPLAY_HEIGHT)"));
    assert!(cpp.contains("gfx->setBrightness(") && cpp.contains("LV_EVENT_INVALIDATE_AREA") && cpp.contains("digitalWrite(DISPLAY_ENABLE_PIN, HIGH)"));
    let pins = &amoled["src/display/board_pins.h"];
    for line in ["LCD_PIN_CS     4", "LCD_PIN_SCLK   5", "LCD_PIN_D0     7", "LCD_PIN_D1     10", "LCD_PIN_D2     11", "LCD_PIN_D3     12", "LCD_PIN_RST    40", "DISPLAY_ENABLE_PIN  9", "TOUCH_I2C_ADDR  0x38", "I2C_PIN_SDA     2"] {
        assert!(pins.contains(line), "missing {line} in\n{pins}");
    }
    assert!(amoled["README.md"].contains("USB CDC On Boot | **Enabled**") && !amoled["README.md"].contains("Lower the pixel clock"));
}

fn inter() -> String {
    format!("{}/../../assets/fonts/Inter.ttf", env!("CARGO_MANIFEST_DIR"))
}

fn font_blob_len(p: &Project) -> usize {
    let (files, warnings) = codegen::generate(p, None).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    files.iter().find(|f| f.path.starts_with("fonts/")).expect("a font file").content.len()
}

#[test]
fn exported_fonts_are_cut_down_to_the_text_in_use() {
    let mut p = templates::thermostat();
    let id = p.alloc_id();
    p.assets.push(Asset::new(id, "inter", "font", &inter(), "auto"));
    let rl = p.find_by_name("room_label").unwrap().id;
    ops::patch_widget(&mut p, rl, &json!({"style": {"text_font": "ttf:inter:20"}, "props": {"text": "Living room"}})).unwrap();
    let small = font_blob_len(&p);
    p.assets[0].subset = false;
    let whole = font_blob_len(&p);
    p.assets[0].subset = true;
    // the C file prints every byte as text, so compare the ratio and not the byte count
    assert!(small * 5 < whole, "subset {small} vs whole {whole}");
    // text outside ASCII adds its glyphs, and so do the extra characters of the asset
    ops::patch_widget(&mut p, rl, &json!({"props": {"text": "Жилая комната ÄÖÜ"}})).unwrap();
    let cyr = font_blob_len(&p);
    assert!(cyr > small, "{cyr} <= {small}");
    ops::patch_widget(&mut p, rl, &json!({"props": {"text": "Living room"}})).unwrap();
    p.assets[0].keep_chars = "ЖилаяКомната".into();
    assert!(font_blob_len(&p) > small);
    // projects saved before the option existed load with subsetting on
    let old: Asset = serde_json::from_str(r#"{"id":1,"name":"f","kind":"font","path":"f.ttf"}"#).unwrap();
    assert!(old.subset && old.keep_chars.is_empty());
}

#[test]
fn font_subset_keeps_the_requested_glyphs_and_kerning() {
    use read_fonts::{FontRef, TableProvider};
    let data = std::fs::read(inter()).unwrap();
    let chars: std::collections::BTreeSet<char> = "Héllo €".chars().collect();
    let s = fontsub::subset_ttf(&data, &chars).unwrap();
    assert_eq!(s.kept, chars.len(), "every requested char is in Inter: {:?}", s.missing);
    let f = FontRef::new(&s.bytes).unwrap();
    let cmap = f.cmap().unwrap();
    for c in ['H', 'é', 'l', 'o', '€'] {
        assert!(cmap.map_codepoint(c as u32).is_some(), "{c} missing");
    }
    assert!(cmap.map_codepoint('Ж' as u32).is_none() && cmap.map_codepoint('z' as u32).is_none());
    assert!(f.gpos().is_ok(), "kerning (GPOS) was dropped");
    println!("Inter {} -> {} bytes for \"Héllo €\"", data.len(), s.bytes.len());
    assert!(s.bytes.len() < 12_000, "{} bytes", s.bytes.len());
    // collections and junk fall back instead of failing the export
    assert!(fontsub::subset_ttf(b"ttcf....", &chars).is_err());
    assert!(fontsub::subset_ttf(b"not a font", &chars).is_err());
}

#[test]
fn project_bundles_round_trip_through_zip() {
    use lvs_core::vfs;
    let tmp = std::env::temp_dir().join(format!("lvs_vfs_test_{}", std::process::id()));
    let _ = vfs::remove_dir_all(&tmp);
    let proj = tmp.join("src");
    vfs::create_dir_all(&proj.join("assets")).unwrap();
    vfs::write(&proj.join("assets/logo.png"), b"not really a png").unwrap();
    // without assets the project downloads as the bare file, with them as a zip holding the project and assets/
    let (name, bytes) = vfs::bundle_project(&proj, "My UI", "{\"x\":1}", &[]).unwrap();
    assert_eq!((name.as_str(), bytes.as_slice()), ("my_ui.lvstudio", b"{\"x\":1}".as_slice()));
    let (name, zip) = vfs::bundle_project(&proj, "My UI", "{\"x\":1}", &["assets/logo.png".into(), "assets/missing.png".into()]).unwrap();
    assert_eq!(name, "my_ui.zip");
    let mut names: Vec<String> = vfs::unzip(&zip).unwrap().into_iter().map(|f| f.0).collect();
    names.sort();
    assert_eq!(names, ["assets/logo.png", "my_ui.lvstudio"]);
    // opening unpacks into a folder and finds the project file; a bare file is stored as given
    let dir = tmp.join("open");
    let path = vfs::unpack_project(&dir, "whatever.zip", &zip).unwrap();
    assert_eq!(path, dir.join("my_ui.lvstudio"));
    assert_eq!(vfs::read(&dir.join("assets/logo.png")).unwrap(), b"not really a png");
    let path = vfs::unpack_project(&dir, "plain.lvstudio", b"{}").unwrap();
    assert_eq!(path, dir.join("plain.lvstudio"));
    assert!(!vfs::exists(&dir.join("assets/logo.png")), "the folder is emptied first");
    assert!(vfs::unpack_project(&dir, "x.zip", b"PK-not-really").is_err());
    let _ = vfs::remove_dir_all(&tmp);
}

#[test]
fn zip_export_keeps_relative_paths() {
    use lvs_core::vfs;
    let files = vec![(std::path::PathBuf::from("ui.c"), b"a".to_vec()), (std::path::PathBuf::from("screens/ui_home.c"), b"b".to_vec())];
    let zip = vfs::zip_files(std::path::Path::new(""), &files).unwrap();
    let got: Vec<String> = vfs::unzip(&zip).unwrap().into_iter().map(|f| f.0).collect();
    assert_eq!(got, ["ui.c", "screens/ui_home.c"]);
}

#[test]
fn rename_variable_rewrites_references_in_screens_and_components() {
    let mut p = templates::blank("t", 320, 240);
    let var = ops::add_variable(&mut p, "temp", "int", json!(1)).unwrap();
    let screen = p.screens[0].id;
    let panel = ops::add_widget(&mut p, screen, "container", None).unwrap();
    let label = ops::add_widget(&mut p, panel, "label", None).unwrap();
    p.find_mut(label).unwrap().bindings.push(Binding { prop: "text".into(), variable: "temp".into(), format: "%d".into(), value: 0 });
    ops::add_event(&mut p, label, "clicked", "set_variable", json!({"variable": "temp", "value": "7"})).unwrap();

    let root_id = p.alloc_id();
    let component_id = p.alloc_id();
    let mut root = Widget::new(root_id, "card", "container");
    root.bindings.push(Binding { prop: "value".into(), variable: "temp".into(), format: String::new(), value: 0 });
    p.components.push(Component { id: component_id, name: "card".into(), root, export_function: false });
    ops::add_event(&mut p, root_id, "clicked", "increment_variable", json!({"variable": "temp", "delta": 1})).unwrap();

    ops::rename_variable(&mut p, var, " TEMP new ").unwrap();
    assert!(p.variable("temp").is_none());
    assert_eq!(p.variable("temp_new").unwrap().id, var);
    let label = p.find(label).unwrap();
    assert_eq!(label.bindings[0].variable, "temp_new");
    assert_eq!(label.events[0].args["variable"], "temp_new");
    assert_eq!(p.components[0].root.bindings[0].variable, "temp_new");
    assert_eq!(p.components[0].root.events[0].args["variable"], "temp_new");
}

#[test]
fn rename_variable_validates_name_and_id() {
    let mut p = templates::blank("t", 320, 240);
    let a = ops::add_variable(&mut p, "a", "int", json!(0)).unwrap();
    let b = ops::add_variable(&mut p, "b", "int", json!(0)).unwrap();
    assert!(ops::rename_variable(&mut p, a, "   ").is_err());
    assert!(ops::rename_variable(&mut p, a, "").is_err());
    assert!(p.variable("item").is_none(), "blank input must not be sanitized into a name");
    assert!(ops::rename_variable(&mut p, a, "b").is_err(), "duplicate name");
    assert!(ops::rename_variable(&mut p, 999_999, "c").is_err(), "unknown id");
    assert_eq!(p.variable("a").unwrap().id, a);
    ops::rename_variable(&mut p, a, " A B ").unwrap();
    assert_eq!(p.variable("a_b").unwrap().id, a);
    ops::rename_variable(&mut p, a, "a_b").unwrap(); // identical name is a no-op
    assert_eq!(p.variables.len(), 2);
    assert_eq!(p.variable("b").unwrap().id, b);
}

#[test]
fn theme_name_is_optional_and_roundtrips() {
    let p = templates::thermostat();
    let v: serde_json::Value = serde_json::from_str(&p.to_json()).unwrap();
    assert!(v["theme"].get("name").is_none(), "an empty theme name is omitted: {}", v["theme"]);
    // projects saved before the field existed still load
    let q = Project::from_json(&v.to_string()).unwrap();
    assert_eq!(q.theme.name, "");
    // a set name round-trips
    let mut named = p.clone();
    named.theme.name = "Ocean".into();
    let text = named.to_json();
    assert!(text.contains("\"name\": \"Ocean\""));
    let q = Project::from_json(&text).unwrap();
    assert_eq!(q.theme.name, "Ocean");
    assert_eq!(q, named);
}

#[test]
fn style_selectors_validate_states() {
    let states = ["alt", "checked", "focused", "focus_key", "edited", "hovered", "pressed", "scrolled", "disabled", "user_1", "user_2", "user_3", "user_4"];
    let def = registry::enum_def("state").unwrap();
    for st in states {
        assert!(def.items.iter().any(|(v, _)| *v == st), "{st} missing from the state enum");
        assert_eq!(ops::validate_selector(&format!("main:{st}")).unwrap(), format!("main:{st}"));
    }
    assert_eq!(ops::validate_selector("indicator: alt + user_1 ").unwrap(), "indicator:alt+user_1");
    assert_eq!(ops::validate_selector("main:default").unwrap(), "main");
    assert!(ops::validate_selector("main:any").is_err());
    assert!(ops::validate_selector("main:nope").is_err());
    assert!(ops::validate_selector("nope:checked").is_err());

    let mut p = templates::blank("t", 320, 240);
    let scr = p.screens[0].id;
    let id = ops::add_widget(&mut p, scr, "button", None).unwrap();
    ops::patch_widget(&mut p, id, &json!({"style": {"main:alt": {"bg_color": "#112233"}, "main:user_2": {"bg_color": "#445566"}}})).unwrap();
    let w = p.find(id).unwrap();
    assert!(w.styles.contains_key("main:alt") && w.styles.contains_key("main:user_2"));
    assert!(ops::patch_widget(&mut p, id, &json!({"style": {"main:nope": {"bg_color": "#112233"}}})).is_err());
    assert!(ops::patch_widget(&mut p, id, &json!({"style_refs": [{"style": "card", "selector": "main:nope"}]})).is_err());
    assert!(ops::set_local_style(p.find_mut(id).unwrap(), "main:nope", "bg_color", Some(json!("#112233"))).is_err());
    ops::patch_widget(&mut p, id, &json!({"states": ["alt", "user_4"]})).unwrap();
    assert_eq!(p.find(id).unwrap().states, vec!["alt".to_string(), "user_4".to_string()]);
    assert!(ops::patch_widget(&mut p, id, &json!({"states": ["nope"]})).is_err());
}

#[test]
fn rename_style_and_asset_update_references() {
    let mut p = templates::blank("t", 320, 240);
    let scr = p.screens[0].id;
    let btn = ops::add_widget(&mut p, scr, "button", None).unwrap();
    let style_id = ops::add_style(&mut p, "card").unwrap();
    p.find_mut(btn).unwrap().style_refs.push(StyleRef { style: "card".into(), selector: "main".into() });
    let root_id = p.alloc_id();
    let comp_id = p.alloc_id();
    let mut root = Widget::new(root_id, "panel", "container");
    root.style_refs.push(StyleRef { style: "card".into(), selector: "main:checked".into() });
    p.components.push(Component { id: comp_id, name: "panel_comp".into(), root, export_function: false });

    assert_eq!(ops::rename_style(&mut p, "card", "Panel!").unwrap(), "panel");
    assert!(p.style("card").is_none());
    assert_eq!(p.style("panel").unwrap().id, style_id);
    assert_eq!(p.find(btn).unwrap().style_refs[0].style, "panel");
    assert_eq!(p.components[0].root.style_refs[0].style, "panel");
    assert_eq!(ops::rename_style(&mut p, "panel", "panel").unwrap(), "panel");
    ops::add_style(&mut p, "other").unwrap();
    assert!(ops::rename_style(&mut p, "panel", "other").is_err());
    assert!(ops::rename_style(&mut p, "missing", "x").is_err());
    assert!(p.style("panel").is_some());

    p.assets.push(Asset::new(100, "logo", "image", "assets/logo.png", "auto"));
    p.assets.push(Asset::new(101, "brand", "font", "assets/brand.ttf", "auto"));
    let img = ops::add_widget(&mut p, scr, "image", None).unwrap();
    p.find_mut(img).unwrap().props.insert("src".into(), json!("logo"));
    let lbl = ops::add_widget(&mut p, scr, "label", None).unwrap();
    ops::set_local_style(p.find_mut(lbl).unwrap(), "main", "text_font", Some(json!("ttf:brand:20"))).unwrap();
    ops::add_style(&mut p, "icon_style").unwrap();
    let mut icon_style = Props::new();
    icon_style.insert("text_font".into(), json!("ttf:brand:24"));
    let style_el = p.styles.iter_mut().find(|s| s.name == "icon_style").unwrap();
    style_el.props = icon_style;
    ops::add_style(&mut p, "block_style").unwrap();
    let block_style = p.styles.iter_mut().find(|s| s.name == "block_style").unwrap();
    block_style.blocks.insert(
        "items:checked".into(),
        serde_json::from_value(json!({ "bg_image_src": "logo", "text_font": "ttf:brand:20" })).unwrap(),
    );

    assert_eq!(ops::rename_asset(&mut p, "logo", "mark").unwrap(), "mark");
    assert!(p.asset("logo").is_none());
    assert!(p.asset("mark").is_some());
    assert_eq!(p.find(img).unwrap().props["src"], "mark");
    assert_eq!(ops::rename_asset(&mut p, "brand", "brand2").unwrap(), "brand2");
    assert!(p.asset("brand").is_none());
    assert_eq!(p.find(lbl).unwrap().styles["main"]["text_font"], "ttf:brand2:20");
    assert_eq!(p.style("icon_style").unwrap().props["text_font"], "ttf:brand2:24");
    let block = &p.style("block_style").unwrap().blocks["items:checked"];
    assert_eq!(block["bg_image_src"], "mark");
    assert_eq!(block["text_font"], "ttf:brand2:20");
    assert_eq!(ops::rename_asset(&mut p, "brand2", "brand2").unwrap(), "brand2");
    assert!(ops::rename_asset(&mut p, "mark", "not valid").is_err());
    assert!(ops::rename_asset(&mut p, "mark", "brand2").is_err());
    assert!(ops::rename_asset(&mut p, "missing", "x").is_err());
    assert!(p.asset("mark").is_some());
}

#[test]
fn removing_an_asset_clears_all_references_and_undo_restores() {
    let mut p = templates::blank("t", 320, 240);
    let scr = p.screens[0].id;
    p.assets.push(Asset::new(100, "bg", "image", "assets/bg.png", "auto"));
    p.assets.push(Asset::new(101, "brand", "font", "assets/brand.ttf", "auto"));

    // screen local style: main + state block
    let screen = p.find_mut(scr).unwrap();
    screen.styles.insert("main".into(), serde_json::from_value(json!({ "bg_image_src": "bg", "bg_color": "#112233" })).unwrap());
    screen.styles.insert("main:pressed".into(), serde_json::from_value(json!({ "bg_image_src": "bg" })).unwrap());

    // widget local styles in several blocks + an image widget src
    let btn = ops::add_widget(&mut p, scr, "button", None).unwrap();
    ops::rename_widget(&mut p, btn, "btn").unwrap();
    {
        let w = p.find_mut(btn).unwrap();
        w.styles.insert("main".into(), serde_json::from_value(json!({ "bg_image_src": "bg", "text_font": "ttf:brand:20" })).unwrap());
        w.styles.insert("main:checked".into(), serde_json::from_value(json!({ "bg_image_src": "bg", "bg_color": "#445566" })).unwrap());
        w.styles.insert("main:pressed".into(), serde_json::from_value(json!({ "bg_image_src": "bg" })).unwrap());
    }
    let img = ops::add_widget(&mut p, scr, "image", None).unwrap();
    ops::rename_widget(&mut p, img, "picture").unwrap();
    p.find_mut(img).unwrap().props.insert("src".into(), json!("bg"));

    // shared style base block and extra selector block
    let sid = ops::add_style(&mut p, "card").unwrap();
    let mut main: Props = serde_json::from_value(json!({ "bg_color": "#000000" })).unwrap();
    main.insert("bg_image_src".into(), json!("bg"));
    main.insert("text_font".into(), json!("ttf:brand:18"));
    ops::update_style_block(&mut p, sid, "main", main).unwrap();
    let pressed: Props = serde_json::from_value(json!({ "bg_image_src": "bg", "text_font": "ttf:brand:22" })).unwrap();
    ops::update_style_block(&mut p, sid, "main:pressed", pressed).unwrap();

    // component root and child
    let mut root = Widget::new(p.alloc_id(), "panel", "container");
    root.styles.insert("main".into(), serde_json::from_value(json!({ "bg_image_src": "bg", "text_font": "ttf:brand:16" })).unwrap());
    let mut child = Widget::new(p.alloc_id(), "panel_picture", "image");
    child.props.insert("src".into(), json!("bg"));
    child.styles.insert("main:checked".into(), serde_json::from_value(json!({ "bg_image_src": "bg" })).unwrap());
    root.children.push(child);
    let comp_id = p.alloc_id();
    p.components.push(Component { id: comp_id, name: "panel".into(), root, export_function: false });
    p.theme.font = "ttf:brand:18".into();

    let before = p.clone();
    let mut sess = Session::new(p);
    sess.edit("Remove asset", |p| ops::remove_asset(p, "bg")).unwrap();
    let after_bg = sess.project.clone();
    {
        let q = &sess.project;
        assert!(q.asset("bg").is_none() && q.asset("brand").is_some());
        let screen = q.find(scr).unwrap();
        assert!(!screen.styles["main"].contains_key("bg_image_src"));
        assert_eq!(screen.styles["main"]["bg_color"], "#112233");
        assert!(!screen.styles.contains_key("main:pressed"), "empty local block is dropped");
        let w = q.find(btn).unwrap();
        assert!(!w.styles["main"].contains_key("bg_image_src"));
        assert_eq!(w.styles["main"]["text_font"], "ttf:brand:20", "unrelated asset refs stay");
        assert!(!w.styles["main:checked"].contains_key("bg_image_src"));
        assert_eq!(w.styles["main:checked"]["bg_color"], "#445566");
        assert!(!w.styles.contains_key("main:pressed"));
        assert!(!q.find(img).unwrap().props.contains_key("src"));
        let sd = q.style("card").unwrap();
        assert!(!sd.props.contains_key("bg_image_src"));
        assert_eq!(sd.props["bg_color"], "#000000");
        assert_eq!(sd.props["text_font"], "ttf:brand:18");
        let pressed = &sd.blocks["main:pressed"];
        assert!(!pressed.contains_key("bg_image_src"));
        assert_eq!(pressed["text_font"], "ttf:brand:22");
        let root = &q.components[0].root;
        assert!(!root.styles["main"].contains_key("bg_image_src"));
        assert_eq!(root.styles["main"]["text_font"], "ttf:brand:16");
        let child = &root.children[0];
        assert!(!child.props.contains_key("src"));
        assert!(!child.styles.contains_key("main:checked"));
    }

    sess.edit("Remove font", |p| ops::remove_asset(p, "brand")).unwrap();
    {
        let q = &sess.project;
        assert!(q.asset("brand").is_none());
        assert_eq!(q.theme.font, "montserrat_14");
        assert!(!q.find(btn).unwrap().styles.contains_key("main"), "empty local block is dropped");
        assert!(!q.style("card").unwrap().props.contains_key("text_font"));
        assert!(!q.style("card").unwrap().blocks.contains_key("main:pressed"));
        assert!(!q.components[0].root.styles.contains_key("main"), "empty component style block is dropped");
    }
    assert!(ops::remove_asset(&mut sess.project, "missing").is_err());

    sess.undo();
    assert_eq!(sess.project, after_bg);
    sess.undo();
    assert_eq!(sess.project, before);
}

#[test]
fn validate_reports_dangling_asset_references() {
    let mut p = templates::blank("t", 320, 240);
    let scr = p.screens[0].id;
    p.find_mut(scr).unwrap().styles.insert("main".into(), serde_json::from_value(json!({ "bg_image_src": "gone_bg" })).unwrap());
    let lbl = ops::add_widget(&mut p, scr, "label", None).unwrap();
    ops::rename_widget(&mut p, lbl, "lbl").unwrap();
    p.find_mut(lbl)
        .unwrap()
        .styles
        .insert("main".into(), serde_json::from_value(json!({ "bg_image_src": "gone_bg", "text_font": "ttf:gone_font:18" })).unwrap());
    let img = ops::add_widget(&mut p, scr, "image", None).unwrap();
    ops::rename_widget(&mut p, img, "pic").unwrap();
    p.find_mut(img).unwrap().props.insert("src".into(), json!("gone_bg"));
    let list = ops::add_widget(&mut p, scr, "list", None).unwrap();
    let row = ops::add_widget(&mut p, list, "list_button", None).unwrap();
    ops::rename_widget(&mut p, row, "row").unwrap();
    p.find_mut(row).unwrap().props.insert("icon".into(), json!("gone_icon"));

    let sid = ops::add_style(&mut p, "card").unwrap();
    let main: Props = serde_json::from_value(json!({ "bg_image_src": "gone_bg", "text_font": "ttf:gone_font:16" })).unwrap();
    ops::update_style_block(&mut p, sid, "main", main).unwrap();
    let block: Props = serde_json::from_value(json!({ "bg_image_src": "gone_bg" })).unwrap();
    ops::update_style_block(&mut p, sid, "main:pressed", block).unwrap();

    let mut root = Widget::new(p.alloc_id(), "panel", "container");
    root.styles.insert("main".into(), serde_json::from_value(json!({ "bg_image_src": "gone_bg" })).unwrap());
    let child_id = p.alloc_id();
    let mut child = Widget::new(child_id, "panel_picture", "image");
    child.props.insert("src".into(), json!("gone_bg"));
    root.children.push(child);
    let comp_id = p.alloc_id();
    p.components.push(Component { id: comp_id, name: "panel".into(), root, export_function: false });
    p.theme.font = "ttf:gone_font:18".into();

    let issues = validate::validate(&p);
    let has = |level, needle: &str| issues.iter().any(|i| i.level == level && i.message.contains(needle));
    assert!(has(validate::Level::Warning, "`home`: image `gone_bg` is not an asset"), "{issues:?}");
    assert!(has(validate::Level::Warning, "Image `pic`: `gone_bg` is not an asset"), "{issues:?}");
    assert!(has(validate::Level::Warning, "`row`: image `gone_icon` is not an asset"), "{issues:?}");
    assert!(has(validate::Level::Error, "`lbl`: font asset `gone_font` does not exist"), "{issues:?}");
    assert!(has(validate::Level::Error, "Style `card`: font asset `gone_font` does not exist"), "{issues:?}");
    assert!(has(validate::Level::Warning, "Style `card` block `main:pressed`: image `gone_bg` is not an asset"), "{issues:?}");
    assert!(has(validate::Level::Error, "Theme: font asset `gone_font` does not exist"), "{issues:?}");
    assert!(has(validate::Level::Warning, "Image `panel_picture`: `gone_bg` is not an asset"), "{issues:?}");
    assert!(
        issues.iter().any(|i| i.level == validate::Level::Warning && i.message.contains("gone_bg") && i.widget == Some(scr)),
        "the screen problem carries the screen's widget id: {issues:?}"
    );
    assert!(
        issues.iter().any(|i| i.level == validate::Level::Warning && i.message.contains("panel_picture") && i.widget == Some(child_id)),
        "the component widget problem carries its widget id: {issues:?}"
    );
}

#[test]
fn shared_style_blocks_model_backcompat_and_ops() {
    let mut p = templates::blank("t", 320, 240);
    let sid = ops::add_style(&mut p, "button").unwrap();
    let main: Props = serde_json::from_value(json!({ "bg_color": "#333333" })).unwrap();
    ops::update_style_block(&mut p, sid, "main", main.clone()).unwrap();
    let pressed: Props = serde_json::from_value(json!({ "bg_color": "#111111" })).unwrap();
    ops::update_style_block(&mut p, sid, "main:pressed", pressed.clone()).unwrap();
    let items: Props = serde_json::from_value(json!({ "bg_color": "#222222" })).unwrap();
    ops::update_style_block(&mut p, sid, "items:checked", items.clone()).unwrap();
    assert!(ops::update_style_block(&mut p, sid, "main:nope", pressed.clone()).is_err());
    assert!(ops::update_style_block(&mut p, sid, "main", serde_json::from_value(json!({ "bogus": 1 })).unwrap()).is_err());

    let sd = p.style("button").unwrap();
    assert_eq!(sd.block("main"), Some(&main));
    assert_eq!(sd.block("main:pressed"), Some(&pressed));
    assert_eq!(sd.block("items:checked"), Some(&items));
    assert_eq!(sd.block_selectors(), vec!["main".to_string(), "items:checked".to_string(), "main:pressed".to_string()]);

    // JSON roundtrip keeps blocks; legacy JSON without blocks loads unchanged and stays without a `blocks` key.
    let text = p.to_json();
    assert!(text.contains("\"blocks\""));
    let q = Project::from_json(&text).unwrap();
    assert_eq!(q, p);
    let mut legacy = templates::blank("old", 320, 240);
    ops::add_style(&mut legacy, "card").unwrap();
    let ltext = legacy.to_json();
    assert!(!ltext.contains("\"blocks\""));
    let lq = Project::from_json(&ltext).unwrap();
    assert_eq!(lq, legacy);
    assert!(lq.style("card").unwrap().blocks.is_empty());

    // blocks["main"] in a hand-written file folds into props
    let mut v: serde_json::Value = serde_json::from_str(&text).unwrap();
    v["styles"][0]["blocks"]["main"] = json!({ "radius": 12 });
    let folded = Project::from_json(&v.to_string()).unwrap();
    let sd = folded.style("button").unwrap();
    assert_eq!(sd.props["bg_color"], "#333333");
    assert_eq!(sd.props["radius"], 12);
    assert!(!sd.blocks.contains_key("main"));

    // selector aliases canonicalise: `main:default` / `main ` fold into props (existing props win),
    // `main:default+pressed` merges into the canonical block (canonical key wins)
    let mut v: serde_json::Value = serde_json::from_str(&text).unwrap();
    v["styles"][0]["blocks"]["main:default"] = json!({ "radius": 12, "bg_color": "#999999" });
    v["styles"][0]["blocks"]["main "] = json!({ "text_color": "#abcdef" });
    v["styles"][0]["blocks"]["main:default+pressed"] = json!({ "bg_color": "#aaaaaa", "radius": 4 });
    let folded = Project::from_json(&v.to_string()).unwrap();
    let sd = folded.style("button").unwrap();
    assert_eq!(sd.props["bg_color"], "#333333", "props win over folded main aliases");
    assert_eq!(sd.props["radius"], 12);
    assert_eq!(sd.props["text_color"], "#abcdef");
    assert!(!sd.blocks.contains_key("main") && !sd.blocks.contains_key("main:default") && !sd.blocks.contains_key("main "));
    assert_eq!(sd.blocks["main:pressed"]["bg_color"], "#111111", "canonical key wins over its alias");
    assert_eq!(sd.blocks["main:pressed"]["radius"], 4);

    // invalid selector keys survive deserialization untouched for validate() to report
    let mut v: serde_json::Value = serde_json::from_str(&text).unwrap();
    v["styles"][0]["blocks"]["nope:checked"] = json!({ "bg_color": "#000000" });
    let loaded = Project::from_json(&v.to_string()).unwrap();
    assert!(loaded.style("button").unwrap().blocks.contains_key("nope:checked"));

    // clearing the last property removes a non-main block
    ops::update_style_block(&mut p, sid, "items:checked", Props::new()).unwrap();
    assert!(!p.style("button").unwrap().blocks.contains_key("items:checked"));

    // rename and duplicate preserve blocks
    let renamed = ops::rename_style(&mut p, "button", "Panel!").unwrap();
    assert_eq!(renamed, "panel");
    assert_eq!(p.style("panel").unwrap().blocks["main:pressed"]["bg_color"], "#111111");
    let copy = ops::duplicate_style(&mut p, "panel", "panel_copy").unwrap();
    let cp = p.styles.iter().find(|s| s.id == copy).unwrap();
    assert_eq!(cp.props["bg_color"], "#333333");
    assert_eq!(cp.blocks["main:pressed"]["bg_color"], "#111111");
    assert!(!cp.blocks.contains_key("items:checked"));

    // validate rejects invalid, main and non-canonical block selectors and checks block properties
    let mut bad = templates::blank("bad", 320, 240);
    let bid = ops::add_style(&mut bad, "x").unwrap();
    let sd = bad.styles.iter_mut().find(|s| s.id == bid).unwrap();
    sd.blocks.insert("nope:checked".into(), pressed.clone());
    sd.blocks.insert("main".into(), pressed.clone());
    sd.blocks.insert("main:default".into(), pressed);
    sd.blocks.insert(
        "main:checked".into(),
        serde_json::from_value(json!({ "bogus_prop": 1, "bg_image_src": "missing_img", "text_font": "ttf:missing_font:12" })).unwrap(),
    );
    let issues = lvs_core::validate::validate(&bad);
    let has = |level, needle: &str| issues.iter().any(|i| i.level == level && i.message.contains(needle));
    assert!(has(lvs_core::validate::Level::Error, "invalid selector `nope:checked`"), "{issues:?}");
    assert!(has(lvs_core::validate::Level::Error, "main block belongs in `props`"), "{issues:?}");
    assert!(has(lvs_core::validate::Level::Error, "selector `main:default` is not canonical"), "{issues:?}");
    assert!(has(lvs_core::validate::Level::Error, "unknown style property `bogus_prop`"), "{issues:?}");
    assert!(has(lvs_core::validate::Level::Error, "font asset `missing_font` does not exist"), "{issues:?}");
    assert!(has(lvs_core::validate::Level::Warning, "image `missing_img` is not an asset"), "{issues:?}");
}

#[test]
fn shared_style_resolution_semantics() {
    let mut sd = StyleDef { id: 1, name: "button".into(), props: serde_json::from_value(json!({ "bg_color": "#333333" })).unwrap(), ..Default::default() };
    sd.set_block("main:pressed", serde_json::from_value(json!({ "bg_color": "#111111" })).unwrap());
    sd.set_block("items:checked", serde_json::from_value(json!({ "bg_color": "#222222" })).unwrap());

    let main = sd.resolved_blocks("main");
    assert_eq!(main.iter().map(|b| (b.source.as_str(), b.selector.as_str())).collect::<Vec<_>>(), vec![("main", "main"), ("items:checked", "items:checked"), ("main:pressed", "main:pressed")]);
    let exact = sd.resolved_blocks("main:pressed");
    assert_eq!(exact.iter().filter(|b| b.selector == "main:pressed").count(), 1);
    assert_eq!(exact.iter().find(|b| b.selector == "main:pressed").unwrap().props["bg_color"], "#111111");
    assert!(!exact.iter().any(|b| b.source == "main"));
    let fallback = sd.resolved_blocks("indicator");
    assert_eq!(fallback.iter().find(|b| b.selector == "indicator").unwrap().props["bg_color"], "#333333");

    // legacy single-block style applies its props under the ref selector
    let legacy = StyleDef { id: 2, name: "old".into(), props: sd.props.clone(), ..Default::default() };
    let rb = legacy.resolved_blocks("main:pressed");
    assert_eq!(rb.len(), 1);
    assert_eq!((rb[0].selector.as_str(), rb[0].props["bg_color"].as_str()), ("main:pressed", Some("#333333")));

    // empty props with blocks applies only the blocks
    let mut only = StyleDef { id: 3, name: "only".into(), ..Default::default() };
    only.set_block("main:checked", serde_json::from_value(json!({ "bg_color": "#111111" })).unwrap());
    let main = only.resolved_blocks("main");
    assert_eq!(main.iter().map(|b| b.selector.as_str()).collect::<Vec<_>>(), vec!["main:checked"]);
}

#[test]
fn apply_style_empty_base_only_clears_selectors_the_style_applies() {
    let mut p = templates::blank("blocks_only", 320, 240);
    let scr = p.screens[0].id;
    let go = ops::add_widget(&mut p, scr, "button", None).unwrap();
    ops::rename_widget(&mut p, go, "go").unwrap();
    let sid = ops::add_style(&mut p, "pressed_only").unwrap();
    ops::update_style_block(&mut p, sid, "main:pressed", serde_json::from_value(json!({ "bg_color": "#111111" })).unwrap()).unwrap();
    ops::update_style_block(&mut p, sid, "main:checked", serde_json::from_value(json!({ "bg_color": "#222222" })).unwrap()).unwrap();
    let w = p.find_mut(go).unwrap();
    ops::set_local_style(w, "main", "bg_color", Some(json!("#333333"))).unwrap();
    ops::set_local_style(w, "main:pressed", "bg_color", Some(json!("#444444"))).unwrap();
    ops::set_local_style(w, "main:checked", "bg_color", Some(json!("#555555"))).unwrap();
    ops::set_local_style(w, "main:hovered", "bg_color", Some(json!("#666666"))).unwrap();

    assert_eq!(
        ops::style_covered_selectors(p.style("pressed_only").unwrap(), "main").unwrap(),
        vec!["main:checked".to_string(), "main:pressed".to_string()],
        "an empty base does not cover `main`"
    );
    let removed = ops::apply_style(&mut p, go, "pressed_only", "main").unwrap();
    assert_eq!(removed, vec!["main:checked".to_string(), "main:pressed".to_string()]);
    let w = p.find(go).unwrap();
    assert_eq!(w.styles["main"]["bg_color"], "#333333", "local base stays when the style has no base block");
    assert_eq!(w.styles["main:hovered"]["bg_color"], "#666666");
    assert!(!w.styles.contains_key("main:pressed") && !w.styles.contains_key("main:checked"));
    assert_eq!(w.style_refs, vec![StyleRef { style: "pressed_only".into(), selector: "main".into() }]);

    // non-main selector: an empty base with no matching block applies only the block selectors
    let w = p.find_mut(go).unwrap();
    ops::set_local_style(w, "main", "radius", Some(json!(4))).unwrap();
    ops::set_local_style(w, "main:hovered", "radius", Some(json!(5))).unwrap();
    ops::set_local_style(w, "main:pressed", "radius", Some(json!(6))).unwrap();
    let removed = ops::apply_style(&mut p, go, "pressed_only", "main:hovered").unwrap();
    assert_eq!(removed, vec!["main:pressed".to_string()]);
    let w = p.find(go).unwrap();
    assert_eq!(w.styles["main:hovered"]["radius"], 5);
    assert_eq!(w.styles["main"]["radius"], 4);
    assert!(!w.styles.contains_key("main:pressed"));

    // a legacy single-block style still covers the reference selector
    let legacy = ops::add_style(&mut p, "legacy").unwrap();
    ops::update_style_block(&mut p, legacy, "main", serde_json::from_value(json!({ "bg_color": "#777777" })).unwrap()).unwrap();
    assert_eq!(ops::style_covered_selectors(p.style("legacy").unwrap(), "main:hovered").unwrap(), vec!["main:hovered".to_string()]);
}

#[test]
fn apply_style_replaces_local_overrides_and_style_from_widget_migrates_all_blocks() {
    let mut p = templates::blank("apply", 320, 240);
    let scr = p.screens[0].id;
    let go = ops::add_widget(&mut p, scr, "button", None).unwrap();
    ops::rename_widget(&mut p, go, "go").unwrap();
    let sid = ops::add_style(&mut p, "style2").unwrap();
    ops::update_style_block(&mut p, sid, "main", serde_json::from_value(json!({ "bg_color": "#333333", "radius": 8 })).unwrap()).unwrap();
    ops::update_style_block(&mut p, sid, "main:pressed", serde_json::from_value(json!({ "bg_color": "#111111" })).unwrap()).unwrap();
    ops::update_style_block(&mut p, sid, "main:checked", serde_json::from_value(json!({ "bg_color": "#111111", "text_color": "#F6FF00" })).unwrap()).unwrap();
    let w = p.find_mut(go).unwrap();
    ops::set_local_style(w, "main", "bg_opa", Some(json!(85))).unwrap();
    ops::set_local_style(w, "main:pressed", "bg_color", Some(json!("#222222"))).unwrap();
    ops::set_local_style(w, "main:checked", "bg_color", Some(json!("#222222"))).unwrap();
    ops::set_local_style(w, "main:hovered", "bg_color", Some(json!("#444444"))).unwrap();

    let removed = ops::apply_style(&mut p, go, "style2", "main").unwrap();
    assert_eq!(removed, vec!["main".to_string(), "main:checked".to_string(), "main:pressed".to_string()]);
    let w = p.find(go).unwrap();
    assert_eq!(w.style_refs, vec![StyleRef { style: "style2".into(), selector: "main".into() }]);
    assert!(!w.styles.contains_key("main") && !w.styles.contains_key("main:checked") && !w.styles.contains_key("main:pressed"));
    assert_eq!(w.styles["main:hovered"]["bg_color"], "#444444", "selectors the style does not cover stay local");
    // idempotent: applying again does not duplicate the ref or remove unrelated local styles
    assert!(ops::apply_style(&mut p, go, "style2", "main").unwrap().is_empty());
    assert_eq!(p.find(go).unwrap().style_refs.len(), 1);

    // creating a shared style from a widget moves every local selector into it, not only the current one
    let mut q = templates::blank("migrate", 320, 240);
    let scr = q.screens[0].id;
    let btn = ops::add_widget(&mut q, scr, "button", None).unwrap();
    ops::rename_widget(&mut q, btn, "btn").unwrap();
    let w = q.find_mut(btn).unwrap();
    ops::set_local_style(w, "main", "bg_color", Some(json!("#333333"))).unwrap();
    ops::set_local_style(w, "main:pressed", "bg_color", Some(json!("#111111"))).unwrap();
    ops::set_local_style(w, "main:checked", "text_color", Some(json!("#F6FF00"))).unwrap();
    assert_eq!(ops::style_from_widget(&mut q, btn, "copied").unwrap(), "copied");
    let w = q.find(btn).unwrap();
    assert!(w.styles.is_empty(), "no local blocks are left behind: {:?}", w.styles);
    assert_eq!(w.style_refs, vec![StyleRef { style: "copied".into(), selector: "main".into() }]);
    let sd = q.style("copied").unwrap();
    assert_eq!(sd.props["bg_color"], "#333333");
    assert_eq!(sd.blocks["main:pressed"]["bg_color"], "#111111");
    assert_eq!(sd.blocks["main:checked"]["text_color"], "#F6FF00");
}

#[test]
fn home_assistant_action_problem_and_backcompat() {
    let ok = |action: &str, entity: &str| HomeAssistantAction { action: action.into(), entity: entity.into() }.problem();
    assert_eq!(ok("scene.turn_on", "scene.movie_night"), None);
    assert_eq!(ok("script.turn_on", "script.morning"), None);
    assert_eq!(ok("light.toggle", "light.desk"), None);
    for (action, entity) in [
        ("", "scene.movie_night"),
        ("scene", "scene.movie_night"),
        ("scene.", "scene.movie_night"),
        (".turn_on", "scene.movie_night"),
        ("Scene.turn_on", "scene.movie_night"),
        ("scene.turn_on.extra", "scene.movie_night"),
        ("scene.turn-on", "scene.movie_night"),
        ("scene.turn__on", "scene.movie_night"),
        ("scene._turn_on", "scene.movie_night"),
    ] {
        assert!(ok(action, entity).is_some(), "action `{action}` should be rejected");
    }
    for entity in ["", "scene", "scene.", ".movie_night", "scene.Movie", "scene.movie__night", "scene.movie.night", "scene.movie-night"] {
        assert!(ok("scene.turn_on", entity).is_some(), "entity `{entity}` should be rejected");
    }
    assert!(ok("scene.turn_on", "light.desk").is_some(), "scene.turn_on needs a scene entity");

    let mut p = templates::blank("ha", 320, 240);
    let scr = p.screens[0].id;
    let go = ops::add_widget(&mut p, scr, "button", None).unwrap();
    ops::rename_widget(&mut p, go, "go").unwrap();
    assert!(p.find(go).unwrap().home_assistant_action.is_none());
    assert!(!p.to_json().contains("home_assistant_action"), "unset action is omitted");
    let ha = HomeAssistantAction { action: "scene.turn_on".into(), entity: "scene.movie_night".into() };
    assert_eq!(serde_json::from_str::<HomeAssistantAction>(r#"{"action":"scene.turn_on","entity":"scene.movie_night"}"#).unwrap(), ha);
    assert_eq!(serde_json::from_str::<HomeAssistantAction>(r#"{}"#).unwrap(), HomeAssistantAction::default());
    ops::patch_widget(&mut p, go, &json!({ "home_assistant_action": { "action": "scene.turn_on", "entity": "scene.movie_night" } })).unwrap();
    assert_eq!(p.find(go).unwrap().home_assistant_action.as_ref(), Some(&ha));
    let q = Project::from_json(&p.to_json()).unwrap();
    assert_eq!(q.find(go).unwrap().home_assistant_action, Some(ha));
    assert!(ops::patch_widget(&mut p, go, &json!({ "home_assistant_action": { "action": "scene.turn_on", "entity": "light.desk" } })).is_err());
    assert!(ops::patch_widget(&mut p, go, &json!({ "home_assistant_action": { "action": "nope", "entity": "scene.x" } })).is_err());
    ops::patch_widget(&mut p, go, &json!({ "home_assistant_action": null })).unwrap();
    assert!(p.find(go).unwrap().home_assistant_action.is_none());

    // older files without the field load unchanged
    let mut with_action = p.clone();
    with_action.find_mut(go).unwrap().home_assistant_action = Some(HomeAssistantAction { action: "scene.turn_on".into(), entity: "scene.movie_night".into() });
    let mut v: serde_json::Value = serde_json::from_str(&with_action.to_json()).unwrap();
    assert!(v["screens"][0]["children"][0].get("home_assistant_action").is_some());
    v["screens"][0]["children"][0].as_object_mut().unwrap().remove("home_assistant_action");
    let old = Project::from_json(&v.to_string()).unwrap();
    assert_eq!(old.find(go).unwrap().home_assistant_action, None);
}


#[test]
fn glyph_codes_and_escapes() {
    use lvs_core::glyphs;
    assert_eq!(glyphs::parse_codepoint("U+F0643").unwrap(), '\u{F0643}');
    assert_eq!(glyphs::parse_codepoint("0xF0643").unwrap(), '\u{F0643}');
    assert_eq!(glyphs::parse_codepoint("\\U000F0643").unwrap(), '\u{F0643}');
    assert_eq!(glyphs::parse_codepoint("f0643").unwrap(), '\u{F0643}');
    assert_eq!(glyphs::format_codepoint('\u{F0643}'), "U+F0643");
    for bad in ["", "U+", "U+110000", "U+D800", "U+0001", "xyz", "123456789"] {
        assert!(glyphs::parse_codepoint(bad).is_err(), "{bad}");
    }
    let mut map = std::collections::BTreeMap::new();
    map.insert("lightbulb".to_string(), '\u{F0643}');
    let r = |t: &str| glyphs::resolve_text(t, &map);
    assert_eq!(r("\\N{lightbulb} lamp"), "\u{F0643} lamp");
    assert_eq!(r("\\U000F0643"), "\u{F0643}");
    assert_eq!(r("\\u00e9"), "é");
    assert_eq!(r("\\N{missing}"), "\\N{missing}");
    assert_eq!(r("C:\\Users"), "C:\\Users");
    assert_eq!(r("\\\\U000F0643"), "\\U000F0643");
    assert_eq!(glyphs::unknown_names("\\N{nope} \\N{lightbulb} \\N{nope}", &map), vec!["nope".to_string()]);
}

#[test]
fn glyph_assets_roundtrip_and_validate() {
    let old: Asset = serde_json::from_str(r#"{"id":1,"name":"f","kind":"font","path":"f.ttf"}"#).unwrap();
    assert!(old.glyphs.is_empty());
    let mut p = templates::blank("t", 320, 240);
    let mut a = Asset::new(1, "icons", "font", "icons.ttf", "auto");
    a.glyphs.push(FontGlyph { name: "lightbulb".into(), code: "U+F0643".into() });
    p.assets.push(a);
    let json_text = p.to_json();
    assert!(json_text.contains("\"glyphs\"") && json_text.contains("\"U+F0643\""), "{json_text}");
    let q = Project::from_json(&p.to_json()).unwrap();
    assert_eq!(q.glyph_map().get("lightbulb"), Some(&'\u{F0643}'));
    // duplicate names and bad codes are errors; unknown named references are warnings
    let mut dup = p.clone();
    dup.assets[0].glyphs.push(FontGlyph { name: "lightbulb".into(), code: "U+F0644".into() });
    dup.assets[0].glyphs.push(FontGlyph { name: "bad name".into(), code: "nope".into() });
    let s = dup.screens[0].id;
    let lbl = ops::add_widget(&mut dup, s, "label", None).unwrap();
    dup.find_mut(lbl).unwrap().props.insert("text".into(), json!("\\N{missing}"));
    let issues = validate::validate(&dup);
    assert!(issues.iter().filter(|i| i.level == validate::Level::Error).count() >= 3, "{issues:?}");
    assert!(issues.iter().any(|i| i.level == validate::Level::Warning && i.message.contains("missing")), "{issues:?}");
}

#[test]
fn supplementary_glyph_string_escapes() {
    let sp = "\u{F0643}";
    assert_eq!(codegen::c_string(sp), "\"\\363\\260\\231\\203\"");
    assert_eq!(mpy::py_string(sp), "\"\\U000f0643\"");
    assert_eq!(mpy::py_string("\u{F643}"), "\"\\uf643\"");
}

#[test]
fn text_fonts_get_the_icon_font_as_fallback() {
    use lvs_core::ir::{self, Arg};
    use lvs_core::model::{Asset, FontGlyph};
    let mut p = templates::blank("t", 320, 240);
    let id = p.alloc_id();
    let mut icons = Asset::new(id, "mdi", "font", "mdi.ttf", "auto");
    icons.glyphs.push(FontGlyph { name: "home".into(), code: "U+F02DC".into() });
    p.assets.push(icons);
    let s = p.screens[0].id;
    let l = ops::add_widget(&mut p, s, "label", None).unwrap();

    // nothing uses an icon: the built-in fonts stay as they are
    ops::patch_widget(&mut p, l, &json!({"props": {"text": "{wifi} plain"}})).unwrap();
    let prog = emit::build_program(&p);
    assert!(prog.fonts.is_empty() && prog.font_copies.is_empty());

    // the braces of a glyph named like an LVGL symbol are kept
    ops::patch_widget(&mut p, l, &json!({"props": {"text": "\\N{home} Home"}, "style": {"text_font": "montserrat_24"}})).unwrap();
    assert_eq!(p.find(l).unwrap().props["text"], json!("\\N{home} Home"));
    let prog = emit::build_program(&p);
    let mut names: Vec<&str> = prog.font_copies.iter().map(|f| f.name.as_str()).collect();
    names.sort();
    assert_eq!(names, ["montserrat_14", "montserrat_24"]);
    for copy in &prog.font_copies {
        assert!(prog.fonts.iter().any(|f| f.icon_fallback && f.var == copy.fallback && f.asset == "mdi"));
    }
    let c = c_of(&p, "ui.c");
    assert!(c.contains("ui_fontcopy_montserrat_24 = lv_font_montserrat_24;"), "{c}");
    assert!(c.contains("ui_fontcopy_montserrat_24.fallback = ui_fontfb_mdi_24;"), "{c}");

    // without a theme that sets a font, screens are given one
    p.theme.kind = "none".into();
    let prog = emit::build_program(&p);
    let sets_screen_font = prog.screens[0].stmts.iter().any(|st| {
        matches!(st, ir::Stmt::Call(c) if c.func == "lv_obj_set_style_text_font" && c.args[0] == Arg::Obj(prog.screens[0].var.clone()))
    });
    assert!(sets_screen_font);
}

#[test]
fn no_theme_keeps_the_display_backdrop_on_opaque_displays() {
    let mut p = templates::blank("t", 320, 240);
    p.theme.kind = "none".into();
    let c = c_of(&p, "ui.c");
    assert!(c.contains("lv_obj_set_style_bg_opa(ui_backdrop, 255, LV_PART_MAIN | LV_STATE_DEFAULT);"), "{c}");
    p.export.language = "micropython".into();
    let py = c_of(&p, "ui.py");
    assert!(py.contains("ui_backdrop = lv.display_get_default().get_layer_bottom()"), "{py}");
    // a display with an alpha channel stays transparent, as LVGL has it
    p.export.language = "c".into();
    p.display.color_format = "ARGB8888".into();
    assert!(!c_of(&p, "ui.c").contains("ui_backdrop"));
}

#[test]
fn an_edit_that_changes_nothing_does_not_name_the_next_one() {
    let mut s = Session::new(templates::blank("t", 320, 240));
    s.label_next_edit("Nudge");
    s.sync(false);
    s.project.name = "renamed".into();
    s.sync(false);
    assert_eq!(s.undo_label(), Some("Edit"));
}
