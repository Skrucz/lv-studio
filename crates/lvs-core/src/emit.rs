//! Lowers a [`Project`] into the call-level IR in [`crate::ir`].

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde_json::Value;

use crate::ir::*;
use crate::model::*;
use crate::palette::parse_color;
use crate::registry::{self, enum_def, widget_def, PropKind};

const OBJ: &str = "lv_obj_t *";

struct Ctx<'a> {
    p: &'a Project,
    prefix: String,
    fonts: BTreeMap<String, FontDecl>,
    user_fns: BTreeSet<String>,
    warnings: Vec<String>,
    handler_counts: HashMap<String, usize>,
    /// Widgets generated inside an expanded component instance: prefixed name -> widget.
    expanded: HashMap<String, Widget>,
    /// Shared style name -> (definition selector -> emitted style identifier without prefix).
    style_blocks: HashMap<String, BTreeMap<String, String>>,
    glyph_map: BTreeMap<String, char>,
    /// The component being lowered to a function ([`Ctx::component_function`]).
    function: Option<String>,
}

/// While a component is lowered to a function, these join names instead of `_`: the instance's and the widget's name in
/// a nested component, and a widget's variable and what is derived from it (a chart's series). Different names then
/// never give the same variable, and the clashes are resolved when the struct members get their names.
const NESTED: &str = "\u{1}";
const DERIVED: &str = "\u{2}";

/// Undo [`NESTED`] and [`DERIVED`] in text for people.
fn plain(s: &str) -> String {
    s.replace([NESTED, DERIVED].map(|x| x.chars().next().unwrap()), "_")
}

/// Words that cannot be a struct member: C keywords, and C++ ones because the header is included from C++ too.
const KEYWORDS: &[&str] = &[
    "alignas", "alignof", "and", "and_eq", "asm", "auto", "bitand", "bitor", "bool", "break", "case", "catch", "char", "char8_t", "char16_t", "char32_t",
    "class", "co_await", "co_return", "co_yield", "compl", "concept", "const", "const_cast", "consteval", "constexpr", "constinit", "continue", "decltype",
    "default", "delete", "do", "double", "dynamic_cast", "else", "enum", "explicit", "export", "extern", "false", "float", "for", "friend", "goto", "if",
    "inline", "int", "long", "mutable", "namespace", "new", "noexcept", "not", "not_eq", "nullptr", "operator", "or", "or_eq", "private", "protected",
    "public", "register", "reinterpret_cast", "requires", "restrict", "return", "short", "signed", "sizeof", "static", "static_assert", "static_cast",
    "struct", "switch", "template", "this", "thread_local", "throw", "true", "try", "typedef", "typeid", "typename", "typeof", "typeof_unqual", "union",
    "unsigned", "using", "virtual", "void", "volatile", "wchar_t", "while", "xor", "xor_eq",
];

/// Macros that `lvgl.h` or a GNU C compiler defines: the preprocessor would expand a member of that name. Names that
/// start with `_` get a suffix too, as that is where the compiler's own macros live.
const MACROS: &[&str] = &["NULL", "errno", "linux", "stderr", "stdin", "stdout", "unix"];

/// Warnings for the exports that cannot make functions of components.
pub(crate) fn c_only_components(p: &Project) -> Vec<String> {
    p.components.iter().filter(|c| c.export_function).map(|c| format!("component `{}`: export as a function works in C only", c.name)).collect()
}

fn s(v: &str) -> Arg {
    Arg::Str(v.to_string())
}
fn obj(v: &str) -> Arg {
    Arg::Obj(v.to_string())
}
fn c(v: &str) -> Arg {
    Arg::Const(v.to_string())
}
fn i(v: i64) -> Arg {
    Arg::Int(v)
}
fn call(func: &str, args: Vec<Arg>) -> Stmt {
    Stmt::Call(Call::new(func, args))
}

fn propv(w: &Widget, key: &str) -> Value {
    if let Some(v) = w.props.get(key) {
        return v.clone();
    }
    widget_def(&w.kind).and_then(|d| d.prop(key)).map(|p| p.default_value()).unwrap_or(Value::Null)
}
fn pstr(w: &Widget, key: &str) -> String {
    propv(w, key).as_str().unwrap_or("").to_string()
}
fn pint(w: &Widget, key: &str) -> i64 {
    let v = propv(w, key);
    v.as_i64().or_else(|| v.as_f64().map(|f| f.round() as i64)).unwrap_or(0)
}
fn pbool(w: &Widget, key: &str) -> bool {
    propv(w, key).as_bool().unwrap_or(false)
}
fn pcolor(w: &Widget, key: &str) -> u32 {
    parse_color(&pstr(w, key)).unwrap_or(0)
}

fn enum_const(name: &str, value: &str) -> String {
    enum_def(name).map(|e| e.c_const(value)).unwrap_or_else(|| value.to_uppercase())
}

fn dim_arg(d: Dim) -> Arg {
    match d {
        Dim::Px(v) => Arg::Int(v as i64),
        Dim::Pct(v) => Arg::Pct(v),
        Dim::Content => Arg::Content,
    }
}

/// The track alignment of a flex container: `auto` means "same as the cross axis" for a single
/// line (so `cross: center` centres the children in a fixed-size row), `start` when it wraps.
fn flex_track(l: &crate::model::Layout) -> String {
    if l.track != "auto" {
        return l.track.clone();
    }
    if l.flow.contains("wrap") {
        "start".into()
    } else {
        flex_cross(l)
    }
}

/// `baseline` is emulated: children are bottom aligned, then `ui_flex_baseline()` raises them.
fn flex_cross(l: &crate::model::Layout) -> String {
    if l.cross == "baseline" {
        if l.flow.starts_with("row") { "end".into() } else { "start".into() }
    } else {
        l.cross.clone()
    }
}

fn selector_const(sel: &str) -> String {
    let (part, states) = crate::ops::parse_selector(sel);
    // the drop-down's popup list is a separate object; its parts map onto the list's own parts
    let part = match part.as_str() {
        "list" => "main".to_string(),
        "list_selected" => "selected".to_string(),
        _ => part,
    };
    let mut s = format!("LV_PART_{}", part.to_uppercase());
    if states.is_empty() {
        s.push_str(" | LV_STATE_DEFAULT");
    } else {
        for st in states {
            s.push_str(&format!(" | LV_STATE_{}", st.to_uppercase()));
        }
    }
    s
}

/// Lower the project for its export language: components become functions in C only.
pub fn build_program(p: &Project) -> Program {
    build(p, !matches!(p.export.language.as_str(), "micropython" | "circuitpython" | "esphome"))
}

/// Lower the project for the C printer, whatever `export.language` says.
pub fn build_c_program(p: &Project) -> Program {
    build(p, true)
}

