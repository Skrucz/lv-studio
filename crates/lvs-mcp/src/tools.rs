//! Tool definitions and the project-editing implementation behind them.

use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

use lvs_core::model::*;
use lvs_core::{assets, ops, registry, templates};

pub struct ToolDef {
    pub name: &'static str,
    pub description: String,
    pub schema: Value,
    pub mutating: bool,
    pub read_only: bool,
}

fn schema(props: Value, required: &[&str]) -> Value {
    json!({"type": "object", "properties": props, "required": required})
}

fn widget_ref() -> Value {
    json!({"description": "Widget name (preferred) or numeric id", "oneOf": [{"type": "string"}, {"type": "integer"}]})
}

fn patch_props() -> Value {
    json!({
        "x": {"type": "integer"},
        "y": {"type": "integer"},
        "w": {"description": "Width: pixels, \"50%\" or \"content\"", "oneOf": [{"type": "integer"}, {"type": "string"}]},
        "h": {"description": "Height: pixels, \"50%\" or \"content\"", "oneOf": [{"type": "integer"}, {"type": "string"}]},
        "align": {"type": "string", "description": "e.g. top_left, center, bottom_mid, out_right_mid"},
        "name": {"type": "string", "description": "Unique C identifier (renames the widget)"},
        "props": {"type": "object", "description": "Widget specific properties, see get_catalog (e.g. {\"text\": \"Hi\"} for a label)"},
        "style": {"type": "object", "description": "Local styles: {\"bg_color\": \"#fff\"} (main part) or {\"indicator:checked\": {\"bg_color\": \"#0f0\"}}. null removes a property."},
        "style_refs": {"type": "array", "items": {"type": "object", "properties": {"style": {"type": "string"}, "selector": {"type": "string"}}}},
        "flags": {"type": "object", "description": "{\"hidden\": true, \"scrollable\": false, \"clickable\": true, ...}"},
        "states": {"type": "array", "items": {"type": "string"}, "description": "Initial states: checked, disabled, ..."},
        "layout": {"type": "object", "description": "{kind: none|flex|grid, flow, main, cross, track, cols, rows, grid_col_align, grid_row_align}"},
        "cell": {"type": "object", "description": "Child placement in a flex/grid parent: {grow, col, row, col_span, row_span, x_align, y_align}"},
        "locked": {"type": "boolean"},
        "note": {"type": "string"}
    })
}

fn with_patch(mut base: Value, required: &[&str]) -> Value {
    if let (Some(b), Some(p)) = (base.as_object_mut(), patch_props().as_object()) {
        for (k, v) in p {
            b.entry(k.clone()).or_insert(v.clone());
        }
    }
    schema(base, required)
}

