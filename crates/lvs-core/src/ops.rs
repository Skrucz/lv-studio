//! Editing operations on a [`Project`]. Both the GUI and the MCP server go through these so
//! that every client gets identical validation and defaults.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use serde_json::{json, Value};

use crate::model::*;
use crate::registry::{self, can_contain, widget_def, PropKind};

pub type Res<T> = Result<T, String>;

// ---------------------------------------------------------------------------------------------
// Names
// ---------------------------------------------------------------------------------------------

pub fn is_c_ident(s: &str) -> bool {
    let mut ch = s.chars();
    match ch.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' => {}
        _ => return false,
    }
    ch.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

pub fn sanitize_name(s: &str) -> String {
    let mut out: String = s
        .trim()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' })
        .collect();
    while out.contains("__") {
        out = out.replace("__", "_");
    }
    let out = out.trim_matches('_').to_string();
    if out.is_empty() {
        return "item".into();
    }
    if out.chars().next().unwrap().is_ascii_digit() {
        return format!("n{out}");
    }
    out
}

/// All widget / screen / component names currently in use.
pub fn used_names(p: &Project) -> HashSet<String> {
    let mut set = HashSet::new();
    for s in &p.screens {
        s.walk(&mut |w, _| {
            set.insert(w.name.clone());
        });
    }
    for c in &p.components {
        set.insert(c.name.clone());
        c.root.walk(&mut |w, _| {
            set.insert(w.name.clone());
        });
    }
    set
}

pub fn unique_name(p: &Project, base: &str) -> String {
    unique_name_ex(p, base, &HashSet::new())
}

/// Like [`unique_name`] but also avoids `extra` (names of widgets not yet inserted).
pub fn unique_name_ex(p: &Project, base: &str, extra: &HashSet<String>) -> String {
    let mut used = used_names(p);
    used.extend(extra.iter().cloned());
    let base = sanitize_name(base);
    if !used.contains(&base) {
        return base;
    }
    let stem = base.trim_end_matches(|c: char| c.is_ascii_digit()).trim_end_matches('_').to_string();
    let stem = if stem.is_empty() { base.clone() } else { stem };
    for i in 1.. {
        let n = format!("{stem}{i}");
        if !used.contains(&n) {
            return n;
        }
    }
    unreachable!()
}

// ---------------------------------------------------------------------------------------------
// Creation
// ---------------------------------------------------------------------------------------------

/// A fresh widget of `kind` with registry defaults filled in. Children defined by
/// `default_children` are created as well.
pub fn make_widget(p: &mut Project, kind: &str) -> Res<Widget> {
    make_widget_ex(p, kind, &mut HashSet::new())
}

fn make_widget_ex(p: &mut Project, kind: &str, taken: &mut HashSet<String>) -> Res<Widget> {
    let def = widget_def(kind).ok_or_else(|| format!("unknown widget type `{kind}`"))?;
    let id = p.alloc_id();
    let name = unique_name_ex(p, def.kind, taken);
    taken.insert(name.clone());
    let mut w = Widget::new(id, name, kind);
    for pr in &def.props {
        w.props.insert(pr.key.to_string(), pr.default_value());
    }
    w.w = if def.default_w > 0 { Dim::Px(def.default_w) } else { Dim::Content };
    w.h = if def.default_h > 0 { Dim::Px(def.default_h) } else { Dim::Content };
    match kind {
        "screen" => {
            w.w = Dim::Px(p.display.width as i32);
            w.h = Dim::Px(p.display.height as i32);
        }
        "list" => {
            // lists lay themselves out vertically
        }
        "tab" => {
            let n = used_names(p).iter().filter(|n| n.starts_with("tab")).count();
            w.props.insert("title".into(), json!(format!("Tab {}", n + 1)));
        }
        "tile" => {}
        // where LVGL puts these when created; stored explicitly so x / y mean what they say
        "keyboard" => w.align = "bottom_mid".into(),
        "msgbox" => w.align = "center".into(),
        _ => {}
    }
    for (i, ck) in def.default_children.iter().enumerate() {
        let mut c = make_widget_ex(p, ck, taken)?;
        match *ck {
            "tile" => {
                c.props.insert("col".into(), json!(i));
                c.props.insert("row".into(), json!(0));
            }
            "tab" => {
                c.props.insert("title".into(), json!(format!("Tab {}", i + 1)));
            }
            "list_button" => {
                c.props.insert("text".into(), json!(format!("Item {}", i)));
            }
            _ => {}
        }
        w.children.push(c);
    }
    Ok(w)
}

pub fn add_screen(p: &mut Project, name: Option<&str>) -> Res<Id> {
    let mut w = make_widget(p, "screen")?;
    let base = name.unwrap_or("screen");
    w.name = unique_name(p, base);
    let id = w.id;
    // the shared layer stays last, so the first screen is always one that can be loaded
    let at = p.screens.iter().position(|s| s.shared_layer).unwrap_or(p.screens.len());
    p.screens.insert(at, w);
    Ok(id)
}

/// Add the shared layer: a screen-like root drawn on top of every screen. A project has at most one.
pub fn add_shared_layer(p: &mut Project) -> Res<Id> {
    if let Some(s) = p.shared_layer() {
        return Err(format!("the project already has a shared layer, `{}`", s.name));
    }
    let mut w = make_widget(p, "screen")?;
    w.name = unique_name(p, "shared_layer");
    w.shared_layer = true;
    let id = w.id;
    p.screens.push(w);
    Ok(id)
}

/// Add a widget of `kind` below `parent`. When `index` is `None` it is appended.
pub fn add_widget(p: &mut Project, parent: Id, kind: &str, index: Option<usize>) -> Res<Id> {
    let pk = p.find(parent).ok_or_else(|| format!("no widget with id {parent}"))?.kind.clone();
    if !can_contain(&pk, kind) {
        return Err(format!("a `{pk}` cannot contain a `{kind}`"));
    }
    let w = make_widget(p, kind)?;
    let id = w.id;
    insert_widget(p, parent, w, index)?;
    Ok(id)
}