fn build(p: &Project, functions: bool) -> Program {
    let mut cx = Ctx {
        p,
        prefix: p.export.prefix.clone(),
        fonts: BTreeMap::new(),
        user_fns: BTreeSet::new(),
        warnings: vec![],
        handler_counts: HashMap::new(),
        expanded: HashMap::new(),
        style_blocks: HashMap::new(),
        glyph_map: p.glyph_map(),
        function: None,
    };
    let prefix = cx.prefix.clone();

    // ---- theme --------------------------------------------------------------------------------
    let mut theme = vec![];
    match p.theme.kind.as_str() {
        "none" => {
            theme.push(Call::new("lv_display_set_theme", vec![Arg::Display, Arg::Null]));
            // Removing the theme also strips the opaque backdrop LVGL gives a display without an alpha channel, and
            // a screen with no background of its own would then show whatever is left in the frame buffer.
            if p.display.color_format != "ARGB8888" {
                let backdrop = format!("{prefix}_backdrop");
                theme.push(Call::new("lv_display_get_layer_bottom", vec![Arg::Display]).ret(&backdrop, OBJ));
                theme.push(Call::new("lv_obj_set_style_bg_opa", vec![obj(&backdrop), i(255), c("LV_PART_MAIN | LV_STATE_DEFAULT")]));
            }
        }
        "simple" => {
            theme.push(Call::new("lv_theme_simple_init", vec![Arg::Display]).ret(&format!("{prefix}_theme"), "lv_theme_t *"));
            theme.push(Call::new("lv_display_set_theme", vec![Arg::Display, obj(&format!("{prefix}_theme"))]));
        }
        "mono" => {
            let font = cx.font_arg(&p.theme.font);
            theme.push(Call::new("lv_theme_mono_init", vec![Arg::Display, Arg::Bool(p.theme.dark), font]).ret(&format!("{prefix}_theme"), "lv_theme_t *"));
            theme.push(Call::new("lv_display_set_theme", vec![Arg::Display, obj(&format!("{prefix}_theme"))]));
        }
        _ => {
            let font = cx.font_arg(&p.theme.font);
            theme.push(
                Call::new(
                    "lv_theme_default_init",
                    vec![
                        Arg::Display,
                        Arg::Color(parse_color(&p.theme.primary).unwrap_or(0x2196F3)),
                        Arg::Color(parse_color(&p.theme.secondary).unwrap_or(0xF44336)),
                        Arg::Bool(p.theme.dark),
                        font,
                    ],
                )
                .ret(&format!("{prefix}_theme"), "lv_theme_t *"),
            );
            theme.push(Call::new("lv_display_set_theme", vec![Arg::Display, obj(&format!("{prefix}_theme"))]));
        }
    }

    // ---- subjects -----------------------------------------------------------------------------
    let subjects: Vec<SubjectDecl> = p
        .variables
        .iter()
        .map(|v| {
            let init = if v.kind == "string" {
                match v.value.as_str() {
                    Some(s) => serde_json::Value::String(cx.text(s)),
                    None => v.value.clone(),
                }
            } else {
                v.value.clone()
            };
            SubjectDecl { var: format!("{prefix}_var_{}", v.name), name: v.name.clone(), kind: v.kind.clone(), init }
        })
        .collect();

    // ---- shared styles ------------------------------------------------------------------------
    let mut styles = vec![];
    let mut style_sources: BTreeMap<String, String> = BTreeMap::new();
    let mut used_style_names: BTreeSet<String> = p.styles.iter().map(|s| s.name.clone()).collect();
    let mut style_blocks: HashMap<String, BTreeMap<String, String>> = HashMap::new();
    for sd in &p.styles {
        if sd.blocks.is_empty() {
            let var = format!("{prefix}_style_{}", sd.name);
            let calls = cx.style_calls(&sd.name, &sd.props);
            styles.push(StyleDecl { var, name: sd.name.clone(), calls });
            style_blocks.insert(sd.name.clone(), BTreeMap::from([("main".to_string(), sd.name.clone())]));
            style_sources.insert(sd.name.clone(), sd.name.clone());
            continue;
        }
        let mut map = BTreeMap::new();
        if !sd.props.is_empty() {
            let var = format!("{prefix}_style_{}", sd.name);
            let calls = cx.style_calls(&sd.name, &sd.props);
            styles.push(StyleDecl { var, name: sd.name.clone(), calls });
            map.insert("main".to_string(), sd.name.clone());
            style_sources.insert(sd.name.clone(), sd.name.clone());
        }
        for (sel, props) in &sd.blocks {
            if props.is_empty() {
                continue;
            }
            let base = format!("{}_{}", sd.name, selector_ident(sel));
            let mut ident = base.clone();
            let mut n = 2;
            while used_style_names.contains(&ident) {
                ident = format!("{base}_{n}");
                n += 1;
            }
            used_style_names.insert(ident.clone());
            map.insert(sel.clone(), ident.clone());
            style_sources.insert(ident.clone(), sd.name.clone());
            let var = format!("{prefix}_style_{ident}");
            let calls = cx.style_calls(&ident, props);
            styles.push(StyleDecl { var, name: ident, calls });
        }
        style_blocks.insert(sd.name.clone(), map);
    }
    cx.style_blocks = style_blocks;

    // ---- screens ------------------------------------------------------------------------------
    let mut screens = vec![];
    for scr in p.screens_pages_first() {
        let mut sp = cx.screen(scr);
        if scr.shared_layer {
            to_top_layer(&mut sp);
        }
        screens.push(sp);
    }
    cx.shared_layer_states(&mut screens);

    // ---- animations that start on a screen load ------------------------------------------------
    for a in &p.animations {
        if a.on_screen_load.is_empty() {
            continue;
        }
        if let Some(sp) = screens.iter_mut().find(|s| s.name == a.on_screen_load) {
            let name = format!("{}_on_{}_anim_{}", prefix, sp.name, a.name);
            let body = cx.play_animation(&a.name);
            sp.handlers.push(Handler { name: name.clone(), comment: format!("Start animation `{}` when the screen is loaded", a.name), body });
            let var = sp.var.clone();
            sp.stmts.push(call("lv_obj_add_event_cb", vec![obj(&var), Arg::FnPtr(name), c("LV_EVENT_SCREEN_LOADED"), Arg::Null]));
        }
    }

    // ---- components exported as functions -------------------------------------------------------
    let components = if functions { p.components.iter().filter(|c| c.export_function).filter_map(|c| cx.component_function(c)).collect() } else { vec![] };

    let fonts = cx.fonts.values().cloned().collect();
    let mut prog = Program {
        project_name: p.name.clone(),
        prefix,
        width: p.display.width,
        height: p.display.height,
        dpi: p.display.dpi,
        theme,
        fonts,
        font_copies: vec![],
        subjects,
        styles,
        style_sources,
        screens,
        components,
        user_functions: cx.user_fns.into_iter().collect(),
        warnings: cx.warnings,
    };
    crate::fontfallback::apply(p, &mut prog);
    prog
}

pub fn style_c_name(key: &str) -> &str {
    key
}

/// `main:pressed` -> `pressed`, `items:checked` -> `items_checked`, `main:pressed+focused` -> `pressed_focused`.
fn selector_ident(sel: &str) -> String {
    let (part, states) = crate::ops::parse_selector(sel);
    let mut parts = Vec::new();
    if part != "main" {
        parts.push(part);
    }
    parts.extend(states);
    if parts.is_empty() {
        return "default".into();
    }
    let raw = parts.join("_");
    let mut out = String::new();
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if !out.ends_with('_') {
            out.push('_');
        }
    }
    out.trim_matches('_').to_string()
}

/// The shared layer is built like a screen, but into a see-through container on the display's top layer: it has to let
/// touches through, and a screen load then only has to hide or show it.
fn to_top_layer(sp: &mut ScreenProg) {
    let var = sp.var.clone();
    let Some(at) = sp.stmts.iter().position(|s| matches!(s, Stmt::Call(c) if c.ret.as_deref() == Some(var.as_str()))) else { return };
    let top = format!("{var}_parent");
    let main = || c("LV_PART_MAIN | LV_STATE_DEFAULT");
    let mut calls = vec![
        Stmt::Call(Call::new("lv_display_get_layer_top", vec![Arg::Display]).ret(&top, OBJ)),
        Stmt::Call(Call::new("lv_obj_create", vec![obj(&top)]).ret(&var, OBJ)),
        call("lv_obj_set_size", vec![obj(&var), Arg::Pct(100), Arg::Pct(100)]),
    ];
    // Keep the theme's text colour and font, but none of the box it draws around a plain object.
    for style in ["bg_opa", "border_width", "outline_width", "shadow_width", "radius", "pad_top", "pad_bottom", "pad_left", "pad_right"] {
        calls.push(call(&format!("lv_obj_set_style_{style}"), vec![obj(&var), i(0), main()]));
    }
    for flag in ["LV_OBJ_FLAG_CLICKABLE", "LV_OBJ_FLAG_SCROLLABLE"] {
        calls.push(call("ui_flag_remove", vec![obj(&var), c(flag)]));
    }
    sp.stmts.splice(at..=at, calls);
    sp.globals.insert(0, (top, OBJ));
}

impl<'a> Ctx<'a> {
    /// Give each screen the calls that adapt the shared layer to it (hidden or not, which widgets are `checked`), run
    /// them when the screen is loaded, and leave the layer in the state of the first screen.
    fn shared_layer_states(&mut self, screens: &mut [ScreenProg]) {
        let Some(layer) = self.p.shared_layer() else { return };
        let mut current: Vec<(String, String)> = vec![];
        self.current_on(layer, "", &mut current);
        let hides = self.p.pages().any(|s| s.hide_shared_layer);
        let layer_var = self.var(&layer.name);
        let pages: Vec<(String, bool)> = self.p.pages().map(|s| (s.name.clone(), s.hide_shared_layer)).collect();
        for (name, hidden) in pages {
            let mut body = vec![];
            if hides {
                let f = if hidden { "ui_flag_add" } else { "ui_flag_remove" };
                body.push(call(f, vec![obj(&layer_var), c("LV_OBJ_FLAG_HIDDEN")]));
            }
            for (widget, on) in &current {
                let f = if *on == name { "lv_obj_add_state" } else { "lv_obj_remove_state" };
                body.push(call(f, vec![obj(&self.var(widget)), c("LV_STATE_CHECKED")]));
            }
            let Some(sp) = screens.iter_mut().find(|s| !s.shared && s.name == name) else { continue };
            if body.is_empty() {
                continue;
            }
            let handler = format!("{}_on_{}_{}", self.prefix, name, layer.name);
            sp.handlers.push(Handler { name: handler.clone(), comment: format!("Adapt `{}` to the screen being loaded", layer.name), body: body.clone() });
            let var = sp.var.clone();
            sp.stmts.push(call("lv_obj_add_event_cb", vec![obj(&var), Arg::FnPtr(handler), c("LV_EVENT_SCREEN_LOAD_START"), Arg::Null]));
            sp.layer_state = body;
        }
        let first = screens.iter().find(|s| !s.shared).map(|s| s.layer_state.clone()).unwrap_or_default();
        if let Some(sp) = screens.iter_mut().find(|s| s.shared) {
            sp.stmts.extend(first);
        }
    }

    /// The layer's widgets that mark a current screen, by their generated names (component instances are expanded).
    fn current_on(&mut self, w: &Widget, prefix: &str, out: &mut Vec<(String, String)>) {
        let mut name = w.name.clone();
        if !prefix.is_empty() {
            name = format!("{prefix}_{name}");
        }
        if !w.current_on.is_empty() {
            if self.p.screen_by_name(&w.current_on).is_some_and(|s| !s.shared_layer) {
                out.push((name.clone(), w.current_on.clone()));
            } else {
                self.warnings.push(format!("widget `{}` is highlighted on the missing screen `{}`", w.name, w.current_on));
            }
        }
        if let Some(comp) = w.component.as_deref().and_then(|c| self.p.component(c)) {
            let mut root = comp.root.clone();
            prefix_names(&mut root, &name, "_");
            for child in &root.children {
                self.current_on(child, "", out);
            }
        }
        for child in &w.children {
            self.current_on(child, prefix, out);
        }
    }