pub fn tool_defs() -> Vec<ToolDef> {
    let t = |name: &'static str, description: &str, schema: Value, mutating: bool, read_only: bool| ToolDef { name, description: description.to_string(), schema, mutating, read_only };
    let mut v = vec![
        t("get_project", "Overview of the open project: display, theme, screens (with widget counts), styles, variables, assets, components, animations, selection and file state.", schema(json!({}), &[]), false, true),
        t("get_catalog", "Describe widget types: properties with types/defaults, parts, states, style properties, enum values and actions. Pass `kind` to get one widget type only (smaller). Call this before using unfamiliar properties.", schema(json!({"kind": {"type": "string", "description": "Optional widget type, e.g. \"slider\""}, "section": {"type": "string", "enum": ["widgets", "style_properties", "enums", "actions", "all"], "description": "Which part of the catalog (default: widgets summary). `all` = every section with widget types as summaries; get one widget type's full definition with `kind`."}}), &[]), false, true),
        t("get_screen", "Return the widget tree of a screen as a compact outline (default) or full JSON.", schema(json!({"screen": {"type": "string", "description": "Screen name or id (default: the screen open in the editor)"}, "format": {"type": "string", "enum": ["outline", "json"]}, "depth": {"type": "integer", "description": "Max depth for json format"}}), &[]), false, true),
        t("get_widget", "Full JSON description of one widget (and optionally its subtree).", schema(json!({"widget": widget_ref(), "depth": {"type": "integer", "description": "Child depth to include (default 0 = none)"}}), &["widget"]), false, true),
        t("find_widgets", "Search widgets by name, kind or text content.", schema(json!({"query": {"type": "string"}, "kind": {"type": "string"}}), &[]), false, true),
        t("render_screen", "Render a screen with the real LVGL library and return it as a PNG image plus the bounds of every widget (pass include_bounds: false to leave them out and save tokens). Use it after every change to check the result.", schema(json!({"screen": {"type": "string", "description": "Screen name or id (default: current)"}, "scale": {"type": "integer", "minimum": 1, "maximum": 4, "description": "Integer upscale factor (default 1)"}, "annotate": {"type": "boolean", "description": "Draw widget bounding boxes"}, "highlight": {"type": "array", "items": widget_ref(), "description": "Only draw boxes for these widgets"}, "include_bounds": {"type": "boolean", "description": "Return the bounds of every widget (default true). Set false for a much smaller reply on big screens."}}), &[]), false, true),
        t("simulate", "Run the interactive LVGL simulation: perform actions (click widgets, drag, wait) and return a screenshot plus the active screen. Use it to test navigation and events.", schema(json!({"screen": {"type": "string", "description": "Start screen (default: current)"}, "actions": {"type": "array", "description": "Each item is one of: {\"click\": widget}, {\"click_at\": [x, y]}, {\"long_press\": widget, \"ms\": 800}, {\"drag\": {\"from\": [x,y], \"to\": [x,y], \"ms\": 300}}, {\"wait\": ms}", "items": {"type": "object"}}, "settle_ms": {"type": "integer", "description": "Wait after the last action (default 400)"}, "scale": {"type": "integer"}, "include_bounds": {"type": "boolean", "description": "Return the bounds of every widget (default true). Set false for a much smaller reply."}}), &["actions"]), false, true),
        t("validate", "Check the project for problems that would break the export (duplicate names, missing assets, dangling references, ...).", schema(json!({}), &[]), false, true),
        t("generate_code", "Generate the code for the project: LVGL 9 C by default, MicroPython (lv_micropython), CircuitPython (omnipython-lvgl firmware) or ESPHome YAML when set_export `language` says so. Returns the file list; pass `file` to read one file's content.", schema(json!({"file": {"type": "string", "description": "Path of one generated file to return, e.g. \"screens/ui_home.c\""}}), &[]), false, true),
        t("export_code", "Write the generated code (C, MicroPython, CircuitPython or ESPHome YAML, see set_export `language`) to a directory on disk.", schema(json!({"out_dir": {"type": "string", "description": "Output directory (default: the project's export folder setting, `ui` next to the project file when unset)"}}), &[]), false, false),
        t("list_devices", "List the built-in display presets usable with set_display.", schema(json!({}), &[]), false, true),
        t("get_selection", "The widgets currently selected in the editor (if a human is working in the GUI) and the current screen.", schema(json!({}), &[]), false, true),
        t("select", "Select a widget in the editor GUI (and switch to its screen).", schema(json!({"widget": widget_ref()}), &["widget"]), false, false),
        t("save_project", "Save the project to its .lvstudio file (or to `path`).", schema(json!({"path": {"type": "string"}}), &[]), false, false),
        t("open_project", "Open a .lvstudio project file, replacing the current project.", schema(json!({"path": {"type": "string"}, "discard_changes": {"type": "boolean", "description": "Required if the current project has unsaved changes"}}), &["path"]), false, false),
        t("new_project", "Create a new project, replacing the current one.", schema(json!({"name": {"type": "string"}, "width": {"type": "integer"}, "height": {"type": "integer"}, "template": {"type": "string", "enum": ["blank", "hello", "thermostat", "printer"]}, "discard_changes": {"type": "boolean"}}), &["name"]), false, false),
        t("undo", "Undo the last change.", schema(json!({}), &[]), false, false),
        t("redo", "Redo the last undone change.", schema(json!({}), &[]), false, false),
        t("batch", "Apply several edit operations atomically (all or nothing, one undo step). `operations` is a list of {tool, arguments} using any editing tool (add_widget, update_widget, set_style, create_style, ...).", schema(json!({"operations": {"type": "array", "items": {"type": "object", "properties": {"tool": {"type": "string"}, "arguments": {"type": "object"}}, "required": ["tool"]}}}), &["operations"]), true, false),
        // ---- editing ----
        t("add_screen", "Add a new screen.", schema(json!({"name": {"type": "string"}}), &[]), true, false),
        t("add_widget", "Add a widget (and optionally a whole subtree via `children`). Any patch field (x, y, w, h, align, props, style, layout, ...) can be given at the same time. `kind` may also be the name of a component, or the preset `layout_box` (an invisible flex row container with no background, border or padding).", with_patch(json!({"parent": widget_ref(), "kind": {"type": "string"}, "index": {"type": "integer", "description": "Position among siblings (default: last)"}, "children": {"type": "array", "description": "Nested widget specs, same fields as add_widget", "items": {"type": "object"}}}), &["kind"]), true, false),
        t("update_widget", "Change a widget: position/size/alignment, props, local styles, flags, states, layout, rename.", with_patch(json!({"widget": widget_ref()}), &["widget"]), true, false),
        t("set_style", "Set (or with null remove) local style properties on a widget part/state.", schema(json!({"widget": widget_ref(), "selector": {"type": "string", "description": "part[:state], default \"main\""}, "properties": {"type": "object", "description": "e.g. {\"bg_color\": \"#202830\", \"radius\": 12}"}}), &["widget", "properties"]), true, false),
        t("delete_widget", "Delete a widget (or a whole screen) and its children.", schema(json!({"widget": widget_ref()}), &["widget"]), true, false),
        t("move_widget", "Move a widget to another parent / position.", schema(json!({"widget": widget_ref(), "parent": widget_ref(), "index": {"type": "integer"}}), &["widget", "parent"]), true, false),
        t("duplicate_widget", "Duplicate a widget with its subtree.", schema(json!({"widget": widget_ref()}), &["widget"]), true, false),
        t("reorder_widget", "Change the z-order of a widget among its siblings.", schema(json!({"widget": widget_ref(), "to": {"type": "string", "enum": ["front", "back", "forward", "backward"]}}), &["widget", "to"]), true, false),
        t("create_style", "Create a shared style.", schema(json!({"name": {"type": "string"}, "properties": {"type": "object"}}), &["name"]), true, false),
        t("update_style", "Change a shared style's properties (null removes one).", schema(json!({"name": {"type": "string"}, "properties": {"type": "object"}, "rename": {"type": "string"}}), &["name"]), true, false),
        t("delete_style", "Delete a shared style (removes it from widgets).", schema(json!({"name": {"type": "string"}}), &["name"]), true, false),
        t("apply_style", "Apply a shared style to a widget part/state.", schema(json!({"widget": widget_ref(), "style": {"type": "string"}, "selector": {"type": "string"}}), &["widget", "style"]), true, false),
        t("remove_style_ref", "Remove a shared style from a widget.", schema(json!({"widget": widget_ref(), "style": {"type": "string"}, "selector": {"type": "string"}}), &["widget", "style"]), true, false),
        t("add_event", "Add an event handler to a widget: when `trigger` fires, run `action` (see get_catalog -> actions for names and args). Returns only the new event and the widget's event count.", schema(json!({"widget": widget_ref(), "trigger": {"type": "string"}, "action": {"type": "string"}, "args": {"type": "object"}}), &["widget", "trigger", "action"]), true, false),
        t("remove_event", "Remove an event handler by index (see get_widget).", schema(json!({"widget": widget_ref(), "index": {"type": "integer"}}), &["widget", "index"]), true, false),
        t("create_variable", "Create a variable (LVGL subject) that widgets can bind to.", schema(json!({"name": {"type": "string"}, "kind": {"type": "string", "enum": ["int", "string"]}, "value": {}}), &["name", "kind"]), true, false),
        t("update_variable", "Change a variable's initial value or rename it.", schema(json!({"name": {"type": "string"}, "value": {}, "rename": {"type": "string"}}), &["name"]), true, false),
        t("delete_variable", "Delete a variable.", schema(json!({"name": {"type": "string"}}), &["name"]), true, false),
        t("bind", "Bind a widget property to a variable: prop is text (label), value (arc/slider/roller/dropdown), checked or hidden_if_eq.", schema(json!({"widget": widget_ref(), "prop": {"type": "string", "enum": ["text", "value", "checked", "hidden_if_eq"]}, "variable": {"type": "string"}, "format": {"type": "string", "description": "printf format for text, e.g. \"%d%%\""}, "value": {"type": "integer"}}), &["widget", "prop", "variable"]), true, false),
        t("unbind", "Remove a binding.", schema(json!({"widget": widget_ref(), "prop": {"type": "string"}}), &["widget", "prop"]), true, false),
        t("create_animation", "Create an animation (a set of property tweens) that can be started by the play_animation action or on screen load.", schema(json!({"name": {"type": "string"}, "on_screen_load": {"type": "string", "description": "Screen name to auto-start on"}, "steps": {"type": "array", "items": {"type": "object", "properties": {"target": {"type": "string"}, "prop": {"type": "string", "enum": ["x", "y", "width", "height", "opacity", "rotation", "scale", "value"]}, "from": {"type": "integer"}, "to": {"type": "integer"}, "duration": {"type": "integer"}, "delay": {"type": "integer"}, "easing": {"type": "string"}, "repeat": {"type": "integer", "description": "0 once, -1 infinite"}, "playback": {"type": "integer", "description": "reverse duration in ms"}}, "required": ["target", "prop", "from", "to"]}}}), &["name", "steps"]), true, false),
        t("delete_animation", "Delete an animation.", schema(json!({"name": {"type": "string"}}), &["name"]), true, false),
        t("add_asset", "Import an image (png/jpg/bmp/gif/webp) or a TTF/OTF font. Give an absolute `path`, or `data_base64` + `filename`.", schema(json!({"path": {"type": "string"}, "data_base64": {"type": "string"}, "filename": {"type": "string"}, "name": {"type": "string"}, "format": {"type": "string", "enum": ["auto", "argb8888", "rgb565", "rgb565a8", "rgb888", "l8", "a8"]}, "subset": {"type": "boolean", "description": "Fonts: export only the glyphs the UI uses (default true)"}, "keep_chars": {"type": "string", "description": "Fonts: extra characters to keep for text your own code sets at run time"}}), &[]), true, false),
        t("set_asset", "Change an asset's options: an image's pixel `format`, or a font's `subset` (export only the glyphs the UI uses; on by default) and `keep_chars` (extra characters to keep on top of the UI's text and printable ASCII, for text your own code shows at run time).", schema(json!({"name": {"type": "string"}, "format": {"type": "string", "enum": ["auto", "argb8888", "rgb565", "rgb565a8", "rgb888", "l8", "a8"]}, "subset": {"type": "boolean"}, "keep_chars": {"type": "string"}}), &["name"]), true, false),
        t("delete_asset", "Remove an asset from the project.", schema(json!({"name": {"type": "string"}}), &["name"]), true, false),
        t("set_display", "Change the display: pass `device` (a preset name from list_devices) or width/height/round/color_format (RGB565|RGB888|ARGB8888|XRGB8888; the preview renders in it)/dpi.", schema(json!({"device": {"type": "string"}, "width": {"type": "integer"}, "height": {"type": "integer"}, "round": {"type": "boolean"}, "color_format": {"type": "string"}, "dpi": {"type": "integer"}}), &[]), true, false),
        t("set_theme", "Configure the LVGL theme.", schema(json!({"kind": {"type": "string", "enum": ["default", "simple", "mono", "none"]}, "dark": {"type": "boolean"}, "primary": {"type": "string"}, "secondary": {"type": "string"}, "font": {"type": "string"}}), &[]), true, false),
        t("set_export", "Configure code export (language c|micropython|circuitpython|esphome: what the export produces, micropython moves lvgl_version from the newest to 9.3, the release lv_micropython bundles, circuitpython uses the newest; out_dir, prefix, lvgl_include, image_mode c_array|file, file_prefix, split_screens, event_stubs, build_system cmake|esp_idf|none, lvgl_component for ESP-IDF, lvgl_version = the LVGL release the exported C is written for).", schema(json!({"lvgl_version": {"type": "string", "enum": lvs_core::compat::SUPPORTED}, "language": {"type": "string", "enum": ["c", "micropython", "circuitpython", "esphome"]}, "build_system": {"type": "string", "enum": ["cmake", "esp_idf", "none"]}, "lvgl_component": {"type": "string"}, "out_dir": {"type": "string"}, "prefix": {"type": "string"}, "lvgl_include": {"type": "string"}, "image_mode": {"type": "string"}, "file_prefix": {"type": "string"}, "split_screens": {"type": "boolean"}, "event_stubs": {"type": "boolean"}}), &[]), true, false),
        t("create_component", "Turn a widget (and its subtree) into a reusable component; the widget becomes an instance.", schema(json!({"widget": widget_ref(), "name": {"type": "string"}}), &["widget", "name"]), true, false),
        t("instantiate_component", "Place an instance of a component.", with_patch(json!({"component": {"type": "string"}, "parent": widget_ref(), "index": {"type": "integer"}}), &["component"]), true, false),
        t("detach_component", "Replace a component instance with a plain copy of its widgets.", schema(json!({"widget": widget_ref()}), &["widget"]), true, false),
        t("delete_component", "Delete a component definition (instances are detached first).", schema(json!({"name": {"type": "string"}}), &["name"]), true, false),
    ];
    // Hints for clients: everything that only reads is read-only, destructive tools are marked in the description.
    for d in v.iter_mut() {
        if d.name == "delete_widget" || d.name == "delete_style" || d.name == "open_project" || d.name == "new_project" {
            d.description.push_str(" (destructive)");
        }
    }
    v
}

