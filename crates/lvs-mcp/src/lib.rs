//! Model Context Protocol server for LV Studio.
//!
//! The same [`McpServer`] drives both the headless stdio mode (`lv-studio mcp`) and the HTTP
//! endpoint embedded in the editor, where agents edit the very document the user has open.

pub mod guide;
pub mod tools;

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};

use lvs_core::model::*;
use lvs_core::session::Session;
use lvs_core::{codegen, ops, registry, templates, validate};
use lvs_sim::{Frame, SceneSpec, Sim};

use tools::*;

pub const SERVER_NAME: &str = "lv-studio";
const PROTOCOL_VERSIONS: &[&str] = &["2025-06-18", "2025-03-26", "2024-11-05"];

pub struct ToolOutput {
    pub content: Vec<Value>,
    pub is_error: bool,
}

impl ToolOutput {
    fn text(v: impl Into<String>) -> ToolOutput {
        ToolOutput { content: vec![json!({"type": "text", "text": v.into()})], is_error: false }
    }
    fn json(v: &Value) -> ToolOutput {
        ToolOutput::text(serde_json::to_string(v).unwrap_or_default())
    }
    fn err(v: impl Into<String>) -> ToolOutput {
        ToolOutput { content: vec![json!({"type": "text", "text": v.into()})], is_error: true }
    }
}

pub struct McpServer {
    pub session: Arc<Mutex<Session>>,
    sim: Sim,
    notify: Box<dyn Fn() + Send + Sync>,
    pub autosave: bool,
    pub source: String,
}