    fn var(&self, name: &str) -> String {
        format!("{}_{}", self.prefix, name)
    }

    /// Resolve glyph escapes (`\N{name}`, `\UXXXXXXXX`, `\uXXXX`) in a project string.
    fn text(&self, s: &str) -> String {
        crate::glyphs::resolve_text(s, &self.glyph_map)
    }

    fn font_arg(&mut self, reference: &str) -> Arg {
        if let Some(rest) = reference.strip_prefix("ttf:") {
            let mut it = rest.rsplitn(2, ':');
            let px: u32 = it.next().and_then(|x| x.parse().ok()).unwrap_or(16);
            let asset = it.next().unwrap_or("").to_string();
            if !self.p.asset(&asset).is_some_and(|a| a.kind == "font") {
                self.warnings.push(format!("font asset `{asset}` does not exist"));
                return Arg::Font("montserrat_14".into());
            }
            let key = format!("ttf:{asset}:{px}");
            self.fonts.entry(key.clone()).or_insert_with(|| FontDecl { var: format!("{}_font_{}_{}", self.prefix, asset, px), asset, px, fallback: None, icon_fallback: false });
            return Arg::Font(key);
        }
        if registry::BUILTIN_FONTS.contains(&reference) {
            Arg::Font(reference.to_string())
        } else {
            self.warnings.push(format!("unknown font `{reference}`, using montserrat_14"));
            Arg::Font("montserrat_14".into())
        }
    }

    fn is_symbol_glyph(s: &str) -> bool {
        !s.is_empty() && s.chars().all(|c| c as u32 >= 0xE000)
    }

    /// Source argument for images: an existing image asset or a symbol glyph. A dangling asset
    /// reference is left out (with a warning) instead of being emitted as a broken id/path.
    fn image_arg(&mut self, src: &str) -> Option<Arg> {
        if src.is_empty() {
            return None;
        }
        if self.p.asset(src).is_some_and(|a| a.kind == "image") {
            Some(Arg::Asset(src.to_string()))
        } else if Self::is_symbol_glyph(src) {
            Some(Arg::Str(src.to_string()))
        } else {
            self.warnings.push(format!("image `{src}` is not an asset, the reference is left out"));
            None
        }
    }

    fn style_value(&mut self, key: &str, v: &Value) -> Option<Arg> {
        let def = registry::style_prop(key)?;
        Some(match &def.kind {
            PropKind::Color => Arg::Color(parse_color(v.as_str()?)?),
            PropKind::Int { .. } => {
                let n = v.as_f64()? as i64;
                match key {
                    "radius" if n >= 32767 => c("LV_RADIUS_CIRCLE"),
                    "transform_scale_x" | "transform_scale_y" => i(n * 256 / 100),
                    _ => i(n),
                }
            }
            PropKind::Float { .. } => i((v.as_f64()? * 10.0).round() as i64),
            PropKind::Bool => Arg::Bool(v.as_bool()?),
            PropKind::Font => {
                let reference = v.as_str()?;
                if let Some(rest) = reference.strip_prefix("ttf:") {
                    let asset = rest.rsplit_once(':').map(|x| x.0).unwrap_or(rest);
                    if !self.p.asset(asset).is_some_and(|a| a.kind == "font") {
                        self.warnings.push(format!("font asset `{asset}` does not exist, the font style is left out"));
                        return None;
                    }
                }
                self.font_arg(reference)
            }
            PropKind::Image => {
                let s = v.as_str()?;
                self.image_arg(s)?
            }
            PropKind::Enum(e) => c(&enum_const(e, v.as_str()?)),
            PropKind::Flags(e) => {
                let items: Vec<String> = v.as_array()?.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect();
                match (*e, items.len()) {
                    ("border_side", 4) => c("LV_BORDER_SIDE_FULL"),
                    ("border_side", 0) => c("LV_BORDER_SIDE_NONE"),
                    ("text_decor", 0) => c("LV_TEXT_DECOR_NONE"),
                    _ => c(&items.iter().map(|x| enum_const(e, x)).collect::<Vec<_>>().join(" | ")),
                }
            }
            _ => return None,
        })
    }

    fn style_calls(&mut self, name: &str, props: &Props) -> Vec<Call> {
        let mut calls = vec![Call::new("lv_style_init", vec![Arg::Style(name.to_string())])];
        for sp in registry::style_props() {
            if let Some(v) = props.get(sp.key) {
                if let Some(a) = self.style_value(sp.key, v) {
                    calls.push(Call::new(&format!("lv_style_set_{}", style_c_name(sp.key)), vec![Arg::Style(name.to_string()), a]));
                }
            }
        }
        calls
    }

    // ---------------------------------------------------------------------------------------
    // Screens
    // ---------------------------------------------------------------------------------------

    fn screen(&mut self, scr: &Widget) -> ScreenProg {
        let var = self.var(&scr.name);
        let mut sp = ScreenProg {
            id: scr.id,
            name: scr.name.clone(),
            var: var.clone(),
            stmts: vec![],
            handlers: vec![],
            widgets: vec![],
            globals: vec![],
            shared: scr.shared_layer,
            layer_state: vec![],
        };
        let mut post = vec![];
        let mut stmts = vec![];
        self.widget(scr, None, &var, "none", &mut sp, &mut stmts, &mut post);
        stmts.push(Stmt::Blank);
        stmts.extend(post);
        // Any other call results (chart series, message box buttons, ...) are globals too.
        for st in &stmts {
            if let Stmt::Call(c) = st {
                if let Some(r) = &c.ret {
                    if !sp.globals.iter().any(|(n, _)| n == r) {
                        sp.globals.push((r.clone(), c.ret_ty));
                    }
                }
            }
        }
        sp.stmts = stmts;
        sp
    }

    // ---------------------------------------------------------------------------------------
    // Components as functions
    // ---------------------------------------------------------------------------------------