// ---------------------------------------------------------------------------------------------
// Argument helpers
// ---------------------------------------------------------------------------------------------

pub fn str_arg<'a>(a: &'a Value, k: &str) -> Result<&'a str, String> {
    a.get(k).and_then(|v| v.as_str()).ok_or_else(|| format!("missing string argument `{k}`"))
}
pub fn opt_str<'a>(a: &'a Value, k: &str) -> Option<&'a str> {
    a.get(k).and_then(|v| v.as_str())
}
pub fn opt_i64(a: &Value, k: &str) -> Option<i64> {
    a.get(k).and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)))
}
pub fn opt_bool(a: &Value, k: &str) -> Option<bool> {
    a.get(k).and_then(|v| v.as_bool())
}

pub struct Ctx<'a> {
    pub p: &'a mut Project,
    pub base_dir: Option<PathBuf>,
    pub default_screen: Option<Id>,
}

fn rest_without(args: &Value, skip: &[&str]) -> Value {
    let mut m = Map::new();
    if let Some(o) = args.as_object() {
        for (k, v) in o {
            if !skip.contains(&k.as_str()) {
                m.insert(k.clone(), v.clone());
            }
        }
    }
    Value::Object(m)
}

fn selector_of(args: &Value) -> String {
    opt_str(args, "selector").unwrap_or("main").to_string()
}

