//! ESPHome export: the IR turned into the `lvgl:` component's YAML.
//!
//! ESPHome describes a UI declaratively (`lvgl: pages: - widgets: - label: ...`), so this backend first rebuilds the
//! widget tree from the IR (a create call opens a node, the calls that follow set its properties), then writes each
//! node as ESPHome configuration. Like the C and MicroPython exports it starts from the one [`Program`] the preview runs.
//!
//! * Style properties keep their LVGL names (`bg_color`, `pad_top`, ...), the part and state selectors become the nested
//!   `indicator:` / `pressed:` blocks ESPHome uses.
//! * Actions become ESPHome actions (`lvgl.page.show`, `lvgl.label.update`, `lvgl.widget.hide`, ...). What has no ESPHome
//!   action (property animations, toggles) runs as a C++ lambda against LVGL 9.6, the version ESPHome bundles; the lambdas
//!   call the helpers of `ui_helpers.h`.
//! * ESPHome has no variables with bindings, so a project variable becomes a `globals` entry and every bound widget is
//!   refreshed by one `script` that actions run after changing the variable.
//! * Widgets ESPHome does not have (chart, scale, calendar, message box) are left out with a warning.
//!
//! Output, laid out for an ESPHome dashboard (which lists every YAML file at the top of its folder): `<name>.yaml` (the
//! part you fill in: board, Wi-Fi, sensors; see [`device_name`]) and a hidden folder `.<name>/` with `ui.yaml` (a package:
//! `lvgl:`, fonts, images, variables, scripts), `hardware.yaml` for boards whose wiring is known (display, touch,
//! backlight, LVGL display/touch/idle wiring), `preview.yaml` + `preview-ui.yaml` (runs the UI in a window on your
//! computer), the assets and the helper headers.
//!
//! ESPHome resolves `file:` and `includes:` paths against the folder of the configuration being run, not of the package
//! that names them. So `ui.yaml` says `.<name>/assets/...`, and the preview, which runs from inside the hidden folder,
//! has its own copy without the prefix.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

use crate::assets;
use crate::codegen::{GeneratedFile, GENERATOR};
use crate::emit::{build_program, c_only_components};
use crate::hw::{Backlight, Bus, Hw, TouchBus};
use crate::ir::*;
use crate::model::*;

// ---------------------------------------------------------------------------------------------
// A tiny YAML tree and writer
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Debug)]
enum Y {
    /// Written as is (numbers, booleans, ids, enum names, `50%`).
    P(String),
    /// A quoted string.
    S(String),
    /// `!lambda` block (a value computed by C++).
    Lam(String),
    /// A plain `|-` block: the `lambda:` action.
    Blk(String),
    M(Vec<(String, Y)>),
    L(Vec<Y>),
}

fn num(n: impl std::fmt::Display) -> Y {
    Y::P(n.to_string())
}