    /// Lower a component to the body of a function that creates it below `parent` and stores every call result in
    /// `out`. Runs after the screens, so that it cannot change what they resolve to.
    fn component_function(&mut self, comp: &Component) -> Option<ComponentProg> {
        if self.uses_component(&comp.root, &comp.name, &mut BTreeSet::new()) {
            self.warnings.push(format!("component `{}` contains itself: it is not exported as a function", comp.name));
            return None;
        }
        // `ui_helpers.h` has this type whatever the prefix is
        if self.var(&comp.name) == "ui_anim_prop" {
            self.warnings.push(format!("component `{}`: `ui_anim_prop_t` is a type of ui_helpers.h, it is not exported as a function; rename the component", comp.name));
            return None;
        }
        comp.root.walk(&mut |w, _| {
            self.expanded.insert(w.name.clone(), w.clone());
        });
        let known = self.warnings.len();
        self.function = Some(comp.name.clone());
        let root_var = self.var(&comp.root.name);
        let mut sp = ScreenProg {
            id: comp.id,
            name: comp.name.clone(),
            var: root_var.clone(),
            stmts: vec![],
            handlers: vec![],
            widgets: vec![],
            globals: vec![],
            shared: false,
            layer_state: vec![],
        };
        let (mut lowered, mut post) = (vec![], vec![]);
        self.widget(&comp.root, None, &root_var, "none", &mut sp, &mut lowered, &mut post);
        self.function = None;
        if !post.is_empty() {
            lowered.push(Stmt::Blank);
            lowered.extend(post);
        }

        // ---- struct members: one per call result ----------------------------------------------
        let prefix = format!("{}_", self.prefix);
        let results: Vec<(String, &'static str)> = lowered.iter().filter_map(|s| if let Stmt::Call(c) = s { c.ret.clone().map(|r| (r, c.ret_ty)) } else { None }).collect();
        let wanted: Vec<String> = results
            .iter()
            .map(|(v, _)| match v.strip_prefix(&root_var) {
                Some("") => "root".to_string(),
                Some(rest) if rest.starts_with(DERIVED) => plain(&format!("root{rest}")),
                _ => plain(v.strip_prefix(&prefix).unwrap_or(v)),
            })
            .collect();
        let mut fields: Vec<(String, &'static str)> = vec![];
        let mut members: HashMap<String, String> = HashMap::new();
        for ((var, ty), base) in results.iter().zip(&wanted) {
            let mut name = base.clone();
            let mut n = 2;
            while KEYWORDS.contains(&name.as_str()) || MACROS.contains(&name.as_str()) || (name == *base && name.starts_with('_')) || fields.iter().any(|(f, _)| *f == name) || (name != *base && wanted.contains(&name)) {
                name = format!("{base}_{n}");
                n += 1;
            }
            members.insert(var.clone(), format!("out->{name}"));
            fields.push((name, ty));
        }

        // ---- the body -------------------------------------------------------------------------
        let mut stmts = vec![];
        for st in lowered {
            match st {
                Stmt::Call(mut c) => {
                    // the function knows its own objects only, not the globals of a screen
                    let outside = c.args.iter().find_map(|a| if let Arg::Obj(v) = a { (!members.contains_key(v)).then(|| v.clone()) } else { None });
                    if let Some(v) = outside {
                        let other = plain(v.strip_prefix(&prefix).unwrap_or(&v));
                        self.warnings.push(format!("component `{}`: `{other}` is not part of it, the call to {} is left out of its function", comp.name, c.func));
                        continue;
                    }
                    for a in &mut c.args {
                        if let Arg::Obj(v) = a {
                            *v = members[v].clone();
                        }
                    }
                    c.ret = c.ret.map(|r| members[&r].clone());
                    stmts.push(Stmt::Call(c));
                }
                Stmt::Comment(t) => stmts.push(Stmt::Comment(plain(&t))),
                Stmt::Blank => stmts.push(Stmt::Blank),
            }
        }

        // what is wrong with a widget was already said if an instance is on a screen
        for w in self.warnings.split_off(known) {
            let w = plain(&w);
            if !self.warnings.contains(&w) {
                self.warnings.push(w);
            }
        }
        if fields.is_empty() {
            return None; // the root could not be created; there is a warning
        }
        Some(ComponentProg { name: comp.name.clone(), var: self.var(&comp.name), stmts, fields })
    }

    /// Whether expanding `w` comes across the component `name`, or never ends.
    fn uses_component(&self, w: &Widget, name: &str, open: &mut BTreeSet<String>) -> bool {
        if let Some(c) = &w.component {
            if c == name || !open.insert(c.clone()) {
                return true;
            }
            let found = self.p.component(c).is_some_and(|c| self.uses_component(&c.root, name, open));
            open.remove(c);
            return found;
        }
        w.children.iter().any(|c| self.uses_component(c, name, open))
    }

    /// Variable for something derived from a widget, such as a chart's series.
    fn derived(&self, var: &str, what: &str) -> String {
        format!("{var}{}{what}", if self.function.is_some() { DERIVED } else { "_" })
    }

    #[allow(clippy::too_many_arguments)]
    fn widget(
        &mut self,
        w: &Widget,
        parent: Option<(&Widget, String)>,
        var: &str,
        parent_layout: &str,
        sp: &mut ScreenProg,
        out: &mut Vec<Stmt>,
        post: &mut Vec<Stmt>,
    ) {
        // Component instances are expanded in place.
        if let Some(cname) = &w.component {
            if let Some(comp) = self.p.component(cname) {
                let mut root = comp.root.clone();
                prefix_names(&mut root, &w.name, if self.function.is_some() { NESTED } else { "_" });
                root.name = w.name.clone();
                root.x = w.x;
                root.y = w.y;
                root.w = w.w;
                root.h = w.h;
                root.align = w.align.clone();
                root.id = w.id;
                root.component = None;
                root.cell = w.cell.clone();
                root.events.extend(w.events.iter().cloned());
                root.esphome_tap |= w.esphome_tap;
                if w.home_assistant_action.is_some() {
                    root.home_assistant_action = w.home_assistant_action.clone();
                }
                for (k, v) in &w.flags {
                    root.flags.insert(k.clone(), *v);
                }
                for (k, v) in &w.styles {
                    root.styles.entry(k.clone()).or_default().extend(v.clone());
                }
                root.walk(&mut |cw, _| {
                    self.expanded.insert(cw.name.clone(), cw.clone());
                });
                self.widget(&root, parent, var, parent_layout, sp, out, post);
                return;
            } else {
                self.warnings.push(format!("widget `{}` uses missing component `{cname}`", w.name));
                return;
            }
        }
        let Some(def) = widget_def(&w.kind) else {
            self.warnings.push(format!("unknown widget type `{}`", w.kind));
            return;
        };
        let parent_var = parent.as_ref().map(|(_, v)| v.clone());
        let pv = match parent_var.as_deref() {
            Some(v) => obj(v),
            // the root of a component function goes below the function's parameter
            None if self.function.is_some() => Arg::Raw("parent".into()),
            None => Arg::Null,
        };
        out.push(Stmt::Comment(format!("{} ({})", w.name, def.label)));

        // ---- create -----------------------------------------------------------------------
        let (cfunc, cargs): (&str, Vec<Arg>) = match w.kind.as_str() {
            "screen" => ("lv_obj_create", vec![Arg::Null]),
            "container" => ("lv_obj_create", vec![pv]),
            "button" => ("lv_button_create", vec![pv]),
            "label" => ("lv_label_create", vec![pv]),
            "image" => ("lv_image_create", vec![pv]),
            "line" => ("lv_line_create", vec![pv]),
            "switch" => ("lv_switch_create", vec![pv]),
            "checkbox" => ("lv_checkbox_create", vec![pv]),
            "slider" => ("lv_slider_create", vec![pv]),
            "dropdown" => ("lv_dropdown_create", vec![pv]),
            "roller" => ("lv_roller_create", vec![pv]),
            "textarea" => ("lv_textarea_create", vec![pv]),
            "spinbox" => ("lv_spinbox_create", vec![pv]),
            "keyboard" => ("lv_keyboard_create", vec![pv]),
            "buttonmatrix" => ("lv_buttonmatrix_create", vec![pv]),
            "arc" => ("lv_arc_create", vec![pv]),
            "bar" => ("lv_bar_create", vec![pv]),
            "led" => ("lv_led_create", vec![pv]),
            "spinner" => ("lv_spinner_create", vec![pv]),
            "scale" => ("lv_scale_create", vec![pv]),
            "chart" => ("lv_chart_create", vec![pv]),
            "table" => ("lv_table_create", vec![pv]),
            "qrcode" => ("lv_qrcode_create", vec![pv]),
            "calendar" => ("lv_calendar_create", vec![pv]),
            "list" => ("lv_list_create", vec![pv]),
            "list_button" => ("lv_list_add_button", vec![pv, {
                let icon = pstr(w, "icon");
                if icon.is_empty() { Arg::Null } else { self.image_arg(&icon).unwrap_or(Arg::Null) }
            }, Arg::Str(self.text(&pstr(w, "text")))]),
            "list_text" => ("lv_list_add_text", vec![pv, Arg::Str(self.text(&pstr(w, "text")))]),
            "tabview" => ("lv_tabview_create", vec![pv]),
            "tab" => ("lv_tabview_add_tab", vec![pv, Arg::Str(self.text(&pstr(w, "title")))]),
            "tileview" => ("lv_tileview_create", vec![pv]),
            "tile" => ("lv_tileview_add_tile", vec![pv, i(pint(w, "col")), i(pint(w, "row")), c(&enum_const("tile_dir", &pstr(w, "dir")))]),
            "msgbox" => ("lv_msgbox_create", vec![pv]),
            other => {
                self.warnings.push(format!("no code generator for `{other}`"));
                return;
            }
        };
        let mut cc = Call::new(cfunc, cargs).ret(var, OBJ);
        cc.widget = Some(w.id);
        out.push(Stmt::Call(cc));
        sp.globals.push((var.to_string(), OBJ));
        sp.widgets.push(WidgetInfo {
            id: w.id,
            var: var.to_string(),
            kind: w.kind.clone(),
            name: w.name.clone(),
            parent: parent.as_ref().map(|(pw, _)| pw.id),
            esphome_tap: w.esphome_tap,
            home_assistant_action: w.home_assistant_action.clone(),
        });
        let o = || obj(var);

        // ---- geometry ---------------------------------------------------------------------
        let skip_geom = matches!(w.kind.as_str(), "screen" | "tab" | "tile" | "list_button" | "list_text");
        if !skip_geom {
            // `LV_SIZE_CONTENT` has to be set explicitly for plain containers only (buttons, labels and
            // the rest already default to it). Widgets with an intrinsic size keep LVGL's default instead.
            let explicit_content = w.kind == "container";
            let skip = |d: Dim| d == Dim::Content && !explicit_content;
            match (skip(w.w), skip(w.h)) {
                (true, true) => {}
                (false, false) => out.push(call("lv_obj_set_size", vec![o(), dim_arg(w.w), dim_arg(w.h)])),
                (false, true) => out.push(call("lv_obj_set_width", vec![o(), dim_arg(w.w)])),
                (true, false) => out.push(call("lv_obj_set_height", vec![o(), dim_arg(w.h)])),
            }
            if parent_layout == "none" {
                // LVGL's keyboard / message box constructors align themselves (bottom / centre), which makes a
                // plain set_pos relative to that alignment: always state the alignment for them.
                let self_aligning = matches!(w.kind.as_str(), "keyboard" | "msgbox");
                if w.align != "top_left" || self_aligning {
                    out.push(call("lv_obj_align", vec![o(), c(&enum_const("align", &w.align)), i(w.x as i64), i(w.y as i64)]));
                } else if w.x != 0 || w.y != 0 {
                    out.push(call("lv_obj_set_pos", vec![o(), i(w.x as i64), i(w.y as i64)]));
                }
            }
        }

        // ---- layout -----------------------------------------------------------------------
        match w.layout.kind.as_str() {
            "flex" => {
                out.push(call("lv_obj_set_flex_flow", vec![o(), c(&enum_const("flex_flow", &w.layout.flow))]));
                out.push(call(
                    "lv_obj_set_flex_align",
                    vec![
                        o(),
                        c(&enum_const("flex_align", &w.layout.main)),
                        c(&enum_const("flex_align", &flex_cross(&w.layout))),
                        c(&enum_const("flex_align", &flex_track(&w.layout))),
                    ],
                ));
                if w.layout.cross == "baseline" {
                    if w.layout.flow.starts_with("row") {
                        // after the children exist and their fonts are known
                        post.push(call("ui_flex_baseline", vec![o()]));
                    } else {
                        self.warnings.push(format!("`{}`: text baseline alignment only works in row layouts", w.name));
                    }
                }
            }
            "grid" => {
                let tracks = |v: &Vec<String>| -> Vec<String> {
                    let mut t: Vec<String> = v.iter().map(|x| track_token(x)).collect();
                    if t.is_empty() {
                        t.push("fr:1".into());
                    }
                    t
                };
                out.push(call("lv_obj_set_grid_dsc_array", vec![o(), Arg::GridDsc(tracks(&w.layout.cols)), Arg::GridDsc(tracks(&w.layout.rows))]));
                out.push(call(
                    "lv_obj_set_grid_align",
                    vec![o(), c(&enum_const("grid_align", &w.layout.grid_col_align)), c(&enum_const("grid_align", &w.layout.grid_row_align))],
                ));
            }
            _ => {}
        }
        if let Some((pw, _)) = &parent {
            match pw.layout.kind.as_str() {
                "flex" if w.cell.grow > 0 => out.push(call("lv_obj_set_flex_grow", vec![o(), i(w.cell.grow as i64)])),
                "grid" => out.push(call(
                    "lv_obj_set_grid_cell",
                    vec![
                        o(),
                        c(&enum_const("grid_align", &w.cell.x_align)),
                        i(w.cell.col as i64),
                        i(w.cell.col_span.max(1) as i64),
                        c(&enum_const("grid_align", &w.cell.y_align)),
                        i(w.cell.row as i64),
                        i(w.cell.row_span.max(1) as i64),
                    ],
                )),
                _ => {}
            }
        }

        // ---- widget specific properties -----------------------------------------------------
        self.props(w, var, out, post);

        // ---- flags / states ---------------------------------------------------------------
        for (f, on) in &w.flags {
            let k = if *on { "ui_flag_add" } else { "ui_flag_remove" };
            out.push(call(k, vec![o(), c(&enum_const("flag", f))]));
        }
        for st in &w.states {
            out.push(call("lv_obj_add_state", vec![o(), c(&enum_const("state", st))]));
        }

        // ---- styles -----------------------------------------------------------------------
        for sr in &w.style_refs {
            let Some(sd) = self.p.style(&sr.style) else {
                self.warnings.push(format!("`{}` uses missing style `{}`", w.name, sr.style));
                continue;
            };
            if sd.blocks.is_empty() {
                out.push(call("lv_obj_add_style", vec![o(), Arg::Style(sr.style.clone()), c(&selector_const(&sr.selector))]));
                continue;
            }
            let map = self.style_blocks.get(&sr.style).cloned().unwrap_or_default();
            for rb in sd.resolved_blocks(&sr.selector) {
                if let Some(ident) = map.get(&rb.source) {
                    out.push(call("lv_obj_add_style", vec![o(), Arg::Style(ident.clone()), c(&selector_const(&rb.selector))]));
                }
            }
        }
        let mut sels: Vec<&String> = w.styles.keys().collect();
        sels.sort_by_key(|s| (s.contains(':'), s.to_string()));
        let mut list_var: Option<String> = None;
        for sel in sels {
            let props = &w.styles[sel];
            let selc = selector_const(sel);
            let (part, _) = crate::ops::parse_selector(sel);
            let target = if part.starts_with("list") {
                if w.kind != "dropdown" {
                    self.warnings.push(format!("`{}`: the `{part}` part only exists on drop-downs", w.name));
                    continue;
                }
                if list_var.is_none() {
                    let lv = self.derived(var, "list");
                    out.push(Stmt::Call(Call::new("lv_dropdown_get_list", vec![o()]).ret(&lv, OBJ)));
                    list_var = Some(lv);
                }
                obj(list_var.as_ref().unwrap())
            } else {
                o()
            };
            for sp_def in registry::style_props() {
                if let Some(v) = props.get(sp_def.key) {
                    if let Some(a) = self.style_value(sp_def.key, v) {
                        out.push(call(&format!("lv_obj_set_style_{}", style_c_name(sp_def.key)), vec![target.clone(), a, c(&selc)]));
                    }
                }
            }
        }

        // ---- LVGL quirk: the last grid line of a chart sits one pixel *outside* the widget when
        // the matching padding is 0 and there is no border, so it is clipped away. One pixel of
        // padding brings it back.
        if w.kind == "chart" {
            let main_val = |key: &str| -> Option<serde_json::Value> {
                let mut v = None;
                for sr in &w.style_refs {
                    let (part, st) = crate::ops::parse_selector(&sr.selector);
                    if part == "main" && st.is_empty() {
                        if let Some(x) = self.p.style(&sr.style).and_then(|st| st.props.get(key)) {
                            v = Some(x.clone());
                        }
                    }
                }
                if let Some(x) = w.styles.get("main").and_then(|m| m.get(key)) {
                    v = Some(x.clone());
                }
                v
            };
            let zero = |key: &str| main_val(key).and_then(|x| x.as_i64().or_else(|| x.as_f64().map(|f| f as i64))) == Some(0);
            let no_border = zero("border_width");
            if no_border {
                if pint(w, "h_div") > 1 && zero("pad_bottom") {
                    out.push(call("lv_obj_set_style_pad_bottom", vec![o(), i(1), c("LV_PART_MAIN | LV_STATE_DEFAULT")]));
                }
                if pint(w, "v_div") > 1 && zero("pad_right") {
                    out.push(call("lv_obj_set_style_pad_right", vec![o(), i(1), c("LV_PART_MAIN | LV_STATE_DEFAULT")]));
                }
            }
        }

        // ---- bindings ---------------------------------------------------------------------
        for b in &w.bindings {
            let Some(var_kind) = self.p.variable(&b.variable).map(|v| v.kind.clone()) else {
                self.warnings.push(format!("`{}` binds to missing variable `{}`", w.name, b.variable));
                continue;
            };
            let vref = Arg::Var(b.variable.clone());
            let float = var_kind == "float";
            match (b.prop.as_str(), w.kind.as_str()) {
                ("text", "label") => {
                    // an empty format means "show the variable as is"
                    let fmt = if b.format.is_empty() { super::ops::default_text_format(&var_kind).to_string() } else { super::ops::fit_format(&b.format, &var_kind) };
                    let fmt = self.text(&fmt);
                    if float {
                        out.push(call("ui_label_bind_float", vec![o(), vref, s(&crate::float::label_format(&fmt))]));
                    } else {
                        out.push(call("lv_label_bind_text", vec![o(), vref, s(&fmt)]));
                    }
                }
                ("value", "arc") if float => out.push(call("ui_arc_bind_float", vec![o(), vref])),
                ("value", "slider") if float => out.push(call("ui_slider_bind_float", vec![o(), vref])),
                ("value", "roller" | "dropdown") | ("checked", _) if float => {
                    self.warnings.push(format!("binding `{}` of `{}` needs an integer variable; `{}` is a float", b.prop, w.name, b.variable));
                }
                ("value", "arc") => out.push(call("lv_arc_bind_value", vec![o(), vref])),
                ("value", "slider") => out.push(call("lv_slider_bind_value", vec![o(), vref])),
                ("value", "spinbox") if self.p.export.language == "esphome" => out.push(call("lv_spinbox_bind_value", vec![o(), vref])),
                ("value", "roller") => out.push(call("lv_roller_bind_value", vec![o(), vref])),
                ("value", "dropdown") => out.push(call("lv_dropdown_bind_value", vec![o(), vref])),
                ("checked", _) => out.push(call("lv_obj_bind_checked", vec![o(), vref])),
                ("hidden_if_eq", _) => {
                    let value = if float { i64::from(b.value) * crate::float::SCALE } else { i64::from(b.value) };
                    out.push(call("lv_obj_bind_flag_if_eq", vec![o(), vref, c("LV_OBJ_FLAG_HIDDEN"), i(value)]));
                }
                (prop, kind) => self.warnings.push(format!("binding `{prop}` is not supported on `{kind}` (`{}`)", w.name)),
            }
        }

        // ---- events -----------------------------------------------------------------------
        // (a component function has none: what a copy does is up to the program that creates it)
        let events: &[EventHandler] = match &self.function {
            Some(c) => {
                if !w.events.is_empty() {
                    self.warnings.push(format!("component `{c}`: the actions on `{}` are not part of {}_create; add them in your code", w.name, self.var(c)));
                }
                &[]
            }
            None => &w.events,
        };
        for ev in events {
            let n = self.handler_counts.entry(format!("{}_{}", w.name, ev.trigger)).or_insert(0);
            *n += 1;
            let suffix = if *n > 1 { format!("_{}", *n) } else { String::new() };
            let hname = format!("{}_on_{}_{}{}", self.prefix, w.name, ev.trigger, suffix);
            let body = self.action(&ev.action, &ev.args);
            let adef = registry::action_def(&ev.action).map(|a| a.label).unwrap_or("action");
            sp.handlers.push(Handler { name: hname.clone(), comment: format!("{} on {}: {}", ev.trigger, w.name, adef), body });
            out.push(call("lv_obj_add_event_cb", vec![o(), Arg::FnPtr(hname), c(&enum_const("event", &ev.trigger)), Arg::Null]));
        }

        // ---- children ---------------------------------------------------------------------
        if !w.children.is_empty() {
            out.push(Stmt::Blank);
        }
        for ch in &w.children {
            let cvar = self.var(&ch.name);
            self.widget(ch, Some((w, var.to_string())), &cvar, &w.layout.kind, sp, out, post);
        }
    }

    // ---------------------------------------------------------------------------------------
    // Widget specific property calls
    // ---------------------------------------------------------------------------------------

    fn props(&mut self, w: &Widget, var: &str, out: &mut Vec<Stmt>, post: &mut Vec<Stmt>) {
        let o = || obj(var);
        let anim_off = || c("LV_ANIM_OFF");
        match w.kind.as_str() {
            "label" => {
                out.push(call("lv_label_set_text", vec![o(), Arg::Str(self.text(&pstr(w, "text")))]));
                let lm = pstr(w, "long_mode");
                if lm != "wrap" {
                    out.push(call("lv_label_set_long_mode", vec![o(), c(&enum_const("label_long_mode", &lm))]));
                }
            }
            "image" => {
                let src = pstr(w, "src");
                if let Some(a) = self.image_arg(&src) {
                    out.push(call("lv_image_set_src", vec![o(), a]));
                }
                let sc = pint(w, "scale");
                if sc != 256 {
                    out.push(call("lv_image_set_scale", vec![o(), i(sc)]));
                }
                let rot = propv(w, "rotation").as_f64().unwrap_or(0.0);
                if rot != 0.0 {
                    out.push(call("lv_image_set_rotation", vec![o(), i((rot * 10.0).round() as i64)]));
                }
                if !pbool(w, "antialias") {
                    out.push(call("lv_image_set_antialias", vec![o(), Arg::Bool(false)]));
                }
                let al = pstr(w, "inner_align");
                if al != "default" && al != "center" {
                    out.push(call("lv_image_set_inner_align", vec![o(), c(&enum_const("image_align", &al))]));
                }
            }
            "line" => {
                let pts: Vec<(i32, i32)> = propv(w, "points")
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|p| {
                                let p = p.as_array()?;
                                Some((p.first()?.as_f64()? as i32, p.get(1)?.as_f64()? as i32))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                if pts.len() >= 2 {
                    let n = pts.len() as i64;
                    out.push(call("lv_line_set_points", vec![o(), Arg::PointArray(pts), i(n)]));
                }
                if pbool(w, "y_invert") {
                    out.push(call("lv_line_set_y_invert", vec![o(), Arg::Bool(true)]));
                }
            }
            "switch" => {
                let ori = pstr(w, "orientation");
                if ori != "auto" {
                    out.push(call("lv_switch_set_orientation", vec![o(), c(&enum_const("switch_orientation", &ori))]));
                }
            }
            "checkbox" => out.push(call("lv_checkbox_set_text", vec![o(), Arg::Str(self.text(&pstr(w, "text")))])),
            "slider" => {
                out.push(call("lv_slider_set_mode", vec![o(), c(&enum_const("slider_mode", &pstr(w, "mode")))]));
                let ori = pstr(w, "orientation");
                if ori != "auto" {
                    out.push(call("lv_slider_set_orientation", vec![o(), c(&enum_const("slider_orientation", &ori))]));
                }
                out.push(call("lv_slider_set_range", vec![o(), i(pint(w, "min")), i(pint(w, "max"))]));
                out.push(call("lv_slider_set_value", vec![o(), i(pint(w, "value")), anim_off()]));
                if pstr(w, "mode") == "range" {
                    out.push(call("lv_slider_set_start_value", vec![o(), i(pint(w, "left_value")), anim_off()]));
                }
            }
            "dropdown" => {
                out.push(call("lv_dropdown_set_options", vec![o(), Arg::Str(self.text(&pstr(w, "options")))]));
                out.push(call("lv_dropdown_set_selected", vec![o(), i(pint(w, "selected"))]));
                let t = self.text(&pstr(w, "text"));
                if !t.is_empty() {
                    out.push(call("lv_dropdown_set_text", vec![o(), Arg::Str(t)]));
                }
                let d = pstr(w, "dir");
                if d != "bottom" {
                    out.push(call("lv_dropdown_set_dir", vec![o(), c(&enum_const("dir", &d))]));
                }
                if !pbool(w, "highlight") {
                    out.push(call("lv_dropdown_set_selected_highlight", vec![o(), Arg::Bool(false)]));
                }
            }
            "roller" => {
                out.push(call("lv_roller_set_options", vec![o(), Arg::Str(self.text(&pstr(w, "options"))), c(&enum_const("roller_mode", &pstr(w, "mode")))]));
                if pint(w, "visible_rows") > 0 {
                    out.push(call("lv_roller_set_visible_row_count", vec![o(), i(pint(w, "visible_rows"))]));
                }
                out.push(call("lv_roller_set_selected", vec![o(), i(pint(w, "selected")), anim_off()]));
            }
            "textarea" => {
                let t = self.text(&pstr(w, "text"));
                if !t.is_empty() {
                    out.push(call("lv_textarea_set_text", vec![o(), Arg::Str(t)]));
                }
                let ph = self.text(&pstr(w, "placeholder"));
                if !ph.is_empty() {
                    out.push(call("lv_textarea_set_placeholder_text", vec![o(), Arg::Str(ph)]));
                }
                if pbool(w, "one_line") {
                    out.push(call("lv_textarea_set_one_line", vec![o(), Arg::Bool(true)]));
                    // a single line scrolls sideways with the cursor; a scrollbar line under the text is just noise
                    out.push(call("lv_obj_set_scrollbar_mode", vec![o(), c("LV_SCROLLBAR_MODE_OFF")]));
                }
                if pbool(w, "password") {
                    out.push(call("lv_textarea_set_password_mode", vec![o(), Arg::Bool(true)]));
                }
                let ml = pint(w, "max_length");
                if ml > 0 {
                    out.push(call("lv_textarea_set_max_length", vec![o(), i(ml)]));
                }
                let ac = self.text(&pstr(w, "accepted_chars"));
                if !ac.is_empty() {
                    out.push(call("lv_textarea_set_accepted_chars", vec![o(), Arg::Str(ac)]));
                }
            }
            "spinbox" => {
                out.push(call("lv_spinbox_set_range", vec![o(), i(pint(w, "min")), i(pint(w, "max"))]));
                let digits = pint(w, "digits").max(1);
                let sep = pint(w, "separator").min(digits - 1).max(0);
                out.push(call("lv_spinbox_set_digit_format", vec![o(), i(digits), i(sep)]));
                out.push(call("lv_spinbox_set_step", vec![o(), i(pint(w, "step"))]));
                out.push(call("lv_spinbox_set_value", vec![o(), i(pint(w, "value"))]));
            }
            "keyboard" => {
                out.push(call("lv_keyboard_set_mode", vec![o(), c(&enum_const("keyboard_mode", &pstr(w, "mode")))]));
                let ta = pstr(w, "textarea");
                if !ta.is_empty() && self.widget_exists(&ta) {
                    post.push(call("lv_keyboard_set_textarea", vec![o(), obj(&self.var(&ta))]));
                    // lv_keyboard_set_textarea() marks the text area as focused; while the keyboard
                    // starts hidden the text area must not look focused (show/hide actions on the
                    // keyboard move the focus look along with it)
                    if w.flags.get("hidden").copied().unwrap_or(false) {
                        post.push(call("lv_obj_remove_state", vec![obj(&self.var(&ta)), c("LV_STATE_FOCUSED")]));
                    }
                }
            }
            "buttonmatrix" => {
                let mut map: Vec<String> = vec![];
                let text = self.text(&pstr(w, "map"));
                let rows: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
                for (ri, row) in rows.iter().enumerate() {
                    if ri > 0 {
                        map.push("\n".into());
                    }
                    for b in row.split_whitespace() {
                        map.push(b.to_string());
                    }
                }
                map.push(String::new());
                out.push(call("lv_buttonmatrix_set_map", vec![o(), Arg::StrArray(map)]));
                let checked = pint(w, "checked");
                if pbool(w, "one_checked") || checked >= 0 {
                    // buttons only toggle when they are checkable
                    out.push(call("lv_buttonmatrix_set_button_ctrl_all", vec![o(), c("LV_BUTTONMATRIX_CTRL_CHECKABLE")]));
                }
                if pbool(w, "one_checked") {
                    out.push(call("lv_buttonmatrix_set_one_checked", vec![o(), Arg::Bool(true)]));
                }
                if checked >= 0 {
                    out.push(call("lv_buttonmatrix_set_button_ctrl", vec![o(), i(checked), c("LV_BUTTONMATRIX_CTRL_CHECKED")]));
                }
            }
            "arc" => {
                out.push(call("lv_arc_set_range", vec![o(), i(pint(w, "min")), i(pint(w, "max"))]));
                out.push(call("lv_arc_set_bg_angles", vec![o(), i(pint(w, "bg_start")), i(pint(w, "bg_end"))]));
                out.push(call("lv_arc_set_rotation", vec![o(), i(pint(w, "rotation"))]));
                out.push(call("lv_arc_set_mode", vec![o(), c(&enum_const("arc_mode", &pstr(w, "mode")))]));
                out.push(call("lv_arc_set_value", vec![o(), i(pint(w, "value"))]));
                if pbool(w, "display_only") {
                    out.push(call("ui_flag_remove", vec![o(), c("LV_OBJ_FLAG_CLICKABLE")]));
                    out.push(call("lv_obj_set_style_bg_opa", vec![o(), i(0), c("LV_PART_KNOB | LV_STATE_DEFAULT")]));
                }
                if !pbool(w, "show_indicator") {
                    out.push(call("lv_obj_set_style_arc_opa", vec![o(), i(0), c("LV_PART_INDICATOR | LV_STATE_DEFAULT")]));
                }
            }
            "bar" => {
                out.push(call("lv_bar_set_mode", vec![o(), c(&enum_const("bar_mode", &pstr(w, "mode")))]));
                let ori = pstr(w, "orientation");
                if ori != "auto" {
                    out.push(call("lv_bar_set_orientation", vec![o(), c(&enum_const("bar_orientation", &ori))]));
                }
                out.push(call("lv_bar_set_range", vec![o(), i(pint(w, "min")), i(pint(w, "max"))]));
                out.push(call("lv_bar_set_value", vec![o(), i(pint(w, "value")), anim_off()]));
                if pstr(w, "mode") == "range" {
                    out.push(call("lv_bar_set_start_value", vec![o(), i(pint(w, "start_value")), anim_off()]));
                }
            }
            "led" => {
                out.push(call("lv_led_set_color", vec![o(), Arg::Color(pcolor(w, "led_color"))]));
                if pbool(w, "on") {
                    out.push(call("lv_led_set_brightness", vec![o(), i(pint(w, "brightness"))]));
                } else {
                    out.push(call("lv_led_off", vec![o()]));
                }
            }
            "spinner" => {
                out.push(call("lv_spinner_set_anim_params", vec![o(), i(pint(w, "duration")), i(pint(w, "arc_length").max(180))]));
            }
            "scale" => {
                out.push(call("lv_scale_set_mode", vec![o(), c(&enum_const("scale_mode", &pstr(w, "mode")))]));
                out.push(call("lv_scale_set_range", vec![o(), i(pint(w, "min")), i(pint(w, "max"))]));
                out.push(call("lv_scale_set_total_tick_count", vec![o(), i(pint(w, "tick_count"))]));
                out.push(call("lv_scale_set_major_tick_every", vec![o(), i(pint(w, "major_every"))]));
                out.push(call("lv_scale_set_label_show", vec![o(), Arg::Bool(pbool(w, "show_labels"))]));
                if pstr(w, "mode").starts_with("round") {
                    out.push(call("lv_scale_set_angle_range", vec![o(), i(pint(w, "angle_range"))]));
                    out.push(call("lv_scale_set_rotation", vec![o(), i(pint(w, "rotation"))]));
                }
            }
            "chart" => {
                out.push(call("lv_chart_set_type", vec![o(), c(&enum_const("chart_type", &pstr(w, "type")))]));
                out.push(call("lv_chart_set_point_count", vec![o(), i(pint(w, "point_count"))]));
                out.push(call("lv_chart_set_axis_range", vec![o(), c("LV_CHART_AXIS_PRIMARY_Y"), i(pint(w, "y_min")), i(pint(w, "y_max"))]));
                out.push(call("lv_chart_set_div_line_count", vec![o(), i(pint(w, "h_div")), i(pint(w, "v_div"))]));
                if !pbool(w, "show_points") {
                    out.push(call("lv_obj_set_style_width", vec![o(), i(0), c("LV_PART_INDICATOR | LV_STATE_DEFAULT")]));
                    out.push(call("lv_obj_set_style_height", vec![o(), i(0), c("LV_PART_INDICATOR | LV_STATE_DEFAULT")]));
                }
                if let Some(series) = propv(w, "series").as_array() {
                    for (si, ser) in series.iter().enumerate() {
                        let sv = self.derived(var, &format!("series{}", si + 1));
                        let col = ser.get("color").and_then(|c| c.as_str()).and_then(parse_color).unwrap_or(0x2196F3);
                        let mut cc = Call::new("lv_chart_add_series", vec![o(), Arg::Color(col), c("LV_CHART_AXIS_PRIMARY_Y")]).ret(&sv, "lv_chart_series_t *");
                        cc.widget = None;
                        out.push(Stmt::Call(cc));
                        let vals: Vec<i64> = ser.get("values").and_then(|v| v.as_array()).map(|a| a.iter().map(|x| x.as_f64().unwrap_or(0.0).round() as i64).collect()).unwrap_or_default();
                        if !vals.is_empty() {
                            let n = vals.len() as i64;
                            out.push(call("lv_chart_set_series_values", vec![o(), obj(&sv), Arg::IntArray(vals), i(n)]));
                        }
                    }
                }
            }
            "table" => {
                let rows = pint(w, "rows").max(1);
                let cols = pint(w, "cols").max(1);
                out.push(call("lv_table_set_column_count", vec![o(), i(cols)]));
                out.push(call("lv_table_set_row_count", vec![o(), i(rows)]));
                for cidx in 0..cols {
                    out.push(call("lv_table_set_column_width", vec![o(), i(cidx), i(pint(w, "col_width"))]));
                }
                if let Some(cells) = propv(w, "cells").as_array() {
                    for (r, row) in cells.iter().enumerate().take(rows as usize) {
                        if let Some(row) = row.as_array() {
                            for (cc, v) in row.iter().enumerate().take(cols as usize) {
                                if let Some(t) = v.as_str() {
                                    if !t.is_empty() {
                                        out.push(call("lv_table_set_cell_value", vec![o(), i(r as i64), i(cc as i64), Arg::Str(self.text(t))]));
                                    }
                                }
                            }
                        }
                    }
                }
            }
            "qrcode" => {
                out.push(call("lv_qrcode_set_size", vec![o(), i(pint(w, "size"))]));
                out.push(call("lv_qrcode_set_dark_color", vec![o(), Arg::Color(pcolor(w, "dark_color"))]));
                out.push(call("lv_qrcode_set_light_color", vec![o(), Arg::Color(pcolor(w, "light_color"))]));
                let data = self.text(&pstr(w, "data"));
                let len = data.len() as i64;
                out.push(call("lv_qrcode_update", vec![o(), Arg::Str(data), i(len)]));
            }
            "calendar" => {
                out.push(call("lv_calendar_set_today_date", vec![o(), i(pint(w, "today_year")), i(pint(w, "today_month")), i(pint(w, "today_day"))]));
                out.push(call("lv_calendar_set_month_shown", vec![o(), i(pint(w, "shown_year")), i(pint(w, "shown_month"))]));
                match pstr(w, "header").as_str() {
                    "arrow" => out.push(call("lv_calendar_add_header_arrow", vec![o()])),
                    "dropdown" => out.push(call("lv_calendar_add_header_dropdown", vec![o()])),
                    _ => {}
                }
            }
            "tabview" => {
                let idx = pint(w, "active_tab").clamp(0, (w.children.len() as i64 - 1).max(0));
                if idx > 0 {
                    // after the tabs exist, so it goes to `post`
                    post.push(call("lv_tabview_set_active", vec![o(), i(idx), c("LV_ANIM_OFF")]));
                }
                out.push(call("lv_tabview_set_tab_bar_position", vec![o(), c(&enum_const("dir", &pstr(w, "tab_position")))]));
                out.push(call("lv_tabview_set_tab_bar_size", vec![o(), i(pint(w, "tab_size"))]));
            }
            "tileview" => {
                let idx = pint(w, "active_tile");
                if idx > 0 {
                    if let Some(t) = w.children.get(idx as usize) {
                        post.push(call("lv_tileview_set_tile_by_index", vec![o(), i(pint(t, "col")), i(pint(t, "row")), c("LV_ANIM_OFF")]));
                    }
                }
            }
            "msgbox" => {
                let t = self.text(&pstr(w, "title"));
                if !t.is_empty() {
                    out.push(call("lv_msgbox_add_title", vec![o(), Arg::Str(t)]));
                }
                let tx = self.text(&pstr(w, "text"));
                if !tx.is_empty() {
                    out.push(call("lv_msgbox_add_text", vec![o(), Arg::Str(tx)]));
                }
                if pbool(w, "close_button") {
                    out.push(call("lv_msgbox_add_close_button", vec![o()]));
                }
                for (bi, b) in pstr(w, "buttons").lines().filter(|l| !l.trim().is_empty()).enumerate() {
                    let bv = self.derived(var, &format!("btn{}", bi + 1));
                    out.push(Stmt::Call(Call::new("lv_msgbox_add_footer_button", vec![o(), Arg::Str(self.text(b))]).ret(&bv, OBJ)));
                }
            }
            _ => {}
        }
    }

    // ---------------------------------------------------------------------------------------
    // Actions
    // ---------------------------------------------------------------------------------------

    /// Whether a widget name exists on a screen or inside an expanded component instance.
    fn widget_exists(&self, name: &str) -> bool {
        self.p.find_by_name(name).is_some() || self.expanded.contains_key(name)
    }

    /// Kind of a widget on a screen or inside an expanded component instance (an instance itself
    /// reports its component root's kind).
    fn widget_kind(&self, name: &str) -> Option<String> {
        if let Some(w) = self.p.find_by_name(name) {
            let mut kind = w.kind.clone();
            if let Some(cn) = &w.component {
                if let Some(cc) = self.p.component(cn) {
                    kind = cc.root.kind.clone();
                }
            }
            return Some(kind);
        }
        self.expanded.get(name).map(|w| w.kind.clone())
    }

    /// The text area a keyboard links to, when that text area exists (including inside expanded
    /// component instances).
    fn keyboard_textarea(&self, name: &str) -> Option<String> {
        let w = self
            .p
            .find_by_name(name)
            .filter(|w| w.kind == "keyboard")
            .or_else(|| self.expanded.get(name).filter(|w| w.kind == "keyboard"))?;
        let ta = w.prop_str("textarea")?;
        if !ta.is_empty() && self.widget_exists(ta) {
            Some(ta.to_string())
        } else {
            None
        }
    }

    fn target_var(&mut self, args: &Props) -> Option<(String, String)> {
        let name = args.get("target").and_then(|v| v.as_str()).unwrap_or("");
        if let Some(kind) = self.widget_kind(name) {
            return Some((self.var(name), kind));
        }
        self.warnings.push(format!("action target `{name}` does not exist"));
        None
    }

    fn action(&mut self, kind: &str, args: &Props) -> Vec<Stmt> {
        let sarg = |k: &str| args.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
        let narg = |k: &str| args.get(k).and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f as i64))).unwrap_or(0);
        let barg = |k: &str| args.get(k).and_then(|v| v.as_bool()).unwrap_or(false);
        let mut out = vec![];
        match kind {
            "change_screen" => {
                let name = sarg("screen");
                if !self.p.screen_by_name(&name).is_some_and(|s| !s.shared_layer) {
                    self.warnings.push(format!("action targets missing screen `{name}`"));
                    return out;
                }
                let target = obj(&self.var(&name));
                let anim = sarg("anim");
                if anim == "none" || anim.is_empty() {
                    out.push(call("lv_screen_load", vec![target]));
                } else {
                    out.push(call(
                        "lv_screen_load_anim",
                        vec![target, c(&enum_const("screen_anim", &anim)), i(narg("time")), i(narg("delay")), Arg::Bool(false)],
                    ));
                }
            }
            "set_text" => {
                if let Some((v, k)) = self.target_var(args) {
                    let f = match k.as_str() {
                        "label" => "lv_label_set_text",
                        "checkbox" => "lv_checkbox_set_text",
                        "textarea" => "lv_textarea_set_text",
                        "dropdown" => "lv_dropdown_set_text",
                        _ => {
                            self.warnings.push(format!("set_text is not supported on `{k}`"));
                            return out;
                        }
                    };
                    out.push(call(f, vec![obj(&v), Arg::Str(self.text(&sarg("text")))]));
                }
            }
            "set_value" => {
                if let Some((v, k)) = self.target_var(args) {
                    let anim = c(if barg("animate") { "LV_ANIM_ON" } else { "LV_ANIM_OFF" });
                    let n = i(narg("value"));
                    let st = match k.as_str() {
                        "arc" => call("lv_arc_set_value", vec![obj(&v), n]),
                        "slider" => call("lv_slider_set_value", vec![obj(&v), n, anim]),
                        "bar" => call("lv_bar_set_value", vec![obj(&v), n, anim]),
                        "roller" => call("lv_roller_set_selected", vec![obj(&v), n, anim]),
                        "dropdown" => call("lv_dropdown_set_selected", vec![obj(&v), n]),
                        "spinbox" => call("lv_spinbox_set_value", vec![obj(&v), n]),
                        "led" => call("lv_led_set_brightness", vec![obj(&v), n]),
                        _ => {
                            self.warnings.push(format!("set_value is not supported on `{k}`"));
                            return out;
                        }
                    };
                    out.push(st);
                }
            }
            "show" | "hide" | "toggle_visibility" => {
                if let Some((v, _)) = self.target_var(args) {
                    let f = match kind {
                        "show" => "ui_flag_remove",
                        "hide" => "ui_flag_add",
                        _ => "ui_flag_toggle",
                    };
                    out.push(call(f, vec![obj(&v), c("LV_OBJ_FLAG_HIDDEN")]));
                    // a keyboard that is linked to a text area carries the "focused" look with it
                    let linked = args.get("target").and_then(|t| t.as_str()).and_then(|name| self.keyboard_textarea(name));
                    if let (Some(ta), true) = (linked, kind != "toggle_visibility") {
                        let f = if kind == "show" { "lv_obj_add_state" } else { "lv_obj_remove_state" };
                        out.push(call(f, vec![obj(&self.var(&ta)), c("LV_STATE_FOCUSED")]));
                    }
                }
            }
            "add_state" | "clear_state" | "toggle_state" => {
                if let Some((v, _)) = self.target_var(args) {
                    let f = match kind {
                        "add_state" => "lv_obj_add_state",
                        "clear_state" => "lv_obj_remove_state",
                        _ => "ui_state_toggle",
                    };
                    out.push(call(f, vec![obj(&v), c(&enum_const("state", &sarg("state")))]));
                }
            }
            "add_flag" | "clear_flag" => {
                if let Some((v, _)) = self.target_var(args) {
                    let f = if kind == "add_flag" { "ui_flag_add" } else { "ui_flag_remove" };
                    out.push(call(f, vec![obj(&v), c(&enum_const("flag", &sarg("flag")))]));
                }
            }
            "set_variable" => {
                let name = sarg("variable");
                match self.p.variable(&name) {
                    Some(var) if var.kind == "string" => out.push(call("lv_subject_set_string", vec![Arg::Var(name), Arg::Str(self.text(&sarg("value")))])),
                    Some(var) if var.kind == "float" => {
                        let v = sarg("value").trim().parse::<f64>().ok().filter(|v| v.is_finite()).unwrap_or(0.0);
                        out.push(call("lv_subject_set_int", vec![Arg::Var(name), i(crate::float::thousandths(v))]));
                    }
                    Some(_) => out.push(call("lv_subject_set_int", vec![Arg::Var(name), i(sarg("value").trim().parse::<i64>().unwrap_or(0))])),
                    None => self.warnings.push(format!("action uses missing variable `{name}`")),
                }
            }
            "increment_variable" => {
                let name = sarg("variable");
                let delta = args.get("delta").and_then(|v| v.as_f64()).unwrap_or(0.0);
                match self.p.variable(&name) {
                    Some(var) if var.kind == "int" => {
                        if delta.fract() != 0.0 {
                            self.warnings.push(format!("variable `{name}` is an integer: a step of {delta} is rounded to {}; make it a float variable to keep the decimals", delta.round()));
                        }
                        out.push(call("ui_subject_inc", vec![Arg::Var(name), i(delta.round() as i64)]));
                    }
                    Some(var) if var.kind == "float" => out.push(call("ui_subject_inc", vec![Arg::Var(name), i(crate::float::thousandths(delta))])),
                    Some(_) => self.warnings.push(format!("variable `{name}` is not a number")),
                    None => self.warnings.push(format!("action uses missing variable `{name}`")),
                }
            }
            "play_animation" => out.extend(self.play_animation(&sarg("animation"))),
            "call_function" => {
                let name = sarg("name");
                if !super::ops::is_c_ident(&name) {
                    self.warnings.push(format!("`{name}` is not a valid C function name"));
                } else {
                    self.user_fns.insert(name.clone());
                    out.push(call(&name, vec![Arg::Event]));
                }
            }
            other => self.warnings.push(format!("unknown action `{other}`")),
        }
        out
    }