fn build_tree(p: &mut Project, parent: Id, spec: &Value, index: Option<usize>, default_name_kind: bool) -> Result<Value, String> {
    let _ = default_name_kind;
    let kind = str_arg(spec, "kind")?.to_string();
    let id = if p.component(&kind).is_some() {
        ops::instantiate_component(p, parent, &kind, index)?
    } else {
        let id = ops::add_widget(p, parent, registry::base_kind(&kind), index)?;
        if registry::preset(&kind).is_some() {
            ops::apply_preset(p, id, &kind)?;
        }
        id
    };
    let mut patch = rest_without(spec, &["parent", "kind", "index", "children", "widget"]);
    // x / y given without an alignment are plain top-left coordinates, also for widgets whose default
    // alignment is bottom / centre (keyboard, message box)
    if (patch.get("x").is_some() || patch.get("y").is_some()) && patch.get("align").is_none() {
        if let Some(o) = patch.as_object_mut() {
            o.insert("align".into(), json!("top_left"));
        }
    }
    let mut warnings = vec![];
    if patch.as_object().map(|o| !o.is_empty()).unwrap_or(false) {
        warnings = ops::patch_widget(p, id, &patch).map_err(|e| format!("{kind}: {e}"))?;
    }
    let mut kids = vec![];
    if let Some(children) = spec.get("children").and_then(|c| c.as_array()) {
        for c in children {
            kids.push(build_tree(p, id, c, None, false)?);
        }
    }
    let w = p.find(id).unwrap();
    let mut out = json!({"id": id, "name": w.name, "kind": w.kind});
    if !warnings.is_empty() {
        out["warnings"] = json!(warnings);
    }
    if !kids.is_empty() {
        out["children"] = json!(kids);
    }
    Ok(out)
}

fn style_props_from(props: &Value) -> Result<Vec<(String, Option<Value>)>, String> {
    let m = props.as_object().ok_or("`properties` must be an object")?;
    let mut out = vec![];
    for (k, v) in m {
        let sp = registry::style_prop(k).ok_or_else(|| {
            let names: Vec<&str> = registry::style_props().iter().map(|s| s.key).collect();
            format!("unknown style property `{k}` (available: {})", names.join(", "))
        })?;
        out.push((k.clone(), if v.is_null() { None } else { Some(ops::coerce_prop(&sp.kind, v)?) }));
    }
    Ok(out)
}