fn quote(s: &str) -> String {
    let mut o = String::from("\"");
    for ch in s.chars() {
        match ch {
            '\\' => o.push_str("\\\\"),
            '"' => o.push_str("\\\""),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(o, "\\x{:02x}", c as u32);
            }
            c if crate::codegen::is_pua(c) => {
                let cp = c as u32;
                if cp <= 0xFFFF {
                    let _ = write!(o, "\\u{:04X}", cp);
                } else {
                    let _ = write!(o, "\\U{:08X}", cp);
                }
            }
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

fn pad(out: &mut String, n: usize) {
    for _ in 0..n {
        out.push(' ');
    }
}

fn scalar(y: &Y) -> Option<String> {
    match y {
        Y::P(s) => Some(s.clone()),
        Y::S(s) => Some(quote(s)),
        Y::M(m) if m.is_empty() => Some("{}".into()),
        Y::L(l) if l.is_empty() => Some("[]".into()),
        _ => None,
    }
}

fn lambda_lines(code: &str, ind: usize, out: &mut String) {
    for line in code.lines() {
        pad(out, ind);
        out.push_str(line);
        out.push('\n');
    }
}

fn emit_map(m: &[(String, Y)], ind: usize, out: &mut String) {
    for (k, v) in m {
        pad(out, ind);
        out.push_str(k);
        match v {
            Y::Lam(code) => {
                out.push_str(": !lambda |-\n");
                lambda_lines(code, ind + 2, out);
            }
            Y::Blk(code) => {
                out.push_str(": |-\n");
                lambda_lines(code, ind + 2, out);
            }
            Y::M(inner) if !inner.is_empty() => {
                out.push_str(":\n");
                emit_map(inner, ind + 2, out);
            }
            Y::L(items) if !items.is_empty() => {
                out.push_str(":\n");
                emit_list(items, ind + 2, out);
            }
            other => {
                let _ = writeln!(out, ": {}", scalar(other).unwrap_or_default());
            }
        }
    }
}

fn emit_list(items: &[Y], ind: usize, out: &mut String) {
    for it in items {
        pad(out, ind);
        match it {
            Y::Lam(code) => {
                out.push_str("- !lambda |-\n");
                lambda_lines(code, ind + 2, out);
            }
            Y::M(m) if !m.is_empty() => {
                let mut tmp = String::new();
                emit_map(m, ind + 2, &mut tmp);
                out.push_str("- ");
                out.push_str(&tmp[ind + 2..]);
            }
            other => {
                let _ = writeln!(out, "- {}", scalar(other).unwrap_or_default());
            }
        }
    }
}

fn m(entries: Vec<(&str, Y)>) -> Y {
    Y::M(entries.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

// ---------------------------------------------------------------------------------------------
// Names
// ---------------------------------------------------------------------------------------------

/// C constant prefixes whose rest, lower-cased, is ESPHome's spelling.
const ENUM_PREFIXES: &[&str] = &[
    "LV_OBJ_FLAG_", "LV_STATE_", "LV_PART_", "LV_ALIGN_", "LV_FLEX_FLOW_", "LV_FLEX_ALIGN_", "LV_GRID_ALIGN_", "LV_DIR_", "LV_SCREEN_LOAD_ANIM_",
    "LV_SCR_LOAD_ANIM_", "LV_SCROLLBAR_MODE_", "LV_BORDER_SIDE_", "LV_TEXT_DECOR_", "LV_TEXT_ALIGN_", "LV_GRAD_DIR_", "LV_LABEL_LONG_MODE_",
    "LV_LABEL_LONG_", "LV_ARC_MODE_", "LV_BAR_MODE_", "LV_SLIDER_MODE_", "LV_ROLLER_MODE_", "LV_KEYBOARD_MODE_", "LV_BUTTONMATRIX_CTRL_",
    "LV_EVENT_", "LV_RADIUS_",
];

fn enum_name(c: &str) -> String {
    let best = ENUM_PREFIXES.iter().filter(|p| c.starts_with(*p)).max_by_key(|p| p.len());
    match best {
        Some(p) => c[p.len()..].to_ascii_lowercase(),
        None => c.trim_start_matches("LV_").to_ascii_lowercase(),
    }
}

fn consts(c: &str) -> Vec<String> {
    c.split('|').map(|t| enum_name(t.trim())).collect()
}

/// LVGL event -> ESPHome trigger name.
fn trigger_for(event: &str) -> Option<&'static str> {
    Some(match event {
        "LV_EVENT_CLICKED" => "on_click",
        "LV_EVENT_PRESSED" => "on_press",
        "LV_EVENT_RELEASED" => "on_release",
        "LV_EVENT_LONG_PRESSED" => "on_long_press",
        "LV_EVENT_LONG_PRESSED_REPEAT" => "on_long_press_repeat",
        "LV_EVENT_VALUE_CHANGED" => "on_change",
        "LV_EVENT_FOCUSED" => "on_focus",
        "LV_EVENT_DEFOCUSED" => "on_defocus",
        "LV_EVENT_READY" => "on_ready",
        "LV_EVENT_CANCEL" => "on_cancel",
        // ESPHome's `on_load` of a page is LVGL's screen load start
        "LV_EVENT_SCREEN_LOADED" | "LV_EVENT_SCREEN_LOAD_START" => "on_load",
        "LV_EVENT_SCREEN_UNLOADED" => "on_unload",
        _ => return None,
    })
}

const OPA_KEYS: &[&str] = &[
    "bg_opa", "border_opa", "text_opa", "shadow_opa", "outline_opa", "arc_opa", "line_opa", "image_opa", "opa", "opa_layered", "bg_grad_opa",
    "bg_image_opa", "bg_image_recolor_opa", "image_recolor_opa", "recolor_opa", "color_filter_opa", "drop_shadow_opa", "text_outline_stroke_opa",
    "bg_main_opa",
];

/// The style properties ESPHome's `lvgl:` accepts (`schemas.BASE_PROPS` plus the object ones).
const STYLE_KEYS: &[&str] = &[
    "align", "anim_duration", "arc_color", "arc_opa", "arc_rounded", "arc_width", "base_dir", "bg_color", "bg_grad_color", "bg_grad_dir",
    "bg_grad_opa", "bg_grad_stop", "bg_image_opa", "bg_image_recolor", "bg_image_recolor_opa", "bg_image_src", "bg_image_tiled", "bg_main_opa",
    "bg_main_stop", "bg_opa", "blend_mode", "border_color", "border_opa", "border_post", "border_side", "border_width", "clip_corner", "height",
    "image_opa", "image_recolor", "image_recolor_opa", "length", "line_color", "line_dash_gap", "line_dash_width", "line_opa", "line_rounded",
    "line_width", "margin_bottom", "margin_left", "margin_right", "margin_top", "max_height", "max_width", "min_height", "min_width", "opa",
    "opa_layered", "outline_color", "outline_opa", "outline_pad", "outline_width", "pad_all", "pad_bottom", "pad_left", "pad_right", "pad_top",
    "radius", "shadow_color", "shadow_offset_x", "shadow_offset_y", "shadow_opa", "shadow_spread", "shadow_width", "text_align", "text_color",
    "text_decor", "text_font", "text_letter_space", "text_line_space", "text_opa", "transform_height", "transform_pivot_x", "transform_pivot_y",
    "transform_rotation", "transform_scale_x", "transform_scale_y", "transform_skew_x", "transform_skew_y", "transform_width", "translate_x",
    "translate_y", "width", "x", "y", "pad_row", "pad_column", "text_outline_stroke_color", "text_outline_stroke_opa", "text_outline_stroke_width",
];

// ---------------------------------------------------------------------------------------------
// The widget tree
// ---------------------------------------------------------------------------------------------

#[derive(Default)]
struct W {
    var: String,
    /// ESPHome widget type (`obj`, `button`, ...), `""` for a widget ESPHome has no equivalent for.
    ty: &'static str,
    name: String,
    kids: Vec<usize>,
    cfg: Vec<(String, Y)>,
    layout: Vec<(String, Y)>,
    /// (part, state) -> style entries
    styles: BTreeMap<(String, String), Vec<(String, Y)>>,
    flags: Vec<(String, bool)>,
    states: Vec<(String, bool)>,
    events: Vec<(String, Vec<Y>)>,
    tab_title: Option<String>,
    tile: Option<(i64, i64, String)>,
    /// the dropdown's popup list (style calls on it go to `dropdown_list`)
    list_of: Option<usize>,
    /// button matrix: rows of button texts, `\n` separated
    map: Vec<String>,
    checkable_all: bool,
    checked_buttons: Vec<i64>,
    list_item: bool,
}

/// A C++ float literal for a number of thousandths.
fn float_literal(thousandths: i64) -> String {
    format!("{:?}f", thousandths as f64 / crate::float::SCALE as f64)
}

#[derive(Clone)]
enum Bind {
    Text(String),
    Value(&'static str),
    Checked,
    HiddenIfEq(i64),
}

struct Gen<'a> {
    prog: &'a Program,
    links: BTreeMap<&'a str, &'a HomeAssistant>,
    nodes: Vec<W>,
    by_var: BTreeMap<String, usize>,
    warnings: Vec<String>,
    /// var -> list of (widget var, binding)
    binds: BTreeMap<String, Vec<(String, Bind)>>,
    fonts: BTreeMap<String, String>,
    /// Built-in fonts the YAML names.
    builtin_fonts: BTreeSet<String>,
    images: BTreeSet<String>,
    has_lambda_helpers: bool,
    user_fns: BTreeSet<String>,
    ids: BTreeMap<String, String>,
    /// theme colours that differ from the ones ESPHome starts with
    primary: Option<u32>,
    secondary: Option<u32>,
    /// shared styles that set a background colour (a button using one keeps it)
    shared_bg: BTreeSet<String>,
}

fn lower_ident(s: &str) -> String {
    s.to_string()
}

impl<'a> Gen<'a> {
    fn warn(&mut self, msg: String) {
        if !self.warnings.contains(&msg) {
            self.warnings.push(msg);
        }
    }

    fn id(&self, var: &str) -> String {
        lower_ident(var)
    }

    fn global_id(&self, var_name: &str) -> String {
        format!("{}_var_{}", self.prog.prefix, var_name)
    }

    fn var_kind(&self, var_name: &str) -> String {
        self.prog.subjects.iter().find(|s| s.name == var_name).map(|s| s.kind.clone()).unwrap_or_else(|| "int".into())
    }

    // ---- values ---------------------------------------------------------------------------

    fn font(&mut self, r: &str) -> Y {
        if let Some(rest) = r.strip_prefix("ttf:") {
            let _ = rest;
            return match self.prog.font_var(r) {
                Some(f) => {
                    self.fonts.insert(f.var.clone(), r.to_string());
                    Y::P(f.var.clone())
                }
                None => Y::P("montserrat_14".into()),
            };
        }
        if r.starts_with("unscii") || r.starts_with("montserrat") {
            self.builtin_fonts.insert(r.to_string());
            Y::P(r.to_string())
        } else {
            self.warn(format!("font `{r}` is not built into ESPHome, using montserrat_14"));
            Y::P("montserrat_14".into())
        }
    }

    fn image(&mut self, n: &str) -> Y {
        self.images.insert(n.to_string());
        Y::P(format!("{}_img_{}", self.prog.prefix, n))
    }

    /// An argument as a configuration value.
    fn val(&mut self, a: &Arg) -> Option<Y> {
        Some(match a {
            Arg::Int(v) => num(v),
            Arg::Float(v) => num(v),
            Arg::Bool(b) => Y::P(b.to_string()),
            Arg::Str(s) => Y::S(s.clone()),
            Arg::Color(c) => Y::P(format!("0x{:06X}", c & 0xFFFFFF)),
            Arg::Const(s) => {
                let v = consts(s);
                if v.len() == 1 {
                    Y::P(v.into_iter().next().unwrap())
                } else {
                    Y::L(v.into_iter().map(Y::P).collect())
                }
            }
            Arg::Pct(v) => Y::P(format!("{v}%")),
            Arg::Content => Y::P("size_content".into()),
            Arg::Font(r) => self.font(r),
            Arg::Asset(n) => self.image(n),
            _ => return None,
        })
    }

    fn opa(v: i64) -> Y {
        match v {
            0 => Y::P("transp".into()),
            255 => Y::P("cover".into()),
            n => Y::P(format!("{:.4}%", n as f64 * 100.0 / 255.0)),
        }
    }

    fn style_val(&mut self, key: &str, a: &Arg) -> Option<Y> {
        if OPA_KEYS.contains(&key) {
            if let Arg::Int(v) = a {
                return Some(Self::opa(*v));
            }
        }
        match (key, a) {
            ("transform_scale_x" | "transform_scale_y" | "transform_scale", Arg::Int(v)) => Some(num(format!("{:.5}", *v as f64 / 256.0).trim_end_matches('0').trim_end_matches('.'))),
            ("transform_rotation" | "transform_skew_x" | "transform_skew_y", Arg::Int(v)) => Some(num(*v as f64 / 10.0)),
            ("radius", Arg::Const(c)) if c.contains("CIRCLE") => Some(Y::P("circle".into())),
            ("border_side", Arg::Const(c)) if c.ends_with("_FULL") => Some(Y::L(["top", "bottom", "left", "right"].iter().map(|s| Y::P(s.to_string())).collect())),
            ("text_decor", Arg::Const(c)) if c.ends_with("_NONE") => Some(Y::P("none".into())),
            _ => self.val(a),
        }
    }

    fn node(&mut self, a: &Arg) -> Option<usize> {
        match a {
            Arg::Obj(v) => self.by_var.get(v).copied(),
            _ => None,
        }
    }

    fn set(&mut self, n: usize, k: &str, v: Y) {
        let cfg = &mut self.nodes[n].cfg;
        if let Some(e) = cfg.iter_mut().find(|(kk, _)| kk == k) {
            e.1 = v;
        } else {
            cfg.push((k.to_string(), v));
        }
    }

    fn set_layout(&mut self, n: usize, k: &str, v: Y) {
        let l = &mut self.nodes[n].layout;
        if let Some(e) = l.iter_mut().find(|(kk, _)| kk == k) {
            e.1 = v;
        } else {
            l.push((k.to_string(), v));
        }
    }

    fn style(&mut self, n: usize, part: &str, state: &str, key: &str, v: Y) {
        let e = self.nodes[n].styles.entry((part.to_string(), state.to_string())).or_default();
        if let Some(x) = e.iter_mut().find(|(k, _)| k == key) {
            x.1 = v;
        } else {
            e.push((key.to_string(), v));
        }
    }

    fn inline_shared_style(&mut self, n: usize, style: &str, sel: &str, in_list: bool) {
        // `style` is the generated style identifier (`button_pressed`); warn with the user's style name.
        let source = self.prog.style_sources.get(style).cloned().unwrap_or_else(|| style.to_string());
        let (mut part, states) = Self::selector(sel);
        if states.len() > 1 {
            self.warn(format!(
                "shared style `{source}` on `{}` is set for several states at once, ESPHome takes one state per block: only `{}` is kept",
                self.nodes[n].name, states[0]
            ));
        }
        let state = states.first().cloned().unwrap_or_else(|| "default".into());
        if in_list {
            part = if part == "selected" { "selected".into() } else { "main".into() };
        }
        let target_part = if in_list { format!("dropdown_list:{part}") } else { part };
        let Some(calls) = self.prog.styles.iter().find(|s| s.name == style).map(|s| s.calls.clone()) else {
            return;
        };
        for c in calls {
            let Some(key) = c.func.strip_prefix("lv_style_set_") else { continue };
            if !STYLE_KEYS.contains(&key) {
                self.warn(format!(
                    "the style property `{key}` of the shared style `{source}` is not supported by ESPHome (set on `{}`), it is skipped",
                    self.nodes[n].name
                ));
                continue;
            }
            let Some(v) = c.args.get(1) else { continue };
            let Some(y) = self.style_val(key, v) else { continue };
            self.style(n, &target_part, &state, key, y);
        }
    }

    fn selector(sel: &str) -> (String, Vec<String>) {
        let mut part = "main".to_string();
        let mut states = vec![];
        for t in sel.split('|') {
            let t = t.trim();
            if let Some(p) = t.strip_prefix("LV_PART_") {
                part = p.to_ascii_lowercase();
            } else if let Some(s) = t.strip_prefix("LV_STATE_") {
                if s != "DEFAULT" {
                    states.push(s.to_ascii_lowercase());
                }
            }
        }
        (part, states)
    }

    // ---- building -------------------------------------------------------------------------

    fn create(&mut self, c: &Call, in_screen: bool) {
        let Some(var) = &c.ret else { return };
        let parent = match c.args.first() {
            Some(Arg::Obj(p)) => self.by_var.get(p).copied(),
            _ => None,
        };
        let f = c.func.as_str();
        let ty = match f {
            "lv_obj_create" => "obj",
            "lv_button_create" => "button",
            "lv_label_create" => "label",
            "lv_image_create" => "image",
            "lv_line_create" => "line",
            "lv_switch_create" => "switch",
            "lv_checkbox_create" => "checkbox",
            "lv_slider_create" => "slider",
            "lv_dropdown_create" => "dropdown",
            "lv_roller_create" => "roller",
            "lv_textarea_create" => "textarea",
            "lv_spinbox_create" => "spinbox",
            "lv_keyboard_create" => "keyboard",
            "lv_buttonmatrix_create" => "buttonmatrix",
            "lv_arc_create" => "arc",
            "lv_bar_create" => "bar",
            "lv_led_create" => "led",
            "lv_spinner_create" => "spinner",
            "lv_table_create" => "table",
            "lv_qrcode_create" => "qrcode",
            "lv_tabview_create" => "tabview",
            "lv_tileview_create" => "tileview",
            "lv_list_create" => "list",
            "lv_tabview_add_tab" => "tab",
            "lv_tileview_add_tile" => "tile",
            "lv_list_add_button" => "button",
            "lv_list_add_text" => "label",
            _ => "",
        };
        let name = var.strip_prefix(&format!("{}_", self.prog.prefix)).unwrap_or(var).to_string();
        let mut w = W { var: var.clone(), ty, name, ..Default::default() };
        if in_screen && parent.is_none() && f == "lv_obj_create" {
            w.ty = "page";
        }
        match f {
            "lv_tabview_add_tab" => w.tab_title = Some(c.args.get(1).and_then(|a| if let Arg::Str(s) = a { Some(s.clone()) } else { None }).unwrap_or_default()),
            "lv_tileview_add_tile" => {
                let n = |i: usize| match c.args.get(i) {
                    Some(Arg::Int(v)) => *v,
                    _ => 0,
                };
                let d = match c.args.get(3) {
                    Some(Arg::Const(s)) => consts(s).join(", "),
                    _ => "all".into(),
                };
                w.tile = Some((n(1), n(2), d));
            }
            "lv_list_add_button" => {
                w.list_item = true;
                if let Some(Arg::Str(t)) = c.args.get(2) {
                    w.cfg.push(("__text".into(), Y::S(t.clone())));
                }
            }
            "lv_list_add_text" => {
                w.list_item = true;
                if let Some(Arg::Str(t)) = c.args.get(1) {
                    w.cfg.push(("text".into(), Y::S(t.clone())));
                }
            }
            _ => {}
        }
        let idx = self.nodes.len();
        self.nodes.push(w);
        self.by_var.insert(var.clone(), idx);
        if let Some(p) = parent {
            self.nodes[p].kids.push(idx);
        }
        if self.nodes[idx].ty.is_empty() && f != "lv_dropdown_get_list" {
            self.warn(format!("`{}` has no ESPHome equivalent: the widget `{}` and what is inside it are left out", f.trim_start_matches("lv_").trim_end_matches("_create"), self.nodes[idx].name));
        }
    }

    fn dims(&mut self, n: usize, key: &str, a: &Arg) {
        if let Some(v) = self.val(a) {
            self.set(n, key, v);
        }
    }

    fn apply(&mut self, c: &Call) {
        let f = c.func.as_str();
        // creating calls
        if c.ret.is_some() && (f.ends_with("_create") || f.contains("_add_") || f == "lv_dropdown_get_list" || f == "lv_msgbox_add_footer_button") {
            if f == "lv_dropdown_get_list" {
                if let (Some(var), Some(d)) = (&c.ret, c.args.first().and_then(|a| self.node(a))) {
                    let idx = self.nodes.len();
                    self.nodes.push(W { var: var.clone(), ty: "", list_of: Some(d), ..Default::default() });
                    self.by_var.insert(var.clone(), idx);
                }
                return;
            }
            if f == "lv_chart_add_series" || f == "lv_msgbox_add_footer_button" {
                return;
            }
            self.create(c, false);
            return;
        }
        let Some(n) = c.args.first().and_then(|a| self.node(a)) else {
            if !matches!(c.args.first(), Some(Arg::Obj(_))) {
                self.warn(format!("`{f}` is not supported by the ESPHome export"));
            }
            return;
        };
        // a dropdown's popup list: its styles go to `dropdown_list`
        let (n, in_list) = match self.nodes[n].list_of {
            Some(d) => (d, true),
            None => (n, false),
        };
        if self.nodes[n].ty.is_empty() {
            return; // inside a widget that is left out
        }
        let a = &c.args;
        let arg_i = |i: usize| match a.get(i) {
            Some(Arg::Int(v)) => *v,
            _ => 0,
        };
        let ty = self.nodes[n].ty;
        match f {
            "lv_obj_set_size" => {
                self.dims(n, "width", &a[1]);
                self.dims(n, "height", &a[2]);
            }
            "lv_obj_set_width" => self.dims(n, "width", &a[1]),
            "lv_obj_set_height" => self.dims(n, "height", &a[1]),
            "lv_obj_set_pos" => {
                self.dims(n, "x", &a[1]);
                self.dims(n, "y", &a[2]);
            }
            "lv_obj_align" => {
                if let Some(Arg::Const(al)) = a.get(1) {
                    let name = enum_name(al);
                    if name.starts_with("out_") {
                        self.warn(format!("`{}`: ESPHome cannot align outside the parent ({name}), it is placed with align `top_left`", self.nodes[n].name));
                    } else {
                        self.set(n, "align", Y::P(name));
                    }
                }
                if arg_i(2) != 0 {
                    self.dims(n, "x", &a[2]);
                }
                if arg_i(3) != 0 {
                    self.dims(n, "y", &a[3]);
                }
            }
            "lv_obj_set_flex_flow" => {
                self.set_layout(n, "type", Y::P("flex".into()));
                if let Some(Arg::Const(s)) = a.get(1) {
                    self.set_layout(n, "flex_flow", Y::P(enum_name(s)));
                }
            }
            "lv_obj_set_flex_align" => {
                self.set_layout(n, "type", Y::P("flex".into()));
                for (i, k) in [(1, "flex_align_main"), (2, "flex_align_cross"), (3, "flex_align_track")] {
                    if let Some(Arg::Const(s)) = a.get(i) {
                        self.set_layout(n, k, Y::P(enum_name(s)));
                    }
                }
            }
            "lv_obj_set_flex_grow" => self.set(n, "flex_grow", num(arg_i(1))),
            "lv_obj_set_grid_dsc_array" => {
                self.set_layout(n, "type", Y::P("grid".into()));
                for (i, k) in [(1, "grid_columns"), (2, "grid_rows")] {
                    if let Some(Arg::GridDsc(t)) = a.get(i) {
                        let items: Vec<Y> = t
                            .iter()
                            .map(|x| {
                                if let Some(f) = x.strip_prefix("fr:") {
                                    Y::P(format!("fr({f})"))
                                } else if let Some(px) = x.strip_prefix("px:") {
                                    Y::P(px.to_string())
                                } else {
                                    Y::P("content".into())
                                }
                            })
                            .collect();
                        self.set_layout(n, k, Y::L(items));
                    }
                }
            }
            "lv_obj_set_grid_align" => {
                self.set_layout(n, "type", Y::P("grid".into()));
                for (i, k) in [(1, "grid_column_align"), (2, "grid_row_align")] {
                    if let Some(Arg::Const(s)) = a.get(i) {
                        self.set_layout(n, k, Y::P(enum_name(s)));
                    }
                }
            }
            "lv_obj_set_grid_cell" => {
                if let Some(Arg::Const(s)) = a.get(1) {
                    self.set(n, "grid_cell_x_align", Y::P(enum_name(s)));
                }
                self.set(n, "grid_cell_column_pos", num(arg_i(2)));
                self.set(n, "grid_cell_column_span", num(arg_i(3).max(1)));
                if let Some(Arg::Const(s)) = a.get(4) {
                    self.set(n, "grid_cell_y_align", Y::P(enum_name(s)));
                }
                self.set(n, "grid_cell_row_pos", num(arg_i(5)));
                self.set(n, "grid_cell_row_span", num(arg_i(6).max(1)));
            }
            "lv_obj_set_scrollbar_mode" => {
                if let Some(Arg::Const(s)) = a.get(1) {
                    self.set(n, "scrollbar_mode", Y::P(enum_name(s)));
                }
            }
            "ui_flag_add" | "ui_flag_remove" => {
                if let Some(Arg::Const(s)) = a.get(1) {
                    let on = f == "ui_flag_add";
                    for fl in consts(s) {
                        self.nodes[n].flags.push((fl, on));
                    }
                }
            }
            "lv_obj_add_state" | "lv_obj_remove_state" => {
                if let Some(Arg::Const(s)) = a.get(1) {
                    for st in consts(s) {
                        self.nodes[n].states.push((st, f == "lv_obj_add_state"));
                    }
                }
            }
            "lv_obj_add_style" => {
                let (Some(Arg::Style(st)), Some(Arg::Const(sel))) = (a.get(1), a.get(2)) else { return };
                let (part, states) = Self::selector(sel);
                if part == "main" && states.is_empty() && !in_list {
                    let id = format!("{}_style_{}", self.prog.prefix, st);
                    let entry = self.nodes[n].cfg.iter_mut().find(|(k, _)| k == "styles");
                    match entry {
                        Some((_, Y::L(l))) => l.push(Y::P(id)),
                        _ => self.nodes[n].cfg.push(("styles".into(), Y::L(vec![Y::P(id)]))),
                    }
                } else {
                    self.inline_shared_style(n, st, sel, in_list);
                }
            }
            "lv_obj_add_event_cb" => {} // handled when the handlers are translated
            _ if f.starts_with("lv_obj_set_style_") => {
                let key = &f["lv_obj_set_style_".len()..];
                let (Some(v), Some(Arg::Const(sel))) = (a.get(1), a.get(2)) else { return };
                if !STYLE_KEYS.contains(&key) {
                    self.warn(format!("the style property `{key}` is not supported by ESPHome (set on `{}`), it is skipped", self.nodes[n].name));
                    return;
                }
                let Some(y) = self.style_val(key, v) else { return };
                let (mut part, states) = Self::selector(sel);
                if in_list {
                    part = if part == "selected" { "selected".into() } else { "main".into() };
                    let key2 = key.to_string();
                    let st = if states.is_empty() { "default".to_string() } else { states.join("+") };
                    self.style(n, &format!("dropdown_list:{part}"), &st, &key2, y);
                    return;
                }
                if states.len() > 1 {
                    self.warn(format!("`{key}` on `{}` is set for several states at once, ESPHome takes one state per block: only `{}` is kept", self.nodes[n].name, states[0]));
                }
                let st = states.first().cloned().unwrap_or_else(|| "default".into());
                self.style(n, &part, &st, key, y);
            }
            _ => self.widget_call(n, ty, f, a),
        }
    }

    fn widget_call(&mut self, n: usize, ty: &'static str, f: &str, a: &[Arg]) {
        let arg_i = |i: usize| match a.get(i) {
            Some(Arg::Int(v)) => *v,
            _ => 0,
        };
        let arg_s = |i: usize| match a.get(i) {
            Some(Arg::Str(s)) => s.clone(),
            _ => String::new(),
        };
        let enum_at = |i: usize| match a.get(i) {
            Some(Arg::Const(s)) => enum_name(s),
            _ => String::new(),
        };
        match f {
            "lv_label_set_text" | "lv_checkbox_set_text" | "lv_textarea_set_text" => self.set(n, "text", Y::S(arg_s(1))),
            "lv_label_set_long_mode" => {
                // ESPHome says `dot` where LVGL has `DOTS`
                let mode = enum_at(1);
                self.set(n, "long_mode", Y::P(if mode == "dots" { "dot".into() } else { mode }))
            }
            "lv_image_set_src" => match a.get(1) {
                Some(Arg::Asset(name)) => {
                    let v = self.image(name);
                    self.set(n, "src", v);
                }
                Some(Arg::Str(s)) => {
                    // LVGL draws a symbol given as the source with its font: that is a label
                    if !s.is_empty() && s.chars().all(|c| (0xE000..=0xF8FF).contains(&(c as u32))) {
                        self.nodes[n].ty = "label";
                        self.set(n, "text", Y::S(s.clone()));
                    } else {
                        let name = self.nodes[n].name.clone();
                        self.warn(format!("the image `{name}` loads `{}` from a path, which ESPHome cannot do: add the picture as an image asset; the widget is left out", s.escape_debug()));
                        self.nodes[n].ty = "";
                    }
                }
                _ => {}
            },
            "lv_image_set_scale" => self.set(n, "scale", num(format!("{:.5}", arg_i(1) as f64 / 256.0).trim_end_matches('0').trim_end_matches('.'))),
            "lv_image_set_rotation" => self.set(n, "angle", num(arg_i(1) as f64 / 10.0)),
            "lv_image_set_antialias" => self.set(n, "antialias", Y::P(matches!(a.get(1), Some(Arg::Bool(true))).to_string())),
            "lv_image_set_inner_align" => {
                let name = self.nodes[n].name.clone();
                self.warn(format!("the inner alignment of the image `{name}` is not supported by ESPHome"));
            }
            "lv_line_set_points" => {
                if let Some(Arg::PointArray(p)) = a.get(1) {
                    self.set(n, "points", Y::L(p.iter().map(|(x, y)| Y::S(format!("{x}, {y}"))).collect()));
                }
            }
            "lv_line_set_y_invert" => {
                let name = self.nodes[n].name.clone();
                self.warn(format!("`y_invert` of the line `{name}` is not supported by ESPHome"));
            }
            "lv_slider_set_mode" | "lv_arc_set_mode" | "lv_bar_set_mode" | "lv_keyboard_set_mode" => self.set(n, "mode", Y::P(enum_at(1))),
            "lv_slider_set_range" | "lv_arc_set_range" | "lv_bar_set_range" => {
                self.set(n, "min_value", num(arg_i(1)));
                self.set(n, "max_value", num(arg_i(2)));
            }
            "lv_slider_set_value" | "lv_arc_set_value" | "lv_bar_set_value" | "lv_spinbox_set_value" => self.set(n, "value", num(arg_i(1))),
            "lv_slider_set_start_value" | "lv_bar_set_start_value" => {
                if ty == "bar" {
                    self.set(n, "start_value", num(arg_i(1)));
                } else {
                    let name = self.nodes[n].name.clone();
                    self.warn(format!("the left value of the range slider `{name}` is not supported by ESPHome"));
                }
            }
            "lv_slider_set_orientation" | "lv_bar_set_orientation" | "lv_switch_set_orientation" => {
                let name = self.nodes[n].name.clone();
                self.warn(format!("the orientation of `{name}` is not supported by ESPHome (it follows the size)"));
            }
            "lv_arc_set_bg_angles" => {
                self.set(n, "start_angle", num(arg_i(1)));
                self.set(n, "end_angle", num(arg_i(2)));
            }
            "lv_arc_set_rotation" => self.set(n, "rotation", num(arg_i(1))),
            "lv_dropdown_set_options" => {
                let opts = arg_s(1);
                self.set(n, "options", Y::L(opts.lines().map(|o| Y::S(o.to_string())).collect()));
            }
            "lv_dropdown_set_selected" | "lv_roller_set_selected" => self.set(n, "selected_index", num(arg_i(1))),
            "lv_dropdown_set_dir" => self.set(n, "dir", Y::P(enum_at(1))),
            "lv_dropdown_set_text" | "lv_dropdown_set_selected_highlight" => {
                let name = self.nodes[n].name.clone();
                self.warn(format!("`{}` of the drop-down `{name}` is not supported by ESPHome", f.trim_start_matches("lv_dropdown_set_")));
            }
            "lv_roller_set_options" => {
                let opts = arg_s(1);
                self.set(n, "options", Y::L(opts.lines().map(|o| Y::S(o.to_string())).collect()));
                self.set(n, "mode", Y::P(enum_at(2)));
            }
            "lv_roller_set_visible_row_count" => self.set(n, "visible_row_count", num(arg_i(1))),
            "lv_textarea_set_placeholder_text" => self.set(n, "placeholder_text", Y::S(arg_s(1))),
            "lv_textarea_set_one_line" => self.set(n, "one_line", Y::P("true".into())),
            "lv_textarea_set_password_mode" => self.set(n, "password_mode", Y::P("true".into())),
            "lv_textarea_set_max_length" => self.set(n, "max_length", num(arg_i(1))),
            "lv_textarea_set_accepted_chars" => self.set(n, "accepted_chars", Y::S(arg_s(1))),
            "lv_spinbox_set_range" => {
                self.set(n, "range_from", num(arg_i(1)));
                self.set(n, "range_to", num(arg_i(2)));
            }
            "lv_spinbox_set_digit_format" => {
                let (digits, sep) = (arg_i(1), arg_i(2));
                self.set(n, "digits", num(digits));
                self.set(n, "decimal_places", num(if sep > 0 { (digits - sep).max(0) } else { 0 }));
            }
            "lv_spinbox_set_step" => {
                let step = arg_i(1).max(1) as f64;
                self.set(n, "selected_digit", num(step.log10().round() as i64));
            }
            "lv_keyboard_set_textarea" => {
                if let Some(Arg::Obj(t)) = a.get(1) {
                    let id = self.id(t);
                    self.set(n, "textarea", Y::P(id));
                }
            }
            "lv_buttonmatrix_set_map" => {
                if let Some(Arg::StrArray(v)) = a.get(1) {
                    self.nodes[n].map = v.clone();
                }
            }
            "lv_buttonmatrix_set_button_ctrl_all" => self.nodes[n].checkable_all = true,
            "lv_buttonmatrix_set_one_checked" => self.set(n, "one_checked", Y::P("true".into())),
            "lv_buttonmatrix_set_button_ctrl" => self.nodes[n].checked_buttons.push(arg_i(1)),
            "lv_led_set_color" => {
                if let Some(Arg::Color(c)) = a.get(1) {
                    self.set(n, "color", Y::P(format!("0x{:06X}", c & 0xFFFFFF)));
                }
            }
            "lv_led_set_brightness" => self.set(n, "brightness", Y::P(format!("{:.4}%", arg_i(1) as f64 * 100.0 / 255.0))),
            "lv_led_off" => self.set(n, "brightness", Y::P("0%".into())),
            "lv_spinner_set_anim_params" => {
                self.set(n, "spin_time", Y::P(format!("{}ms", arg_i(1))));
                self.set(n, "arc_length", Y::P(format!("{}deg", arg_i(2))));
            }
            "lv_qrcode_set_size" => self.set(n, "size", num(arg_i(1))),
            "lv_qrcode_set_dark_color" | "lv_qrcode_set_light_color" => {
                if let Some(Arg::Color(c)) = a.get(1) {
                    let k = if f.contains("dark") { "dark_color" } else { "light_color" };
                    self.set(n, k, Y::P(format!("0x{:06X}", c & 0xFFFFFF)));
                }
            }
            "lv_qrcode_update" => self.set(n, "text", Y::S(arg_s(1))),
            "lv_table_set_column_count" => self.set(n, "column_count", num(arg_i(1))),
            "lv_table_set_row_count" => self.set(n, "row_count", num(arg_i(1))),
            "lv_table_set_column_width" => {
                let e = self.nodes[n].cfg.iter().position(|(k, _)| k == "__colw");
                let w = arg_i(2);
                match e {
                    Some(i) => {
                        if let Y::L(l) = &mut self.nodes[n].cfg[i].1 {
                            l.push(num(w));
                        }
                    }
                    None => self.nodes[n].cfg.push(("__colw".into(), Y::L(vec![num(w)]))),
                }
            }
            "lv_table_set_cell_value" => {
                let (r, c) = (arg_i(1), arg_i(2));
                let t = arg_s(3);
                self.nodes[n].cfg.push((format!("__cell:{r}:{c}"), Y::S(t)));
            }
            "lv_tabview_set_tab_bar_position" => self.set(n, "position", Y::P(enum_at(1))),
            "lv_tabview_set_tab_bar_size" => self.set(n, "size", num(arg_i(1))),
            "lv_tabview_set_active" | "lv_tileview_set_tile_by_index" => {
                let name = self.nodes[n].name.clone();
                self.warn(format!("the start tab / tile of `{name}` cannot be set by ESPHome's configuration, the first one is shown"));
            }
            "lv_label_bind_text" | "lv_arc_bind_value" | "lv_slider_bind_value" | "lv_spinbox_bind_value" | "lv_roller_bind_value" | "lv_dropdown_bind_value" | "lv_obj_bind_checked" | "lv_obj_bind_flag_if_eq" | "ui_label_bind_float" | "ui_arc_bind_float" | "ui_slider_bind_float" => {
                let Some(Arg::Var(vn)) = a.get(1) else { return };
                let var = self.nodes[n].var.clone();
                let b = match f {
                    "lv_label_bind_text" | "ui_label_bind_float" => Bind::Text(arg_s(2)),
                    "lv_arc_bind_value" | "ui_arc_bind_float" => Bind::Value("arc"),
                    "lv_slider_bind_value" | "ui_slider_bind_float" => Bind::Value("slider"),
                    "lv_spinbox_bind_value" => Bind::Value("spinbox"),
                    "lv_roller_bind_value" => Bind::Value("roller"),
                    "lv_dropdown_bind_value" => Bind::Value("dropdown"),
                    "lv_obj_bind_checked" => Bind::Checked,
                    _ => Bind::HiddenIfEq(arg_i(3)),
                };
                self.binds.entry(vn.clone()).or_default().push((var, b));
            }
            _ => {
                let name = self.nodes[n].name.clone();
                self.warn(format!("`{f}` (on `{name}`) is not supported by the ESPHome export and was left out"));
            }
        }
    }
}

mod home_assistant;
use home_assistant::{branch, connected_action, test};

/// The `lambda:` action running a C++ statement.
fn act(code: String) -> Y {
    m(vec![("lambda", Y::Blk(code))])
}

// ---------------------------------------------------------------------------------------------
// Handlers -> actions
// ---------------------------------------------------------------------------------------------

impl<'a> Gen<'a> {
    fn c_arg(&mut self, a: &Arg) -> Option<String> {
        Some(match a {
            Arg::Obj(v) => {
                self.has_lambda_helpers = true;
                format!("ui_obj(id({}))", self.id(v))
            }
            Arg::Null => "NULL".into(),
            Arg::Int(v) => v.to_string(),
            Arg::Bool(b) => b.to_string(),
            Arg::Str(s) => crate::codegen::c_string(s),
            Arg::Color(c) => format!("lv_color_hex(0x{:06X})", c & 0xFFFFFF),
            Arg::Const(s) => s.clone(),
            Arg::Pct(v) => format!("lv_pct({v})"),
            Arg::Content => "LV_SIZE_CONTENT".into(),
            Arg::FnPtr(f) => f.clone(),
            Arg::Event => return None,
            _ => return None,
        })
    }

    /// An IR call as a C++ statement for a lambda.
    fn c_stmt(&mut self, c: &Call) -> Option<String> {
        let mut args = vec![];
        for a in &c.args {
            args.push(self.c_arg(a)?);
        }
        Some(format!("{}({});", c.func, args.join(", ")))
    }

    fn page_id(&self, v: &str) -> String {
        self.id(v)
    }

    /// The ESPHome actions for the statements of a handler.
    fn actions(&mut self, body: &[Stmt], widget_var: &str) -> Vec<Y> {
        let mut out = vec![];
        for s in body {
            let Stmt::Call(c) = s else { continue };
            let f = c.func.as_str();
            let a = &c.args;
            let obj_id = |g: &mut Self, i: usize| -> Option<String> {
                match a.get(i) {
                    Some(Arg::Obj(v)) if g.by_var.contains_key(v) => Some(g.id(v)),
                    _ => None,
                }
            };
            let kind_of = |g: &Self, i: usize| -> &'static str {
                match a.get(i) {
                    Some(Arg::Obj(v)) => g.by_var.get(v).map(|n| g.nodes[*n].ty).unwrap_or(""),
                    _ => "",
                }
            };
            match f {
                "lv_screen_load" => {
                    if let Some(Arg::Obj(v)) = a.first() {
                        out.push(m(vec![("lvgl.page.show", Y::P(self.page_id(v)))]));
                    }
                }
                "lv_screen_load_anim" => {
                    if let (Some(Arg::Obj(v)), Some(Arg::Const(an))) = (a.first(), a.get(1)) {
                        let time = if let Some(Arg::Int(t)) = a.get(2) { *t } else { 300 };
                        let an = enum_name(an);
                        let mut e = vec![("id", Y::P(self.page_id(v))), ("animation", Y::P(an.clone())), ("time", Y::P(format!("{time}ms")))];
                        if an == "none" {
                            e.truncate(1);
                        }
                        out.push(m(vec![("lvgl.page.show", m(e))]));
                    }
                }
                "lv_label_set_text" | "lv_checkbox_set_text" | "lv_textarea_set_text" => {
                    if let (Some(id), Some(Arg::Str(t))) = (obj_id(self, 0), a.get(1)) {
                        let (key, text_key) = match f {
                            "lv_label_set_text" => ("lvgl.label.update", "text"),
                            "lv_checkbox_set_text" => ("lvgl.checkbox.update", "text"),
                            _ => ("lvgl.textarea.update", "text"),
                        };
                        out.push(m(vec![(key, m(vec![("id", Y::P(id)), (text_key, Y::S(t.clone()))]))]));
                    }
                }
                "lv_arc_set_value" | "lv_slider_set_value" | "lv_bar_set_value" | "lv_spinbox_set_value" => {
                    if let (Some(id), Some(Arg::Int(v))) = (obj_id(self, 0), a.get(1)) {
                        let key = match f {
                            "lv_arc_set_value" => "lvgl.arc.update",
                            "lv_slider_set_value" => "lvgl.slider.update",
                            "lv_bar_set_value" => "lvgl.bar.update",
                            _ => "lvgl.spinbox.update",
                        };
                        out.push(m(vec![(key, m(vec![("id", Y::P(id)), ("value", num(v))]))]));
                    }
                }
                "lv_roller_set_selected" | "lv_dropdown_set_selected" => {
                    if let (Some(id), Some(Arg::Int(v))) = (obj_id(self, 0), a.get(1)) {
                        let key = if f.contains("roller") { "lvgl.roller.update" } else { "lvgl.dropdown.update" };
                        out.push(m(vec![(key, m(vec![("id", Y::P(id)), ("selected_index", num(v))]))]));
                    }
                }
                "lv_led_set_brightness" => {
                    if let (Some(id), Some(Arg::Int(v))) = (obj_id(self, 0), a.get(1)) {
                        out.push(m(vec![("lvgl.led.update", m(vec![("id", Y::P(id)), ("brightness", Y::P(format!("{:.2}%", *v as f64 * 100.0 / 255.0)))]))]));
                    }
                }
                "ui_flag_add" | "ui_flag_remove" | "ui_flag_toggle" => {
                    if let (Some(id), Some(Arg::Const(fl))) = (obj_id(self, 0), a.get(1)) {
                        let flag = enum_name(fl);
                        match (f, flag.as_str()) {
                            ("ui_flag_remove", "hidden") => out.push(m(vec![("lvgl.widget.show", Y::P(id))])),
                            ("ui_flag_add", "hidden") => out.push(m(vec![("lvgl.widget.hide", Y::P(id))])),
                            ("ui_flag_toggle", _) => {
                                self.has_lambda_helpers = true;
                                out.push(act(format!("lv_obj_t * o = ui_obj(id({id}));\nif(lv_obj_has_flag(o, {fl})) lv_obj_remove_flag(o, {fl}); else lv_obj_add_flag(o, {fl});")));
                            }
                            _ => out.push(m(vec![("lvgl.widget.update", m(vec![("id", Y::P(id)), (flag.as_str(), Y::P((f == "ui_flag_add").to_string()))]))])),
                        }
                    }
                }
                "lv_obj_add_state" | "lv_obj_remove_state" => {
                    if let (Some(id), Some(Arg::Const(st))) = (obj_id(self, 0), a.get(1)) {
                        let states: Vec<(String, Y)> = consts(st).into_iter().map(|s| (s, Y::P((f == "lv_obj_add_state").to_string()))).collect();
                        out.push(m(vec![("lvgl.widget.update", m(vec![("id", Y::P(id)), ("state", Y::M(states))]))]));
                    }
                }
                "ui_subject_inc" | "lv_subject_set_int" | "lv_subject_set_string" => {
                    if let Some(Arg::Var(vn)) = a.first() {
                        let g = self.global_id(vn);
                        let float = self.var_kind(vn) == "float";
                        let code = match (f, a.get(1)) {
                            // the IR counts floats in thousandths; ESPHome keeps a real float, rounded so steps do not drift
                            ("ui_subject_inc", Some(Arg::Int(d))) if float => format!("id({g}) = std::round((id({g}) + {}) * 1000.0f) / 1000.0f;", float_literal(*d)),
                            ("lv_subject_set_int", Some(Arg::Int(v))) if float => format!("id({g}) = {};", float_literal(*v)),
                            ("ui_subject_inc", Some(Arg::Int(d))) => format!("id({g}) += {d};"),
                            ("lv_subject_set_int", Some(Arg::Int(v))) => format!("id({g}) = {v};"),
                            ("lv_subject_set_string", Some(Arg::Str(s))) => format!("id({g}) = {};", crate::codegen::c_string(s)),
                            _ => continue,
                        };
                        out.extend(self.local_edit(vn, code));
                    }
                }
                "ui_state_toggle" | "ui_flex_baseline" | "ui_anim_start" => {
                    if let Some(code) = self.c_stmt(c) {
                        self.has_lambda_helpers = true;
                        out.push(act(code));
                    }
                }
                _ if self.prog.user_functions.iter().any(|u| u == f) => {
                    self.user_fns.insert(f.to_string());
                    out.push(act(format!("{f}();")));
                }
                _ => {
                    let _ = (kind_of(self, 0), widget_var);
                    match self.c_stmt(c) {
                        Some(code) => out.push(act(code)),
                        None => self.warn(format!("`{f}` in an action is not supported by the ESPHome export and was left out")),
                    }
                }
            }
        }
        out
    }
}

// ---------------------------------------------------------------------------------------------
// Writing the configuration
// ---------------------------------------------------------------------------------------------

impl<'a> Gen<'a> {
    fn state_block(&self, props: &[(String, Y)]) -> Vec<(String, Y)> {
        props.to_vec()
    }

    /// Styles of a node, grouped as ESPHome wants them: top level for the main part, `part: { state: {..} }` otherwise.
    fn style_entries(&self, w: &W) -> Vec<(String, Y)> {
        let mut main: Vec<(String, Y)> = vec![];
        let mut parts: BTreeMap<String, Vec<(String, Y)>> = BTreeMap::new();
        for ((part, state), props) in &w.styles {
            if part.starts_with("dropdown_list:") {
                continue;
            }
            let target: &mut Vec<(String, Y)> = if part == "main" { &mut main } else { parts.entry(part.clone()).or_default() };
            if state == "default" {
                target.extend(self.state_block(props));
            } else {
                target.push((state.clone(), Y::M(self.state_block(props))));
            }
        }
        // states come after the plain properties
        let order = |v: &mut Vec<(String, Y)>| {
            let (plain, st): (Vec<_>, Vec<_>) = std::mem::take(v).into_iter().partition(|(_, y)| !matches!(y, Y::M(_)));
            v.extend(plain);
            v.extend(st);
        };
        order(&mut main);
        let mut out = main;
        for (p, mut v) in parts {
            order(&mut v);
            out.push((p, Y::M(v)));
        }
        // the drop-down's popup list
        let mut lists: BTreeMap<String, Vec<(String, Y)>> = BTreeMap::new();
        for ((part, state), props) in &w.styles {
            if let Some(lp) = part.strip_prefix("dropdown_list:") {
                let t = lists.entry(lp.to_string()).or_default();
                if state == "default" {
                    t.extend(props.clone());
                } else {
                    t.push((state.clone(), Y::M(props.clone())));
                }
            }
        }
        if !lists.is_empty() {
            let mut dl: Vec<(String, Y)> = vec![];
            for (p, mut v) in lists {
                order(&mut v);
                if p == "main" {
                    dl.extend(v);
                } else {
                    dl.push((p, Y::M(v)));
                }
            }
            out.push(("dropdown_list".into(), Y::M(dl)));
        }
        out
    }

    /// The theme colours ESPHome cannot be told about, written on the widgets that use them: buttons (list items keep the
    /// theme's flat look) and the buttons of a tab view's tab bar.
    fn theme_buttons(&self, ty: &str, list_item: bool, styles: &mut Vec<(String, Y)>, cfg: &mut Vec<(String, Y)>) {
        let hex = |c: u32| Y::P(format!("0x{c:06X}"));
        match ty {
            "button" if !list_item => {
                let shared_fill = cfg.iter().any(|(k, v)| k == "styles" && matches!(v, Y::L(l) if l.iter().any(|i| matches!(i, Y::P(id) if self.shared_bg.contains(id)))));
                if let Some(pri) = self.primary {
                    if !shared_fill && !styles.iter().any(|(k, _)| k == "bg_color") {
                        styles.insert(0, ("bg_color".into(), hex(pri)));
                    }
                }
                if let Some(sec) = self.secondary {
                    match styles.iter_mut().find(|(k, _)| k == "checked") {
                        Some((_, Y::M(c))) => {
                            if !c.iter().any(|(k, _)| k == "bg_color") {
                                c.insert(0, ("bg_color".into(), hex(sec)));
                            }
                        }
                        _ => styles.push(("checked".into(), Y::M(vec![("bg_color".into(), hex(sec))]))),
                    }
                }
            }
            "tabview" => {
                if let Some(pri) = self.primary {
                    if !cfg.iter().any(|(k, _)| k == "tab_style") {
                        let checked = Y::M(vec![("bg_color".into(), hex(pri)), ("text_color".into(), hex(pri)), ("border_color".into(), hex(pri))]);
                        cfg.push(("tab_style".into(), Y::M(vec![("items".into(), Y::M(vec![("checked".into(), checked)]))])));
                    }
                }
            }
            _ => {}
        }
    }

    fn widget_yaml(&mut self, idx: usize, handlers: &BTreeMap<String, Vec<Stmt>>) -> Option<Y> {
        let ty = self.nodes[idx].ty;
        if ty.is_empty() {
            return None;
        }
        if ty == "image" && !self.nodes[idx].cfg.iter().any(|(k, _)| k == "src") {
            let name = self.nodes[idx].name.clone();
            self.warn(format!("the image `{name}` has no source, the widget is left out"));
            return None;
        }
        let mut cfg: Vec<(String, Y)> = vec![("id".into(), Y::P(self.id(&self.nodes[idx].var)))];
        let w = &self.nodes[idx];
        for (k, v) in &w.cfg {
            if !k.starts_with("__") {
                cfg.push((k.clone(), v.clone()));
            }
        }
        // widget specific structures
        match ty {
            "buttonmatrix" => {
                let mut rows: Vec<Y> = vec![];
                let mut cur: Vec<Y> = vec![];
                let mut idx_btn = 0i64;
                let checked = w.checked_buttons.clone();
                for t in &w.map {
                    if t == "\n" {
                        rows.push(m(vec![("buttons", Y::L(std::mem::take(&mut cur)))]));
                    } else if !t.is_empty() {
                        let mut b = vec![("text", Y::S(t.clone()))];
                        let mut ctrl = vec![];
                        if w.checkable_all {
                            ctrl.push(("checkable", Y::P("true".into())));
                        }
                        if checked.contains(&idx_btn) {
                            ctrl.push(("checked", Y::P("true".into())));
                        }
                        if !ctrl.is_empty() {
                            b.push(("control", m(ctrl)));
                        }
                        cur.push(m(b));
                        idx_btn += 1;
                    }
                }
                if !cur.is_empty() {
                    rows.push(m(vec![("buttons", Y::L(cur))]));
                }
                cfg.push(("rows".into(), Y::L(rows)));
                // ESPHome turns `one_checked` on after it has set the buttons up, which clears the button that starts
                // checked (LVGL's own order is the other way round): check it again once everything exists
                if w.cfg.iter().any(|(k, v)| k == "one_checked" && matches!(v, Y::P(t) if t == "true")) && !checked.is_empty() {
                    self.has_lambda_helpers = true;
                    let id = self.id(&w.var);
                    let code = checked.iter().map(|b| format!("lv_buttonmatrix_set_button_ctrl(ui_obj(id({id})), {b}, LV_BUTTONMATRIX_CTRL_CHECKED);")).collect::<Vec<_>>().join("\n");
                    cfg.push(("on_boot".into(), Y::L(vec![act(code)])));
                }
            }
            "table" => {
                let rows = w.cfg.iter().find(|(k, _)| k == "row_count").map(|_| 0).unwrap_or(0);
                let _ = rows;
                let colw: Vec<Y> = w.cfg.iter().find(|(k, _)| k == "__colw").and_then(|(_, y)| if let Y::L(l) = y { Some(l.clone()) } else { None }).unwrap_or_default();
                if !colw.is_empty() {
                    cfg.push(("columns".into(), Y::L(colw.into_iter().map(|wd| m(vec![("width", wd)])).collect())));
                }
                let mut cells: BTreeMap<(i64, i64), Y> = BTreeMap::new();
                for (k, v) in &w.cfg {
                    if let Some(rest) = k.strip_prefix("__cell:") {
                        let mut it = rest.split(':');
                        let r: i64 = it.next().and_then(|x| x.parse().ok()).unwrap_or(0);
                        let c: i64 = it.next().and_then(|x| x.parse().ok()).unwrap_or(0);
                        cells.insert((r, c), v.clone());
                    }
                }
                let nrows: i64 = w.cfg.iter().find(|(k, _)| k == "row_count").and_then(|(_, y)| if let Y::P(s) = y { s.parse().ok() } else { None }).unwrap_or(0);
                let ncols: i64 = w.cfg.iter().find(|(k, _)| k == "column_count").and_then(|(_, y)| if let Y::P(s) = y { s.parse().ok() } else { None }).unwrap_or(0);
                let mut rows_y = vec![];
                for r in 0..nrows {
                    let row: Vec<Y> = (0..ncols).map(|c| m(vec![("text", cells.get(&(r, c)).cloned().unwrap_or(Y::S(String::new())))])).collect();
                    rows_y.push(m(vec![("cells", Y::L(row))]));
                }
                cfg.retain(|(k, _)| k != "row_count" && k != "column_count");
                cfg.push(("rows".into(), Y::L(rows_y)));
            }
            _ => {}
        }
        // layout
        if !w.layout.is_empty() {
            cfg.push(("layout".into(), Y::M(w.layout.clone())));
        }
        // flags and states
        for (f, on) in &w.flags {
            if let Some(e) = cfg.iter_mut().find(|(k, _)| k == f) {
                e.1 = Y::P(on.to_string());
            } else {
                cfg.push((f.clone(), Y::P(on.to_string())));
            }
        }
        if !w.states.is_empty() {
            cfg.push(("state".into(), Y::M(w.states.iter().map(|(s, on)| (s.clone(), Y::P(on.to_string()))).collect())));
        }
        // a display-only arc has no knob handling in ESPHome unless it is adjustable
        if ty == "arc" && !w.flags.iter().any(|(f, on)| f == "clickable" && !*on) {
            cfg.push(("adjustable".into(), Y::P("true".into())));
        }
        let mut styles = self.style_entries(&self.nodes[idx]);
        self.theme_buttons(ty, self.nodes[idx].list_item, &mut styles, &mut cfg);
        // the gaps of a flex / grid layout are options of the layout in ESPHome (a button matrix has its own); without a
        // layout they have no effect in LVGL either
        if ty != "buttonmatrix" {
            let gaps: Vec<(String, Y)> = styles.iter().filter(|(k, _)| k == "pad_row" || k == "pad_column").cloned().collect();
            styles.retain(|(k, _)| k != "pad_row" && k != "pad_column");
            if !gaps.is_empty() {
                if let Some((_, Y::M(l))) = cfg.iter_mut().find(|(k, _)| k == "layout") {
                    l.extend(gaps);
                }
            }
        }
        cfg.extend(styles);
        // events
        let var = self.nodes[idx].var.clone();
        let evs = self.nodes[idx].events.clone();
        let mut by_trigger: BTreeMap<String, Vec<Y>> = BTreeMap::new();
        for (trig, acts) in evs {
            by_trigger.entry(trig).or_default().extend(acts);
        }
        // two way bindings: the widget writes its value back into the variable
        for (vn, bs) in self.binds.clone() {
            for (wv, b) in bs {
                if wv != var {
                    continue;
                }
                let g = self.global_id(&vn);
                let id = self.id(&wv);
                let read = match &b {
                    Bind::Value("arc") => Some(format!("id({g}) = lv_arc_get_value(ui_obj(id({id})));")),
                    Bind::Value("slider") => Some(format!("id({g}) = lv_slider_get_value(ui_obj(id({id})));")),
                    Bind::Value("spinbox") => {
                        // ESPHome scales spinbox values by 10^decimal_places.
                        let decimals = self.nodes[idx].cfg.iter().find_map(|(key, v)| match v {
                            Y::P(s) if key == "decimal_places" => s.parse::<u32>().ok(),
                            _ => None,
                        }).unwrap_or(0);
                        let scale = 10_u64.pow(decimals.min(10));
                        if self.var_kind(&vn) == "float" {
                            Some(format!("id({g}) = lv_spinbox_get_value(ui_obj(id({id}))) / {scale}.0f;"))
                        } else {
                            Some(format!("id({g}) = lroundf(lv_spinbox_get_value(ui_obj(id({id}))) / {scale}.0f);"))
                        }
                    }
                    Bind::Value("roller") => Some(format!("id({g}) = lv_roller_get_selected(ui_obj(id({id})));")),
                    Bind::Value(_) => Some(format!("id({g}) = lv_dropdown_get_selected(ui_obj(id({id})));")),
                    Bind::Checked => Some(format!("id({g}) = lv_obj_has_state(ui_obj(id({id})), LV_STATE_CHECKED) ? 1 : 0;")),
                    _ => None,
                };
                if let Some(code) = read {
                    self.has_lambda_helpers = true;
                    let acts = by_trigger.entry("on_change".into()).or_default();
                    acts.splice(0..0, self.local_edit(&vn, code));
                }
            }
        }
        for (trig, acts) in by_trigger {
            cfg.push((trig, Y::L(acts)));
        }
        let _ = handlers;
        // children
        let kids = self.nodes[idx].kids.clone();
        match ty {
            "tabview" => {
                let tabs: Vec<Y> = kids
                    .iter()
                    .filter_map(|k| {
                        let mut tab = vec![("name".to_string(), Y::S(self.nodes[*k].tab_title.clone().unwrap_or_default())), ("id".to_string(), Y::P(self.id(&self.nodes[*k].var)))];
                        let sub = self.children_yaml(*k, handlers);
                        let mut extra = self.style_entries(&self.nodes[*k]);
                        tab.append(&mut extra);
                        if !sub.is_empty() {
                            tab.push(("widgets".into(), Y::L(sub)));
                        }
                        Some(Y::M(tab))
                    })
                    .collect();
                cfg.push(("tabs".into(), Y::L(tabs)));
            }
            "tileview" => {
                let tiles: Vec<Y> = kids
                    .iter()
                    .map(|k| {
                        let (col, row, dir) = self.nodes[*k].tile.clone().unwrap_or((0, 0, "all".into()));
                        let mut t = vec![("id".to_string(), Y::P(self.id(&self.nodes[*k].var))), ("row".to_string(), num(row)), ("column".to_string(), num(col)), ("dir".to_string(), Y::P(dir.to_ascii_lowercase()))];
                        let sub = self.children_yaml(*k, handlers);
                        if !sub.is_empty() {
                            t.push(("widgets".into(), Y::L(sub)));
                        }
                        Y::M(t)
                    })
                    .collect();
                cfg.push(("tiles".into(), Y::L(tiles)));
            }
            "button" if self.nodes[idx].list_item => {
                let text = self.nodes[idx].cfg.iter().find(|(k, _)| k == "__text").map(|(_, y)| y.clone());
                // lv_list_add_button(): a button as wide as the list whose label fills it
                cfg.push(("width".into(), Y::P("100%".into())));
                cfg.push(("height".into(), Y::P("size_content".into())));
                if let Some(t) = text {
                    cfg.push(("widgets".into(), Y::L(vec![m(vec![("label", m(vec![("text", t)]))])])));
                }
            }
            _ => {
                let sub = self.children_yaml(idx, handlers);
                if !sub.is_empty() {
                    cfg.push(("widgets".into(), Y::L(sub)));
                }
            }
        }
        Some(m(vec![(if ty == "page" { "page" } else { ty }, Y::M(cfg))]))
    }

    fn children_yaml(&mut self, idx: usize, handlers: &BTreeMap<String, Vec<Stmt>>) -> Vec<Y> {
        let kids = self.nodes[idx].kids.clone();
        let mut out = vec![];
        for k in kids {
            if let Some(y) = self.widget_yaml(k, handlers) {
                out.push(y);
            }
        }
        out
    }
}

/// The ESP chip family for an MCU id of the hardware tables.
fn esp_board(mcu: &str) -> (&'static str, &'static str) {
    match mcu {
        m if m.contains("s3") => ("esp32-s3-devkitc-1", "esp-idf"),
        m if m.contains("c6") => ("esp32-c6-devkitc-1", "esp-idf"),
        m if m.contains("c3") => ("esp32-c3-devkitm-1", "esp-idf"),
        _ => ("esp32dev", "esp-idf"),
    }
}

/// LVGL's default theme colours (what ESPHome starts with): blue and red.
const DEFAULT_PRIMARY: u32 = 0x2196F3;
const DEFAULT_SECONDARY: u32 = 0xF44336;

/// ESPHome sets up LVGL's default theme with its own colours and offers no option for them: the places the theme uses the
/// primary / secondary colour are restyled through `theme:` instead.
fn theme_colors(primary: u32, secondary: u32) -> Vec<(String, Y)> {
    let hex = |c: u32| Y::P(format!("0x{c:06X}"));
    let mut out: Vec<(String, Y)> = vec![];
    if primary != DEFAULT_PRIMARY {
        let pr = |entries: Vec<(&str, Y)>| Y::M(entries.into_iter().map(|(k, v)| (k.to_string(), v)).collect());
        let ind = |k: &str, v: Y| pr(vec![(k, v)]);
        out.push(("bar".into(), pr(vec![("bg_color", hex(primary)), ("indicator", ind("bg_color", hex(primary)))])));
        out.push(("slider".into(), pr(vec![("bg_color", hex(primary)), ("indicator", ind("bg_color", hex(primary))), ("knob", ind("bg_color", hex(primary)))])));
        out.push(("arc".into(), pr(vec![("indicator", ind("arc_color", hex(primary))), ("knob", ind("bg_color", hex(primary)))])));
        out.push(("spinner".into(), pr(vec![("indicator", ind("arc_color", hex(primary)))])));
        out.push(("switch".into(), pr(vec![("indicator", pr(vec![("checked", ind("bg_color", hex(primary)))]))])));
        out.push(("checkbox".into(), pr(vec![("indicator", pr(vec![("border_color", hex(primary)), ("checked", ind("bg_color", hex(primary)))]))])));
        out.push(("roller".into(), pr(vec![("selected", ind("bg_color", hex(primary)))])));
        out.push(("spinbox".into(), pr(vec![("cursor", ind("bg_color", hex(primary)))])));
        out.push(("buttonmatrix".into(), pr(vec![("items", pr(vec![("checked", ind("bg_color", hex(primary)))]))])));
    }
    let _ = secondary; // used by the buttons themselves, see `Gen::theme_buttons`
    out
}

/// The C++ twin of `ui_helpers.c` (ESPHome compiles the lambdas as C++, which is stricter about `void *`).
const HELPERS_H: &str = r#"#pragma once
#include <lvgl.h>
#include "esphome/components/lvgl/lvgl_esphome.h"

/* id(widget) is an lv_obj_t * for most widgets and a wrapper for the compound ones (button matrix, drop-down, keyboard,
 * table, ...): ui_obj() gives the LVGL object of either. */
inline lv_obj_t * ui_obj(lv_obj_t * o) { return o; }
inline lv_obj_t * ui_obj(esphome::lvgl::LvCompound * c) { return c->obj; }

typedef enum {
    UI_ANIM_X, UI_ANIM_Y, UI_ANIM_WIDTH, UI_ANIM_HEIGHT, UI_ANIM_OPACITY,
    UI_ANIM_ROTATION, UI_ANIM_SCALE, UI_ANIM_VALUE,
} ui_anim_prop_t;

inline void ui_state_toggle(lv_obj_t * obj, lv_state_t state)
{
    if(lv_obj_has_state(obj, state)) lv_obj_remove_state(obj, state);
    else lv_obj_add_state(obj, state);
}

/* Characters `font` lacks (icons) are drawn with `next`. */
inline void ui_font_fallback(const lv_font_t * font, const lv_font_t * next)
{
    const_cast<lv_font_t *>(font)->fallback = next;
}

typedef struct {
    const lv_font_t * from;
    const lv_font_t * to;
} ui_font_swap_t;

inline lv_obj_tree_walk_res_t ui_font_swap(lv_obj_t * obj, void * user_data)
{
    const ui_font_swap_t * swap = (const ui_font_swap_t *)user_data;
    const lv_part_t parts[] = {LV_PART_MAIN, LV_PART_INDICATOR, LV_PART_SELECTED, LV_PART_ITEMS};
    for(const lv_part_t part : parts) {
        if(lv_obj_get_style_text_font(obj, part) == swap->from) lv_obj_set_style_text_font(obj, swap->to, part);
    }
    return LV_OBJ_TREE_WALK_NEXT;
}

/* LVGL's built-in fonts are const: `copy` becomes one with a fallback and takes the original's place on every widget. */
inline void ui_font_replace(lv_font_t * copy, const lv_font_t * original, const lv_font_t * next)
{
    *copy = *original;
    copy->fallback = next;
    ui_font_swap_t swap = {original, copy};
    lv_obj_tree_walk(NULL, ui_font_swap, &swap);
}

/* LVGL has no baseline alignment for flex rows: raise every label by the difference between its font's baseline
 * offset and the largest one in the row. */
inline int32_t ui_baseline_of(lv_obj_t * o)
{
#if LV_USE_LABEL
    if(!lv_obj_check_type(o, &lv_label_class)) return 0;
    const lv_font_t * f = lv_obj_get_style_text_font(o, LV_PART_MAIN);
    return (f ? f->base_line : 0) + lv_obj_get_style_pad_bottom(o, LV_PART_MAIN) + lv_obj_get_style_border_width(o, LV_PART_MAIN);
#else
    (void)o;
    return 0;
#endif
}

inline void ui_flex_baseline(lv_obj_t * row)
{
    const uint32_t n = lv_obj_get_child_count(row);
    int32_t max_b = 0;
    for(uint32_t i = 0; i < n; i++) {
        const int32_t b = ui_baseline_of(lv_obj_get_child(row, (int32_t)i));
        if(b > max_b) max_b = b;
    }
    for(uint32_t i = 0; i < n; i++) {
        lv_obj_t * ch = lv_obj_get_child(row, (int32_t)i);
        lv_obj_set_style_margin_bottom(ch, max_b - ui_baseline_of(ch), LV_PART_MAIN);
    }
}

inline void ui_anim_x(void * o, int32_t v) { lv_obj_set_x((lv_obj_t *)o, v); }
inline void ui_anim_y(void * o, int32_t v) { lv_obj_set_y((lv_obj_t *)o, v); }
inline void ui_anim_w(void * o, int32_t v) { lv_obj_set_width((lv_obj_t *)o, v); }
inline void ui_anim_h(void * o, int32_t v) { lv_obj_set_height((lv_obj_t *)o, v); }
inline void ui_anim_opa(void * o, int32_t v) { lv_obj_set_style_opa((lv_obj_t *)o, (lv_opa_t)v, 0); }
inline void ui_anim_rot(void * o, int32_t v) { lv_obj_set_style_transform_rotation((lv_obj_t *)o, v, 0); }
inline void ui_anim_scale(void * o, int32_t v) { lv_obj_set_style_transform_scale((lv_obj_t *)o, v, 0); }
inline void ui_anim_value(void * p, int32_t v)
{
    /* ESPHome only switches on the widgets the YAML uses (LV_USE_<WIDGET> is 0 for the others, so their classes and
     * functions are not declared): ask for each one before touching it. */
    lv_obj_t * o = (lv_obj_t *)p;
    (void)o; (void)v;
#if LV_USE_ARC
    if(lv_obj_check_type(o, &lv_arc_class)) { lv_arc_set_value(o, v); return; }
#endif
#if LV_USE_SLIDER
    if(lv_obj_check_type(o, &lv_slider_class)) { lv_slider_set_value(o, v, LV_ANIM_OFF); return; }
#endif
#if LV_USE_BAR
    if(lv_obj_check_type(o, &lv_bar_class)) { lv_bar_set_value(o, v, LV_ANIM_OFF); return; }
#endif
}

inline void ui_anim_start(lv_obj_t * obj, ui_anim_prop_t prop, int32_t from, int32_t to, uint32_t duration,
                          uint32_t delay, lv_anim_path_cb_t path, int32_t repeat, uint32_t playback)
{
    static lv_anim_exec_xcb_t const cbs[] = {ui_anim_x, ui_anim_y, ui_anim_w, ui_anim_h, ui_anim_opa, ui_anim_rot, ui_anim_scale, ui_anim_value};
    lv_anim_t a;
    lv_anim_init(&a);
    lv_anim_set_var(&a, obj);
    lv_anim_set_exec_cb(&a, cbs[prop]);
    lv_anim_set_values(&a, from, to);
    lv_anim_set_duration(&a, duration);
    lv_anim_set_delay(&a, delay);
    if(path) lv_anim_set_path_cb(&a, path);
    lv_anim_set_repeat_count(&a, repeat < 0 ? LV_ANIM_REPEAT_INFINITE : (uint32_t)repeat);
    if(playback) lv_anim_set_reverse_duration(&a, playback);
    lv_anim_start(&a);
}
"#;

fn header(file: &str) -> String {
    format!("# {file}\n# Generated by {GENERATOR} {}. Do not edit: changes are overwritten on the next export.\n\n", env!("CARGO_PKG_VERSION"))
}

fn slug(s: &str) -> String {
    let t: String = s.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect();
    let t = t.trim_matches('-').to_string();
    if t.is_empty() {
        "lvgl-ui".into()
    } else {
        t
    }
}

/// ESPHome spells GPIOs `GPIO12` (plain numbers work too, but this matches what `esphome config` prints).
fn gpio(pin: i32) -> Y {
    Y::P(format!("GPIO{pin}"))
}

/// ESPHome wants a frequency with a unit.
fn frequency(hz: u32) -> Y {
    if hz != 0 && hz % 1_000_000 == 0 {
        Y::P(format!("{}MHz", hz / 1_000_000))
    } else {
        Y::P(format!("{hz}Hz"))
    }
}

/// ESPHome's `init_sequence:`. Each command is a flow sequence, e.g. `[0xFF, 0x77]`, except a first command that names
/// a built-in start-up table, which is a plain number: ESPHome reads `- 1` as "send table 1" but `- [0x01]` as the
/// single command 0x01 (software reset), which leaves the panel without its set-up after a power cycle.
fn init_yaml(seq: &[Vec<u8>]) -> Y {
    Y::L(
        seq.iter()
            .enumerate()
            .map(|(i, cmd)| match crate::hw::builtin_init_table(i, cmd) {
                Some(n) => Y::P(n.to_string()),
                None => Y::P(format!("[{}]", cmd.iter().map(|b| format!("0x{b:02X}")).collect::<Vec<_>>().join(", "))),
            })
            .collect(),
    )
}

/// The hardware package: board wiring from `hw.rs` plus the `lvgl:` display / touch / idle wiring. It is written to
/// `hardware.yaml` and included next to `ui.yaml` by the generated `device.yaml`. The `lvgl:` keys merge with the ones
/// in `ui.yaml` (ESPHome packages merge maps), so the UI package stays usable on its own in `preview.yaml`.
///
/// Returns the YAML and whether a backlight light was written. Only panels whose pins and start-up table can be
/// described faithfully (ST7701S RGB with a 3-wire SPI set-up) get a file: other boards keep the commented example in
/// `device.yaml`.
fn hardware_package(hw: &Hw, w: u32, h: u32, sleep_s: u32, warnings: &mut Vec<String>) -> Option<(String, bool)> {
    let unsupported = |what: &str, warnings: &mut Vec<String>| {
        warnings.push(format!("no ESPHome hardware.yaml for {what}; describe it in your device configuration instead"));
        None
    };
    if hw.display.driver != "st7701" {
        return unsupported(&format!("display driver `{}`", hw.display.driver), warnings);
    }
    let (rgb, init_spi) = match &hw.display.bus {
        Bus::Rgb16(b) => (b, b.init_spi.as_ref()),
        _ => return unsupported("this display bus", warnings),
    };
    let Some(init_spi) = init_spi else {
        return unsupported("an RGB panel without a 3-wire SPI set-up", warnings);
    };
    if rgb.data.iter().any(|p| *p < 0) || rgb.de < 0 || rgb.hsync < 0 || rgb.vsync < 0 || rgb.pclk < 0 || init_spi.cs < 0 || init_spi.sclk < 0 || init_spi.mosi < 0 {
        return unsupported("an RGB panel with an unconnected pin", warnings);
    }
    let i2c = match hw.touch.as_ref().map(|t| &t.bus) {
        Some(TouchBus::I2c { sda, scl, .. }) => Some((*sda, *scl)),
        _ => None,
    };
    if hw.touch.as_ref().is_some_and(|t| t.driver != "gt911" || i2c.is_none()) {
        return unsupported("a touch controller other than GT911 on I2C", warnings);
    }

    let mut top: Vec<(String, Y)> = vec![];
    if let Some(mode) = hw.memory.psram.as_deref() {
        top.push(("psram".into(), m(vec![("mode", Y::P(mode.into())), ("speed", Y::P("80MHz".into()))])));
    }

    // Backlight: a PWM pin becomes an LEDC output plus a monochromatic light. A plain GPIO does the same with a digital
    // output. Anything else (a controller register or an I2C helper chip) is left to the user's device.yaml.
    let mut has_light = false;
    match &hw.backlight {
        Backlight::Pwm { pin, active_high: true } => {
            let out = vec![("platform", Y::P("ledc".into())), ("id", Y::P("backlight_output".into())), ("pin", gpio(*pin)), ("frequency", Y::P("100Hz".into()))];
            top.push(("output".into(), Y::L(vec![m(out)])));
            top.push((
                "light".into(),
                Y::L(vec![m(vec![
                    ("platform", Y::P("monochromatic".into())),
                    ("name", Y::S("Backlight".into())),
                    ("id", Y::P("display_backlight".into())),
                    ("output", Y::P("backlight_output".into())),
                    ("restore_mode", Y::P("ALWAYS_ON".into())),
                ])]),
            ));
            has_light = true;
        }
        Backlight::Gpio { pin, active_high: true } => {
            top.push(("output".into(), Y::L(vec![m(vec![("platform", Y::P("gpio".into())), ("id", Y::P("backlight_output".into())), ("pin", gpio(*pin))])])));
            top.push((
                "light".into(),
                Y::L(vec![m(vec![
                    ("platform", Y::P("monochromatic".into())),
                    ("name", Y::S("Backlight".into())),
                    ("id", Y::P("display_backlight".into())),
                    ("output", Y::P("backlight_output".into())),
                    ("restore_mode", Y::P("ALWAYS_ON".into())),
                ])]),
            ));
            has_light = true;
        }
        _ => {}
    }

    top.push((
        "spi".into(),
        Y::L(vec![m(vec![
            ("id", Y::P("lcd_spi".into())),
            ("clk_pin", gpio(init_spi.sclk)),
            ("mosi_pin", gpio(init_spi.mosi)),
        ])]),
    ));
    if let Some((sda, scl)) = i2c {
        let scl_yaml = if scl == 45 {
            m(vec![("number", gpio(scl)), ("ignore_strapping_warning", Y::P("true".into()))])
        } else {
            gpio(scl)
        };
        top.push(("i2c".into(), Y::L(vec![m(vec![("id", Y::P("touchscreen_bus".into())), ("sda", gpio(sda)), ("scl", scl_yaml)])])));
    }

    let pins = |from: usize, to: usize| Y::L(rgb.data[from..to].iter().map(|p| gpio(*p)).collect());
    let mut display = vec![
        ("platform", Y::P("st7701s".into())),
        ("id", Y::P("tft_display".into())),
        ("dimensions", m(vec![("width", num(w)), ("height", num(h))])),
        ("spi_mode", Y::P("MODE3".into())),
        ("data_rate", Y::P("2MHz".into())),
        ("color_order", Y::P(if hw.display.bgr { "BGR" } else { "RGB" }.into())),
        ("invert_colors", Y::P(hw.display.invert.to_string())),
        ("transform", m(vec![("mirror_x", Y::P("false".into())), ("mirror_y", Y::P("false".into()))])),
        ("cs_pin", gpio(init_spi.cs)),
        ("de_pin", gpio(rgb.de)),
        ("hsync_pin", gpio(rgb.hsync)),
        ("vsync_pin", gpio(rgb.vsync)),
        ("pclk_pin", gpio(rgb.pclk)),
        ("pclk_frequency", frequency(rgb.pclk_hz)),
        ("pclk_inverted", Y::P(rgb.pclk_active_neg.to_string())),
        ("hsync_pulse_width", num(rgb.hsync_pulse)),
        ("hsync_front_porch", num(rgb.hsync_front)),
        ("hsync_back_porch", num(rgb.hsync_back)),
        ("vsync_pulse_width", num(rgb.vsync_pulse)),
        ("vsync_front_porch", num(rgb.vsync_front)),
        ("vsync_back_porch", num(rgb.vsync_back)),
        ("update_interval", Y::P("never".into())),
        ("auto_clear_enabled", Y::P("false".into())),
        (
            "data_pins",
            m(vec![("red", pins(11, 16)), ("green", pins(5, 11)), ("blue", pins(0, 5))]),
        ),
    ];
    if !hw.display.esphome_init_sequence.is_empty() {
        display.push(("init_sequence", init_yaml(&hw.display.esphome_init_sequence)));
    }
    top.push(("display".into(), Y::L(vec![m(display)])));

    let mut lvgl = vec![("displays".into(), Y::L(vec![Y::P("tft_display".into())]))];
    if let Some(t) = hw.touch.as_ref() {
        let x_max = if t.raw_x_max != 0 { t.raw_x_max } else { w };
        let y_max = if t.raw_y_max != 0 { t.raw_y_max } else { h };
        let mut touch = vec![
            ("platform", Y::P("gt911".into())),
            ("id", Y::P("tft_touch".into())),
            ("display", Y::P("tft_display".into())),
            (
                "calibration",
                m(vec![("x_min", num(0)), ("x_max", num(x_max)), ("y_min", num(0)), ("y_max", num(y_max))]),
            ),
            (
                "transform",
                m(vec![("mirror_x", Y::P(t.mirror_x.to_string())), ("mirror_y", Y::P(t.mirror_y.to_string())), ("swap_xy", Y::P(t.swap_xy.to_string()))]),
            ),
        ];
        if sleep_s > 0 {
            let mut wake = vec![];
            if has_light {
                wake.push(m(vec![("light.turn_on", Y::P("display_backlight".into()))]));
            }
            wake.push(m(vec![("lvgl.resume", Y::M(vec![]))]));
            wake.push(m(vec![("lvgl.widget.redraw", Y::M(vec![]))]));
            // Wake on release, not on touch: ESPHome only delivers touches to LVGL once it is resumed, so resuming
            // inside `on_touch` would make the rest of the wake tap press whatever widget is under the finger.
            touch.push((
                "on_release",
                m(vec![(
                    "then",
                    Y::L(vec![m(vec![(
                        "if",
                        m(vec![
                            ("condition", m(vec![("lvgl.is_paused", Y::M(vec![]))])),
                            ("then", Y::L(wake)),
                        ]),
                    )])]),
                )]),
            ));
        }
        top.push(("touchscreen".into(), Y::L(vec![m(touch)])));
        lvgl.push(("touchscreens".into(), Y::L(vec![Y::P("tft_touch".into())])));
    } else if sleep_s > 0 {
        warnings.push("this board has no touchscreen, so a touch cannot wake the display after it goes to sleep".into());
    }

    if sleep_s > 0 {
        let mut then = vec![];
        if has_light {
            then.push(m(vec![("light.turn_off", Y::P("display_backlight".into()))]));
        } else {
            warnings.push("this board has no backlight: LVGL pauses when the display sleeps, but the panel stays lit".into());
        }
        then.push(m(vec![("lvgl.pause", m(vec![("show_snow", Y::P("false".into()))]))]));
        lvgl.push((
            "on_idle".into(),
            m(vec![("timeout", Y::P(format!("{sleep_s}s"))), ("then", Y::L(then))]),
        ));
    }
    top.push(("lvgl".into(), Y::M(lvgl)));

    let mut out = String::new();
    emit_map(&top, 0, &mut out);
    Some((out, has_light))
}

fn ha_action_error(p: &Project) -> Option<String> {
    let mut err = None;
    let mut check = |w: &Widget| {
        if err.is_none() {
            if let Some(problem) = w.home_assistant_action.as_ref().and_then(|h| h.problem()) {
                err = Some(format!("Home Assistant · {}: {problem}", w.name));
            }
        }
    };
    for s in &p.screens {
        s.walk(&mut |w, _| check(w));
    }
    for c in &p.components {
        c.root.walk(&mut |w, _| check(w));
    }
    err
}

fn clear_ha_actions(p: &mut Project) {
    fn clear(w: &mut Widget) {
        w.home_assistant_action = None;
        for c in &mut w.children {
            clear(c);
        }
    }
    for s in &mut p.screens {
        clear(s);
    }
    for c in &mut p.components {
        clear(&mut c.root);
    }
}

pub fn generate(p: &Project, project_dir: Option<&Path>) -> Result<(Vec<GeneratedFile>, Vec<String>), String> {
    for v in &p.variables {
        if let Some(problem) = v.home_assistant.as_ref().and_then(|h| h.problem(&v.kind)) {
            return Err(format!("Home Assistant · {}: {problem}", v.name));
        }
    }
    if let Some(err) = ha_action_error(p) {
        return Err(err);
    }
    let name = device_name(p);
    let folder = format!(".{name}/");
    let (mut files, device, warnings) = package(p, project_dir, &folder, false)?;

    // The preview runs from inside the folder, and must never send actions to a real home or open an API port.
    let mut local = p.clone();
    for v in &mut local.variables {
        v.home_assistant = None;
    }
    clear_ha_actions(&mut local);
    let (offline, _, _) = package(&local, project_dir, "", true)?;
    let mut ui = offline.into_iter().find(|f| f.path == "ui.yaml").unwrap();
    ui.path = "preview-ui.yaml".into();
    files.push(ui);

    for f in &mut files {
        f.path.insert_str(0, &folder);
    }
    files.insert(0, device);
    Ok((files, warnings))
}

/// The ESPHome device name: `export.esphome_name`, or the project's name. It names the device file (`<name>.yaml`),
/// the folder beside it (`.<name>/`) and `esphome: name:`, which ESPHome limits to 31 characters.
pub fn device_name(p: &Project) -> String {
    let own = p.export.esphome_name.trim();
    device_name_from(if own.is_empty() { &p.name } else { own })
}

/// `text` as an ESPHome device name.
pub fn device_name_from(text: &str) -> String {
    let mut name = slug(text);
    name.truncate(31);
    let name = name.trim_end_matches('-');
    // `secrets.yaml` is ESPHome's own file
    if name == "secrets" {
        "secrets-ui".into()
    } else {
        name.into()
    }
}

/// Call after an ESPHome export: an unset device name is stored in the project, so that renaming the project later
/// does not start a new device file without the user's settings. Returns whether the project changed.
pub fn keep_device_name(p: &mut Project) -> bool {
    let unset = p.export.language == "esphome" && p.export.esphome_name.trim().is_empty();
    if unset {
        p.export.esphome_name = device_name(p);
    }
    unset
}

/// Exports made by LV Studio 0.8.0 and older put every file at the top of the folder. Call before writing `files` to
/// `out_dir`: the user's own settings (`device.yaml`, `ui_events.h`) are carried into the new layout, and the returned
/// notes say what is left over. Nothing is deleted. Does nothing for other export targets.
pub fn adopt_old_layout(files: &mut [GeneratedFile], out_dir: &Path) -> Vec<String> {
    let Some(folder) = files.iter().find_map(|f| f.path.strip_suffix("/ui.yaml").filter(|d| d.starts_with('.'))).map(str::to_string) else {
        return vec![];
    };
    let name = folder[1..].to_string();
    let device = format!("{name}.yaml");
    let read = |file: &str| crate::vfs::read(&out_dir.join(file)).ok().and_then(|b| String::from_utf8(b).ok());
    let old = read("ui.yaml").is_some_and(|y| y.starts_with("# ui.yaml\n# Generated by "));
    let mut notes = vec![];
    match read(&device) {
        Some(yaml) if !yaml.contains(&format!("{folder}/ui.yaml")) => {
            notes.push(format!("`{device}` is yours and was left alone, but it does not include the UI: add `ui: !include {folder}/ui.yaml` under its `packages:`"));
        }
        Some(_) => {}
        None => {
            let carried = old.then(|| read("device.yaml")).flatten().filter(|y| y.starts_with("# device.yaml\n# Created once by "));
            if let (Some(yaml), Some(f)) = (carried, files.iter_mut().find(|f| f.path == device)) {
                let mut yaml = yaml.replacen("# device.yaml\n", &format!("# {device}\n"), 1);
                for package in ["ui.yaml", "hardware.yaml"] {
                    yaml = yaml.replace(&format!("!include {package}"), &format!("!include {folder}/{package}"));
                }
                f.content = yaml.into_bytes();
                notes.push(format!("your settings from `device.yaml` were copied to `{device}`"));
            }
        }
    }
    if old {
        let events = format!("{folder}/ui_events.h");
        if let (None, Some(code)) = (read(&events), read("ui_events.h")) {
            if let Some(f) = files.iter_mut().find(|f| f.path == events) {
                f.content = code.into_bytes();
                notes.push(format!("your `ui_events.h` was copied to `{events}`"));
            }
        }
        notes.push(format!("the export now lives in `{device}` and `{folder}/`. The files of the old layout in this folder (`device.yaml`, `ui.yaml`, `hardware.yaml`, `preview*.yaml`, `ui_*.h`, `assets/`) are no longer updated: delete them when `{device}` works"));
    }
    notes
}

/// One `.<name>/` folder's worth of files (paths without the folder) and the device file beside it. `refs` is what
/// the YAML puts in front of the files it names. `preview` is the package the computer preview runs, which has no
/// Home Assistant to wait for.
fn package(p: &Project, project_dir: Option<&Path>, refs: &str, preview: bool) -> Result<(Vec<GeneratedFile>, GeneratedFile, Vec<String>), String> {
    let prog = build_program(p);
    let mut files: Vec<GeneratedFile> = vec![];
    let mut g = Gen {
        prog: &prog,
        links: p.variables.iter().filter_map(|v| v.home_assistant.as_ref().map(|h| (v.name.as_str(), h))).collect(),
        nodes: vec![],
        by_var: BTreeMap::new(),
        warnings: prog.warnings.iter().cloned().chain(c_only_components(p)).collect(),
        binds: BTreeMap::new(),
        fonts: BTreeMap::new(),
        builtin_fonts: BTreeSet::new(),
        images: BTreeSet::new(),
        has_lambda_helpers: false,
        user_fns: BTreeSet::new(),
        ids: BTreeMap::new(),
        primary: None,
        secondary: None,
        shared_bg: BTreeSet::new(),
    };
    if let Some(c) = prog.theme.iter().find(|c| c.func == "lv_theme_default_init") {
        if let (Some(Arg::Color(pri)), Some(Arg::Color(sec))) = (c.args.get(1), c.args.get(2)) {
            g.primary = Some(pri & 0xFFFFFF).filter(|c| *c != DEFAULT_PRIMARY);
            g.secondary = Some(sec & 0xFFFFFF).filter(|c| *c != DEFAULT_SECONDARY);
        }
    }
    let _ = &g.ids;

    // ---- the widget tree ------------------------------------------------------------------
    let mut pages: Vec<usize> = vec![];
    let mut layer: Option<usize> = None;
    let mut handler_bodies: BTreeMap<String, Vec<Stmt>> = BTreeMap::new();
    for sc in &prog.screens {
        for h in &sc.handlers {
            handler_bodies.insert(h.name.clone(), h.body.clone());
        }
        let before = g.nodes.len();
        for s in &sc.stmts {
            let Stmt::Call(c) = s else { continue };
            // the shared layer is ESPHome's `top_layer:`, so there is no call to get it
            if sc.shared && c.func == "lv_display_get_layer_top" {
                continue;
            }
            if c.ret.as_deref() == Some(sc.var.as_str()) {
                g.create(c, !sc.shared);
                continue;
            }
            g.apply(c);
        }
        if g.nodes.len() > before {
            if sc.shared {
                layer = Some(before);
            } else {
                pages.push(before);
            }
        }
    }

    for (&name, _) in &g.links {
        if g.var_kind(name) == "string" && g.binds.get(name).is_some_and(|uses| uses.iter().any(|(_, b)| !matches!(b, Bind::Text(_)))) {
            return Err(format!("Home Assistant · {name}: use an Integer variable for controls. Strings bind to label text."));
        }
    }

    // ---- events (after the whole tree exists: handlers refer to widgets of other screens) ------
    for sc in &prog.screens {
        for s in &sc.stmts {
            let Stmt::Call(c) = s else { continue };
            if c.func != "lv_obj_add_event_cb" {
                continue;
            }
            let (Some(Arg::Obj(v)), Some(Arg::FnPtr(h)), Some(Arg::Const(ev))) = (c.args.first(), c.args.get(1), c.args.get(2)) else { continue };
            let Some(&n) = g.by_var.get(v) else { continue };
            if g.nodes[n].ty.is_empty() {
                continue;
            }
            let Some(trig) = trigger_for(ev) else {
                let name = g.nodes[n].name.clone();
                g.warn(format!("the event `{}` on `{name}` is not supported by ESPHome, its action is left out", ev.trim_start_matches("LV_EVENT_").to_ascii_lowercase()));
                continue;
            };
            let body = handler_bodies.get(h).cloned().unwrap_or_default();
            let acts = g.actions(&body, v);
            if !acts.is_empty() {
                g.nodes[n].events.push((trig.to_string(), acts));
            }
        }
    }

    // Append to existing click actions. widget_yaml groups them under one on_click.
    let mut tap_events = vec![];
    for widget in prog.screens.iter().flat_map(|sc| &sc.widgets) {
        if !widget.esphome_tap || widget.kind != "button" {
            continue;
        }
        let Some(&n) = g.by_var.get(&widget.var) else { continue };
        let mut id = format!("lvs_tap_{}", widget.var);
        while g.by_var.contains_key(&id) {
            id.insert(0, '_');
        }
        tap_events.push(m(vec![
            ("platform", Y::P("template".into())),
            ("id", Y::P(id.clone())),
            ("name", Y::S(format!("{} tap", widget.name))),
            ("device_class", Y::P("button".into())),
            ("event_types", Y::L(vec![Y::P("tap".into())])),
        ]));
        let action = m(vec![("event.trigger", m(vec![("id", Y::P(id)), ("event_type", Y::P("tap".into()))]))]);
        g.nodes[n].events.push(("on_click".into(), vec![action]));
    }
    let mut saw_action = false;
    for widget in prog.screens.iter().flat_map(|sc| &sc.widgets) {
        let Some(ha) = widget.home_assistant_action.as_ref() else { continue };
        let Some(&n) = g.by_var.get(&widget.var) else { continue };
        if g.nodes[n].ty.is_empty() {
            continue;
        }
        saw_action = true;
        g.nodes[n].events.push(("on_click".into(), vec![connected_action(&ha.normalized_action(), &ha.entity)]));
    }

    // ---- shared styles ----------------------------------------------------------------------
    let mut style_defs: Vec<Y> = vec![];
    for st in &prog.styles {
        // Extra shared-style selector blocks are inlined on the widgets that use them, not style definitions.
        if p.style(&st.name).is_none() {
            continue;
        }
        let mut entries: Vec<(String, Y)> = vec![("id".into(), Y::P(st.var.clone()))];
        for c in &st.calls {
            let Some(key) = c.func.strip_prefix("lv_style_set_") else { continue };
            if !STYLE_KEYS.contains(&key) {
                g.warn(format!("the style property `{key}` of the shared style `{}` is not supported by ESPHome", st.name));
                continue;
            }
            if let Some(v) = c.args.get(1).and_then(|a| g.style_val(key, a)) {
                entries.push((key.to_string(), v));
            }
        }
        if entries.iter().any(|(k, _)| k == "bg_color") {
            g.shared_bg.insert(st.var.clone());
        }
        style_defs.push(Y::M(entries));
    }

    // ---- the offline screen ---------------------------------------------------------------
    // ESPHome shows the first page at start-up, so the offline screen goes first. The preview never connects, so it
    // goes last there.
    let mut offline: Option<(usize, usize)> = None;
    let wanted = p.export.esphome_offline_screen.as_str();
    if !wanted.is_empty() {
        match pages.iter().position(|&n| g.nodes[n].name == wanted) {
            None => g.warn(format!("the offline screen `{wanted}` is not a screen of this project, so it was ignored")),
            Some(_) if pages.len() < 2 => g.warn(format!("the offline screen `{wanted}` needs a second screen to open once Home Assistant connects, so it was ignored")),
            Some(at) => {
                let page = pages.remove(at);
                offline = Some((page, pages[0]));
                pages.insert(if preview { pages.len() } else { 0 }, page);
            }
        }
    }
    let offline = offline.filter(|_| !preview);

    // ---- pages ----------------------------------------------------------------------------
    let layer_yaml = layer.and_then(|n| g.widget_yaml(n, &handler_bodies));
    let mut page_yaml: Vec<Y> = vec![];
    for &pi in &pages {
        let sc_var = g.nodes[pi].var.clone();
        let mut cfg: Vec<(String, Y)> = vec![("id".into(), Y::P(g.id(&sc_var)))];
        let y = g.widget_yaml(pi, &handler_bodies);
        if let Some(Y::M(outer)) = y {
            if let Some((_, Y::M(inner))) = outer.into_iter().next() {
                cfg = inner;
            }
        }
        if offline.is_some_and(|(page, _)| page == pi) {
            // swiping or "next screen" must not land on it
            cfg.insert(1.min(cfg.len()), ("skip".into(), Y::P("true".into())));
        }
        page_yaml.push(Y::M(cfg));
    }

    // ---- the lvgl block -------------------------------------------------------------------
    let default_font = match prog.theme.iter().find(|c| c.func.contains("theme_")) {
        Some(c) => match c.args.last() {
            Some(Arg::Font(f)) if !f.starts_with("ttf:") => f.clone(),
            _ => "montserrat_14".into(),
        },
        None => "montserrat_14".into(),
    };
    let dark = prog.theme.iter().any(|c| c.func == "lv_theme_default_init" && matches!(c.args.get(3), Some(Arg::Bool(true))));
    let mut lvgl: Vec<(String, Y)> = vec![];
    g.builtin_fonts.insert(default_font.clone());
    lvgl.push(("default_font".into(), Y::P(default_font)));
    if dark || p.theme.kind == "default" {
        let mut theme = vec![("dark_mode".to_string(), Y::P(dark.to_string()))];
        if let Some(c) = prog.theme.iter().find(|c| c.func == "lv_theme_default_init") {
            if let (Some(Arg::Color(pri)), Some(Arg::Color(sec))) = (c.args.get(1), c.args.get(2)) {
                theme.extend(theme_colors(*pri & 0xFFFFFF, *sec & 0xFFFFFF));
            }
        }
        lvgl.push(("theme".into(), Y::M(theme)));
    }
    if !style_defs.is_empty() {
        lvgl.push(("style_definitions".into(), Y::L(style_defs)));
    }
    lvgl.push(("pages".into(), Y::L(page_yaml)));
    if let Some(y) = layer_yaml {
        lvgl.push(("top_layer".into(), m(vec![("widgets", Y::L(vec![y]))])));
    }

    // ---- top level pieces ------------------------------------------------------------------
    let mut top: Vec<(String, Y)> = vec![];

    if !tap_events.is_empty() {
        top.push(("event".into(), Y::L(tap_events)));
    }

    // variables
    let mut scripts = vec![];
    if !prog.subjects.is_empty() || saw_action {
        let mut gl = vec![];
        if !g.links.is_empty() || saw_action {
            g.home_assistant(&mut top, &mut gl, &mut scripts);
        }
        if !prog.subjects.is_empty() {
            for s in &prog.subjects {
                let (ty, init) = match s.kind.as_str() {
                    "string" => ("std::string", crate::codegen::c_string(s.init.as_str().unwrap_or(""))),
                    "float" => ("float", format!("{:?}", s.init.as_f64().unwrap_or(0.0))),
                    _ => ("int", s.init.as_i64().unwrap_or(0).to_string()),
                };
                gl.push(m(vec![
                    ("id", Y::P(g.global_id(&s.name))),
                    ("type", Y::P(ty.into())),
                    ("restore_value", Y::P("no".into())),
                    ("initial_value", Y::S(init)),
                ]));
            }
            top.push(("globals".into(), Y::L(gl)));
        }
    }

    if let Some((page, home)) = offline {
        let (page, home) = (g.id(&g.nodes[page].var), g.id(&g.nodes[home].var));
        top.push(("interval".into(), Y::L(vec![home_assistant::offline_screen(&page, &home)])));
        if !top.iter().any(|(k, _)| k == "api") {
            top.push(("api".into(), m(vec![])));
        }
    }

    // scripts that refresh the widgets bound to a variable
    let mut boot_scripts: Vec<Y> = vec![];
    for (vn, bs) in g.binds.clone() {
        let gid = g.global_id(&vn);
        let kind = g.var_kind(&vn);
        let (string, float) = (kind == "string", kind == "float");
        let mut acts: Vec<Y> = vec![];
        for (wv, b) in bs {
            let Some(&n) = g.by_var.get(&wv) else { continue };
            if g.nodes[n].ty.is_empty() {
                continue;
            }
            let id = g.id(&wv);
            let val = if string { format!("id({gid}).c_str()") } else { format!("id({gid})") };
            match b {
                Bind::Text(fmt) => {
                    let fmt = if fmt.is_empty() {
                        crate::ops::default_text_format(&kind).into()
                    } else if g.links.contains_key(vn.as_str()) {
                        crate::ops::template_to_format(&crate::ops::format_to_template(&fmt), &kind)
                    } else {
                        fmt
                    };
                    let label = |text| m(vec![("lvgl.label.update", m(vec![("id", Y::P(id.clone())), ("text", text)]))]);
                    let update = label(m(vec![("format", Y::S(fmt)), ("args", Y::L(vec![Y::S(val)]))]));
                    if g.links.contains_key(vn.as_str()) {
                        acts.push(branch(test(format!("return id({}_ready_{vn});", prog.prefix)), vec![update], vec![label(Y::S("--".into()))]));
                    } else {
                        acts.push(update);
                    }
                }
                Bind::Value(kind) => {
                    // arcs, sliders and the like take whole numbers; a spinbox has decimal places
                    let value = if float && kind != "spinbox" { format!("return lroundf(id({gid}));") } else { format!("return id({gid});") };
                    let (key, field) = match kind {
                        "arc" => ("lvgl.arc.update", "value"),
                        "slider" => ("lvgl.slider.update", "value"),
                        "spinbox" => ("lvgl.spinbox.update", "value"),
                        "roller" => ("lvgl.roller.update", "selected_index"),
                        _ => ("lvgl.dropdown.update", "selected_index"),
                    };
                    acts.push(m(vec![(key, m(vec![("id", Y::P(id)), (field, Y::Lam(value))]))]));
                }
                Bind::Checked => acts.push(m(vec![("lvgl.widget.update", m(vec![("id", Y::P(id)), ("state", m(vec![("checked", Y::Lam(format!("return id({gid}) != 0;")))]))]))])),
                Bind::HiddenIfEq(v) => {
                    let v = if float { float_literal(v) } else { v.to_string() };
                    acts.push(m(vec![("lvgl.widget.update", m(vec![("id", Y::P(id)), ("hidden", Y::Lam(format!("return id({gid}) == {v};")))]))]))
                }
            }
        }
        let sid = format!("{}_update_{}", prog.prefix, vn);
        boot_scripts.push(m(vec![("script.execute", Y::P(sid.clone()))]));
        scripts.push(m(vec![("id", Y::P(sid)), ("then", Y::L(acts))]));
    }
    if !scripts.is_empty() {
        top.push(("script".into(), Y::L(scripts)));
    }

    // fonts
    let mut font_yaml: Vec<Y> = vec![];
    let mut asset_files: Vec<GeneratedFile> = vec![];
    let used = prog.used_chars();
    let mut emitted: BTreeSet<String> = BTreeSet::new();
    let mut font_vars: Vec<String> = g.fonts.keys().cloned().collect();
    font_vars.extend(prog.fonts.iter().filter(|f| f.icon_fallback).map(|f| f.var.clone()));
    for var in font_vars {
        let Some(fd) = prog.fonts.iter().find(|f| f.var == var) else { continue };
        let Some(a) = p.asset(&fd.asset) else { continue };
        let path = assets::asset_file(p, project_dir, a);
        match crate::vfs::read(&path) {
            Ok(original) => {
                // Request only the text used in the UI plus declared glyphs and keep_chars. Filter against
                // the ORIGINAL font's cmap: subsetting an icon-only font to zero glyphs drops its cmap.
                let mut requested: BTreeSet<char> = used.clone();
                requested.extend(a.keep_chars.chars());
                let declared: BTreeSet<char> = a.glyphs.iter().filter_map(|g| crate::glyphs::parse_codepoint(&g.code).ok()).collect();
                requested.extend(declared.iter().copied());
                let mut glyph_chars = BTreeSet::new();
                let readable = match crate::fontsub::chars_in_font(&original, &requested) {
                    Ok(mapped) => {
                        glyph_chars.extend(mapped);
                        // A text font (most printable ASCII present) keeps printable ASCII for text set at
                        // run time; an icon font maps none and gets only its requested/declared glyphs.
                        if let Ok(ascii) = crate::fontsub::chars_in_font(&original, &crate::fontsub::base_chars()) {
                            if ascii.len() >= 0x20 {
                                glyph_chars.extend(ascii);
                            }
                        }
                        if let Ok(mapped_declared) = crate::fontsub::chars_in_font(&original, &declared) {
                            for glyph in &a.glyphs {
                                if let Ok(c) = crate::glyphs::parse_codepoint(&glyph.code) {
                                    if !mapped_declared.contains(&c) {
                                        g.warnings.push(format!("font asset `{}`: glyph `{}` ({}) is not in the font", a.name, glyph.name, crate::glyphs::format_codepoint(c)));
                                    }
                                }
                            }
                        }
                        true
                    }
                    Err(e) => {
                        g.warnings.push(format!("font asset `{}`: {e}; listing the requested glyphs as written", a.name));
                        glyph_chars.extend(requested.iter().copied());
                        false
                    }
                };
                let _ = readable;
                glyph_chars.retain(|c| (*c as u32) >= 0x20);
                if glyph_chars.is_empty() {
                    let fallback = crate::fontsub::lowest_char_in_font(&original).ok().flatten();
                    if let Some(c) = fallback {
                        glyph_chars.insert(c);
                        g.warnings.push(format!("font asset `{}` has no glyphs used by the UI; add Glyphs or extra characters (using {})", a.name, crate::glyphs::format_codepoint(c)));
                    } else {
                        glyph_chars.insert(' ');
                        g.warnings.push(format!("font asset `{}` has no glyphs used by the UI and its glyphs could not be read; add Glyphs or extra characters", a.name));
                    }
                }
                let bytes = if a.subset {
                    match crate::fontsub::subset_ttf(&original, &glyph_chars) {
                        Ok(s) if s.kept > 0 && s.bytes.len() < original.len() && crate::fontsub::has_cmap(&s.bytes) => s.bytes,
                        Ok(s) if s.kept == 0 => {
                            g.warnings.push(format!("font asset `{}`: none of the requested characters are in the font; exporting the whole file", a.name));
                            original
                        }
                        Ok(_) => original,
                        Err(e) => {
                            g.warnings.push(format!("font `{}` is exported whole: {e}", a.name));
                            original
                        }
                    }
                } else {
                    original
                };
                let file = format!("assets/{}.ttf", a.name);
                if !asset_files.iter().any(|f| f.path == file) {
                    asset_files.push(GeneratedFile { path: file.clone(), content: bytes, overwrite: true });
                }
                let glyphs: String = glyph_chars.into_iter().collect();
                emitted.insert(var.clone());
                font_yaml.push(m(vec![("file", Y::S(format!("{refs}{file}"))), ("id", Y::P(var.clone())), ("size", num(fd.px)), ("glyphs", Y::S(glyphs))]));
            }
            Err(e) => g.warnings.push(format!("font asset `{}`: {}: {e}", a.name, path.display())),
        }
    }
    if !font_yaml.is_empty() {
        top.push(("font".into(), Y::L(font_yaml)));
    }
    // images
    let mut image_yaml: Vec<Y> = vec![];
    for name in g.images.clone() {
        let Some(a) = p.asset(&name) else { continue };
        let path = assets::asset_file(p, project_dir, a);
        match crate::vfs::read(&path) {
            Ok(bytes) => {
                let ext = path.extension().map(|e| e.to_string_lossy().to_string()).unwrap_or_else(|| "png".into());
                let file = format!("assets/{}.{ext}", a.name);
                let alpha = assets::load_pixels(&path).map(|px| px.has_alpha()).unwrap_or(false);
                asset_files.push(GeneratedFile { path: file.clone(), content: bytes, overwrite: true });
                let ty = match assets::effective_format(&a.format, &assets::Pixels { w: 1, h: 1, rgba: vec![0, 0, 0, if alpha { 0 } else { 255 }] }, &p.display.color_format) {
                    "l8" => "GRAYSCALE",
                    "rgb565" | "rgb565a8" => "RGB565",
                    _ => "RGB",
                };
                let mut e = vec![("platform", Y::P("file".into())), ("file", Y::S(format!("{refs}{file}"))), ("id", Y::P(format!("{}_img_{}", prog.prefix, a.name))), ("type", Y::P(ty.into()))];
                if alpha {
                    e.push(("transparency", Y::P("alpha_channel".into())));
                }
                image_yaml.push(m(e));
            }
            Err(e) => g.warnings.push(format!("asset `{}`: {}: {e}", a.name, path.display())),
        }
    }
    if !image_yaml.is_empty() {
        top.push(("image".into(), Y::L(image_yaml)));
    }

    // Icons in text: ESPHome has no setting for `lv_font_t::fallback`, so a boot lambda wires it up
    let mut code = String::new();
    let lv_font = |var: &str| format!("id({var})->get_lv_font()");
    for f in prog.fonts.iter().filter(|f| emitted.contains(&f.var)) {
        if let Some(next) = f.fallback.as_ref().filter(|n| emitted.contains(*n)) {
            let _ = writeln!(code, "ui_font_fallback({}, {});", lv_font(&f.var), lv_font(next));
        }
    }
    for f in prog.font_copies.iter().filter(|f| g.builtin_fonts.contains(&f.name) && emitted.contains(&f.fallback)) {
        let _ = writeln!(code, "static lv_font_t {};", f.var);
        let _ = writeln!(code, "ui_font_replace(&{}, &lv_font_{}, {});", f.var, f.name, lv_font(&f.fallback));
    }
    if !code.is_empty() {
        g.has_lambda_helpers = true;
        boot_scripts.insert(0, act(code.trim_end().to_string()));
        // ESPHome only builds a font for LVGL when the `lvgl:` block names it
        let refs: Vec<Y> = prog
            .fonts
            .iter()
            .filter(|f| f.icon_fallback && emitted.contains(&f.var))
            .map(|f| m(vec![("id", Y::P(format!("{}_ref", f.var))), ("text_font", Y::P(f.var.clone()))]))
            .collect();
        match lvgl.iter_mut().find(|(k, _)| k == "style_definitions") {
            Some((_, Y::L(list))) => list.extend(refs),
            _ => {
                let at = lvgl.iter().position(|(k, _)| k == "pages").unwrap_or(lvgl.len());
                lvgl.insert(at, ("style_definitions".into(), Y::L(refs)));
            }
        }
    }

    // esphome: includes for lambda helpers and user functions
    let mut includes: Vec<Y> = vec![];
    if g.has_lambda_helpers {
        includes.push(Y::P(format!("{refs}ui_helpers.h")));
    }
    if !g.user_fns.is_empty() {
        includes.push(Y::P(format!("{refs}ui_events.h")));
    }
    let mut esphome_block: Vec<(String, Y)> = vec![];
    if !includes.is_empty() {
        esphome_block.push(("includes".into(), Y::L(includes)));
    }
    if !boot_scripts.is_empty() {
        esphome_block.push(("on_boot".into(), m(vec![("priority", num(-10)), ("then", Y::L(boot_scripts))])));
    }
    let mut ui = header("ui.yaml");
    let _ = writeln!(ui, "# The UI of `{}` as an ESPHome package. Include it from your device configuration:\n#\n#   packages:\n#     ui: !include {refs}ui.yaml\n", p.name);
    if !esphome_block.is_empty() {
        let mut s = String::new();
        emit_map(&[("esphome".to_string(), Y::M(esphome_block))], 0, &mut s);
        ui.push_str(&s);
        ui.push('\n');
    }
    let mut s = String::new();
    emit_map(&top, 0, &mut s);
    ui.push_str(&s);
    if !s.is_empty() {
        ui.push('\n');
    }
    emit_map(&[("lvgl".to_string(), Y::M(lvgl))], 0, &mut ui);
    files.push(GeneratedFile::text("ui.yaml", ui));
    files.extend(asset_files);

    // ---- helper headers ------------------------------------------------------------------------
    if g.has_lambda_helpers {
        files.push(GeneratedFile::text("ui_helpers.h", format!("// ui_helpers.h\n// Generated by {GENERATOR} {}. Helpers for the lambdas in ui.yaml (LVGL 9.6, the version ESPHome bundles).\n{HELPERS_H}", env!("CARGO_PKG_VERSION"))));
    }
    if !g.user_fns.is_empty() {
        let mut h = String::from("// ui_events.h: yours. LV Studio only creates this file once and never overwrites it.\n// Functions the `Call function` actions run. Put your code in the bodies.\n#pragma once\n\n");
        for f in &g.user_fns {
            let _ = writeln!(h, "inline void {f}() {{\n    // add your code here\n}}\n");
        }
        files.push(GeneratedFile { path: "ui_events.h".into(), content: h.into_bytes(), overwrite: false });
    }

    // ---- the hardware package, the device configuration and the preview ---------------------------
    let name = device_name(p);
    let folder = format!(".{name}/");
    let device_file = format!("{name}.yaml");
    let (w, h) = (p.display.width, p.display.height);
    let hw = crate::boards::effective_hw(&p.display);
    let (board, framework) = match &hw {
        Some(hw) => esp_board(&hw.mcu),
        None => ("esp32dev", "esp-idf"),
    };
    let hardware = hw.as_ref().and_then(|desc| hardware_package(desc, w, h, p.export.esphome_sleep_s, &mut g.warnings));
    if p.export.esphome_sleep_s > 0 && hardware.is_none() {
        g.warnings.push("display sleep needs a board with ESPHome hardware settings, so no sleep actions were written".into());
    }
    if let Some((yaml, _)) = &hardware {
        files.push(GeneratedFile::text("hardware.yaml", yaml.clone()));
    }
    let mut dev = format!(
        "{}esphome:\n  name: {name}\n\nesp32:\n  board: {board}\n  framework:\n    type: {framework}\n\nlogger:\n\n",
        format!("# {device_file}\n# Created once by {GENERATOR} {}. This file is yours: it is never overwritten.\n\n", env!("CARGO_PKG_VERSION"))
    );
    if hardware.is_some() {
        dev.push_str("# The display, touchscreen, backlight and their LVGL wiring come from hardware.yaml, generated from\n# the board settings in LV Studio. Add Wi-Fi, `api:` and your own settings here.\n\n");
    } else {
        dev.push_str("# Fill in your panel and touch controller (see https://esphome.io/components/display/ and https://esphome.io/components/touchscreen/).\n");
        let _ = writeln!(dev, "# The size of this UI is {w} x {h}.");
        dev.push_str("#\n# display:\n#   - platform: mipi_rgb      # or ili9xxx, st7789v, mipi_spi, ...\n#     id: my_display\n#     dimensions:\n");
        let _ = writeln!(dev, "#       width: {w}\n#       height: {h}");
        dev.push_str("#     # pins, init sequence ...\n#\n# touchscreen:\n#   - platform: gt911         # or ft63x6, cst816, xpt2046, ...\n#     id: my_touch\n#     # pins ...\n#\n# lvgl:\n#   touchscreens:\n#     - my_touch\n#\n# (the `lvgl:` block itself comes from ui.yaml; add `displays:` there if you have more than one display)\n\n");
    }
    let _ = writeln!(dev, "packages:\n  ui: !include {folder}ui.yaml");
    if hardware.is_some() {
        let _ = writeln!(dev, "  hardware: !include {folder}hardware.yaml");
    }
    let device = GeneratedFile { path: device_file.clone(), content: dev.into_bytes(), overwrite: false };
    let preview_name = name[..name.len().min(23)].trim_end_matches('-');
    let prev = format!(
        "{}# Runs the UI in a window on your computer: `esphome run {folder}preview.yaml` (needs SDL2 and a C++ compiler).\n# The mouse acts as the touch screen.\nesphome:\n  name: {preview_name}-preview\n\nhost:\n\nlogger:\n\ndisplay:\n  - platform: sdl\n    id: preview_display\n    dimensions:\n      width: {w}\n      height: {h}\n\ntouchscreen:\n  - platform: sdl\n    id: preview_touch\n\nlvgl:\n  touchscreens:\n    - preview_touch\n\npackages:\n  ui: !include preview-ui.yaml\n",
        header("preview.yaml")
    );
    files.push(GeneratedFile::text("preview.yaml", prev));

    // ---- README ---------------------------------------------------------------------------------------
    let mut readme = String::new();
    let _ = writeln!(readme, "# {} — generated ESPHome UI\n", p.name);
    let _ = writeln!(
        readme,
        "Generated by {GENERATOR} {} for ESPHome's [`lvgl`](https://esphome.io/components/lvgl/) component ({w}x{h}). ESPHome bundles LVGL 9.6, the version the preview in LV Studio runs.\n",
        env!("CARGO_PKG_VERSION")
    );
    if !g.links.is_empty() {
        readme.push_str("## Home Assistant\n\nConfigure networking and native API encryption in your device file, then add the panel to Home Assistant. For writable variables, allow the device to perform Home Assistant actions in the ESPHome integration. Labels show -- until a valid value arrives. The preview uses local values only.\n\n");
    }
    let _ = writeln!(readme, "Export into your ESPHome configuration folder. The dashboard lists only `{device_file}`; it does not look into this hidden `{folder}` folder.\n");
    let _ = writeln!(readme, "## Files\n\n- `../{device_file}`: the part that is yours (board, Wi-Fi, sensors). Created once, never overwritten; it includes `ui.yaml{}`.", if hardware.is_some() { " and `hardware.yaml`" } else { "" });
    let _ = writeln!(readme, "- `ui.yaml`: the UI (`lvgl:`, fonts, images, variables) as an ESPHome package. Regenerated on every export.");
    if hardware.is_some() {
        let _ = writeln!(readme, "- `hardware.yaml`: the board's display, touch, backlight and LVGL wiring, generated from the board settings in LV Studio. Regenerated on every export; edit the settings in LV Studio or copy the file into your own config.");
    }
    let _ = writeln!(readme, "- `preview.yaml`: and `preview-ui.yaml` run the UI in a window on your computer with the SDL display: `esphome run {folder}preview.yaml`.");
    if g.has_lambda_helpers {
        let _ = writeln!(readme, "- `ui_helpers.h`: C++ helpers for the animations and toggles in `ui.yaml`.");
    }
    if !g.user_fns.is_empty() {
        let _ = writeln!(readme, "- `ui_events.h`: the functions your `Call function` actions run. Yours, never overwritten.");
    }
    if hardware.is_some() {
        let _ = writeln!(readme, "\n## Use it\n\n1. Add Wi-Fi, `api:` and any other settings to `{device_file}`.\n2. Install it from the dashboard, or `esphome run {device_file}`.\n3. In a configuration of your own, include both packages: `ui: !include {folder}ui.yaml` and `hardware: !include {folder}hardware.yaml`.\n");
    } else {
        let _ = writeln!(readme, "\n## Use it\n\n1. Describe your display and touch controller in `{device_file}`.\n2. Install it from the dashboard, or `esphome run {device_file}`.\n");
    }
    if let Some((page, home)) = offline {
        let _ = writeln!(
            readme,
            "\nOffline screen: `{}` is shown at start-up and whenever Home Assistant is not connected; `{}` opens when it connects. This needs Wi-Fi and `api:` in `{device_file}`. The preview starts on `{}`, as it has no Home Assistant.\n",
            g.nodes[page].name, g.nodes[home].name, g.nodes[home].name
        );
    }
    if p.export.esphome_sleep_s > 0 {
        let _ = writeln!(
            readme,
            "\nDisplay sleep: after {} seconds without a touch the backlight turns off and LVGL pauses; releasing a touch turns the light back on and resumes it, so the wake tap does not click a widget. Set **Display sleep** to 0 in the export settings to turn this off.\n",
            p.export.esphome_sleep_s
        );
    }
    if !prog.subjects.is_empty() {
        let _ = writeln!(readme, "Variables are `globals` named `{}_var_<name>`. After changing one from your own automations run the script `{}_update_<name>` so bound widgets follow:\n\n```yaml\n- lambda: 'id({}_var_<name>) = 5;'\n- script.execute: {}_update_<name>\n```\n", prog.prefix, prog.prefix, prog.prefix, prog.prefix);
    }
    files.push(GeneratedFile::text("README.md", readme));

    Ok((files, device, g.warnings))
}
