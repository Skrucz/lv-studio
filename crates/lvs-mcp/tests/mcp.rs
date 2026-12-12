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
    let (err, text) = call(&s, "generate_code", json!({"file": "ui.yaml"}));
    assert!(!err && text.contains("lvgl:") && text.contains("pages:"), "{text}");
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
    let (err, _) = call(&s, "set_display", json!({"color_format": "rgb888"}));
    assert!(!err);
    assert_eq!(s.session.lock().unwrap().project.display.color_format, "RGB888");
    let (err, text) = call(&s, "set_display", json!({"color_format": "rgb999"}));
    assert!(err && text.contains("RGB565"), "{text}");
}