fn find_style_mut<'a>(p: &'a mut Project, name: &str) -> Result<&'a mut StyleDef, String> {
    p.styles.iter_mut().find(|s| s.name == name).ok_or_else(|| format!("no style named `{name}`"))
}

/// Execute one editing tool against the project.
pub fn apply_edit(cx: &mut Ctx, tool: &str, args: &Value) -> Result<Value, String> {
    let p = &mut *cx.p;
    match tool {
        "add_screen" => {
            let id = ops::add_screen(p, opt_str(args, "name"))?;
            Ok(json!({"id": id, "name": p.find(id).unwrap().name}))
        }
        "add_widget" => {
            let parent = match args.get("parent") {
                Some(v) => ops::resolve(p, v)?,
                None => cx.default_screen.or_else(|| p.screens.first().map(|s| s.id)).ok_or("the project has no screen; call add_screen first")?,
            };
            let index = opt_i64(args, "index").map(|i| i.max(0) as usize);
            build_tree(p, parent, args, index, true)
        }
        "update_widget" => {
            let id = ops::resolve(p, args.get("widget").ok_or("missing `widget`")?)?;
            let patch = rest_without(args, &["widget"]);
            let warnings = ops::patch_widget(p, id, &patch)?;
            Ok(json!({"id": id, "name": p.find(id).unwrap().name, "warnings": warnings}))
        }
        "set_style" => {
            let id = ops::resolve(p, args.get("widget").ok_or("missing `widget`")?)?;
            let sel = selector_of(args);
            let (part, states) = ops::parse_selector(&sel);
            if !registry::PARTS.iter().any(|(k, _)| *k == part) {
                return Err(format!("unknown part `{part}`"));
            }
            let sel = ops::make_selector(&part, &states);
            let props = style_props_from(args.get("properties").ok_or("missing `properties`")?)?;
            let w = p.find_mut(id).unwrap();
            for (k, v) in props {
                ops::set_local_style(w, &sel, &k, v)?;
            }
            Ok(json!({"widget": w.name, "selector": sel, "style": w.styles.get(&sel)}))
        }
        "delete_widget" => {
            let id = ops::resolve(p, args.get("widget").ok_or("missing `widget`")?)?;
            let name = p.find(id).unwrap().name.clone();
            ops::remove_widget(p, id)?;
            Ok(json!({"deleted": name}))
        }
        "move_widget" => {
            let id = ops::resolve(p, args.get("widget").ok_or("missing `widget`")?)?;
            let parent = ops::resolve(p, args.get("parent").ok_or("missing `parent`")?)?;
            ops::move_widget(p, id, parent, opt_i64(args, "index").map(|i| i.max(0) as usize))?;
            Ok(json!({"moved": p.find(id).unwrap().name}))
        }
        "duplicate_widget" => {
            let id = ops::resolve(p, args.get("widget").ok_or("missing `widget`")?)?;
            let n = ops::duplicate_widget(p, id)?;
            Ok(json!({"id": n, "name": p.find(n).unwrap().name}))
        }
        "reorder_widget" => {
            let id = ops::resolve(p, args.get("widget").ok_or("missing `widget`")?)?;
            let delta = match str_arg(args, "to")? {
                "front" => i32::MAX / 2,
                "back" => -(i32::MAX / 2),
                "forward" => 1,
                "backward" => -1,
                o => return Err(format!("unknown reorder target `{o}`")),
            };
            ops::reorder(p, id, delta)?;
            Ok(json!({"ok": true}))
        }
        "create_style" => {
            let id = ops::add_style(p, str_arg(args, "name")?)?;
            let name = p.styles.iter().find(|s| s.id == id).unwrap().name.clone();
            if let Some(props) = args.get("properties") {
                let list = style_props_from(props)?;
                let s = find_style_mut(p, &name)?;
                for (k, v) in list {
                    if let Some(v) = v {
                        s.props.insert(k, v);
                    }
                }
            }
            Ok(json!({"id": id, "name": name}))
        }
        "update_style" => {
            let name = str_arg(args, "name")?.to_string();
            if let Some(props) = args.get("properties") {
                let list = style_props_from(props)?;
                let s = find_style_mut(p, &name)?;
                for (k, v) in list {
                    match v {
                        Some(v) => {
                            s.props.insert(k, v);
                        }
                        None => {
                            s.props.remove(&k);
                        }
                    }
                }
            }
            if let Some(new) = opt_str(args, "rename") {
                let new = ops::sanitize_name(new);
                if p.style(&new).is_some() {
                    return Err(format!("style `{new}` already exists"));
                }
                find_style_mut(p, &name)?.name = new.clone();
                for s in p.screens.iter_mut() {
                    rename_style_refs(s, &name, &new);
                }
                for c in p.components.iter_mut() {
                    rename_style_refs(&mut c.root, &name, &new);
                }
                return Ok(json!({"name": new}));
            }
            Ok(json!({"name": name, "properties": find_style_mut(p, &name)?.props}))
        }
        "delete_style" => {
            let name = str_arg(args, "name")?.to_string();
            let before = p.styles.len();
            p.styles.retain(|s| s.name != name);
            if p.styles.len() == before {
                return Err(format!("no style named `{name}`"));
            }
            for s in p.screens.iter_mut() {
                strip_style_refs(s, &name);
            }
            for c in p.components.iter_mut() {
                strip_style_refs(&mut c.root, &name);
            }
            Ok(json!({"deleted": name}))
        }
        "apply_style" => {
            let id = ops::resolve(p, args.get("widget").ok_or("missing `widget`")?)?;
            let style = str_arg(args, "style")?.to_string();
            if p.style(&style).is_none() {
                return Err(format!("no style named `{style}`"));
            }
            let sel = selector_of(args);
            let w = p.find_mut(id).unwrap();
            if !w.style_refs.iter().any(|r| r.style == style && r.selector == sel) {
                w.style_refs.push(StyleRef { style, selector: sel });
            }
            Ok(json!({"style_refs": w.style_refs}))
        }
        "remove_style_ref" => {
            let id = ops::resolve(p, args.get("widget").ok_or("missing `widget`")?)?;
            let style = str_arg(args, "style")?.to_string();
            let sel = opt_str(args, "selector").map(|s| s.to_string());
            let w = p.find_mut(id).unwrap();
            w.style_refs.retain(|r| !(r.style == style && sel.as_ref().map(|s| *s == r.selector).unwrap_or(true)));
            Ok(json!({"style_refs": w.style_refs}))
        }
        "add_event" => {
            let id = ops::resolve(p, args.get("widget").ok_or("missing `widget`")?)?;
            ops::add_event(p, id, str_arg(args, "trigger")?, str_arg(args, "action")?, args.get("args").cloned().unwrap_or(json!({})))?;
            // only the new event: echoing the whole list made batches of events quadratic
            let w = p.find(id).unwrap();
            Ok(json!({"index": w.events.len() - 1, "event": w.events.last(), "event_count": w.events.len()}))
        }
        "remove_event" => {
            let id = ops::resolve(p, args.get("widget").ok_or("missing `widget`")?)?;
            let idx = opt_i64(args, "index").ok_or("missing `index`")? as usize;
            let w = p.find_mut(id).unwrap();
            if idx >= w.events.len() {
                return Err(format!("`{}` has only {} events", w.name, w.events.len()));
            }
            let removed = w.events.remove(idx);
            Ok(json!({"removed": removed, "event_count": w.events.len()}))
        }
        "create_variable" => {
            let id = ops::add_variable(p, str_arg(args, "name")?, str_arg(args, "kind")?, args.get("value").cloned().unwrap_or(Value::Null))?;
            Ok(json!({"id": id}))
        }
        "update_variable" => {
            let name = str_arg(args, "name")?.to_string();
            let var = p.variables.iter_mut().find(|v| v.name == name).ok_or_else(|| format!("no variable named `{name}`"))?;
            if let Some(v) = args.get("value") {
                var.value = if var.kind == "int" { json!(v.as_i64().ok_or("int variable needs a number")?) } else { json!(v.as_str().ok_or("string variable needs a string")?) };
            }
            if let Some(new) = opt_str(args, "rename") {
                let new = ops::sanitize_name(new);
                var.name = new.clone();
                fn fix(w: &mut Widget, old: &str, new: &str) {
                    for b in w.bindings.iter_mut() {
                        if b.variable == old {
                            b.variable = new.to_string();
                        }
                    }
                    for e in w.events.iter_mut() {
                        if let Some(Value::String(s)) = e.args.get_mut("variable") {
                            if s == old {
                                *s = new.to_string();
                            }
                        }
                    }
                    for c in w.children.iter_mut() {
                        fix(c, old, new);
                    }
                }
                for s in p.screens.iter_mut() {
                    fix(s, &name, &new);
                }
            }
            Ok(json!({"ok": true}))
        }
        "delete_variable" => {
            let name = str_arg(args, "name")?.to_string();
            p.variables.retain(|v| v.name != name);
            fn strip(w: &mut Widget, name: &str) {
                w.bindings.retain(|b| b.variable != name);
                for c in w.children.iter_mut() {
                    strip(c, name);
                }
            }
            for s in p.screens.iter_mut() {
                strip(s, &name);
            }
            Ok(json!({"deleted": name}))
        }
        "bind" => {
            let id = ops::resolve(p, args.get("widget").ok_or("missing `widget`")?)?;
            let prop = str_arg(args, "prop")?.to_string();
            let variable = str_arg(args, "variable")?.to_string();
            if p.variable(&variable).is_none() {
                return Err(format!("no variable named `{variable}`"));
            }
            let w = p.find_mut(id).unwrap();
            w.bindings.retain(|b| b.prop != prop);
            w.bindings.push(Binding { prop, variable, format: opt_str(args, "format").unwrap_or("").to_string(), value: opt_i64(args, "value").unwrap_or(0) });
            Ok(json!({"bindings": w.bindings}))
        }
        "unbind" => {
            let id = ops::resolve(p, args.get("widget").ok_or("missing `widget`")?)?;
            let prop = str_arg(args, "prop")?.to_string();
            let w = p.find_mut(id).unwrap();
            w.bindings.retain(|b| b.prop != prop);
            Ok(json!({"bindings": w.bindings}))
        }
        "create_animation" => {
            let id = ops::add_animation(p, str_arg(args, "name")?)?;
            let steps: Vec<AnimStep> = serde_json::from_value(args.get("steps").cloned().unwrap_or(json!([]))).map_err(|e| format!("steps: {e}"))?;
            for s in &steps {
                if !registry::enum_def("anim_prop").unwrap().items.iter().any(|(v, _)| *v == s.prop) {
                    return Err(format!("unknown animation property `{}`", s.prop));
                }
                if !registry::enum_def("easing").unwrap().items.iter().any(|(v, _)| *v == s.easing) {
                    return Err(format!("unknown easing `{}`", s.easing));
                }
            }
            let a = p.animations.iter_mut().find(|a| a.id == id).unwrap();
            a.steps = steps;
            a.on_screen_load = opt_str(args, "on_screen_load").unwrap_or("").to_string();
            Ok(json!({"id": id}))
        }
        "delete_animation" => {
            let name = str_arg(args, "name")?.to_string();
            p.animations.retain(|a| a.name != name);
            Ok(json!({"deleted": name}))
        }
        "add_asset" => add_asset(cx, args),
        "set_asset" => {
            let name = str_arg(args, "name")?.to_string();
            let a = p.assets.iter_mut().find(|a| a.name == name).ok_or_else(|| format!("no asset named `{name}`"))?;
            if let Some(f) = opt_str(args, "format") {
                a.format = f.to_string();
            }
            if let Some(b) = args.get("subset").and_then(|v| v.as_bool()) {
                a.subset = b;
            }
            if let Some(c) = opt_str(args, "keep_chars") {
                a.keep_chars = c.to_string();
            }
            Ok(json!({"name": name, "format": a.format, "subset": a.subset, "keep_chars": a.keep_chars}))
        }
        "delete_asset" => {
            let name = str_arg(args, "name")?.to_string();
            p.assets.retain(|a| a.name != name);
            Ok(json!({"deleted": name}))
        }
        "set_display" => {
            if let Some(dev) = opt_str(args, "device") {
                let d = templates::DEVICES.iter().find(|d| d.name.eq_ignore_ascii_case(dev)).ok_or_else(|| format!("unknown device `{dev}` (see list_devices)"))?;
                templates::apply_device(p, d);
            }
            if let Some(w) = opt_i64(args, "width") {
                p.display.width = w.clamp(8, 8192) as u32;
            }
            if let Some(h) = opt_i64(args, "height") {
                p.display.height = h.clamp(8, 8192) as u32;
            }
            if let Some(r) = opt_bool(args, "round") {
                p.display.round = r;
            }
            if let Some(c) = opt_str(args, "color_format") {
                let up = c.to_ascii_uppercase();
                if !["RGB565", "RGB888", "ARGB8888", "XRGB8888"].contains(&up.as_str()) {
                    return Err("color_format must be RGB565, RGB888, ARGB8888 or XRGB8888".into());
                }
                p.display.color_format = up;
            }
            if let Some(d) = opt_i64(args, "dpi") {
                p.display.dpi = d.clamp(20, 600) as u32;
            }
            let (w, h) = (p.display.width as i32, p.display.height as i32);
            for s in p.screens.iter_mut() {
                s.w = Dim::Px(w);
                s.h = Dim::Px(h);
            }
            Ok(json!({"display": p.display}))
        }
        "set_theme" => {
            if let Some(k) = opt_str(args, "kind") {
                p.theme.kind = k.to_string();
            }
            if let Some(d) = opt_bool(args, "dark") {
                p.theme.dark = d;
            }
            for (k, slot) in [("primary", 0), ("secondary", 1)] {
                if let Some(c) = opt_str(args, k) {
                    let v = lvs_core::palette::parse_color(c).ok_or_else(|| format!("bad color `{c}`"))?;
                    let hex = lvs_core::palette::color_to_hex(v);
                    if slot == 0 { p.theme.primary = hex } else { p.theme.secondary = hex }
                }
            }
            if let Some(f) = opt_str(args, "font") {
                if !registry::BUILTIN_FONTS.contains(&f) {
                    return Err(format!("unknown font `{f}`"));
                }
                p.theme.font = f.to_string();
            }
            Ok(json!({"theme": p.theme}))
        }
        "set_export" => {
            let e = &mut p.export;
            if let Some(v) = opt_str(args, "out_dir") { e.out_dir = v.into() }
            if let Some(v) = opt_str(args, "prefix") {
                if !ops::is_c_ident(v) {
                    return Err("prefix must be a C identifier".into());
                }
                e.prefix = v.into()
            }
            if let Some(v) = opt_str(args, "lvgl_include") { e.lvgl_include = v.into() }
            if let Some(v) = opt_str(args, "image_mode") { e.image_mode = v.into() }
            if let Some(v) = opt_str(args, "file_prefix") { e.file_prefix = v.into() }
            if let Some(v) = opt_bool(args, "split_screens") { e.split_screens = v }
            if let Some(v) = opt_bool(args, "event_stubs") { e.event_stubs = v }
            if let Some(v) = opt_str(args, "build_system") {
                if !["cmake", "esp_idf", "none"].contains(&v) {
                    return Err("build_system must be cmake, esp_idf or none".into());
                }
                e.build_system = v.into()
            }
            if let Some(v) = opt_str(args, "lvgl_component") { e.lvgl_component = v.into() }
            if let Some(v) = opt_str(args, "language") {
                if !lvs_core::LANGUAGES.iter().any(|(id, _)| *id == v) {
                    return Err(format!("language must be one of {}", lvs_core::LANGUAGES.iter().map(|(id, _)| *id).collect::<Vec<_>>().join(", ")));
                }
                e.set_language(v);
            }
            if let Some(v) = opt_str(args, "lvgl_version") {
                match lvs_core::compat::Target::parse(v) {
                    Some(t) => e.lvgl_version = t.label(),
                    None => return Err(format!("lvgl_version must be one of {}", lvs_core::compat::SUPPORTED.join(", "))),
                }
            }
            Ok(json!({"export": p.export}))
        }
        "create_component" => {
            let id = ops::resolve(p, args.get("widget").ok_or("missing `widget`")?)?;
            let cid = ops::make_component(p, id, str_arg(args, "name")?)?;
            Ok(json!({"component_id": cid}))
        }
        "instantiate_component" => {
            let comp = str_arg(args, "component")?.to_string();
            let parent = match args.get("parent") {
                Some(v) => ops::resolve(p, v)?,
                None => cx.default_screen.or_else(|| p.screens.first().map(|s| s.id)).ok_or("no screen")?,
            };
            let id = ops::instantiate_component(p, parent, &comp, opt_i64(args, "index").map(|i| i.max(0) as usize))?;
            let patch = rest_without(args, &["component", "parent", "index"]);
            if patch.as_object().map(|o| !o.is_empty()).unwrap_or(false) {
                ops::patch_widget(p, id, &patch)?;
            }
            Ok(json!({"id": id, "name": p.find(id).unwrap().name}))
        }
        "detach_component" => {
            let id = ops::resolve(p, args.get("widget").ok_or("missing `widget`")?)?;
            ops::detach_component(p, id)?;
            Ok(json!({"ok": true}))
        }
        "delete_component" => {
            let name = str_arg(args, "name")?.to_string();
            let ids: Vec<Id> = {
                let mut v = vec![];
                for s in &p.screens {
                    s.walk(&mut |w, _| {
                        if w.component.as_deref() == Some(name.as_str()) {
                            v.push(w.id)
                        }
                    });
                }
                v
            };
            for id in ids {
                ops::detach_component(p, id)?;
            }
            p.components.retain(|c| c.name != name);
            Ok(json!({"deleted": name}))
        }
        other => Err(format!("unknown editing tool `{other}`")),
    }
}