impl McpServer {
    pub fn new(session: Arc<Mutex<Session>>, sim: Sim, notify: impl Fn() + Send + Sync + 'static) -> McpServer {
        McpServer { session, sim, notify: Box::new(notify), autosave: false, source: "mcp".into() }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Session> {
        self.session.lock().unwrap_or_else(|e| e.into_inner())
    }

    // ---------------------------------------------------------------------------------------
    // JSON-RPC
    // ---------------------------------------------------------------------------------------

    /// Handle one JSON-RPC message; `None` for notifications.
    pub fn handle(&self, msg: Value) -> Option<Value> {
        if let Value::Array(batch) = msg {
            let out: Vec<Value> = batch.into_iter().filter_map(|m| self.handle(m)).collect();
            return if out.is_empty() { None } else { Some(Value::Array(out)) };
        }
        let method = msg.get("method").and_then(|m| m.as_str()).unwrap_or("").to_string();
        let id = msg.get("id").cloned();
        let params = msg.get("params").cloned().unwrap_or(json!({}));
        let Some(id) = id else {
            // notification
            return None;
        };
        let result = self.dispatch(&method, &params);
        Some(match result {
            Ok(r) => json!({"jsonrpc": "2.0", "id": id, "result": r}),
            Err((code, message)) => json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}}),
        })
    }

    fn dispatch(&self, method: &str, params: &Value) -> Result<Value, (i64, String)> {
        match method {
            "initialize" => {
                let requested = params.get("protocolVersion").and_then(|v| v.as_str()).unwrap_or("");
                let version = if PROTOCOL_VERSIONS.contains(&requested) { requested } else { PROTOCOL_VERSIONS[0] };
                Ok(json!({
                    "protocolVersion": version,
                    "capabilities": {"tools": {"listChanged": false}, "resources": {"listChanged": false, "subscribe": false}, "prompts": {"listChanged": false}},
                    "serverInfo": {"name": SERVER_NAME, "title": "LV Studio", "version": env!("CARGO_PKG_VERSION")},
                    "instructions": guide::INSTRUCTIONS,
                }))
            }
            "ping" => Ok(json!({})),
            "logging/setLevel" => Ok(json!({})),
            "tools/list" => {
                let tools: Vec<Value> = tool_defs()
                    .into_iter()
                    .map(|d| {
                        json!({
                            "name": d.name,
                            "description": d.description,
                            "inputSchema": d.schema,
                            "annotations": {"readOnlyHint": d.read_only, "destructiveHint": d.name.starts_with("delete") || d.name == "open_project" || d.name == "new_project", "openWorldHint": false},
                        })
                    })
                    .collect();
                Ok(json!({"tools": tools}))
            }
            "tools/call" => {
                let name = params.get("name").and_then(|n| n.as_str()).ok_or((-32602, "missing tool name".to_string()))?;
                let args = params.get("arguments").cloned().unwrap_or(json!({}));
                let out = self.call_tool(name, &args);
                Ok(json!({"content": out.content, "isError": out.is_error}))
            }
            "resources/list" => Ok(json!({"resources": [
                {"uri": "lvstudio://project", "name": "project", "title": "Project JSON", "description": "The full project document", "mimeType": "application/json"},
                {"uri": "lvstudio://catalog", "name": "catalog", "title": "Widget catalog", "description": "All widget types, properties, style properties, enums and actions", "mimeType": "application/json"},
                {"uri": "lvstudio://guide", "name": "guide", "title": "Design guide", "description": "How to design LVGL UIs with LV Studio", "mimeType": "text/markdown"},
            ]})),
            "resources/templates/list" => Ok(json!({"resourceTemplates": []})),
            "resources/read" => {
                let uri = params.get("uri").and_then(|u| u.as_str()).unwrap_or("");
                let (mime, text) = match uri {
                    "lvstudio://project" => ("application/json", self.lock().project.to_json()),
                    "lvstudio://catalog" => ("application/json", serde_json::to_string_pretty(&registry::catalog_json()).unwrap()),
                    "lvstudio://guide" => ("text/markdown", guide::GUIDE.to_string()),
                    _ => return Err((-32002, format!("unknown resource `{uri}`"))),
                };
                Ok(json!({"contents": [{"uri": uri, "mimeType": mime, "text": text}]}))
            }
            "prompts/list" => Ok(json!({"prompts": [
                {"name": "design_screen", "title": "Design a screen", "description": "Design a polished LVGL screen from a description", "arguments": [
                    {"name": "description", "description": "What the screen should contain and how it should feel", "required": true},
                    {"name": "screen", "description": "Screen name (default: home)", "required": false}]},
                {"name": "review_design", "title": "Review the design", "description": "Review the current project for layout, consistency and LVGL pitfalls", "arguments": []},
            ]})),
            "prompts/get" => {
                let name = params.get("name").and_then(|n| n.as_str()).unwrap_or("");
                let args = params.get("arguments").cloned().unwrap_or(json!({}));
                let text = match name {
                    "design_screen" => guide::design_screen_prompt(opt_str(&args, "description").unwrap_or("a clean, modern screen"), opt_str(&args, "screen").unwrap_or("home")),
                    "review_design" => "Review the open LV Studio project: call get_project, render every screen with render_screen, then validate. Report layout problems (clipping, misalignment, inconsistent spacing, low contrast) and fix them with batch edits, verifying with another render.".to_string(),
                    _ => return Err((-32602, format!("unknown prompt `{name}`"))),
                };
                Ok(json!({"description": name, "messages": [{"role": "user", "content": {"type": "text", "text": text}}]}))
            }
            m => Err((-32601, format!("method not found: {m}"))),
        }
    }

    // ---------------------------------------------------------------------------------------
    // Tools
    // ---------------------------------------------------------------------------------------

    pub fn call_tool(&self, name: &str, args: &Value) -> ToolOutput {
        let defs = tool_defs();
        let Some(def) = defs.iter().find(|d| d.name == name) else {
            return ToolOutput::err(format!("unknown tool `{name}`. Use tools/list to see the available tools."));
        };
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.call_tool_inner(name, args, def.mutating)));
        let out = match r {
            Ok(Ok(o)) => o,
            Ok(Err(e)) => ToolOutput::err(e),
            Err(_) => ToolOutput::err("internal error while running the tool"),
        };
        if !out.is_error && (def.mutating || matches!(name, "select" | "open_project" | "new_project" | "undo" | "redo")) {
            self.after_change(name);
        }
        out
    }

    fn after_change(&self, tool: &str) {
        {
            let mut s = self.lock();
            s.log(&self.source, format!("{tool}"));
            if self.autosave && s.path.is_some() {
                let _ = s.save();
            }
        }
        (self.notify)();
    }

    fn resolve_screen(&self, args: &Value) -> Result<(Project, Option<PathBuf>, Id), String> {
        let s = self.lock();
        let p = s.project.clone();
        let base = s.project_dir();
        let id = match args.get("screen") {
            Some(v) => {
                let r = ops::resolve(&p, v)?;
                p.screen_of(r).map(|sc| sc.id).ok_or("that widget is not on a screen")?
            }
            None => s.current_screen.or_else(|| p.screens.first().map(|x| x.id)).ok_or("the project has no screens")?,
        };
        Ok((p, base, id))
    }

    fn call_tool_inner(&self, name: &str, args: &Value, mutating: bool) -> Result<ToolOutput, String> {
        if mutating {
            let (default_screen, base_dir) = {
                let s = self.lock();
                (s.current_screen, s.project_dir())
            };
            let res = {
                let mut s = self.lock();
                if name == "batch" {
                    let ops_list = args.get("operations").and_then(|o| o.as_array()).ok_or("`operations` must be an array")?.clone();
                    s.edit("MCP batch", |p| {
                        let mut results = vec![];
                        for (i, op) in ops_list.iter().enumerate() {
                            let tool = str_arg(op, "tool").map_err(|e| format!("operation {i}: {e}"))?;
                            if tool == "batch" || !tool_defs().iter().any(|d| d.name == tool && d.mutating) {
                                return Err(format!("operation {i}: `{tool}` cannot be used in a batch"));
                            }
                            let a = op.get("arguments").cloned().unwrap_or(json!({}));
                            let mut cx = Ctx { p, base_dir: base_dir.clone(), default_screen };
                            results.push(apply_edit(&mut cx, tool, &a).map_err(|e| format!("operation {i} ({tool}): {e}"))?);
                        }
                        Ok(Value::Array(results))
                    })?
                } else {
                    s.edit(&format!("AI: {name}"), |p| {
                        let mut cx = Ctx { p, base_dir, default_screen };
                        apply_edit(&mut cx, name, args)
                    })?
                }
            };
            return Ok(ToolOutput::json(&res));
        }

        match name {
            "get_project" => {
                let s = self.lock();
                let p = &s.project;
                let screens: Vec<Value> = p.screens.iter().map(|sc| json!({"id": sc.id, "name": sc.name, "widgets": sc.count(), "current": Some(sc.id) == s.current_screen, "shared_layer": sc.shared_layer})).collect();
                Ok(ToolOutput::json(&json!({
                    "name": p.name,
                    "file": s.path.as_ref().map(|p| p.to_string_lossy().to_string()),
                    "unsaved_changes": s.dirty,
                    "display": p.display,
                    "theme": p.theme,
                    "export": p.export,
                    "screens": screens,
                    "styles": p.styles.iter().map(|x| json!({"name": x.name, "properties": x.props, "blocks": x.blocks})).collect::<Vec<_>>(),
                    "variables": p.variables.iter().map(|v| json!({"name": v.name, "kind": v.kind, "value": v.value})).collect::<Vec<_>>(),
                    "assets": p.assets.iter().map(|a| json!({"name": a.name, "kind": a.kind, "path": a.path, "glyphs": a.glyphs})).collect::<Vec<_>>(),
                    "components": p.components.iter().map(|c| {
                        let mut v = json!({"name": c.name, "kind": c.root.kind});
                        if c.export_function {
                            v["export_function"] = json!(true);
                        }
                        v
                    }).collect::<Vec<_>>(),
                    "animations": p.animations.iter().map(|a| json!({"name": a.name, "steps": a.steps.len(), "on_screen_load": a.on_screen_load})).collect::<Vec<_>>(),
                    "selection": s.selection.iter().filter_map(|id| p.find(*id).map(|w| w.name.clone())).collect::<Vec<_>>(),
                })))
            }
            "get_catalog" => {
                let cat = registry::catalog_json();
                let kind = opt_str(args, "kind");
                if let Some(k) = kind {
                    let w = cat["widgets"].as_array().and_then(|a| a.iter().find(|w| w["kind"] == k)).ok_or_else(|| format!("unknown widget type `{k}`"))?;
                    return Ok(ToolOutput::json(w));
                }
                let summary = |cat: &Value| -> Vec<Value> {
                    cat["widgets"].as_array().unwrap().iter().map(|w| json!({"kind": w["kind"], "category": w["category"], "description": w["description"], "container": w["container"], "props": w["props"].as_array().map(|p| p.iter().map(|x| x["key"].clone()).collect::<Vec<_>>())})).collect()
                };
                match opt_str(args, "section").unwrap_or("widgets") {
                    // trimmed: widget types only as a summary (full property definitions are one `kind` call away)
                    "all" => Ok(ToolOutput::json(&json!({
                        "widgets": summary(&cat),
                        "style_selector": cat["style_selector"],
                        "parts": cat["parts"],
                        "style_properties": cat["style_properties"],
                        "fonts": cat["fonts"],
                        "enums": cat["enums"],
                        "actions": cat["actions"],
                        "symbols": cat["symbols"],
                        "hint": "widgets are summaries here: get_catalog {kind} returns the full property definitions of one widget type",
                    }))),
                    "style_properties" => Ok(ToolOutput::json(&json!({"selector_format": cat["style_selector"], "parts": cat["parts"], "style_properties": cat["style_properties"], "fonts": cat["fonts"]}))),
                    "enums" => Ok(ToolOutput::json(&cat["enums"])),
                    "actions" => Ok(ToolOutput::json(&json!({"triggers": cat["enums"]["event"], "actions": cat["actions"]}))),
                    _ => {
                        Ok(ToolOutput::json(&json!({"widgets": summary(&cat), "hint": "get_catalog {kind} returns full property definitions; section = style_properties | enums | actions | all", "symbols": cat["symbols"]})))
                    }
                }
            }
            "get_screen" => {
                let (p, _, id) = self.resolve_screen(args)?;
                let sc = p.screen(id).unwrap();
                if opt_str(args, "format") == Some("json") {
                    return Ok(ToolOutput::json(&ops::widget_json(sc, opt_i64(args, "depth").map(|d| d.max(0) as usize))));
                }
                let mut text = format!("screen `{}` on a {}x{} display{}\n", sc.name, p.display.width, p.display.height, if p.display.round { " (round)" } else { "" });
                ops::outline(sc, 0, &mut text);
                Ok(ToolOutput::text(text))
            }
            "get_widget" => {
                let s = self.lock();
                let id = ops::resolve(&s.project, args.get("widget").ok_or("missing `widget`")?)?;
                let depth = opt_i64(args, "depth").unwrap_or(0).max(0) as usize;
                Ok(ToolOutput::json(&ops::widget_json(s.project.find(id).unwrap(), Some(depth))))
            }
            "find_widgets" => {
                let s = self.lock();
                let q = opt_str(args, "query").unwrap_or("").to_lowercase();
                let kind = opt_str(args, "kind");
                let mut out = vec![];
                for sc in &s.project.screens {
                    sc.walk(&mut |w, _| {
                        if kind.map(|k| k == w.kind).unwrap_or(true) {
                            let text = w.prop_str("text").or_else(|| w.prop_str("title")).unwrap_or("").to_lowercase();
                            if q.is_empty() || w.name.to_lowercase().contains(&q) || text.contains(&q) {
                                out.push(json!({"id": w.id, "name": w.name, "kind": w.kind, "screen": sc.name, "text": w.prop_str("text")}));
                            }
                        }
                    });
                }
                Ok(ToolOutput::json(&json!(out)))
            }
            "render_screen" => self.render_screen(args),
            "simulate" => self.simulate(args),
            "validate" => {
                let s = self.lock();
                let issues = validate::validate(&s.project);
                let errors = issues.iter().filter(|i| i.level == validate::Level::Error).count();
                Ok(ToolOutput::json(&json!({"ok": errors == 0, "errors": errors, "issues": issues})))
            }
            "generate_code" => {
                let (p, base, _) = self.resolve_screen(&json!({}))?;
                let (files, warnings) = codegen::generate(&p, base.as_deref())?;
                if let Some(f) = opt_str(args, "file") {
                    let file = files.iter().find(|x| x.path == f).ok_or_else(|| format!("no generated file `{f}`; available: {}", files.iter().map(|x| x.path.as_str()).collect::<Vec<_>>().join(", ")))?;
                    return Ok(ToolOutput::text(file.as_str()));
                }
                Ok(ToolOutput::json(&json!({
                    "files": files.iter().map(|f| json!({"path": f.path, "bytes": f.content.len(), "user_file": !f.overwrite})).collect::<Vec<_>>(),
                    "warnings": warnings,
                    "hint": "pass `file` to read one file"
                })))
            }
            "export_code" => {
                let (p, base, _) = self.resolve_screen(&json!({}))?;
                let out_dir = match opt_str(args, "out_dir") {
                    Some(d) => PathBuf::from(d),
                    None => p.export.resolved_dir(base.as_deref()).ok_or("the project has no file yet: pass an absolute `out_dir`")?,
                };
                let (mut files, mut warnings) = codegen::generate(&p, base.as_deref())?;
                warnings.extend(lvs_core::esphome::adopt_old_layout(&mut files, &out_dir));
                let written = codegen::write_files(&files, &out_dir)?;
                let kept = {
                    let mut s = self.lock();
                    let kept = s.edit("keep ESPHome device name", |p| Ok(lvs_core::esphome::keep_device_name(p)))?;
                    if kept && self.autosave && s.path.is_some() {
                        let _ = s.save();
                    }
                    kept
                };
                if kept {
                    (self.notify)();
                }
                Ok(ToolOutput::json(&json!({"out_dir": out_dir.to_string_lossy(), "files_written": written.len(), "files": written, "warnings": warnings})))
            }
            "export_theme" => {
                let (p, base) = {
                    let s = self.lock();
                    (s.project.clone(), s.project_dir())
                };
                let include_styles = opt_bool(args, "include_styles").unwrap_or(true);
                let bundle = lvs_core::transfer::export_theme_in(&p, base.as_deref(), include_styles)?;
                let text = bundle.to_json()?;
                if let Some(path) = opt_str(args, "path") {
                    let path = PathBuf::from(path);
                    if let Some(parent) = path.parent() {
                        if !parent.as_os_str().is_empty() {
                            lvs_core::vfs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
                        }
                    }
                    lvs_core::vfs::write(&path, text.as_bytes()).map_err(|e| format!("{}: {e}", path.display()))?;
                    Ok(ToolOutput::json(&json!({"path": path.to_string_lossy(), "bytes": text.len()})))
                } else {
                    Ok(ToolOutput::json(&serde_json::from_str::<Value>(&text).map_err(|e| e.to_string())?))
                }
            }
            "export_component" => {
                let (p, base) = {
                    let s = self.lock();
                    (s.project.clone(), s.project_dir())
                };
                let name = str_arg(args, "name")?;
                let bundle = lvs_core::transfer::export_component_in(&p, base.as_deref(), name)?;
                let text = bundle.to_json()?;
                if let Some(path) = opt_str(args, "path") {
                    let path = PathBuf::from(path);
                    if let Some(parent) = path.parent() {
                        if !parent.as_os_str().is_empty() {
                            lvs_core::vfs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
                        }
                    }
                    lvs_core::vfs::write(&path, text.as_bytes()).map_err(|e| format!("{}: {e}", path.display()))?;
                    Ok(ToolOutput::json(&json!({"path": path.to_string_lossy(), "bytes": text.len()})))
                } else {
                    Ok(ToolOutput::json(&serde_json::from_str::<Value>(&text).map_err(|e| e.to_string())?))
                }
            }
            "list_devices" => Ok(ToolOutput::json(&json!(templates::DEVICES.iter().map(|d| json!({"name": d.name, "width": d.width, "height": d.height, "round": d.round})).collect::<Vec<_>>()))),
            "list_boards" => Ok(ToolOutput::json(&json!(lvs_core::boards::BOARDS.iter().map(|b| json!({"id": b.id, "vendor": b.vendor, "name": b.name, "width": b.width, "height": b.height, "hardware": b.hardware.is_some()})).collect::<Vec<_>>()))),
            "get_selection" => {
                let s = self.lock();
                Ok(ToolOutput::json(&json!({
                    "selected": s.selection.iter().filter_map(|id| s.project.find(*id)).map(|w| json!({"id": w.id, "name": w.name, "kind": w.kind})).collect::<Vec<_>>(),
                    "current_screen": s.current_screen.and_then(|i| s.project.screen(i)).map(|x| x.name.clone()),
                })))
            }
            "select" => {
                let mut s = self.lock();
                let id = ops::resolve(&s.project, args.get("widget").ok_or("missing `widget`")?)?;
                s.select(id);
                Ok(ToolOutput::json(&json!({"selected": id})))
            }
            "save_project" => {
                let mut s = self.lock();
                let path = match opt_str(args, "path") {
                    Some(p) => {
                        let pb = PathBuf::from(p);
                        s.save_as(&pb)?;
                        pb
                    }
                    None => s.save()?,
                };
                Ok(ToolOutput::json(&json!({"saved": path.to_string_lossy()})))
            }
            "open_project" => {
                let mut s = self.lock();
                if s.dirty && opt_bool(args, "discard_changes") != Some(true) {
                    return Err("the current project has unsaved changes: save it first or pass discard_changes: true".into());
                }
                let path = PathBuf::from(str_arg(args, "path")?);
                let new = Session::open(&path)?;
                let proj = new.project;
                s.replace_project(proj, Some(path));
                Ok(ToolOutput::json(&json!({"opened": s.project.name, "screens": s.project.screens.len()})))
            }
            "new_project" => {
                let mut s = self.lock();
                if s.dirty && opt_bool(args, "discard_changes") != Some(true) {
                    return Err("the current project has unsaved changes: save it first or pass discard_changes: true".into());
                }
                let name = str_arg(args, "name")?;
                let (w, h) = (opt_i64(args, "width").unwrap_or(480).clamp(8, 8192) as u32, opt_i64(args, "height").unwrap_or(320).clamp(8, 8192) as u32);
                let p = match opt_str(args, "template").unwrap_or("blank") {
                    "thermostat" => {
                        let mut p = templates::thermostat();
                        p.name = name.to_string();
                        p
                    }
                    "printer" => {
                        let mut p = templates::printer();
                        p.name = name.to_string();
                        p
                    }
                    "hello" => templates::hello(name, w, h),
                    _ => templates::blank(name, w, h),
                };
                s.replace_project(p, None);
                Ok(ToolOutput::json(&json!({"created": name})))
            }
            "undo" => {
                let mut s = self.lock();
                match s.undo() {
                    Some(l) => Ok(ToolOutput::text(format!("undid: {l}"))),
                    None => Err("nothing to undo".into()),
                }
            }
            "redo" => {
                let mut s = self.lock();
                match s.redo() {
                    Some(l) => Ok(ToolOutput::text(format!("redid: {l}"))),
                    None => Err("nothing to redo".into()),
                }
            }
            other => Err(format!("tool `{other}` is not implemented")),
        }
    }

    fn frame_to_image(&self, p: &Project, f: &Frame, scale: u32, boxes: &[(String, lvs_sim::Rect)]) -> Value {
        let scale = scale.clamp(1, 4);
        let (w, h) = (f.info.width, f.info.height);
        let mut img = image::RgbaImage::from_raw(w, h, f.rgba.clone()).unwrap_or_else(|| image::RgbaImage::new(w.max(1), h.max(1)));
        if p.display.round {
            let (cx, cy, r) = (w as f32 / 2.0, h as f32 / 2.0, w.min(h) as f32 / 2.0);
            for (x, y, px) in img.enumerate_pixels_mut() {
                let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
                if d > r {
                    *px = image::Rgba([0, 0, 0, 255]);
                }
            }
        }
        if scale > 1 {
            img = image::imageops::resize(&img, w * scale, h * scale, image::imageops::FilterType::Nearest);
        }
        let palette = [[255u8, 64, 64], [64, 160, 255], [255, 200, 40], [80, 220, 120], [220, 90, 255]];
        for (i, (_, r)) in boxes.iter().enumerate() {
            let c = palette[i % palette.len()];
            let (x0, y0) = (r.x.max(0) as u32 * scale, r.y.max(0) as u32 * scale);
            let (x1, y1) = (((r.x + r.w).max(0) as u32 * scale).min(img.width().saturating_sub(1)), ((r.y + r.h).max(0) as u32 * scale).min(img.height().saturating_sub(1)));
            for x in x0..=x1.max(x0) {
                for y in [y0, y1] {
                    if x < img.width() && y < img.height() {
                        img.put_pixel(x, y, image::Rgba([c[0], c[1], c[2], 255]));
                    }
                }
            }
            for y in y0..=y1.max(y0) {
                for x in [x0, x1] {
                    if x < img.width() && y < img.height() {
                        img.put_pixel(x, y, image::Rgba([c[0], c[1], c[2], 255]));
                    }
                }
            }
        }
        let mut png = Vec::new();
        let _ = img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png);
        use base64::Engine as _;
        json!({"type": "image", "data": base64::engine::general_purpose::STANDARD.encode(png), "mimeType": "image/png"})
    }

    fn bounds_json(&self, p: &Project, f: &Frame) -> Vec<Value> {
        f.info
            .rects
            .iter()
            .filter_map(|r| {
                let w = p.find(r.id)?;
                Some(json!({"name": w.name, "id": w.id, "kind": w.kind, "x": r.rect.x, "y": r.rect.y, "w": r.rect.w, "h": r.rect.h, "hidden": r.hidden}))
            })
            .collect()
    }

    fn render_screen(&self, args: &Value) -> Result<ToolOutput, String> {
        let (p, base, id) = self.resolve_screen(args)?;
        let spec = SceneSpec::from_project(&p, base.as_deref(), Some(id), false);
        let warnings = spec.program.warnings.clone();
        let frame = self.sim.render(spec)?;
        let scale = opt_i64(args, "scale").unwrap_or(1).clamp(1, 4) as u32;
        let mut boxes: Vec<(String, lvs_sim::Rect)> = vec![];
        if let Some(h) = args.get("highlight").and_then(|h| h.as_array()) {
            for r in h {
                let wid = ops::resolve(&p, r)?;
                if let Some(wr) = frame.rect_of(wid) {
                    boxes.push((p.find(wid).unwrap().name.clone(), wr.rect));
                }
            }
        } else if opt_bool(args, "annotate") == Some(true) {
            for wr in &frame.info.rects {
                if wr.id != id && !wr.hidden {
                    boxes.push((p.find(wr.id).map(|w| w.name.clone()).unwrap_or_default(), wr.rect));
                }
            }
        }
        let img = self.frame_to_image(&p, &frame, scale, &boxes);
        let logs: Vec<&String> = frame.info.logs.iter().collect();
        let info = json!({
            "screen": p.screen(id).map(|s| s.name.clone()),
            "size": [frame.info.width, frame.info.height],
            "scale": scale,
            "warnings": warnings,
            "runtime_log": logs,
        });
        let mut info = info;
        if opt_bool(args, "include_bounds") != Some(false) {
            info["bounds"] = json!(self.bounds_json(&p, &frame));
        }
        Ok(ToolOutput { content: vec![img, json!({"type": "text", "text": serde_json::to_string(&info).unwrap_or_default()})], is_error: false })
    }

    fn simulate(&self, args: &Value) -> Result<ToolOutput, String> {
        let (p, base, id) = self.resolve_screen(args)?;
        let spec = SceneSpec::from_project(&p, base.as_deref(), Some(id), true);
        let mut latest = self.sim.live_start(spec)?;
        let sim = &self.sim;
        let result = (|| -> Result<(), String> {
            let pump = |latest: &mut Frame, ms: u64| {
                let steps = (ms / 10).max(1);
                for _ in 0..steps {
                    std::thread::sleep(Duration::from_millis(10));
                    if let Some(f) = sim.take_live_frame() {
                        *latest = f;
                    }
                }
            };
            let center = |latest: &Frame, w: &Value| -> Result<(i32, i32), String> {
                let wid = ops::resolve(&p, w)?;
                let r = latest.rect_of(wid).ok_or_else(|| format!("`{}` is not on the screen that is currently shown", p.find(wid).unwrap().name))?;
                Ok((r.rect.x + r.rect.w / 2, r.rect.y + r.rect.h / 2))
            };
            let actions = args.get("actions").and_then(|a| a.as_array()).ok_or("`actions` must be an array")?;
            for (i, a) in actions.iter().enumerate() {
                let ctx = |e: String| format!("action {i}: {e}");
                if let Some(w) = a.get("click") {
                    let (x, y) = center(&latest, w).map_err(ctx)?;
                    sim.pointer(x, y, true);
                    pump(&mut latest, 80);
                    sim.pointer(x, y, false);
                    pump(&mut latest, 150);
                } else if let Some(pt) = a.get("click_at").and_then(|c| c.as_array()) {
                    let (x, y) = (pt.first().and_then(|v| v.as_i64()).unwrap_or(0) as i32, pt.get(1).and_then(|v| v.as_i64()).unwrap_or(0) as i32);
                    sim.pointer(x, y, true);
                    pump(&mut latest, 80);
                    sim.pointer(x, y, false);
                    pump(&mut latest, 150);
                } else if let Some(w) = a.get("long_press") {
                    let (x, y) = center(&latest, w).map_err(ctx)?;
                    sim.pointer(x, y, true);
                    pump(&mut latest, opt_i64(a, "ms").unwrap_or(800).clamp(50, 5000) as u64);
                    sim.pointer(x, y, false);
                    pump(&mut latest, 150);
                } else if let Some(d) = a.get("drag") {
                    let pt = |k: &str| -> (i32, i32) {
                        let a = d.get(k).and_then(|c| c.as_array());
                        (a.and_then(|a| a.first()).and_then(|v| v.as_i64()).unwrap_or(0) as i32, a.and_then(|a| a.get(1)).and_then(|v| v.as_i64()).unwrap_or(0) as i32)
                    };
                    let (f, t) = (pt("from"), pt("to"));
                    let ms = opt_i64(d, "ms").unwrap_or(300).clamp(50, 5000) as u64;
                    let steps = (ms / 20).max(2);
                    sim.pointer(f.0, f.1, true);
                    pump(&mut latest, 40);
                    for s in 1..=steps {
                        let x = f.0 + ((t.0 - f.0) as i64 * s as i64 / steps as i64) as i32;
                        let y = f.1 + ((t.1 - f.1) as i64 * s as i64 / steps as i64) as i32;
                        sim.pointer(x, y, true);
                        pump(&mut latest, 20);
                    }
                    sim.pointer(t.0, t.1, false);
                    pump(&mut latest, 150);
                } else if let Some(ms) = a.get("wait").and_then(|m| m.as_i64()) {
                    pump(&mut latest, ms.clamp(0, 10000) as u64);
                } else {
                    return Err(format!("action {i}: expected one of click, click_at, long_press, drag, wait"));
                }
            }
            pump(&mut latest, opt_i64(args, "settle_ms").unwrap_or(400).clamp(0, 10000) as u64);
            Ok(())
        })();
        self.sim.live_stop();
        result?;
        let active = latest.info.active_screen.and_then(|i| p.screen(i)).map(|s| s.name.clone());
        let img = self.frame_to_image(&p, &latest, opt_i64(args, "scale").unwrap_or(1) as u32, &[]);
        let mut info = json!({"active_screen": active, "runtime_log": latest.info.logs});
        if opt_bool(args, "include_bounds") != Some(false) {
            info["bounds"] = json!(self.bounds_json(&p, &latest));
        }
        Ok(ToolOutput { content: vec![img, json!({"type": "text", "text": serde_json::to_string(&info).unwrap_or_default()})], is_error: false })
    }
}

