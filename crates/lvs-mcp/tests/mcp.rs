use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use lvs_core::{templates, Session};
use lvs_mcp::McpServer;
use lvs_sim::Sim;
use serde_json::{json, Value};

fn server() -> McpServer {
    // Rendering tools are covered by the end-to-end tests; these never spawn the worker.
    let sim = Sim::new(PathBuf::from("/nonexistent"), vec![]);
    McpServer::new(Arc::new(Mutex::new(Session::new(templates::blank("t", 480, 320)))), sim, || {})
}

fn call(s: &McpServer, name: &str, args: Value) -> (bool, String) {
    let out = s.call_tool(name, &args);
    let text = out.content.iter().filter_map(|c| c["text"].as_str()).collect::<Vec<_>>().join("\n");
    (out.is_error, text)
}

#[test]
fn protocol_basics() {
    let s = server();
    let r = s.handle(json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2024-11-05"}})).unwrap();
    assert_eq!(r["result"]["protocolVersion"], "2024-11-05");
    assert!(r["result"]["instructions"].as_str().unwrap().contains("render_screen"));
    // notifications get no reply
    assert!(s.handle(json!({"jsonrpc": "2.0", "method": "notifications/initialized"})).is_none());
    let r = s.handle(json!({"jsonrpc": "2.0", "id": 2, "method": "nope"})).unwrap();
    assert_eq!(r["error"]["code"], -32601);
    let tools = s.handle(json!({"jsonrpc": "2.0", "id": 3, "method": "tools/list"})).unwrap();
    let list = tools["result"]["tools"].as_array().unwrap();
    assert!(list.len() > 40);
    let mut names = std::collections::HashSet::new();
    for t in list {
        assert!(names.insert(t["name"].as_str().unwrap().to_string()), "duplicate tool");
        assert_eq!(t["inputSchema"]["type"], "object");
        assert!(!t["description"].as_str().unwrap().is_empty());
    }
    for r in ["resources/list", "prompts/list"] {
        assert!(s.handle(json!({"jsonrpc": "2.0", "id": 4, "method": r})).unwrap().get("result").is_some());
    }
    let g = s.handle(json!({"jsonrpc": "2.0", "id": 5, "method": "resources/read", "params": {"uri": "lvstudio://guide"}})).unwrap();
    assert!(g["result"]["contents"][0]["text"].as_str().unwrap().contains("Layout"));
}

#[test]
fn building_a_screen_in_one_batch() {
    let s = server();
    let (err, text) = call(&s, "batch", json!({"operations": [
        {"tool": "create_style", "arguments": {"name": "card", "properties": {"bg_color": "#223344", "radius": 12}}},
        {"tool": "add_widget", "arguments": {"parent": "home", "kind": "container", "name": "panel", "w": 300, "h": 200, "style_refs": [{"style": "card"}],
            "layout": {"kind": "flex", "flow": "column"},
            "children": [{"kind": "label", "name": "title", "props": {"text": "{home} Hi"}}, {"kind": "slider", "name": "level"}]}},
        {"tool": "add_event", "arguments": {"widget": "level", "trigger": "value_changed", "action": "set_text", "args": {"target": "title", "text": "moved"}}},
    ]}));
    assert!(!err, "{text}");
    let sess = s.session.lock().unwrap();
    let p = &sess.project;
    assert_eq!(p.find_by_name("title").unwrap().prop_str("text").unwrap().chars().next().map(|c| c as u32), Some(0xF015));
    assert_eq!(p.parent_of(p.find_by_name("level").unwrap().id), p.find_by_name("panel").map(|w| w.id));
    assert_eq!(p.find_by_name("panel").unwrap().style_refs[0].style, "card");
    drop(sess);
    let (err, text) = call(&s, "validate", json!({}));
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert!(!err && v["ok"] == true, "{text}");
}

#[test]
fn batch_is_atomic_and_errors_are_helpful() {
    let s = server();
    let before = s.session.lock().unwrap().project.clone();
    let (err, text) = call(&s, "batch", json!({"operations": [
        {"tool": "add_widget", "arguments": {"kind": "label", "name": "ok_one"}},
        {"tool": "update_widget", "arguments": {"widget": "ok_one", "props": {"bogus": 1}}},
    ]}));
    assert!(err);
    assert!(text.contains("operation 1") && text.contains("no property `bogus`") && text.contains("available: text"), "{text}");
    assert_eq!(s.session.lock().unwrap().project, before, "failed batch must not change the project");

    let (err, text) = call(&s, "add_widget", json!({"kind": "tab"}));
    assert!(err && text.contains("cannot contain"), "{text}");
    let (err, text) = call(&s, "update_widget", json!({"widget": "missing", "x": 1}));
    assert!(err && text.contains("no widget named"), "{text}");
    let (err, _) = call(&s, "set_style", json!({"widget": "home", "properties": {"bg_color": "not-a-color"}}));
    assert!(err);
    let (err, text) = call(&s, "set_style", json!({"widget": "home", "selector": "nonsense", "properties": {"bg_color": "#fff"}}));
    assert!(err && text.contains("unknown part"), "{text}");
}

#[test]
fn undo_after_ai_edit_and_catalog() {
    let s = server();
    call(&s, "add_widget", json!({"kind": "button", "name": "go"}));
    assert!(s.session.lock().unwrap().project.find_by_name("go").is_some());
    let (err, _) = call(&s, "undo", json!({}));
    assert!(!err);
    assert!(s.session.lock().unwrap().project.find_by_name("go").is_none());
    let (err, text) = call(&s, "get_catalog", json!({"kind": "arc"}));
    assert!(!err && text.contains("bg_start"), "{text}");
    let (err, text) = call(&s, "get_catalog", json!({"section": "actions"}));
    assert!(!err && text.contains("change_screen"));
    let (err, _) = call(&s, "get_catalog", json!({"kind": "nosuch"}));
    assert!(err);
}

#[test]
fn code_generation_tools() {
    let s = server();
    call(&s, "add_widget", json!({"kind": "label", "name": "hello", "props": {"text": "Hello"}}));
    let (err, text) = call(&s, "generate_code", json!({"file": "screens/ui_home.c"}));
    assert!(!err && text.contains("lv_label_set_text(ui_hello, \"Hello\")"), "{text}");
    let dir = std::env::temp_dir().join(format!("lvs_mcp_export_{}", std::process::id()));
    let (err, text) = call(&s, "export_code", json!({"out_dir": dir.to_string_lossy()}));
    assert!(!err, "{text}");
    assert!(dir.join("ui.c").exists() && dir.join("screens/ui_home.c").exists());
    // the user-owned file is never overwritten
    std::fs::write(dir.join("ui_events.c"), "// mine").unwrap();
    call(&s, "export_code", json!({"out_dir": dir.to_string_lossy()}));
    assert_eq!(std::fs::read_to_string(dir.join("ui_events.c")).unwrap(), "// mine");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn esphome_export_keeps_the_device_name() {
    let s = server();
    let (err, text) = call(&s, "set_export", json!({"language": "esphome"}));
    assert!(!err, "{text}");
    let name = lvs_core::esphome::device_name(&s.session.lock().unwrap().project);
    let dir = std::env::temp_dir().join(format!("lvs_mcp_esphome_{}", std::process::id()));
    let (err, text) = call(&s, "export_code", json!({"out_dir": dir.to_string_lossy()}));
    assert!(!err, "{text}");
    s.session.lock().unwrap().project.name = "renamed".into();
    let (err, text) = call(&s, "export_code", json!({"out_dir": dir.to_string_lossy()}));
    assert!(!err, "{text}");
    assert!(dir.join(format!("{name}.yaml")).exists() && !dir.join("renamed.yaml").exists(), "{text}");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn open_requires_confirmation_when_dirty() {
    let s = server();
    call(&s, "add_widget", json!({"kind": "label"}));
    let (err, text) = call(&s, "new_project", json!({"name": "x"}));
    assert!(err && text.contains("unsaved"), "{text}");
    let (err, _) = call(&s, "new_project", json!({"name": "x", "discard_changes": true}));
    assert!(!err);
}

#[test]
fn replies_stay_small() {
    let s = server();
    call(&s, "add_widget", json!({"kind": "button", "name": "go"}));
    for i in 0..4 {
        let (err, text) = call(&s, "add_event", json!({"widget": "go", "trigger": "clicked", "action": "set_text", "args": {"target": "go", "text": format!("n{i}")}}));
        assert!(!err, "{text}");
        let v: Value = serde_json::from_str(&text).unwrap();
        // only the new event comes back, not the growing list
        assert_eq!(v["index"], i);
        assert_eq!(v["event_count"], i + 1);
        assert!(v.get("events").is_none());
    }
    let (err, text) = call(&s, "remove_event", json!({"widget": "go", "index": 0}));
    assert!(!err && serde_json::from_str::<Value>(&text).unwrap()["event_count"] == 3, "{text}");
    // `all` keeps widget types as summaries
    let (err, text) = call(&s, "get_catalog", json!({"section": "all"}));
    let v: Value = serde_json::from_str(&text).unwrap();
    let arc = v["widgets"].as_array().unwrap().iter().find(|w| w["kind"] == "arc").unwrap();
    assert!(!err && arc["props"][0].is_string());
    let full = call(&s, "get_catalog", json!({"kind": "arc"})).1;
    assert!(text.len() < 30_000 && full.contains("\"label\""), "all = {} bytes", text.len());
}

#[test]
fn export_language_selects_the_generator() {
    let s = server();
    let (err, text) = call(&s, "set_export", json!({"language": "cobol"}));
    assert!(err && text.contains("c, micropython, circuitpython, esphome"), "{text}");
    let (err, text) = call(&s, "set_export", json!({"language": "micropython"}));
    assert!(!err, "{text}");
    {
        let p = &s.session.lock().unwrap().project;
        assert_eq!((p.export.language.as_str(), p.export.lvgl_version.as_str()), ("micropython", "9.3"));
    }
    let (err, text) = call(&s, "generate_code", json!({"file": "ui.py"}));
    assert!(!err && text.contains("import lvgl as lv"), "{text}");
    let (err, text) = call(&s, "set_export", json!({"language": "circuitpython"}));
    assert!(!err, "{text}");
    {
        let p = &s.session.lock().unwrap().project;
        assert_eq!((p.export.language.as_str(), p.export.lvgl_version.as_str(), p.export.language_chosen), ("circuitpython", "9.6", true));
    }
    let (err, text) = call(&s, "generate_code", json!({"file": "ui.py"}));
    assert!(!err && text.contains("H.font(\"montserrat_"), "{text}");
    let (err, text) = call(&s, "set_export", json!({"language": "esphome"}));
    assert!(!err, "{text}");
    let (err, text) = call(&s, "set_export", json!({"esphome_name": "hall-panel"}));
    assert!(!err, "{text}");
    let (err, text) = call(&s, "generate_code", json!({"file": ".hall-panel/ui.yaml"}));
    assert!(!err && text.contains("lvgl:") && text.contains("pages:"), "{text}");
    for bad in ["Hall Panel", "-hall", "secrets", "a-name-that-is-much-too-long-for-esphome"] {
        let (err, text) = call(&s, "set_export", json!({"esphome_name": bad}));
        assert!(err && text.contains("at most 31"), "{bad}: {text}");
    }
    assert_eq!(s.session.lock().unwrap().project.export.esphome_name, "hall-panel");
    // an explicit version wins over the one the language switch picks
    let (err, _) = call(&s, "set_export", json!({"language": "micropython", "lvgl_version": "9.4"}));
    assert!(!err);
    assert_eq!(s.session.lock().unwrap().project.export.lvgl_version, "9.4");
}

#[test]
fn export_and_display_options() {
    let s = server();
    let (err, text) = call(&s, "set_export", json!({"build_system": "esp_idf", "lvgl_component": "lvgl"}));
    assert!(!err, "{text}");
    assert_eq!(s.session.lock().unwrap().project.export.build_system, "esp_idf");
    let (err, text) = call(&s, "set_export", json!({"build_system": "make"}));
    assert!(err && text.contains("cmake, esp_idf or none"), "{text}");
    let (err, text) = call(&s, "generate_code", json!({"file": "CMakeLists.txt"}));
    assert!(!err && text.contains("idf_component_register") && text.contains("REQUIRES lvgl\n"), "{text}");
    let (err, text) = call(&s, "set_export", json!({"lvgl_version": "9.3"}));
    assert!(!err, "{text}");
    assert_eq!(s.session.lock().unwrap().project.export.lvgl_version, "9.3");
    let (err, text) = call(&s, "set_export", json!({"lvgl_version": "8.3"}));
    assert!(err && text.contains("9.0, 9.1"), "{text}");
    let (err, text) = call(&s, "set_export", json!({"esphome_sleep_s": 5}));
    assert!(!err, "{text}");
    assert_eq!(s.session.lock().unwrap().project.export.esphome_sleep_s, 5);
    let (err, text) = call(&s, "set_export", json!({"esphome_sleep_s": 0}));
    assert!(!err && s.session.lock().unwrap().project.export.esphome_sleep_s == 0, "{text}");
    let screen = s.session.lock().unwrap().project.screens[0].name.clone();
    let (err, text) = call(&s, "set_export", json!({"esphome_offline_screen": screen}));
    assert!(!err, "{text}");
    assert_eq!(s.session.lock().unwrap().project.export.esphome_offline_screen, screen);
    let (err, text) = call(&s, "set_export", json!({"esphome_offline_screen": "no_such_screen"}));
    assert!(err && text.contains("no screen named"), "{text}");
    let (err, text) = call(&s, "set_export", json!({"esphome_offline_screen": ""}));
    assert!(!err && s.session.lock().unwrap().project.export.esphome_offline_screen.is_empty(), "{text}");
    for bad in [json!(-1), json!(3601), json!("5")] {
        let (err, text) = call(&s, "set_export", json!({"esphome_sleep_s": bad}));
        assert!(err && text.contains("0 to 3600"), "{bad}: {text}");
    }
    let (err, _) = call(&s, "set_display", json!({"color_format": "rgb888"}));
    assert!(!err);
    assert_eq!(s.session.lock().unwrap().project.display.color_format, "RGB888");
    let (err, text) = call(&s, "set_display", json!({"color_format": "rgb999"}));
    assert!(err && text.contains("RGB565"), "{text}");
}

#[test]
fn set_display_boards_and_presets_clear_stale_hardware() {
    let s = server();
    let (err, text) = call(&s, "list_boards", json!({}));
    assert!(!err && text.contains("esp32-4848s040") && text.contains("\"custom\""), "{text}");
    // a stale custom hardware description must not shadow the selected catalog board preset
    let custom_hw = lvs_core::hw::default_hw("rp2040").unwrap();
    {
        let mut sess = s.session.lock().unwrap();
        sess.project.display.hw = Some(custom_hw);
    }
    let (err, text) = call(&s, "set_display", json!({"board": "esp32-4848s040"}));
    assert!(!err, "{text}");
    {
        let sess = s.session.lock().unwrap();
        let p = &sess.project;
        assert_eq!(p.display.board, "esp32-4848s040");
        assert_eq!(p.display.hw, None);
        assert_eq!((p.display.width, p.display.height), (480, 480));
        let hw = lvs_core::boards::effective_hw(&p.display).unwrap();
        assert_eq!(hw.mcu, "esp32s3");
        assert_eq!(hw.display.esphome_init_sequence, vec![vec![1], vec![0xFF, 0x77, 0x01, 0x00, 0x00, 0x10], vec![0xCD, 0x00]]);
    }
    // a generic device preset clears both the board and any custom hardware
    {
        let mut sess = s.session.lock().unwrap();
        sess.project.display.hw = Some(lvs_core::hw::default_hw("esp32s3").unwrap());
    }
    let (err, text) = call(&s, "set_display", json!({"device": "Generic 320 × 240"}));
    assert!(!err, "{text}");
    {
        let sess = s.session.lock().unwrap();
        let p = &sess.project;
        assert_eq!(p.display.board, "");
        assert_eq!(p.display.hw, None);
        assert_eq!((p.display.width, p.display.height), (320, 240));
    }
    // custom display keeps the current size and gets an editable hardware description
    let (err, text) = call(&s, "set_display", json!({"board": "esp32-4848s040", "width": 480, "height": 480}));
    assert!(!err, "{text}");
    {
        let mut sess = s.session.lock().unwrap();
        sess.project.display.hw = None;
    }
    let (err, text) = call(&s, "set_display", json!({"board": "custom"}));
    assert!(!err, "{text}");
    {
        let sess = s.session.lock().unwrap();
        let p = &sess.project;
        assert_eq!(p.display.board, "");
        assert_eq!(p.display.device, "Custom 480x480");
        assert!(p.display.hw.is_some());
    }
    // a custom display with a different size keeps the device label, hardware dimensions and screens in sync
    let (err, text) = call(&s, "set_display", json!({"board": "custom", "width": 320, "height": 240}));
    assert!(!err, "{text}");
    {
        let sess = s.session.lock().unwrap();
        let p = &sess.project;
        assert_eq!(p.display.board, "");
        assert_eq!((p.display.width, p.display.height), (320, 240));
        assert_eq!(p.display.device, "Custom 320x240");
        let hw = p.display.hw.as_ref().unwrap();
        assert_eq!((hw.display.width, hw.display.height), (320, 240));
        let eff = lvs_core::boards::effective_hw(&p.display).unwrap();
        assert_eq!((eff.display.width, eff.display.height), (320, 240));
        assert_eq!(p.screens[0].w, lvs_core::Dim::Px(320));
        assert_eq!(p.screens[0].h, lvs_core::Dim::Px(240));
    }
    let (err, text) = call(&s, "set_display", json!({"board": "no-such-board"}));
    assert!(err && text.contains("unknown board"), "{text}");
}

#[test]
fn update_variable_uses_the_shared_rename_op() {
    let s = server();
    for name in ["temp", "other"] {
        let (err, text) = call(&s, "create_variable", json!({"name": name, "kind": "int", "value": 1}));
        assert!(!err, "{text}");
    }
    let (err, text) = call(&s, "add_widget", json!({"parent": "home", "kind": "label", "name": "lamp"}));
    assert!(!err, "{text}");
    let (err, text) = call(&s, "bind", json!({"widget": "lamp", "prop": "value", "variable": "temp"}));
    assert!(!err, "{text}");
    let (err, text) = call(&s, "add_event", json!({"widget": "lamp", "trigger": "clicked", "action": "set_variable", "args": {"variable": "temp", "value": "7"}}));
    assert!(!err, "{text}");
    // Component roots hold references too.
    let (err, text) = call(&s, "add_widget", json!({"parent": "home", "kind": "container", "name": "card"}));
    assert!(!err, "{text}");
    let (err, text) = call(&s, "bind", json!({"widget": "card", "prop": "value", "variable": "temp"}));
    assert!(!err, "{text}");
    let (err, text) = call(&s, "create_component", json!({"widget": "card", "name": "card_comp"}));
    assert!(!err, "{text}");

    let (err, text) = call(&s, "update_variable", json!({"name": "temp", "value": 9, "rename": " new temp "}));
    assert!(!err, "{text}");
    {
        let sess = s.session.lock().unwrap();
        let p = &sess.project;
        assert!(p.variable("temp").is_none());
        assert_eq!(p.variable("new_temp").unwrap().value, json!(9));
        let lamp = p.find_by_name("lamp").unwrap();
        assert_eq!(lamp.bindings[0].variable, "new_temp");
        assert_eq!(lamp.events[0].args["variable"], "new_temp");
        assert_eq!(p.components[0].root.bindings[0].variable, "new_temp");
    }
    for rename in ["  ", "other"] {
        let (err, text) = call(&s, "update_variable", json!({"name": "new_temp", "rename": rename}));
        assert!(err, "{text}");
    }
    let sess = s.session.lock().unwrap();
    assert!(sess.project.variable("new_temp").is_some());
    assert!(sess.project.variable("other").is_some());
    assert_eq!(sess.project.find_by_name("lamp").unwrap().bindings[0].variable, "new_temp");
}

#[test]
fn set_theme_name_and_style_states() {
    let s = server();
    let (err, text) = call(&s, "set_theme", json!({"name": "  Ocean  "}));
    assert!(!err, "{text}");
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["theme"]["name"], "Ocean");
    assert_eq!(s.session.lock().unwrap().project.theme.name, "Ocean");

    let (err, text) = call(&s, "add_widget", json!({"kind": "button", "name": "go"}));
    assert!(!err, "{text}");
    let (err, text) = call(&s, "set_style", json!({"widget": "go", "selector": "main:alt+user_1", "properties": {"bg_color": "#112233"}}));
    assert!(!err, "{text}");
    {
        let sess = s.session.lock().unwrap();
        let w = sess.project.find_by_name("go").unwrap();
        assert!(w.styles.contains_key("main:alt+user_1"));
        assert_eq!(w.styles["main:alt+user_1"]["bg_color"], "#112233");
    }
    let (err, text) = call(&s, "set_style", json!({"widget": "go", "selector": "main:nope", "properties": {"bg_color": "#ffffff"}}));
    assert!(err && text.contains("unknown state"), "{text}");
    for st in ["alt", "checked", "focused", "focus_key", "edited", "hovered", "pressed", "scrolled", "disabled", "user_1", "user_2", "user_3", "user_4"] {
        let (err, text) = call(&s, "set_style", json!({"widget": "go", "selector": format!("indicator:{st}"), "properties": {"bg_color": "#112233"}}));
        assert!(!err, "{st}: {text}");
    }

    let (err, text) = call(&s, "create_style", json!({"name": "card"}));
    assert!(!err, "{text}");
    let (err, text) = call(&s, "apply_style", json!({"widget": "go", "style": "card", "selector": "main:nope"}));
    assert!(err && text.contains("unknown state"), "{text}");
    let (err, text) = call(&s, "apply_style", json!({"widget": "go", "style": "card", "selector": "main:user_2"}));
    assert!(!err, "{text}");
    let (err, text) = call(&s, "update_style", json!({"name": "card", "rename": "Panel"}));
    assert!(!err && text.contains("\"panel\""), "{text}");
    let sess = s.session.lock().unwrap();
    assert!(sess.project.style("card").is_none());
    assert!(sess.project.style("panel").is_some());
    assert_eq!(sess.project.find_by_name("go").unwrap().style_refs[0].style, "panel");
    assert_eq!(sess.project.find_by_name("go").unwrap().style_refs[0].selector, "main:user_2");
}

#[test]
fn theme_bundles_export_import_and_undo() {
    let s = server();
    let (err, text) = call(&s, "set_theme", json!({"name": "Ocean", "dark": true, "primary": "#112233", "secondary": "#445566"}));
    assert!(!err, "{text}");
    let (err, text) = call(&s, "create_style", json!({"name": "card", "properties": {"bg_color": "#223344", "radius": 12}}));
    assert!(!err, "{text}");

    let (err, text) = call(&s, "export_theme", json!({}));
    assert!(!err, "{text}");
    let bundle: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(bundle["format"], 1);
    assert_eq!(bundle["kind"], "theme");
    assert_eq!(bundle["name"], "Ocean");
    assert_eq!(bundle["theme"]["dark"], true);
    assert_eq!(bundle["theme"]["primary"], "#112233");
    assert_eq!(bundle["styles"].as_array().unwrap().len(), 1);
    assert_eq!(bundle["styles"][0]["name"], "card");

    // include_styles: false leaves the shared styles (and their assets) out
    let (err, text) = call(&s, "export_theme", json!({"include_styles": false}));
    assert!(!err, "{text}");
    let bare: Value = serde_json::from_str(&text).unwrap();
    assert!(bare["styles"].as_array().unwrap().is_empty());

    // path form: export to a file while the theme has its styles
    let dir = std::env::temp_dir().join(format!("lvs_mcp_theme_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("ocean.lvtheme");
    let (err, text) = call(&s, "export_theme", json!({"path": path.to_string_lossy()}));
    assert!(!err, "{text}");
    let written: Value = serde_json::from_str(&text).unwrap();
    assert!(written["path"].as_str().unwrap().ends_with("ocean.lvtheme"));
    let file_bundle: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(file_bundle["kind"], "theme");
    assert_eq!(file_bundle["styles"].as_array().unwrap().len(), 1);

    // change the project, import the bundle back and undo it
    let (err, text) = call(&s, "set_theme", json!({"name": "Other", "dark": false, "primary": "#FFFFFF"}));
    assert!(!err, "{text}");
    let (err, text) = call(&s, "delete_style", json!({"name": "card"}));
    assert!(!err, "{text}");
    let before_import = s.session.lock().unwrap().project.clone();
    let (err, text) = call(&s, "import_theme", json!({"json": bundle.to_string()}));
    assert!(!err, "{text}");
    let summary: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(summary["theme_name"], "Ocean");
    assert_eq!(summary["styles_added"], 1);
    {
        let sess = s.session.lock().unwrap();
        let p = &sess.project;
        assert_eq!(p.theme.name, "Ocean");
        assert_eq!(p.theme.dark, true);
        assert_eq!(p.theme.primary, "#112233");
        assert_eq!(p.style("card").unwrap().props["radius"], 12);
    }
    let (err, _) = call(&s, "undo", json!({}));
    assert!(!err);
    assert_eq!(s.session.lock().unwrap().project, before_import);

    // import the exported file into a fresh project
    let (err, _) = call(&s, "new_project", json!({"name": "Other", "discard_changes": true}));
    assert!(!err);
    let (err, text) = call(&s, "import_theme", json!({"path": path.to_string_lossy()}));
    assert!(!err, "{text}");
    let summary: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(summary["styles_added"], 1);
    assert_eq!(s.session.lock().unwrap().project.style("card").unwrap().props["bg_color"], "#223344");

    // exactly one of path / json
    let (err, text) = call(&s, "import_theme", json!({"path": path.to_string_lossy(), "json": bundle.to_string()}));
    assert!(err && text.contains("not both"), "{text}");
    let (err, text) = call(&s, "import_theme", json!({}));
    assert!(err && text.contains("give `path` or `json`"), "{text}");
    let (err, text) = call(&s, "import_theme", json!({"json": "not json"}));
    assert!(err && text.contains("not a valid theme bundle"), "{text}");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn component_bundles_export_import_and_undo() {
    let s = server();
    let (err, text) = call(&s, "create_style", json!({"name": "card", "properties": {"bg_color": "#223344"}}));
    assert!(!err, "{text}");
    let (err, text) = call(&s, "create_variable", json!({"name": "temp", "kind": "int", "value": 5}));
    assert!(!err, "{text}");
    let (err, text) = call(&s, "add_widget", json!({"parent": "home", "kind": "container", "name": "panel"}));
    assert!(!err, "{text}");
    let (err, text) = call(&s, "add_widget", json!({"parent": "panel", "kind": "label", "name": "title", "props": {"text": "Hi"}}));
    assert!(!err, "{text}");
    let (err, text) = call(&s, "apply_style", json!({"widget": "title", "style": "card"}));
    assert!(!err, "{text}");
    let (err, text) = call(&s, "bind", json!({"widget": "title", "prop": "text", "variable": "temp", "format": "%d"}));
    assert!(!err, "{text}");
    let (err, text) = call(&s, "create_component", json!({"widget": "panel", "name": "card_comp"}));
    assert!(!err, "{text}");

    let (err, text) = call(&s, "export_component", json!({"name": "card_comp"}));
    assert!(!err, "{text}");
    let bundle: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(bundle["format"], 1);
    assert_eq!(bundle["kind"], "component");
    assert_eq!(bundle["name"], "card_comp");
    assert_eq!(bundle["root"]["name"], "card_comp");
    assert_eq!(bundle["styles"].as_array().unwrap().len(), 1);
    assert_eq!(bundle["variables"].as_array().unwrap().len(), 1);
    assert_eq!(bundle["variables"][0]["name"], "temp");

    // path form: export to a file while the component exists
    let dir = std::env::temp_dir().join(format!("lvs_mcp_comp_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("card_comp.lvcomp");
    let (err, text) = call(&s, "export_component", json!({"name": "card_comp", "path": path.to_string_lossy()}));
    assert!(!err, "{text}");
    let written: Value = serde_json::from_str(&text).unwrap();
    assert!(written["path"].as_str().unwrap().ends_with("card_comp.lvcomp"));
    let file_bundle: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(file_bundle["kind"], "component");

    // import into a fresh project; undo reverts it
    let (err, text) = call(&s, "new_project", json!({"name": "Fresh", "discard_changes": true}));
    assert!(!err, "{text}");
    let before_import = s.session.lock().unwrap().project.clone();
    let (err, text) = call(&s, "import_component", json!({"json": bundle.to_string()}));
    assert!(!err, "{text}");
    let summary: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(summary["component_name"], "card_comp");
    assert_eq!(summary["widgets"], 2);
    assert_eq!(summary["styles_added"], 1);
    assert_eq!(summary["variables_added"], 1);
    {
        let sess = s.session.lock().unwrap();
        let p = &sess.project;
        let c = p.component("card_comp").unwrap();
        assert_eq!(c.root.name, "card_comp");
        assert_eq!(c.root.children[0].name, "title");
        assert_eq!(c.root.children[0].style_refs[0].style, "card");
        assert_eq!(c.root.children[0].bindings[0].variable, "temp");
    }
    let (err, _) = call(&s, "undo", json!({}));
    assert!(!err);
    assert_eq!(s.session.lock().unwrap().project, before_import);

    // import the exported file, then again: the second import picks a unique name and reuses
    // the identical style and variable
    let (err, text) = call(&s, "import_component", json!({"path": path.to_string_lossy()}));
    assert!(!err, "{text}");
    let summary: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(summary["component_name"], "card_comp");
    assert_eq!(summary["styles_added"], 1);
    let (err, text) = call(&s, "import_component", json!({"path": path.to_string_lossy()}));
    assert!(!err, "{text}");
    let summary: Value = serde_json::from_str(&text).unwrap();
    assert_ne!(summary["component_name"], "card_comp");
    assert_eq!(summary["styles_reused"], 1);
    assert_eq!(summary["variables_reused"], 1);
    {
        let sess = s.session.lock().unwrap();
        assert_eq!(sess.project.components.len(), 2);
        assert!(sess.project.component(summary["component_name"].as_str().unwrap()).is_some());
    }

    let (err, text) = call(&s, "export_component", json!({}));
    assert!(err && text.contains("missing string argument `name`"), "{text}");
    let (err, text) = call(&s, "import_component", json!({"path": path.to_string_lossy(), "json": bundle.to_string()}));
    assert!(err && text.contains("not both"), "{text}");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn shared_style_blocks_via_mcp() {
    let s = server();
    let (err, text) = call(&s, "add_widget", json!({"kind": "button", "name": "go"}));
    assert!(!err, "{text}");
    let (err, text) = call(&s, "create_style", json!({"name": "button", "properties": {"bg_color": "#333333"}}));
    assert!(!err, "{text}");
    let (err, text) = call(&s, "update_style", json!({"name": "button", "selector": "main:pressed", "properties": {"bg_color": "#111111"}}));
    assert!(!err, "{text}");
    let (err, text) = call(&s, "update_style", json!({"name": "button", "selector": "main:checked", "properties": {"bg_color": "#111111", "text_color": "#f6ff00"}}));
    assert!(!err, "{text}");
    let (err, text) = call(&s, "update_style", json!({"name": "button", "selector": "nope:checked", "properties": {"bg_color": "#eeeeee"}}));
    assert!(err && text.contains("unknown part"), "{text}");

    let (err, text) = call(&s, "create_style", json!({"name": "bad", "selector": "nope:checked", "properties": {"bg_color": "#eeeeee"}}));
    assert!(err && text.contains("unknown part"), "{text}");
    assert!(s.session.lock().unwrap().project.style("bad").is_none(), "invalid create_style must not add a style");

    let (err, text) = call(&s, "create_style", json!({"name": "keys", "selector": "items:checked", "properties": {"bg_color": "#222222"}}));
    assert!(!err, "{text}");
    let created: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(created["selector"], "items:checked");
    assert!(created["properties"].as_object().unwrap().is_empty(), "create_style returns the base properties: {text}");
    assert_eq!(created["blocks"]["items:checked"]["bg_color"], "#222222");
    {
        let sess = s.session.lock().unwrap();
        let b = sess.project.style("button").unwrap();
        assert_eq!(b.props["bg_color"], "#333333");
        assert_eq!(b.blocks["main:pressed"]["bg_color"], "#111111");
        assert_eq!(b.blocks["main:checked"]["text_color"], "#F6FF00");
        let k = sess.project.style("keys").unwrap();
        assert!(k.props.is_empty());
        assert_eq!(k.blocks["items:checked"]["bg_color"], "#222222");
    }

    let (err, text) = call(&s, "get_project", json!({}));
    assert!(!err, "{text}");
    let v: Value = serde_json::from_str(&text).unwrap();
    let styles = v["styles"].as_array().unwrap();
    let b = styles.iter().find(|s| s["name"] == "button").unwrap();
    assert_eq!(b["properties"]["bg_color"], "#333333");
    assert_eq!(b["blocks"]["main:pressed"]["bg_color"], "#111111");
    let k = styles.iter().find(|s| s["name"] == "keys").unwrap();
    assert_eq!(k["blocks"]["items:checked"]["bg_color"], "#222222");

    let (err, text) = call(&s, "apply_style", json!({"widget": "go", "style": "button", "selector": "main:pressed"}));
    assert!(!err, "{text}");
    {
        let sess = s.session.lock().unwrap();
        let w = sess.project.find_by_name("go").unwrap();
        assert_eq!(w.style_refs.last().unwrap().style, "button");
        assert_eq!(w.style_refs.last().unwrap().selector, "main:pressed");
    }

    // null removes a property and an emptied non-main block disappears
    let (err, text) = call(&s, "update_style", json!({"name": "button", "selector": "main:pressed", "properties": {"bg_color": null}}));
    assert!(!err, "{text}");
    let updated: Value = serde_json::from_str(&text).unwrap();
    assert!(updated["blocks"].get("main:pressed").is_none(), "{text}");
    assert!(s.session.lock().unwrap().project.style("button").unwrap().blocks.get("main:pressed").is_none());

    // rename keeps blocks and references; the response still reports the selector and selected block
    let (err, text) = call(&s, "update_style", json!({"name": "button", "rename": "Panel"}));
    assert!(!err, "{text}");
    let renamed: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(renamed["name"], "panel");
    assert_eq!(renamed["selector"], "main");
    assert_eq!(renamed["properties"]["bg_color"], "#333333", "{text}");
    assert_eq!(renamed["blocks"]["main:checked"]["bg_color"], "#111111", "{text}");
    {
        let sess = s.session.lock().unwrap();
        let panel = sess.project.style("panel").unwrap();
        assert_eq!(panel.blocks["main:checked"]["bg_color"], "#111111");
        assert_eq!(sess.project.find_by_name("go").unwrap().style_refs.last().unwrap().style, "panel");
    }

    // properties + rename reports the edited block, not the base block
    let (err, text) = call(
        &s,
        "update_style",
        json!({"name": "panel", "selector": "main:checked", "properties": {"radius": 9}, "rename": "Chip"}),
    );
    assert!(!err, "{text}");
    let updated: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(updated["name"], "chip");
    assert_eq!(updated["selector"], "main:checked");
    assert_eq!(updated["properties"]["bg_color"], "#111111", "{text}");
    assert_eq!(updated["properties"]["radius"], 9, "{text}");
    assert_eq!(updated["blocks"]["main:checked"]["radius"], 9, "{text}");
    assert_eq!(s.session.lock().unwrap().project.find_by_name("go").unwrap().style_refs.last().unwrap().style, "chip");

    // rename only with a non-main selector returns that selected block too
    let (err, text) = call(&s, "update_style", json!({"name": "chip", "selector": "main:checked", "rename": "Panel"}));
    assert!(!err, "{text}");
    let renamed: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(renamed["name"], "panel");
    assert_eq!(renamed["selector"], "main:checked");
    assert_eq!(renamed["properties"]["radius"], 9, "{text}");
    assert_eq!(renamed["blocks"]["main:checked"]["bg_color"], "#111111", "{text}");
}

#[test]
fn style_tool_schemas_expose_optional_selector() {
    let s = server();
    let tools = s.handle(json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"})).unwrap();
    let list = tools["result"]["tools"].as_array().unwrap();
    for name in ["create_style", "update_style"] {
        let t = list.iter().find(|t| t["name"] == name).unwrap();
        let props = t["inputSchema"]["properties"].as_object().unwrap();
        assert_eq!(props["selector"]["type"], "string", "{name}: {:?}", props["selector"]);
        let required = t["inputSchema"]["required"].as_array().unwrap();
        assert!(!required.iter().any(|r| r == "selector"), "{name}: selector must be optional");
    }
}

#[test]
fn apply_style_removes_matching_local_overrides_via_mcp() {
    let s = server();
    let (err, text) = call(&s, "add_widget", json!({"kind": "button", "name": "go"}));
    assert!(!err, "{text}");
    let (err, text) = call(&s, "create_style", json!({"name": "style2", "properties": {"bg_color": "#333333"}}));
    assert!(!err, "{text}");
    let (err, text) = call(&s, "update_style", json!({"name": "style2", "selector": "main:pressed", "properties": {"bg_color": "#111111"}}));
    assert!(!err, "{text}");
    let (err, text) = call(&s, "update_style", json!({"name": "style2", "selector": "main:checked", "properties": {"text_color": "#f6ff00"}}));
    assert!(!err, "{text}");
    let (err, text) = call(&s, "set_style", json!({"widget": "go", "selector": "main:pressed", "properties": {"bg_color": "#222222"}}));
    assert!(!err, "{text}");
    let (err, text) = call(&s, "set_style", json!({"widget": "go", "selector": "main:checked", "properties": {"text_color": "#222222"}}));
    assert!(!err, "{text}");
    let (err, text) = call(&s, "set_style", json!({"widget": "go", "selector": "main:hovered", "properties": {"bg_color": "#444444"}}));
    assert!(!err, "{text}");

    let (err, text) = call(&s, "apply_style", json!({"widget": "go", "style": "style2", "selector": "main"}));
    assert!(!err, "{text}");
    let applied: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(applied["removed"], json!(["main:checked", "main:pressed"]), "{text}");
    assert_eq!(applied["style_refs"][0]["style"], "style2");
    {
        let sess = s.session.lock().unwrap();
        let w = sess.project.find_by_name("go").unwrap();
        assert!(!w.styles.contains_key("main:checked") && !w.styles.contains_key("main:pressed"));
        assert_eq!(w.styles["main:hovered"]["bg_color"], "#444444");
    }
    // applying again does not duplicate the ref and reports no new removals
    let (err, text) = call(&s, "apply_style", json!({"widget": "go", "style": "style2", "selector": "main"}));
    assert!(!err, "{text}");
    let again: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(again["removed"], json!([]));
    assert_eq!(again["style_refs"].as_array().unwrap().len(), 1);
}

#[test]
fn home_assistant_action_via_mcp() {
    let s = server();
    let (err, text) = call(&s, "add_widget", json!({"kind": "button", "name": "go"}));
    assert!(!err, "{text}");
    let (err, text) = call(
        &s,
        "update_widget",
        json!({"widget": "go", "home_assistant_action": {"action": "scene.turn_on", "entity": "scene.movie_night"}}),
    );
    assert!(!err, "{text}");
    let (err, text) = call(&s, "get_widget", json!({"widget": "go"}));
    assert!(!err, "{text}");
    let w: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(w["home_assistant_action"], json!({"action": "scene.turn_on", "entity": "scene.movie_night"}));

    for (action, entity) in [("scene", "scene.movie_night"), ("scene.turn_on", "light.desk"), ("scene.turn_on", "bad id")] {
        let (err, text) = call(&s, "update_widget", json!({"widget": "go", "home_assistant_action": {"action": action, "entity": entity}}));
        assert!(err && text.contains("Home Assistant · go:"), "{action} {entity}: {text}");
    }
    // failed patch does not replace the stored valid action
    let (err, text) = call(&s, "get_widget", json!({"widget": "go"}));
    assert!(!err, "{text}");
    let w: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(w["home_assistant_action"]["entity"], "scene.movie_night");

    // object form can also be passed to add_widget, and null clears it
    let (err, text) = call(&s, "add_widget", json!({"kind": "button", "name": "go2", "home_assistant_action": {"action": "light.toggle", "entity": "light.desk"}}));
    assert!(!err, "{text}");
    {
        let sess = s.session.lock().unwrap();
        let w = sess.project.find_by_name("go2").unwrap();
        assert_eq!(w.home_assistant_action.as_ref().unwrap().action, "light.toggle");
    }
    let (err, text) = call(&s, "update_widget", json!({"widget": "go", "home_assistant_action": null}));
    assert!(!err, "{text}");
    let (err, text) = call(&s, "get_widget", json!({"widget": "go"}));
    assert!(!err, "{text}");
    let w: Value = serde_json::from_str(&text).unwrap();
    assert!(w.get("home_assistant_action").is_none(), "{text}");
}


#[test]
fn delete_asset_clears_references_and_undo_restores() {
    let s = server();
    let dir = std::env::temp_dir().join(format!("lvs_mcp_delete_asset_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let png = dir.join("bg.png");
    image::RgbaImage::from_pixel(2, 2, image::Rgba([1, 2, 3, 255])).save(&png).unwrap();
    let (err, text) = call(&s, "add_asset", json!({"path": png.to_string_lossy(), "name": "bg"}));
    assert!(!err, "{text}");
    let (err, text) = call(&s, "set_style", json!({"widget": "home", "properties": {"bg_image_src": "bg"}}));
    assert!(!err, "{text}");
    let (err, text) = call(&s, "create_style", json!({"name": "card", "properties": {"bg_image_src": "bg"}}));
    assert!(!err, "{text}");
    let (err, text) = call(&s, "update_style", json!({"name": "card", "selector": "main:pressed", "properties": {"bg_image_src": "bg"}}));
    assert!(!err, "{text}");
    let (err, text) = call(
        &s,
        "add_widget",
        json!({"kind": "image", "name": "picture", "props": {"src": "bg"}, "style": {"main:pressed": {"bg_image_src": "bg"}}}),
    );
    assert!(!err, "{text}");
    let (err, text) = call(&s, "create_component", json!({"widget": "picture", "name": "pic_comp"}));
    assert!(!err, "{text}");
    let before = s.session.lock().unwrap().project.clone();
    let (err, text) = call(&s, "delete_asset", json!({"name": "bg"}));
    assert!(!err, "{text}");
    {
        let sess = s.session.lock().unwrap();
        let p = &sess.project;
        assert!(p.asset("bg").is_none());
        let home = p.find_by_name("home").unwrap();
        assert!(!home.styles.get("main").is_some_and(|m| m.contains_key("bg_image_src")));
        let card = p.style("card").unwrap();
        assert!(!card.props.contains_key("bg_image_src"));
        assert!(!card.blocks.contains_key("main:pressed"));
        let comp = p.component("pic_comp").unwrap();
        assert!(!comp.root.props.contains_key("src"));
        assert!(!comp.root.styles.values().any(|m| m.contains_key("bg_image_src")));
    }
    let (err, text) = call(&s, "undo", json!({}));
    assert!(!err, "{text}");
    assert_eq!(s.session.lock().unwrap().project, before);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn asset_glyphs_via_mcp() {
    let s = server();
    let font = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts/Inter.ttf");
    let (err, text) = call(&s, "add_asset", json!({"path": font.to_string_lossy(), "name": "inter", "glyphs": [{"name": "lstroke", "code": "0x142"}]}));
    assert!(!err, "{text}");
    {
        let sess = s.session.lock().unwrap();
        let a = sess.project.asset("inter").unwrap();
        assert_eq!(a.glyphs, vec![lvs_core::model::FontGlyph { name: "lstroke".into(), code: "U+0142".into() }]);
    }
    let (err, text) = call(&s, "set_asset", json!({"name": "inter", "glyphs": [{"name": "lightbulb", "code": "U+F0643"}]}));
    assert!(!err, "{text}");
    let (err, text) = call(&s, "get_project", json!({}));
    assert!(!err, "{text}");
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["assets"][0]["glyphs"][0]["code"], "U+F0643");
    for bad in [json!([{"name": "bad name", "code": "U+F0643"}]), json!([{"name": "x", "code": "nope"}]), json!([{"name": "x", "code": "U+F0643"}, {"name": "x", "code": "U+F0644"}])] {
        let (err, text) = call(&s, "set_asset", json!({"name": "inter", "glyphs": bad}));
        assert!(err, "{text}");
    }
    let (err, text) = call(&s, "set_asset", json!({"name": "inter", "glyphs": null}));
    assert!(!err, "{text}");
    assert!(s.session.lock().unwrap().project.asset("inter").unwrap().glyphs.is_empty());
}

#[test]
fn the_shared_layer_can_be_built() {
    let s = server();
    let (err, text) = call(&s, "batch", json!({"operations": [
        {"tool": "add_screen", "arguments": {"name": "settings"}},
        {"tool": "add_screen", "arguments": {"name": "bar", "shared_layer": true}},
        {"tool": "add_widget", "arguments": {"parent": "bar", "kind": "button", "name": "nav", "current_on": "settings"}},
        {"tool": "update_widget", "arguments": {"widget": "settings", "hide_shared_layer": true}},
    ]}));
    assert!(!err, "{text}");
    let (err, text) = call(&s, "add_screen", json!({"shared_layer": true}));
    assert!(err, "a second layer: {text}");
    let (err, text) = call(&s, "get_project", json!({}));
    assert!(!err && text.contains("\"shared_layer\""), "{text}");
    let sess = s.session.lock().unwrap();
    assert_eq!(sess.project.shared_layer().unwrap().name, "bar");
    assert_eq!(sess.project.find_by_name("nav").unwrap().current_on, "settings");
    assert!(sess.project.screen_by_name("settings").unwrap().hide_shared_layer);
}

#[test]
fn component_function_flag() {
    let s = server();
    let (err, text) = call(&s, "add_widget", json!({"parent": "home", "kind": "container", "name": "panel"}));
    assert!(!err, "{text}");
    let (err, text) = call(&s, "create_component", json!({"widget": "panel", "name": "row"}));
    assert!(!err, "{text}");
    let components = |s: &McpServer| -> Value {
        let (err, text) = call(s, "get_project", json!({}));
        assert!(!err, "{text}");
        serde_json::from_str::<Value>(&text).unwrap()["components"].clone()
    };
    assert_eq!(components(&s), json!([{"name": "row", "kind": "container"}]));

    let (err, text) = call(&s, "set_component_function", json!({"name": "row", "export_function": true}));
    assert!(!err, "{text}");
    assert_eq!(components(&s), json!([{"name": "row", "kind": "container", "export_function": true}]));

    let (err, text) = call(&s, "set_component_function", json!({"name": "nope", "export_function": true}));
    assert!(err && text.contains("unknown component `nope`"), "{text}");
    let (err, text) = call(&s, "set_component_function", json!({"name": "row"}));
    assert!(err && text.contains("export_function"), "{text}");

    let (err, text) = call(&s, "batch", json!({"operations": [{"tool": "set_component_function", "arguments": {"name": "row", "export_function": false}}]}));
    assert!(!err, "{text}");
    assert_eq!(components(&s), json!([{"name": "row", "kind": "container"}]));
}