    fn play_animation(&mut self, name: &str) -> Vec<Stmt> {
        let mut out = vec![];
        let Some(a) = self.p.animations.iter().find(|a| a.name == name) else {
            self.warnings.push(format!("animation `{name}` does not exist"));
            return out;
        };
        for st in &a.steps {
            if self.p.find_by_name(&st.target).is_none() {
                self.warnings.push(format!("animation `{name}` targets missing widget `{}`", st.target));
                continue;
            }
            let prop = format!("UI_ANIM_{}", st.prop.to_uppercase());
            out.push(call(
                "ui_anim_start",
                vec![
                    obj(&self.var(&st.target)),
                    c(&prop),
                    i(st.from),
                    i(st.to),
                    i(st.duration as i64),
                    i(st.delay as i64),
                    Arg::FnPtr(format!("lv_anim_path_{}", st.easing)),
                    i(st.repeat as i64),
                    i(st.playback as i64),
                ],
            ));
        }
        out
    }
}

fn track_token(t: &str) -> String {
    let t = t.trim();
    if t.eq_ignore_ascii_case("content") || t.eq_ignore_ascii_case("auto") {
        "content".into()
    } else if let Some(n) = t.strip_suffix("fr") {
        format!("fr:{}", n.trim().parse::<i32>().unwrap_or(1).max(1))
    } else {
        format!("px:{}", t.trim_end_matches("px").trim().parse::<i32>().unwrap_or(50))
    }
}