// ---------------------------------------------------------------------------------------------
// Transports
// ---------------------------------------------------------------------------------------------

/// Serve JSON-RPC over stdio (newline delimited), as MCP clients expect for local servers.
pub fn serve_stdio(server: &McpServer) {
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(msg) => server.handle(msg),
            Err(e) => Some(json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": format!("parse error: {e}")}})),
        };
        if let Some(r) = reply {
            let mut out = stdout.lock();
            let _ = writeln!(out, "{}", r);
            let _ = out.flush();
        }
    }
}

pub struct HttpHandle {
    server: Arc<tiny_http::Server>,
    pub port: u16,
}

impl HttpHandle {
    pub fn stop(&self) {
        self.server.unblock();
    }
}

fn host_is_local(h: &str) -> bool {
    let host = h.trim().trim_start_matches("http://").trim_start_matches("https://");
    let host = host.split('/').next().unwrap_or("");
    let name = if let Some(rest) = host.strip_prefix('[') { rest.split(']').next().unwrap_or("") } else { host.split(':').next().unwrap_or("") };
    matches!(name, "localhost" | "127.0.0.1" | "::1")
}

/// Serve MCP over HTTP (JSON responses) on 127.0.0.1. Requests with a non-local `Host` or
/// `Origin` header are rejected to defend against DNS-rebinding and cross-site requests.
pub fn serve_http(server: Arc<McpServer>, port: u16) -> Result<HttpHandle, String> {
    let http = tiny_http::Server::http(("127.0.0.1", port)).map_err(|e| format!("cannot listen on 127.0.0.1:{port}: {e}"))?;
    let actual = http.server_addr().to_ip().map(|a| a.port()).unwrap_or(port);
    let http = Arc::new(http);
    let h2 = http.clone();
    std::thread::spawn(move || {
        for mut req in h2.incoming_requests() {
            let header = |name: &str| req.headers().iter().find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(name)).map(|h| h.value.as_str().to_string());
            let json_hdr = || tiny_http::Header::from_bytes(&b"Content-Type"[..], &b"application/json"[..]).unwrap();
            if let Some(host) = header("host") {
                if !host_is_local(&host) {
                    let _ = req.respond(tiny_http::Response::from_string("forbidden host").with_status_code(403));
                    continue;
                }
            }
            if let Some(origin) = header("origin") {
                if !host_is_local(&origin) {
                    let _ = req.respond(tiny_http::Response::from_string("forbidden origin").with_status_code(403));
                    continue;
                }
            }
            let path = req.url().split('?').next().unwrap_or("/").to_string();
            match (req.method(), path.as_str()) {
                (tiny_http::Method::Get, "/health") => {
                    let _ = req.respond(tiny_http::Response::from_string("ok"));
                }
                (tiny_http::Method::Post, "/mcp") | (tiny_http::Method::Post, "/") => {
                    let mut body = String::new();
                    let _ = req.as_reader().read_to_string(&mut body);
                    match serde_json::from_str::<Value>(&body) {
                        Ok(msg) => match server.handle(msg) {
                            Some(r) => {
                                let _ = req.respond(tiny_http::Response::from_string(r.to_string()).with_header(json_hdr()));
                            }
                            None => {
                                let _ = req.respond(tiny_http::Response::from_string("").with_status_code(202));
                            }
                        },
                        Err(e) => {
                            let r = json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": format!("parse error: {e}")}});
                            let _ = req.respond(tiny_http::Response::from_string(r.to_string()).with_header(json_hdr()).with_status_code(400));
                        }
                    }
                }
                (tiny_http::Method::Delete, "/mcp") => {
                    let _ = req.respond(tiny_http::Response::from_string("").with_status_code(200));
                }
                _ => {
                    let _ = req.respond(tiny_http::Response::from_string("LV Studio MCP endpoint: POST /mcp").with_status_code(405));
                }
            }
        }
    });
    Ok(HttpHandle { server: http, port: actual })
}

/// Convenience used by the CLI: open (or create) a project and wrap it in a session.
pub fn session_for(path: Option<&Path>) -> Result<Arc<Mutex<Session>>, String> {
    let s = match path {
        Some(p) if p.exists() => Session::open(p)?,
        Some(p) => {
            let mut s = Session::new(templates::blank(&p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "Untitled".into()), 480, 320));
            s.path = Some(p.to_path_buf());
            s
        }
        None => Session::new(templates::blank("Untitled", 480, 320)),
    };
    Ok(Arc::new(Mutex::new(s)))
}