fn strip_style_refs(w: &mut Widget, name: &str) {
    w.style_refs.retain(|r| r.style != name);
    for c in w.children.iter_mut() {
        strip_style_refs(c, name);
    }
}
fn rename_style_refs(w: &mut Widget, old: &str, new: &str) {
    for r in w.style_refs.iter_mut() {
        if r.style == old {
            r.style = new.to_string();
        }
    }
    for c in w.children.iter_mut() {
        rename_style_refs(c, old, new);
    }
}

fn add_asset(cx: &mut Ctx, args: &Value) -> Result<Value, String> {
    let (source, filename): (PathBuf, String) = if let Some(path) = opt_str(args, "path") {
        let pb = PathBuf::from(path);
        if !pb.is_file() {
            return Err(format!("`{path}` is not a file"));
        }
        let fname = pb.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
        (pb, fname)
    } else if let Some(b64) = opt_str(args, "data_base64") {
        let fname = opt_str(args, "filename").ok_or("`filename` is required with data_base64")?.to_string();
        use base64::Engine as _;
        let bytes = base64::engine::general_purpose::STANDARD.decode(b64.trim()).map_err(|e| format!("bad base64: {e}"))?;
        let base = cx.base_dir.clone().ok_or("save the project first (save_project) so imported files have somewhere to live")?;
        let dir = base.join("assets");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let safe = Path::new(&fname).file_name().ok_or("bad filename")?.to_owned();
        let target = dir.join(safe);
        std::fs::write(&target, bytes).map_err(|e| e.to_string())?;
        (target, fname)
    } else {
        return Err("give `path` or `data_base64`".into());
    };
    let kind = assets::kind_for_path(&source);
    let stem = Path::new(&filename).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "asset".into());
    let mut name = ops::sanitize_name(opt_str(args, "name").unwrap_or(&stem));
    if cx.p.asset(&name).is_some() {
        let mut i = 2;
        while cx.p.asset(&format!("{name}{i}")).is_some() {
            i += 1;
        }
        name = format!("{name}{i}");
    }
    // Copy into the project's assets folder when possible so the project stays relocatable.
    let mut stored = source.to_string_lossy().to_string();
    if let Some(base) = &cx.base_dir {
        let dir = base.join("assets");
        if !source.starts_with(&dir) {
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let target = dir.join(source.file_name().unwrap());
            std::fs::copy(&source, &target).map_err(|e| e.to_string())?;
            stored = format!("assets/{}", target.file_name().unwrap().to_string_lossy());
        } else {
            stored = format!("assets/{}", source.file_name().unwrap().to_string_lossy());
        }
    }
    let id = cx.p.alloc_id();
    let format = opt_str(args, "format").unwrap_or("auto").to_string();
    let mut asset = Asset::new(id, &name, kind, &stored, &format);
    asset.subset = args.get("subset").and_then(|v| v.as_bool()).unwrap_or(true);
    asset.keep_chars = opt_str(args, "keep_chars").unwrap_or("").to_string();
    cx.p.assets.push(asset);
    let mut out = json!({"id": id, "name": name, "kind": kind});
    if kind == "image" {
        if let Some((w, h)) = assets::image_dimensions(&source) {
            out["size"] = json!([w, h]);
        }
        out["usage"] = json!(format!("set an image widget's props.src to \"{name}\""));
    } else {
        out["usage"] = json!(format!("use the font as \"ttf:{name}:<pixel size>\" in a text_font style; the export keeps only the glyphs the UI uses (set `keep_chars` for text your code sets at run time)"));
    }
    Ok(out)
}