pub fn insert_widget(p: &mut Project, parent: Id, w: Widget, index: Option<usize>) -> Res<()> {
    let par = p.find_mut(parent).ok_or_else(|| format!("no widget with id {parent}"))?;
    if par.component.is_some() {
        return Err("cannot add children to a component instance; detach it first".into());
    }
    let i = index.unwrap_or(par.children.len()).min(par.children.len());
    par.children.insert(i, w);
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Removal / moving / duplication
// ---------------------------------------------------------------------------------------------

pub fn remove_widget(p: &mut Project, id: Id) -> Res<Widget> {
    if let Some(pos) = p.screens.iter().position(|s| s.id == id) {
        return Ok(p.screens.remove(pos));
    }
    fn rec(w: &mut Widget, id: Id) -> Option<Widget> {
        if let Some(pos) = w.children.iter().position(|c| c.id == id) {
            return Some(w.children.remove(pos));
        }
        w.children.iter_mut().find_map(|c| rec(c, id))
    }
    for s in p.screens.iter_mut() {
        if let Some(w) = rec(s, id) {
            return Ok(w);
        }
    }
    for c in p.components.iter_mut() {
        if let Some(w) = rec(&mut c.root, id) {
            return Ok(w);
        }
    }
    Err(format!("no widget with id {id}"))
}

pub fn move_widget(p: &mut Project, id: Id, new_parent: Id, index: Option<usize>) -> Res<()> {
    if id == new_parent {
        return Err("cannot move a widget into itself".into());
    }
    let w = p.find(id).ok_or_else(|| format!("no widget with id {id}"))?;
    if w.find(new_parent).is_some() {
        return Err("cannot move a widget into its own descendant".into());
    }
    let wk = w.kind.clone();
    let pk = p.find(new_parent).ok_or_else(|| format!("no widget with id {new_parent}"))?.kind.clone();
    if !can_contain(&pk, &wk) {
        return Err(format!("a `{pk}` cannot contain a `{wk}`"));
    }
    // Adjust the index if moving inside the same parent downwards.
    let mut index = index;
    if let (Some(old_parent), Some(i)) = (p.parent_of(id), index) {
        if old_parent == new_parent {
            let old_i = p.find(old_parent).unwrap().children.iter().position(|c| c.id == id).unwrap();
            if old_i < i {
                index = Some(i - 1);
            }
        }
    }
    let w = remove_widget(p, id)?;
    insert_widget(p, new_parent, w, index)
}

/// Re-order a widget among its siblings (`delta` -1 = backwards in z-order).
pub fn reorder(p: &mut Project, id: Id, delta: i32) -> Res<()> {
    let parent = p.parent_of(id).ok_or("widget has no parent")?;
    let par = p.find_mut(parent).unwrap();
    let pos = par.children.iter().position(|c| c.id == id).unwrap() as i32;
    let np = (pos + delta).clamp(0, par.children.len() as i32 - 1);
    if np != pos {
        let w = par.children.remove(pos as usize);
        par.children.insert(np as usize, w);
    }
    Ok(())
}

fn reassign_ids(p: &mut Project, w: &mut Widget, rename: &mut HashSet<String>) {
    w.id = p.alloc_id();
    let base = w.name.clone();
    // unique against both the project and names handed out in this copy
    let mut n = unique_name(p, &base);
    while rename.contains(&n) {
        n = format!("{n}_");
    }
    rename.insert(n.clone());
    w.name = n;
    for c in w.children.iter_mut() {
        reassign_ids(p, c, rename);
    }
}

/// A deep copy of `w` with fresh ids and unique names (not inserted anywhere).
pub fn fresh_copy(p: &mut Project, w: &Widget) -> Widget {
    let mut copy = w.clone();
    let mut taken = HashSet::new();
    reassign_ids(p, &mut copy, &mut taken);
    copy
}

pub fn duplicate_widget(p: &mut Project, id: Id) -> Res<Id> {
    if p.shared_layer().is_some_and(|s| s.id == id) {
        return Err("a project has only one shared layer".into());
    }
    let src = p.find(id).ok_or_else(|| format!("no widget with id {id}"))?.clone();
    let mut copy = src;
    let mut taken = HashSet::new();
    reassign_ids(p, &mut copy, &mut taken);
    let new_id = copy.id;
    if p.screens.iter().any(|s| s.id == id) {
        copy.name = unique_name(p, &format!("{}_copy", copy.name));
        let pos = p.screens.iter().position(|s| s.id == id).unwrap();
        p.screens.insert(pos + 1, copy);
        return Ok(new_id);
    }
    let parent = p.parent_of(id).ok_or("widget has no parent")?;
    let idx = p.find(parent).unwrap().children.iter().position(|c| c.id == id).unwrap() + 1;
    if copy.component.is_none() {
        copy.x += 12;
        copy.y += 12;
    }
    insert_widget(p, parent, copy, Some(idx))?;
    Ok(new_id)
}

// ---------------------------------------------------------------------------------------------
// Rename + reference maintenance
// ---------------------------------------------------------------------------------------------

pub fn rename_widget(p: &mut Project, id: Id, new_name: &str) -> Res<()> {
    let new_name = new_name.trim();
    if !is_c_ident(new_name) {
        return Err(format!("`{new_name}` is not a valid C identifier"));
    }
    let old = p.find(id).ok_or_else(|| format!("no widget with id {id}"))?.name.clone();
    if old == new_name {
        return Ok(());
    }
    if used_names(p).contains(new_name) {
        return Err(format!("the name `{new_name}` is already used"));
    }
    p.find_mut(id).unwrap().name = new_name.to_string();
    rename_refs(p, &old, new_name);
    Ok(())
}

/// Update every reference (events, animations, widget links) to a renamed widget / screen.
pub fn rename_refs(p: &mut Project, old: &str, new: &str) {
    fn fix(w: &mut Widget, old: &str, new: &str) {
        for e in w.events.iter_mut() {
            if let Some(def) = registry::action_def(&e.action) {
                for a in &def.args {
                    if matches!(a.kind, PropKind::Widget | PropKind::Screen) {
                        if let Some(Value::String(s)) = e.args.get_mut(a.key) {
                            if s == old {
                                *s = new.to_string();
                            }
                        }
                    }
                }
            }
        }
        if let Some(Value::String(s)) = w.props.get_mut("textarea") {
            if s == old {
                *s = new.to_string();
            }
        }
        if w.current_on == old {
            w.current_on = new.to_string();
        }
        for c in w.children.iter_mut() {
            fix(c, old, new);
        }
    }
    for s in p.screens.iter_mut() {
        fix(s, old, new);
    }
    for c in p.components.iter_mut() {
        fix(&mut c.root, old, new);
    }
    if p.export.esphome_offline_screen == old {
        p.export.esphome_offline_screen = new.to_string();
    }
    for a in p.animations.iter_mut() {
        if a.on_screen_load == old {
            a.on_screen_load = new.to_string();
        }
        for st in a.steps.iter_mut() {
            if st.target == old {
                st.target = new.to_string();
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Selectors  (`part[:state[+state]]`)
// ---------------------------------------------------------------------------------------------

pub fn parse_selector(sel: &str) -> (String, Vec<String>) {
    let mut it = sel.splitn(2, ':');
    let part = it.next().unwrap_or("main").trim();
    let part = if part.is_empty() { "main" } else { part };
    let states = it
        .next()
        .map(|s| s.split('+').map(|x| x.trim().to_string()).filter(|x| !x.is_empty() && x != "default").collect())
        .unwrap_or_default();
    (part.to_string(), states)
}

pub fn make_selector(part: &str, states: &[String]) -> String {
    if states.is_empty() {
        part.to_string()
    } else {
        format!("{}:{}", part, states.join("+"))
    }
}

/// Check a style selector (`part[:state[+state]]`) against the registry's parts and states,
/// returning its canonical spelling (`default` is dropped, spaces trimmed).
pub fn validate_selector(sel: &str) -> Res<String> {
    let (part, states) = parse_selector(sel);
    if !registry::PARTS.iter().any(|(k, _)| *k == part) {
        return Err(format!("unknown part `{part}`"));
    }
    let def = registry::enum_def("state").ok_or("the state enum is missing")?;
    for st in &states {
        if st == "default" || !def.items.iter().any(|(v, _)| v == st) {
            let all: Vec<&str> = def.items.iter().map(|(v, _)| *v).filter(|v| *v != "default").collect();
            return Err(format!("unknown state `{st}`; expected one of: {}", all.join(", ")));
        }
    }
    Ok(make_selector(&part, &states))
}

// ---------------------------------------------------------------------------------------------
// Style editing
// ---------------------------------------------------------------------------------------------

pub fn set_local_style(w: &mut Widget, selector: &str, key: &str, value: Option<Value>) -> Res<()> {
    registry::style_prop(key).ok_or_else(|| format!("unknown style property `{key}`"))?;
    let selector = validate_selector(selector)?;
    match value {
        Some(v) => {
            w.styles.entry(selector).or_default().insert(key.to_string(), v);
        }
        None => {
            if let Some(m) = w.styles.get_mut(&selector) {
                m.remove(key);
                if m.is_empty() {
                    w.styles.remove(&selector);
                }
            }
        }
    }
    Ok(())
}

/// Replace one block of a shared style. `selector` may be `main` (updates `props`) or any other
/// canonical selector (writes/removes `blocks[selector]`); an empty block is removed.
pub fn update_style_block(p: &mut Project, style_id: Id, selector: &str, props: Props) -> Res<()> {
    let selector = validate_selector(selector)?;
    if let Some(k) = props.keys().find(|k| registry::style_prop(k).is_none()) {
        return Err(format!("unknown style property `{k}`"));
    }
    let s = p.styles.iter_mut().find(|s| s.id == style_id).ok_or_else(|| format!("no style with id {style_id}"))?;
    s.set_block(&selector, props);
    Ok(())
}

/// Canonical selectors a shared style touches when applied with `selector`: the selectors of the
/// blocks `resolved_blocks` actually emits (base, states and parts). A multi-block style with an
/// empty base emits nothing under the reference selector, so a local block there is not covered.
pub fn style_covered_selectors(sd: &StyleDef, selector: &str) -> Res<Vec<String>> {
    let sel = validate_selector(selector)?;
    let covered: BTreeSet<String> = sd.resolved_blocks(&sel).into_iter().map(|b| b.selector).collect();
    Ok(covered.into_iter().collect())
}

/// Remove the widget-local style entries for the given covered selectors, returning the removed
/// canonical selectors in sorted order.
pub fn clear_style_overrides(w: &mut Widget, covered: &[String]) -> Vec<String> {
    let mut removed: Vec<String> = covered.iter().filter(|s| w.styles.contains_key(*s)).cloned().collect();
    removed.sort();
    removed.dedup();
    for s in &removed {
        w.styles.remove(s);
    }
    removed
}

/// Apply a shared style to a widget and remove widget-local style entries for every selector the
/// style applies (`resolved_blocks`), so the shared style actually takes effect.
/// Returns the removed local selectors in canonical order.
pub fn apply_style(p: &mut Project, widget_id: Id, style: &str, selector: &str) -> Res<Vec<String>> {
    let sd = p.style(style).ok_or_else(|| format!("no style named `{style}`"))?.clone();
    let covered = style_covered_selectors(&sd, selector)?;
    let sel = validate_selector(selector)?;
    let w = p.find_mut(widget_id).ok_or_else(|| format!("no widget with id {widget_id}"))?;
    if !w.style_refs.iter().any(|r| r.style == style && r.selector == sel) {
        w.style_refs.push(StyleRef { style: style.to_string(), selector: sel });
    }
    Ok(clear_style_overrides(w, &covered))
}

/// Create a shared style from all of a widget's local style blocks (`main` -> `props`, other
/// selectors -> `blocks`), clear the local styles and apply the new style with selector `main`.
/// Returns the final (sanitized) style name.
pub fn style_from_widget(p: &mut Project, widget_id: Id, name: &str) -> Res<String> {
    let w = p.find(widget_id).ok_or_else(|| format!("no widget with id {widget_id}"))?;
    for (sel, props) in &w.styles {
        validate_selector(sel)?;
        if let Some(k) = props.keys().find(|k| registry::style_prop(k).is_none()) {
            return Err(format!("unknown style property `{k}`"));
        }
    }
    let id = add_style(p, name)?;
    let final_name = p.styles.iter().find(|s| s.id == id).map(|s| s.name.clone()).ok_or("the new style disappeared")?;
    let local = std::mem::take(&mut p.find_mut(widget_id).unwrap().styles);
    for (sel, props) in local {
        update_style_block(p, id, &sel, props)?;
    }
    p.find_mut(widget_id).unwrap().style_refs.push(StyleRef { style: final_name.clone(), selector: "main".into() });
    Ok(final_name)
}

// ---------------------------------------------------------------------------------------------
// JSON patching (MCP)
// ---------------------------------------------------------------------------------------------

fn as_dim(v: &Value) -> Res<Dim> {
    match v {
        Value::Number(n) => Ok(Dim::Px(n.as_f64().unwrap_or(0.0).round() as i32)),
        Value::String(s) => Dim::parse(s).ok_or_else(|| format!("bad dimension `{s}` (use 120, \"50%\" or \"content\")")),
        _ => Err("dimension must be a number or string".into()),
    }
}

fn as_i32(v: &Value, what: &str) -> Res<i32> {
    v.as_f64().map(|f| f.round() as i32).ok_or_else(|| format!("`{what}` must be a number"))
}

/// Validate and normalise a widget prop value against its registry definition.
pub fn coerce_prop(kind: &PropKind, v: &Value) -> Res<Value> {
    Ok(match kind {
        PropKind::Int { min, max } => {
            let n = match v {
                Value::Number(n) => n.as_f64().unwrap_or(0.0),
                Value::String(s) => s.trim().parse::<f64>().map_err(|_| format!("`{s}` is not a number"))?,
                Value::Bool(b) => *b as i64 as f64,
                _ => return Err("expected an integer".into()),
            };
            json!((n.round() as i64).clamp(*min, *max))
        }
        PropKind::Float { min, max } => {
            let n = v.as_f64().ok_or("expected a number")?;
            json!(n.clamp(*min, *max))
        }
        PropKind::Bool => match v {
            Value::Bool(b) => json!(b),
            Value::Number(n) => json!(n.as_f64().unwrap_or(0.0) != 0.0),
            Value::String(s) => json!(matches!(s.to_lowercase().as_str(), "true" | "1" | "yes" | "on")),
            _ => return Err("expected a boolean".into()),
        },
        PropKind::Text | PropKind::Multiline => match v {
            // `{wifi}` style symbol tokens become the LVGL symbol glyphs
            Value::String(s) => json!(crate::palette::tokens_to_symbols(s)),
            Value::Number(n) => json!(n.to_string()),
            Value::Null => json!(""),
            _ => return Err("expected a string".into()),
        },
        PropKind::Image | PropKind::Font | PropKind::Screen | PropKind::Widget | PropKind::Variable | PropKind::Animation => match v {
            Value::String(s) => json!(crate::palette::tokens_to_symbols(s)),
            Value::Number(n) => json!(n.to_string()),
            Value::Null => json!(""),
            _ => return Err("expected a string".into()),
        },
        PropKind::Color => {
            let s = v.as_str().ok_or("expected a color string like \"#2196F3\"")?;
            let c = crate::palette::parse_color(s).ok_or_else(|| format!("`{s}` is not a valid color"))?;
            json!(crate::palette::color_to_hex(c))
        }
        PropKind::Enum(e) => {
            let s = v.as_str().ok_or("expected a string")?.to_lowercase().replace([' ', '-'], "_");
            let def = registry::enum_def(e).ok_or("unknown enum")?;
            if def.items.iter().any(|(val, _)| *val == s) {
                json!(s)
            } else {
                let all: Vec<&str> = def.items.iter().map(|(v, _)| *v).collect();
                return Err(format!("`{s}` is not valid here; expected one of: {}", all.join(", ")));
            }
        }
        PropKind::Flags(e) => {
            let def = registry::enum_def(e).ok_or("unknown enum")?;
            let arr: Vec<String> = match v {
                Value::Array(a) => a.iter().filter_map(|x| x.as_str().map(|s| s.to_lowercase())).collect(),
                Value::String(s) => s.split(['|', ',']).map(|x| x.trim().to_lowercase()).filter(|x| !x.is_empty()).collect(),
                _ => return Err("expected an array of strings".into()),
            };
            for a in &arr {
                if !def.items.iter().any(|(val, _)| val == a) {
                    let all: Vec<&str> = def.items.iter().map(|(v, _)| *v).collect();
                    return Err(format!("`{a}` is not valid here; expected any of: {}", all.join(", ")));
                }
            }
            json!(arr)
        }
        PropKind::Json => v.clone(),
    })
}

/// Apply a JSON patch to a widget. Recognised keys:
/// `name`, `x`, `y`, `w`/`width`, `h`/`height`, `align`, `props`, `style`, `style_refs`,
/// `flags`, `states`, `layout`, `cell`, `locked`, `editor_hidden`, `note`, `home_assistant_action`.
pub fn patch_widget(p: &mut Project, id: Id, patch: &Value) -> Res<Vec<String>> {
    let obj = patch.as_object().ok_or("patch must be a JSON object")?;
    let mut warnings = vec![];
    // rename first so later errors do not lose it
    if let Some(n) = obj.get("name").and_then(|v| v.as_str()) {
        rename_widget(p, id, n)?;
    }
    let kind = p.find(id).ok_or_else(|| format!("no widget with id {id}"))?.kind.clone();
    let def = widget_def(&kind);
    let known_style: Vec<&str> = registry::style_props().iter().map(|s| s.key).collect();
    let component_names: Vec<String> = p.components.iter().map(|c| c.name.clone()).collect();
    let page_names: Vec<String> = p.pages().map(|s| s.name.clone()).collect();
    let w = p.find_mut(id).unwrap();

    for (k, v) in obj {
        match k.as_str() {
            "name" | "id" | "kind" | "children" => {}
            "x" => w.x = as_i32(v, "x")?,
            "y" => w.y = as_i32(v, "y")?,
            "w" | "width" => w.w = as_dim(v)?,
            "h" | "height" => w.h = as_dim(v)?,
            "size" => {
                let a = v.as_array().filter(|a| a.len() == 2).ok_or("size must be [w, h]")?;
                w.w = as_dim(&a[0])?;
                w.h = as_dim(&a[1])?;
            }
            "pos" => {
                let a = v.as_array().filter(|a| a.len() == 2).ok_or("pos must be [x, y]")?;
                w.x = as_i32(&a[0], "x")?;
                w.y = as_i32(&a[1], "y")?;
            }
            "align" => {
                let c = coerce_prop(&PropKind::Enum("align"), v)?;
                w.align = c.as_str().unwrap().to_string();
            }
            "props" => {
                let m = v.as_object().ok_or("props must be an object")?;
                for (pk, pv) in m {
                    let pdef = def.and_then(|d| d.prop(pk)).ok_or_else(|| {
                        let keys: Vec<&str> = def.map(|d| d.props.iter().map(|p| p.key).collect()).unwrap_or_default();
                        format!("`{kind}` has no property `{pk}` (available: {})", keys.join(", "))
                    })?;
                    w.props.insert(pk.clone(), coerce_prop(&pdef.kind, pv)?);
                }
            }
            "style" => {
                // { "main": {bg_color: "#fff"}, "main:pressed": {...} } or flat {bg_color: ...} for main
                let m = v.as_object().ok_or("style must be an object")?;
                for (sk, sv) in m {
                    if known_style.contains(&sk.as_str()) {
                        let sp = registry::style_prop(sk).unwrap();
                        if sv.is_null() {
                            set_local_style(w, "main", sk, None)?;
                        } else {
                            set_local_style(w, "main", sk, Some(coerce_prop(&sp.kind, sv)?))?;
                        }
                    } else {
                        let sel = validate_selector(sk)?;
                        let inner = sv.as_object().ok_or_else(|| format!("`{sk}` is neither a style property nor a selector object"))?;
                        for (pk, pv) in inner {
                            let sp = registry::style_prop(pk).ok_or_else(|| format!("unknown style property `{pk}`"))?;
                            if pv.is_null() {
                                set_local_style(w, &sel, pk, None)?;
                            } else {
                                set_local_style(w, &sel, pk, Some(coerce_prop(&sp.kind, pv)?))?;
                            }
                        }
                    }
                }
            }
            "style_refs" => {
                let mut refs: Vec<StyleRef> = serde_json::from_value(v.clone()).map_err(|e| format!("style_refs: {e}"))?;
                for r in &mut refs {
                    r.selector = validate_selector(&r.selector)?;
                }
                w.style_refs = refs;
            }
            "flags" => {
                let m = v.as_object().ok_or("flags must be an object of {flag: bool}")?;
                for (fk, fv) in m {
                    if !registry::enum_def("flag").unwrap().items.iter().any(|(n, _)| n == fk) {
                        return Err(format!("unknown flag `{fk}`"));
                    }
                    match fv {
                        Value::Bool(b) => {
                            w.flags.insert(fk.clone(), *b);
                        }
                        Value::Null => {
                            w.flags.remove(fk);
                        }
                        _ => return Err("flag values must be booleans".into()),
                    }
                }
            }
            "states" => {
                let c = coerce_prop(&PropKind::Flags("state"), v)?;
                w.states = serde_json::from_value(c).unwrap_or_default();
            }
            "layout" => {
                let mut l = w.layout.clone();
                let m = v.as_object().ok_or("layout must be an object")?;
                for (lk, lv) in m {
                    match lk.as_str() {
                        "kind" => l.kind = coerce_prop(&PropKind::Enum("layout_kind"), lv)?.as_str().unwrap().into(),
                        "flow" => l.flow = coerce_prop(&PropKind::Enum("flex_flow"), lv)?.as_str().unwrap().into(),
                        "main" => l.main = coerce_prop(&PropKind::Enum("flex_align"), lv)?.as_str().unwrap().into(),
                        "cross" => l.cross = coerce_prop(&PropKind::Enum("flex_cross"), lv)?.as_str().unwrap().into(),
                        "track" => l.track = coerce_prop(&PropKind::Enum("flex_track"), lv)?.as_str().unwrap().into(),
                        "grid_col_align" => l.grid_col_align = coerce_prop(&PropKind::Enum("grid_align"), lv)?.as_str().unwrap().into(),
                        "grid_row_align" => l.grid_row_align = coerce_prop(&PropKind::Enum("grid_align"), lv)?.as_str().unwrap().into(),
                        "cols" => l.cols = serde_json::from_value(lv.clone()).map_err(|e| format!("cols: {e}"))?,
                        "rows" => l.rows = serde_json::from_value(lv.clone()).map_err(|e| format!("rows: {e}"))?,
                        other => return Err(format!("unknown layout key `{other}`")),
                    }
                }
                w.layout = l;
            }
            "cell" => {
                let mut c = w.cell.clone();
                let m = v.as_object().ok_or("cell must be an object")?;
                for (ck, cv) in m {
                    match ck.as_str() {
                        "grow" => c.grow = cv.as_u64().unwrap_or(0).min(255) as u8,
                        "col" => c.col = as_i32(cv, "col")?,
                        "row" => c.row = as_i32(cv, "row")?,
                        "col_span" => c.col_span = as_i32(cv, "col_span")?.max(1),
                        "row_span" => c.row_span = as_i32(cv, "row_span")?.max(1),
                        "x_align" => c.x_align = coerce_prop(&PropKind::Enum("grid_align"), cv)?.as_str().unwrap().into(),
                        "y_align" => c.y_align = coerce_prop(&PropKind::Enum("grid_align"), cv)?.as_str().unwrap().into(),
                        other => return Err(format!("unknown cell key `{other}`")),
                    }
                }
                w.cell = c;
            }
            "hide_shared_layer" => {
                if w.kind != "screen" || w.shared_layer {
                    return Err("hide_shared_layer is a setting of ordinary screens".into());
                }
                w.hide_shared_layer = v.as_bool().ok_or("hide_shared_layer must be a boolean")?;
            }
            "current_on" => {
                let n = v.as_str().ok_or("current_on must be a screen name, or empty")?;
                if !n.is_empty() && !page_names.iter().any(|s| s == n) {
                    return Err(format!("no screen named `{n}`"));
                }
                w.current_on = n.to_string();
            }
            "locked" => w.locked = v.as_bool().unwrap_or(false),
            "editor_hidden" => w.editor_hidden = v.as_bool().unwrap_or(false),
            "note" => w.note = v.as_str().unwrap_or("").to_string(),
            "home_assistant_action" => {
                if v.is_null() {
                    w.home_assistant_action = None;
                } else {
                    let mut ha: HomeAssistantAction = serde_json::from_value(v.clone()).map_err(|e| format!("home_assistant_action: {e}"))?;
                    ha.action = ha.normalized_action();
                    if let Some(problem) = ha.problem() {
                        return Err(format!("Home Assistant · {}: {problem}", w.name));
                    }
                    w.home_assistant_action = Some(ha);
                }
            }
            "component" => {
                let n = v.as_str().unwrap_or("");
                if !component_names.iter().any(|c| c == n) {
                    return Err(format!("unknown component `{n}`"));
                }
                w.component = Some(n.to_string());
            }
            other => {
                // Convenience: allow widget props at the top level.
                if let Some(pdef) = def.and_then(|d| d.prop(other)) {
                    w.props.insert(other.to_string(), coerce_prop(&pdef.kind, v)?);
                } else if let Some(sp) = registry::style_prop(other) {
                    set_local_style(w, "main", other, Some(coerce_prop(&sp.kind, v)?))?;
                } else {
                    warnings.push(format!("ignored unknown key `{other}`"));
                }
            }
        }
    }
    Ok(warnings)
}

// ---------------------------------------------------------------------------------------------
// Events / animations / variables / styles
// ---------------------------------------------------------------------------------------------

pub fn add_event(p: &mut Project, id: Id, trigger: &str, action: &str, args: Value) -> Res<()> {
    let trig = coerce_prop(&PropKind::Enum("event"), &json!(trigger))?;
    let adef = registry::action_def(action).ok_or_else(|| {
        format!("unknown action `{action}` (available: {})", registry::actions().iter().map(|a| a.kind).collect::<Vec<_>>().join(", "))
    })?;
    let mut props = Props::new();
    for a in &adef.args {
        props.insert(a.key.to_string(), a.default_value());
    }
    if let Some(m) = args.as_object() {
        for (k, v) in m {
            let a = adef.args.iter().find(|a| a.key == k).ok_or_else(|| format!("action `{action}` has no argument `{k}`"))?;
            props.insert(k.clone(), coerce_prop(&a.kind, v)?);
        }
    }
    let w = p.find_mut(id).ok_or_else(|| format!("no widget with id {id}"))?;
    w.events.push(EventHandler { trigger: trig.as_str().unwrap().into(), action: action.into(), args: props });
    Ok(())
}

pub fn add_style(p: &mut Project, name: &str) -> Res<Id> {
    let name = sanitize_name(name);
    if p.style(&name).is_some() {
        return Err(format!("style `{name}` already exists"));
    }
    let id = p.alloc_id();
    p.styles.push(StyleDef { id, name, props: Props::new(), blocks: Default::default() });
    Ok(id)
}

/// Duplicate a shared style (including its selector blocks) under a new name.
pub fn duplicate_style(p: &mut Project, name: &str, new_name: &str) -> Res<Id> {
    let src = p.style(name).cloned().ok_or_else(|| format!("no style named `{name}`"))?;
    let id = add_style(p, new_name)?;
    let dst = p.styles.iter_mut().find(|s| s.id == id).unwrap();
    dst.props = src.props;
    dst.blocks = src.blocks;
    Ok(id)
}

/// Rename a shared style (sanitizing the new name) and update every widget reference to it.
pub fn rename_style(p: &mut Project, old: &str, new_name: &str) -> Res<String> {
    if p.style(old).is_none() {
        return Err(format!("no style named `{old}`"));
    }
    let new = sanitize_name(new_name);
    if old == new {
        return Ok(new);
    }
    if p.style(&new).is_some() {
        return Err(format!("style `{new}` already exists"));
    }
    p.styles.iter_mut().find(|s| s.name == old).unwrap().name = new.clone();
    fn fix(w: &mut Widget, old: &str, new: &str) {
        for r in w.style_refs.iter_mut() {
            if r.style == old {
                r.style = new.to_string();
            }
        }
        for c in w.children.iter_mut() {
            fix(c, old, new);
        }
    }
    for s in p.screens.iter_mut() {
        fix(s, old, &new);
    }
    for c in p.components.iter_mut() {
        fix(&mut c.root, old, &new);
    }
    Ok(new)
}

/// Split `ttf:<asset>:<px>` into the asset name and the pixel size part.
pub(crate) fn split_ttf(s: &str) -> Option<(&str, &str)> {
    let rest = s.strip_prefix("ttf:")?;
    rest.rsplit_once(':')
}

fn rewrite_asset_value(kind: &PropKind, v: &mut Value, map: &BTreeMap<String, String>) {
    let Some(s) = v.as_str() else { return };
    match kind {
        PropKind::Image => {
            if let Some(new) = map.get(s) {
                *v = json!(new);
            }
        }
        PropKind::Font => {
            if let Some((asset, px)) = split_ttf(s) {
                if let Some(new) = map.get(asset) {
                    *v = json!(format!("ttf:{new}:{px}"));
                }
            }
        }
        _ => {}
    }
}

/// Rewrite asset references in a style property map (`bg_image_src`, `text_font` `ttf:`...).
pub(crate) fn rewrite_style_asset_refs(props: &mut Props, map: &BTreeMap<String, String>) {
    for (key, v) in props.iter_mut() {
        if let Some(def) = registry::style_prop(key) {
            rewrite_asset_value(&def.kind, v, map);
        }
    }
}

/// Rewrite asset references in a widget's own props (image `src`, list button `icon`, ...).
pub(crate) fn rewrite_widget_asset_refs(w: &mut Widget, map: &BTreeMap<String, String>) {
    if let Some(def) = widget_def(&w.kind) {
        for p in &def.props {
            if let Some(v) = w.props.get_mut(p.key) {
                rewrite_asset_value(&p.kind, v, map);
            }
        }
    }
}

/// Rename an asset and update every widget property and style referencing it.
pub fn rename_asset(p: &mut Project, old: &str, new_name: &str) -> Res<String> {
    if p.asset(old).is_none() {
        return Err(format!("no asset named `{old}`"));
    }
    let new = new_name.trim();
    if !is_c_ident(new) {
        return Err(format!("`{new}` is not a valid C identifier"));
    }
    if old == new {
        return Ok(new.to_string());
    }
    if p.asset(new).is_some() {
        return Err(format!("asset `{new}` already exists"));
    }
    p.assets.iter_mut().find(|a| a.name == old).unwrap().name = new.to_string();
    let mut map = BTreeMap::new();
    map.insert(old.to_string(), new.to_string());
    fn fix(w: &mut Widget, map: &BTreeMap<String, String>) {
        rewrite_widget_asset_refs(w, map);
        for props in w.styles.values_mut() {
            rewrite_style_asset_refs(props, map);
        }
        for c in w.children.iter_mut() {
            fix(c, map);
        }
    }
    for sd in p.styles.iter_mut() {
        rewrite_style_asset_refs(&mut sd.props, &map);
        for props in sd.blocks.values_mut() {
            rewrite_style_asset_refs(props, &map);
        }
    }
    for s in p.screens.iter_mut() {
        fix(s, &map);
    }
    for c in p.components.iter_mut() {
        fix(&mut c.root, &map);
    }
    Ok(new.to_string())
}

fn value_references_asset(kind: &PropKind, v: &Value, asset: &str) -> bool {
    let Some(s) = v.as_str() else { return false };
    match kind {
        PropKind::Image => s == asset,
        PropKind::Font => split_ttf(s).is_some_and(|(a, _)| a == asset),
        _ => false,
    }
}

fn kind_matches_asset(kind: &PropKind, asset_kind: &str) -> bool {
    matches!((kind, asset_kind), (PropKind::Image, "image") | (PropKind::Font, "font"))
}

fn strip_style_asset_refs(props: &mut Props, asset_kind: &str, asset: &str) {
    props.retain(|key, v| match registry::style_prop(key) {
        Some(def) => !(kind_matches_asset(&def.kind, asset_kind) && value_references_asset(&def.kind, v, asset)),
        None => true,
    });
}

fn strip_widget_asset_refs(w: &mut Widget, asset_kind: &str, asset: &str) {
    if let Some(def) = widget_def(&w.kind) {
        for pr in &def.props {
            if kind_matches_asset(&pr.kind, asset_kind) && w.props.get(pr.key).is_some_and(|v| value_references_asset(&pr.kind, v, asset)) {
                w.props.remove(pr.key);
            }
        }
    }
    for e in w.events.iter_mut() {
        let Some(def) = registry::action_def(&e.action) else { continue };
        for a in &def.args {
            if kind_matches_asset(&a.kind, asset_kind) && e.args.get(a.key).is_some_and(|v| value_references_asset(&a.kind, v, asset)) {
                e.args.remove(a.key);
            }
        }
    }
    for props in w.styles.values_mut() {
        strip_style_asset_refs(props, asset_kind, asset);
    }
    w.styles.retain(|_, props| !props.is_empty());
    for c in w.children.iter_mut() {
        strip_widget_asset_refs(c, asset_kind, asset);
    }
}

/// Remove the asset `name` and every reference to it: image properties and styles (`bg_image_src`,
/// image `src`, list button `icon`, ...) for an image, or `ttf:<asset>:<px>` font properties/styles
/// and the theme font for a font. Empty widget-local and shared-style blocks are removed as well.
/// Both the editor and the MCP server use this so deletion behaves the same everywhere.
pub fn remove_asset(p: &mut Project, name: &str) -> Res<Asset> {
    let pos = p.assets.iter().position(|a| a.name == name).ok_or_else(|| format!("no asset named `{name}`"))?;
    let asset_kind = p.assets[pos].kind.clone();
    let asset = p.assets.remove(pos);
    if asset_kind == "font" {
        if let Some((referenced, _px)) = split_ttf(&p.theme.font) {
            if referenced == name {
                p.theme.font = ThemeCfg::default().font;
            }
        }
    }
    for sd in p.styles.iter_mut() {
        strip_style_asset_refs(&mut sd.props, &asset_kind, name);
        for props in sd.blocks.values_mut() {
            strip_style_asset_refs(props, &asset_kind, name);
        }
        sd.blocks.retain(|_, props| !props.is_empty());
    }
    for s in p.screens.iter_mut() {
        strip_widget_asset_refs(s, &asset_kind, name);
    }
    for c in p.components.iter_mut() {
        strip_widget_asset_refs(&mut c.root, &asset_kind, name);
    }
    Ok(asset)
}

/// Check the initial value of a variable of `kind`; `null` gives the kind's empty value.
pub fn variable_value(kind: &str, value: &Value) -> Res<Value> {
    Ok(match (kind, value) {
        ("int", Value::Null) => json!(0),
        ("int", v) => json!(v.as_i64().ok_or("int variable needs a number")?),
        ("float", Value::Null) => json!(0.0),
        ("float", v) => {
            let v = v.as_f64().ok_or("float variable needs a number")?;
            if v.abs() > crate::float::LIMIT {
                return Err(format!("float variables hold at most ±{}", crate::float::LIMIT));
            }
            json!(crate::float::round(v))
        }
        ("string", Value::Null) => json!(""),
        ("string", v) => json!(v.as_str().ok_or("string variable needs a string")?),
        _ => return Err("variable kind must be `int`, `float` or `string`".into()),
    })
}

pub fn add_variable(p: &mut Project, name: &str, kind: &str, value: Value) -> Res<Id> {
    let name = sanitize_name(name);
    if p.variable(&name).is_some() {
        return Err(format!("variable `{name}` already exists"));
    }
    let value = variable_value(kind, &value)?;
    let id = p.alloc_id();
    p.variables.push(Variable { id, name, kind: kind.into(), value, home_assistant: None });
    Ok(id)
}

/// Rename a variable (sanitizing the new name) and every reference to it.
pub fn rename_variable(p: &mut Project, id: Id, new_name: &str) -> Res<()> {
    if new_name.trim().is_empty() {
        return Err("variable name cannot be blank".into());
    }
    let new_name = sanitize_name(new_name);
    let old = p.variables.iter().find(|v| v.id == id).ok_or_else(|| format!("no variable with id {id}"))?.name.clone();
    if old == new_name {
        return Ok(());
    }
    if p.variable(&new_name).is_some() {
        return Err(format!("variable `{new_name}` already exists"));
    }
    p.variables.iter_mut().find(|v| v.id == id).unwrap().name = new_name.clone();
    rename_variable_refs(p, &old, &new_name);
    Ok(())
}

/// Update bindings and variable event arguments in screens and components after a rename.
fn rename_variable_refs(p: &mut Project, old: &str, new: &str) {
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
            if let Some(def) = registry::action_def(&e.action) {
                for a in &def.args {
                    if matches!(a.kind, PropKind::Variable) {
                        if let Some(Value::String(s)) = e.args.get_mut(a.key) {
                            if s == old {
                                *s = new.to_string();
                            }
                        }
                    }
                }
            }
        }
        for c in w.children.iter_mut() {
            fix(c, old, new);
        }
    }
    for s in p.screens.iter_mut() {
        fix(s, old, new);
    }
    for c in p.components.iter_mut() {
        fix(&mut c.root, old, new);
    }
}

pub fn add_animation(p: &mut Project, name: &str) -> Res<Id> {
    let name = sanitize_name(name);
    if p.animations.iter().any(|a| a.name == name) {
        return Err(format!("animation `{name}` already exists"));
    }
    let id = p.alloc_id();
    p.animations.push(AnimDef { id, name, steps: vec![], on_screen_load: String::new() });
    Ok(id)
}

// ---------------------------------------------------------------------------------------------
// Components
// ---------------------------------------------------------------------------------------------

/// Turn the widget `id` into a reusable component; the widget becomes an instance of it.
pub fn make_component(p: &mut Project, id: Id, name: &str) -> Res<Id> {
    let name = sanitize_name(name);
    if p.component(&name).is_some() || used_names(p).contains(&name) {
        return Err(format!("the name `{name}` is already used"));
    }
    let w = p.find(id).ok_or_else(|| format!("no widget with id {id}"))?.clone();
    if w.kind == "screen" {
        return Err("screens cannot become components".into());
    }
    let mut root = w.clone();
    root.x = 0;
    root.y = 0;
    root.align = default_align();
    root.name = name.clone();
    root.events.clear();
    let cid = p.alloc_id();
    p.components.push(Component { id: cid, name: name.clone(), root, export_function: false });
    // The original becomes an instance.
    let inst = p.find_mut(id).unwrap();
    inst.component = Some(name);
    inst.children.clear();
    inst.props.clear();
    inst.styles.clear();
    inst.style_refs.clear();
    inst.events.clear();
    Ok(cid)
}

/// Rename a component (sanitizing the new name) and point its instances at it. The instances keep their own names,
/// which event actions and exported code refer to. Returns the name that was given.
pub fn rename_component(p: &mut Project, component: &str, new_name: &str) -> Res<String> {
    fn repoint(w: &mut Widget, old: &str, new: &str) {
        if w.component.as_deref() == Some(old) {
            w.component = Some(new.to_string());
        }
        for c in w.children.iter_mut() {
            repoint(c, old, new);
        }
    }
    let at = p.components.iter().position(|c| c.name == component).ok_or_else(|| format!("unknown component `{component}`"))?;
    if new_name.trim().is_empty() {
        return Err("component name cannot be blank".into());
    }
    let new = sanitize_name(new_name);
    if new == component {
        return Ok(new);
    }
    // the component's own name and its root's (usually the same) are free for it to take
    let mut others = p.clone();
    others.components.remove(at);
    if used_names(&others).contains(&new) {
        return Err(format!("the name `{new}` is already used"));
    }
    let root_named_after_it = p.components[at].root.name == component;
    p.components[at].name = new.clone();
    if root_named_after_it {
        p.components[at].root.name = new.clone();
    }
    for s in p.screens.iter_mut() {
        repoint(s, component, &new);
    }
    for c in p.components.iter_mut() {
        repoint(&mut c.root, component, &new);
    }
    Ok(new)
}

/// Choose whether the C export also has a function that creates the component at run time.
pub fn set_component_function(p: &mut Project, component: &str, on: bool) -> Res<()> {
    let c = p.components.iter_mut().find(|c| c.name == component).ok_or_else(|| format!("unknown component `{component}`"))?;
    c.export_function = on;
    Ok(())
}

pub fn instantiate_component(p: &mut Project, parent: Id, component: &str, index: Option<usize>) -> Res<Id> {
    let c = p.component(component).ok_or_else(|| format!("unknown component `{component}`"))?.clone();
    let mut w = Widget::new(p.alloc_id(), "", c.root.kind.clone());
    w.name = unique_name(p, &format!("{component}_inst"));
    w.w = c.root.w;
    w.h = c.root.h;
    w.component = Some(component.to_string());
    let id = w.id;
    insert_widget(p, parent, w, index)?;
    Ok(id)
}

/// Replace a component instance with a real copy of the component's widgets.
pub fn detach_component(p: &mut Project, id: Id) -> Res<()> {
    let w = p.find(id).ok_or_else(|| format!("no widget with id {id}"))?;
    let cname = w.component.clone().ok_or("widget is not a component instance")?;
    let comp = p.component(&cname).ok_or("component no longer exists")?.root.clone();
    let (x, y, align, name, wd, ht) = (w.x, w.y, w.align.clone(), w.name.clone(), w.w, w.h);
    let mut copy = comp;
    let mut taken = HashSet::new();
    taken.insert(name.clone());
    reassign_ids(p, &mut copy, &mut taken);
    copy.id = id;
    copy.name = name;
    copy.x = x;
    copy.y = y;
    copy.align = align;
    copy.w = wd;
    copy.h = ht;
    copy.component = None;
    *p.find_mut(id).unwrap() = copy;
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Introspection
// ---------------------------------------------------------------------------------------------

/// JSON representation of a widget; `depth` limits recursion (`None` = unlimited).
pub fn widget_json(w: &Widget, depth: Option<usize>) -> Value {
    let mut v = serde_json::to_value(w).unwrap_or(Value::Null);
    if let Value::Object(m) = &mut v {
        match depth {
            Some(0) => {
                let n = w.children.len();
                m.remove("children");
                if n > 0 {
                    m.insert("children_count".into(), json!(n));
                }
            }
            _ => {
                if !w.children.is_empty() {
                    let d = depth.map(|d| d - 1);
                    m.insert("children".into(), Value::Array(w.children.iter().map(|c| widget_json(c, d)).collect()));
                }
            }
        }
    }
    v
}

/// Compact, human friendly outline of a widget tree.
pub fn outline(w: &Widget, indent: usize, out: &mut String) {
    let pad = "  ".repeat(indent);
    let mut extra = String::new();
    if let Some(t) = w.prop_str("text").or_else(|| w.prop_str("title")) {
        extra = format!(" \"{}\"", t.replace('\n', "\\n"));
    }
    out.push_str(&format!(
        "{pad}- {} [{}] id={} pos=({},{}) size={}x{}{}{}\n",
        w.name,
        w.kind,
        w.id,
        w.x,
        w.y,
        w.w,
        w.h,
        if w.align != "top_left" { format!(" align={}", w.align) } else { String::new() },
        extra
    ));
    for c in &w.children {
        outline(c, indent + 1, out);
    }
}

/// Resolve a widget reference given as id, name or `screen/path/name`.
pub fn resolve(p: &Project, r: &Value) -> Res<Id> {
    match r {
        Value::Number(n) => {
            let id = n.as_u64().ok_or("bad id")? as Id;
            p.find(id).map(|w| w.id).ok_or_else(|| format!("no widget with id {id}"))
        }
        Value::String(s) => {
            if let Ok(id) = s.parse::<Id>() {
                if p.find(id).is_some() {
                    return Ok(id);
                }
            }
            let last = s.rsplit('/').next().unwrap_or(s);
            if let Some(w) = p.find_by_name(last) {
                return Ok(w.id);
            }
            if let Some(c) = p.component(last) {
                return Ok(c.root.id);
            }
            let names: Vec<String> = used_names(p).into_iter().take(12).collect();
            Err(format!("no widget named `{s}` (some existing names: {})", names.join(", ")))
        }
        _ => Err("widget reference must be an id or a name".into()),
    }
}

/// Summary counts used by status bars and `project_info`.
pub fn stats(p: &Project) -> BTreeMap<&'static str, usize> {
    let mut m = BTreeMap::new();
    m.insert("screens", p.screens.len());
    m.insert("widgets", p.total_widgets());
    m.insert("styles", p.styles.len());
    m.insert("assets", p.assets.len());
    m.insert("components", p.components.len());
    m.insert("variables", p.variables.len());
    m.insert("animations", p.animations.len());
    m
}

// ---------------------------------------------------------------------------------------------
// Text binding templates
//
// `lv_label_bind_text` takes a printf format. People should not have to know that, so the editor
// shows a template such as `Target: {value}°C` and converts it to/from the stored printf format.
// ---------------------------------------------------------------------------------------------

/// Length of a printf conversion (`%d`, `%5d`, `%ld`, `%s`, `%.1f`...) starting at `s[0] == '%'`.
pub(crate) fn printf_spec_len(s: &[char]) -> Option<usize> {
    let mut i = 1;
    while i < s.len() && matches!(s[i], '-' | '+' | '0'..='9' | '.') {
        i += 1;
    }
    while i < s.len() && s[i] == 'l' {
        i += 1;
    }
    match s.get(i) {
        Some('d' | 'i' | 'u' | 's' | 'f' | 'g' | 'x' | 'X' | 'c') if i > 0 => Some(i + 1),
        _ => None,
    }
}

/// The printf format LVGL needs to show a variable of `kind` unchanged.
pub fn default_text_format(kind: &str) -> &'static str {
    match kind {
        "string" => "%s",
        "float" => "%g",
        _ => "%d",
    }
}

/// A label's binding format made to match a variable of `kind`. The format is stored when the binding is made and
/// the variable's type can change afterwards: `%d` would round a float, and `%g` given an integer prints garbage.
/// A plain conversion is what the editor shows as `{value}`, so it always shows the variable as it is; one with a
/// width or precision (`%.1f`, `%03d`) was typed by hand and is kept where the type allows it.
pub fn fit_format(fmt: &str, kind: &str) -> String {
    let c: Vec<char> = fmt.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < c.len() {
        if c[i] == '%' && c.get(i + 1) == Some(&'%') {
            out.push_str("%%");
            i += 2;
        } else if let Some(n) = (c[i] == '%').then(|| printf_spec_len(&c[i..])).flatten() {
            let conversion = c[i + n - 1];
            let plain = c[i + 1..i + n - 1].iter().all(|c| *c == 'l');
            let fits = match kind {
                "string" => conversion == 's',
                // `float::label_format` turns hand-written integer conversions into float ones
                "float" => !plain,
                _ => matches!(conversion, 'd' | 'i' | 'u' | 'x' | 'X' | 'c'),
            };
            if fits {
                out.extend(&c[i..i + n]);
            } else {
                out.push_str(default_text_format(kind));
            }
            i += n;
        } else {
            out.push(c[i]);
            i += 1;
        }
    }
    out
}

/// `Target: %d°C` -> `Target: {value}°C`. Conversions that are not plain `%d`/`%s` are kept verbatim.
pub fn format_to_template(fmt: &str) -> String {
    let c: Vec<char> = fmt.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < c.len() {
        if c[i] == '%' {
            if c.get(i + 1) == Some(&'%') {
                out.push('%');
                i += 2;
                continue;
            }
            if let Some(n) = printf_spec_len(&c[i..]) {
                let spec: String = c[i..i + n].iter().collect();
                if matches!(spec.as_str(), "%d" | "%i" | "%u" | "%s" | "%g" | "%f" | "%ld" | "%li" | "%lu") {
                    out.push_str("{value}");
                } else {
                    out.push_str(&spec);
                }
                i += n;
                continue;
            }
        }
        out.push(c[i]);
        i += 1;
    }
    out
}

/// `Target: {value}°C` -> `Target: %d°C` (`%s` for string variables). A literal `%` is escaped.
pub fn template_to_format(template: &str, kind: &str) -> String {
    let spec = default_text_format(kind);
    let c: Vec<char> = template.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < c.len() {
        if c[i] == '{' && c[i..].starts_with(&['{', 'v', 'a', 'l', 'u', 'e', '}']) {
            out.push_str(spec);
            i += 7;
            continue;
        }
        if c[i] == '%' {
            // an advanced printf conversion typed by hand is passed through
            if let Some(n) = printf_spec_len(&c[i..]) {
                out.extend(&c[i..i + n]);
                i += n;
                continue;
            }
            out.push_str("%%");
            i += 1;
            continue;
        }
        out.push(c[i]);
        i += 1;
    }
    out
}

/// What a text binding will show for a variable's initial value.
pub fn preview_template(template: &str, value: &Value) -> String {
    let shown = match value {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        v => v.to_string(),
    };
    template.replace("{value}", &shown)
}

// ---------------------------------------------------------------------------------------------
// Presets
// ---------------------------------------------------------------------------------------------

/// The main style properties that [`make_transparent`] sets to 0.
const TRANSPARENT_ZEROES: [&str; 11] =
    ["bg_opa", "border_width", "outline_width", "shadow_width", "radius", "pad_top", "pad_bottom", "pad_left", "pad_right", "pad_row", "pad_column"];

/// Strip a container down to an invisible layout helper: no background, border, outline, shadow,
/// padding, radius or scrolling.
pub fn make_transparent(p: &mut Project, id: Id) -> Res<()> {
    let style: serde_json::Map<String, Value> = TRANSPARENT_ZEROES.iter().map(|k| (k.to_string(), json!(0))).collect();
    patch_widget(p, id, &json!({"flags": {"scrollable": false}, "style": style}))?;
    Ok(())
}

/// Whether a container draws nothing of its own: no background, border, outline or shadow in its main style, going by
/// its local styles, its shared styles and then what the theme gives a plain object. A background image does not count.
pub fn is_transparent(p: &Project, w: &Widget) -> bool {
    let value = |key: &str| -> Option<i64> {
        let shared = w.style_refs.iter().rev().filter(|r| r.selector == "main").find_map(|r| p.style(&r.style)?.props.get(key));
        w.styles.get("main").and_then(|m| m.get(key)).or(shared).and_then(Value::as_i64)
    };
    // the themes give a container an opaque background, and all but `simple` a border
    let themed = p.theme.kind != "none";
    let bordered = themed && p.theme.kind != "simple";
    let drawn = |width: &str, opa: &str, by_theme: bool| value(width).map(|v| v > 0).unwrap_or(by_theme) && value(opa) != Some(0);
    !value("bg_opa").map(|v| v > 0).unwrap_or(themed)
        && !drawn("border_width", "border_opa", bordered)
        && !drawn("outline_width", "outline_opa", false)
        && !drawn("shadow_width", "shadow_opa", false)
}

/// Undo [`make_transparent`]: remove the zeroes it set, so the theme's look returns, and let the container scroll
/// again. Values that were changed since are kept.
pub fn remove_transparency(p: &mut Project, id: Id) -> Res<()> {
    clear_transparency(p.find_mut(id).ok_or_else(|| format!("no widget with id {id}"))?);
    Ok(())
}

/// [`remove_transparency`] on a widget that need not be in a project.
pub fn clear_transparency(w: &mut Widget) {
    if let Some(main) = w.styles.get_mut("main") {
        main.retain(|key, value| !(TRANSPARENT_ZEROES.contains(&key.as_str()) && value.as_i64() == Some(0)));
        if main.is_empty() {
            w.styles.remove("main");
        }
    }
    if w.flags.get("scrollable") == Some(&false) {
        w.flags.remove("scrollable");
    }
}

/// Turn a freshly added widget into the preset `id` (see [`registry::PRESETS`]).
pub fn apply_preset(p: &mut Project, widget: Id, id: &str) -> Res<()> {
    match id {
        "layout_box" => {
            make_transparent(p, widget)?;
            let name = unique_name(p, "box");
            patch_widget(
                p,
                widget,
                &json!({
                    "name": name, "w": 160, "h": 48,
                    "layout": {"kind": "flex", "flow": "row", "main": "start", "cross": "center", "track": "center"}
                }),
            )?;
            Ok(())
        }
        other => Err(format!("unknown preset `{other}`")),
    }
}