fn collect_prefix_map(w: &Widget, prefix: &str, sep: &str, map: &mut HashMap<String, String>) {
    for ch in &w.children {
        map.insert(ch.name.clone(), format!("{prefix}{sep}{}", ch.name));
        collect_prefix_map(ch, prefix, sep, map);
    }
}

/// Point widget-name references inside an expanded component (event targets, linked keyboard text
/// areas) at the prefixed widget names.
fn rewrite_widget_refs_map(w: &mut Widget, map: &HashMap<String, String>) {
    if let Some(def) = widget_def(&w.kind) {
        for p in &def.props {
            if matches!(p.kind, PropKind::Widget) {
                if let Some(Value::String(s)) = w.props.get_mut(p.key) {
                    if let Some(new) = map.get(s) {
                        *s = new.clone();
                    }
                }
            }
        }
    }
    for e in w.events.iter_mut() {
        let Some(def) = registry::action_def(&e.action) else { continue };
        for a in &def.args {
            if matches!(a.kind, PropKind::Widget) {
                if let Some(Value::String(s)) = e.args.get_mut(a.key) {
                    if let Some(new) = map.get(s) {
                        *s = new.clone();
                    }
                }
            }
        }
    }
}

fn apply_prefix(w: &mut Widget, prefix: &str, sep: &str, map: &HashMap<String, String>) {
    rewrite_widget_refs_map(w, map);
    for ch in w.children.iter_mut() {
        ch.name = format!("{prefix}{sep}{}", ch.name);
        ch.id = 0; // internals of an instance are not individually addressable
        apply_prefix(ch, prefix, sep, map);
    }
}

fn prefix_names(w: &mut Widget, prefix: &str, sep: &str) {
    let mut map = HashMap::new();
    map.insert(w.name.clone(), prefix.to_string());
    collect_prefix_map(w, prefix, sep, &mut map);
    apply_prefix(w, prefix, sep, &map);
}
