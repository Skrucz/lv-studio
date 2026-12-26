//! MicroPython export: the IR printed as Python for the `lvgl` module of lv_micropython.
//!
//! The same [`Program`] that becomes C in [`crate::codegen`] and runs in the simulator is translated here, so the
//! widgets, properties, styles and actions are exactly the ones of the preview. What differs is only spelling:
//!
//! * `lv_label_set_text(obj, "x")` becomes `obj.set_text("x")`, `lv_label_create(parent)` becomes `lv.label(parent)`;
//! * `LV_ALIGN_CENTER` becomes `lv.ALIGN.CENTER` ([`ENUMS`] is the table);
//! * the helper functions of `ui_helpers.h` and the variables (LVGL subjects) are written in Python
//!   (`ui_helpers.py`): the binding does not expose the observer API the same way on every release, and a few lines of
//!   Python are easier to keep correct than a version matrix.
//!
//! Names follow the binding of the chosen LVGL release (`export.lvgl_version`, see [`crate::compat`]): lv_micropython
//! bundles one fixed LVGL (9.3 at the time of writing), pick that one in the export settings.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

/// Which Python the export is for. Both bind LVGL as `import lvgl as lv` with the same names, so the code is the same;
/// what differs is the firmware that has the module, how it starts the program and what the README says.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Flavor {
    /// lv_micropython / lvgl_micropython: MicroPython firmware with the `lvgl` module.
    MicroPython,
    /// CircuitPython firmware with the `lvgl` module of omnipython-lvgl.
    CircuitPython,
}

impl Flavor {
    pub fn of(language: &str) -> Option<Flavor> {
        match language {
            "micropython" => Some(Flavor::MicroPython),
            "circuitpython" => Some(Flavor::CircuitPython),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Flavor::MicroPython => "MicroPython",
            Flavor::CircuitPython => "CircuitPython",
        }
    }

    /// The file the interpreter runs at start-up.
    pub fn entry(self) -> &'static str {
        match self {
            Flavor::MicroPython => "main.py",
            Flavor::CircuitPython => "code.py",
        }
    }
}

use crate::assets;
use crate::codegen::{subset_font_bytes, GeneratedFile, GENERATOR};
use crate::compat::{Lowered, Target};
use crate::emit::{build_program, c_only_components};
use crate::ir::*;
use crate::model::*;
use crate::palette;

/// C constant prefix -> Python spelling, for the enumerations the exporter can emit. The longest match wins.
/// Anything else (`LV_SIZE_CONTENT`, `LV_RADIUS_CIRCLE`, ...) becomes `lv.<rest>`.
pub const ENUMS: &[(&str, &str)] = &[
    ("LV_OBJ_FLAG_", "lv.obj.FLAG."),
    ("LV_STATE_", "lv.STATE."),
    ("LV_PART_", "lv.PART."),
    ("LV_EVENT_", "lv.EVENT."),
    ("LV_ALIGN_", "lv.ALIGN."),
    ("LV_FLEX_FLOW_", "lv.FLEX_FLOW."),
    ("LV_FLEX_ALIGN_", "lv.FLEX_ALIGN."),
    ("LV_GRID_ALIGN_", "lv.GRID_ALIGN."),
    ("LV_DIR_", "lv.DIR."),
    // the binding of a release spells it one way or the other (9.3 development snapshots still had SCR): `ui_helpers` picks
    ("LV_SCREEN_LOAD_ANIM_", "H.SCREEN_LOAD_ANIM."),
    ("LV_SCR_LOAD_ANIM_", "H.SCREEN_LOAD_ANIM."),
    ("LV_SCROLLBAR_MODE_", "lv.SCROLLBAR_MODE."),
    ("LV_BORDER_SIDE_", "lv.BORDER_SIDE."),
    ("LV_TEXT_DECOR_", "lv.TEXT_DECOR."),
    ("LV_TEXT_ALIGN_", "lv.TEXT_ALIGN."),
    ("LV_GRAD_DIR_", "lv.GRAD_DIR."),
    ("LV_LABEL_LONG_MODE_", "lv.label.LONG_MODE."),
    ("LV_LABEL_LONG_", "lv.label.LONG."),
    ("LV_ARC_MODE_", "lv.arc.MODE."),
    ("LV_BAR_MODE_", "lv.bar.MODE."),
    ("LV_BAR_ORIENTATION_", "lv.bar.ORIENTATION."),
    ("LV_SLIDER_MODE_", "lv.slider.MODE."),
    ("LV_SLIDER_ORIENTATION_", "lv.slider.ORIENTATION."),
    ("LV_SWITCH_ORIENTATION_", "lv.switch.ORIENTATION."),
    ("LV_CHART_TYPE_", "lv.chart.TYPE."),
    ("LV_CHART_AXIS_", "lv.chart.AXIS."),
    ("LV_ROLLER_MODE_", "lv.roller.MODE."),
    ("LV_KEYBOARD_MODE_", "lv.keyboard.MODE."),
    ("LV_SCALE_MODE_", "lv.scale.MODE."),
    ("LV_IMAGE_ALIGN_", "lv.image.ALIGN."),
    ("LV_BUTTONMATRIX_CTRL_", "lv.buttonmatrix.CTRL."),
];

/// Widget classes of the binding. `lv_<class>_<method>(obj, ...)` is `obj.<method>(...)`.
const CLASSES: &[&str] = &[
    "buttonmatrix", "checkbox", "calendar", "textarea", "dropdown", "keyboard", "tileview", "tabview", "spinner", "spinbox", "msgbox",
    "button", "switch", "slider", "roller", "qrcode", "image", "label", "table", "chart", "scale", "style", "line", "list", "obj",
    "arc", "bar", "led",
];

/// One Python constant, e.g. `LV_PART_MAIN | LV_STATE_PRESSED` -> `lv.PART.MAIN | lv.STATE.PRESSED`.
pub fn py_const(s: &str) -> String {
    s.split('|').map(|t| py_const_one(t.trim())).collect::<Vec<_>>().join(" | ")
}

fn py_const_one(t: &str) -> String {
    match t {
        // in 9.0 .. 9.3 these are macros for true / false, later an enum: a bool is accepted by both
        "LV_ANIM_ON" => return "True".into(),
        "LV_ANIM_OFF" => return "False".into(),
        _ => {}
    }
    if t.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false) {
        return t.to_string();
    }
    let best = ENUMS.iter().filter(|(c, _)| t.starts_with(c)).max_by_key(|(c, _)| c.len());
    match best {
        Some((c, py)) => format!("{py}{}", &t[c.len()..]),
        None => format!("lv.{}", t.strip_prefix("LV_").unwrap_or(t)),
    }
}

/// A Python string literal. Symbol glyphs become `lv.SYMBOL.X`, joined with `+`.
pub fn py_string(s: &str) -> String {
    let mut parts: Vec<String> = vec![];
    let mut cur = String::new();
    let flush = |cur: &mut String, parts: &mut Vec<String>| {
        if !cur.is_empty() {
            parts.push(format!("\"{}\"", cur));
            cur.clear();
        }
    };
    for ch in s.chars() {
        if let Some(name) = palette::symbol_name(ch) {
            flush(&mut cur, &mut parts);
            parts.push(format!("lv.SYMBOL.{}", name.to_uppercase()));
            continue;
        }
        match ch {
            '\\' => cur.push_str("\\\\"),
            '"' => cur.push_str("\\\""),
            '\n' => cur.push_str("\\n"),
            '\r' => cur.push_str("\\r"),
            '\t' => cur.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(cur, "\\x{:02x}", c as u32);
            }
            c if crate::codegen::is_pua(c) => {
                let cp = c as u32;
                if cp <= 0xFFFF {
                    let _ = write!(cur, "\\u{:04x}", cp);
                } else {
                    let _ = write!(cur, "\\U{:08x}", cp);
                }
            }
            c => cur.push(c),
        }
    }
    flush(&mut cur, &mut parts);
    if parts.is_empty() {
        "\"\"".into()
    } else {
        parts.join(" + ")
    }
}

fn banner(file: &str) -> String {
    format!("# {file}\n# Generated by {GENERATOR} {}. Do not edit: changes are overwritten on the next export.\n\n", env!("CARGO_PKG_VERSION"))
}

/// `lv_<class>_<method>` -> (class, method).
fn split_class(rest: &str) -> Option<(&'static str, &str)> {
    CLASSES.iter().find_map(|c| rest.strip_prefix(c).and_then(|m| m.strip_prefix('_')).map(|m| (*c, m)))
}

struct Py<'a> {
    prog: &'a Program,
    p: &'a Project,
    t: Target,
    file_mode: bool,
    n: usize,
    /// Tables the binding keeps pointers to (button maps, grid templates, line points): module level, so they live on.
    hoisted: String,
    warnings: Vec<String>,
    /// widget variable -> widget type, to call the generic `lv.obj` method where a widget class hides it
    kinds: BTreeMap<String, String>,
}

/// `(widget type, lv_obj method)`: the widget's own class defines a method of the same name, so `qr.set_size(w, h)`
/// would reach the wrong one (C keeps `lv_qrcode_set_size` and `lv_obj_set_size` apart). Only `set_size` is handled.
const SHADOWED: &[(&str, &str)] = &[("qrcode", "set_size")];

impl<'a> Py<'a> {
    fn var_name(&self, name: &str) -> String {
        format!("{}_var_{}", self.prog.prefix, name)
    }

    fn font(&self, r: &str) -> String {
        if r.starts_with("ttf:") {
            self.prog.font_var(r).map(|f| f.var.clone()).unwrap_or_else(|| "None".into())
        } else {
            // a build only has the sizes its lv_conf.h enabled: the helper falls back to a font file or the nearest size
            match self.prog.font_copy(r) {
                Some(copy) => copy.var.clone(),
                None => format!("H.font(\"{r}\")"),
            }
        }
    }

    fn hoist(&mut self, stem: &str, value: String) -> String {
        self.n += 1;
        let name = format!("{}_{stem}_{}", self.prog.prefix, self.n);
        let _ = writeln!(self.hoisted, "{name} = {value}");
        name
    }

    fn arg(&mut self, a: &Arg) -> String {
        match a {
            Arg::Obj(v) => v.clone(),
            Arg::Null => "None".into(),
            Arg::Int(v) => v.to_string(),
            Arg::Float(v) => format!("{v:?}"),
            Arg::Bool(b) => if *b { "True" } else { "False" }.into(),
            Arg::Str(s) => py_string(s),
            Arg::Color(c) => format!("lv.color_hex(0x{:06X})", c & 0xFFFFFF),
            Arg::Const(s) => py_const(s),
            Arg::Pct(v) => format!("lv.pct({v})"),
            Arg::Content => "lv.SIZE_CONTENT".into(),
            Arg::Font(r) => self.font(r),
            Arg::Asset(n) => {
                if self.file_mode {
                    let file = self.p.asset(n).map(|a| Path::new(&a.path).file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default()).unwrap_or_default();
                    let prefix = &self.p.export.file_prefix;
                    py_string(&format!("{prefix}/{file}").trim_start_matches('/').replace("//", "/"))
                } else {
                    format!("{}_img_{}", self.prog.prefix, n)
                }
            }
            Arg::Style(n) => format!("{}_style_{}", self.prog.prefix, n),
            Arg::Var(n) => self.var_name(n),
            Arg::FnPtr(n) => match n.strip_prefix("lv_anim_path_") {
                Some(path) => format!("lv.anim_t.path_{path}"),
                None => n.clone(),
            },
            Arg::StrArray(v) => {
                let items: Vec<String> = v.iter().map(|s| py_string(s)).collect();
                self.hoist("map", format!("[{}]", items.join(", ")))
            }
            Arg::IntArray(v) => format!("[{}]", v.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(", ")),
            Arg::PointArray(v) => {
                let items: Vec<String> = v.iter().map(|(x, y)| format!("{{\"x\": {x}, \"y\": {y}}}")).collect();
                self.hoist("points", format!("[{}]", items.join(", ")))
            }
            Arg::GridDsc(v) => {
                let mut items: Vec<String> = v
                    .iter()
                    .map(|t| {
                        if let Some(n) = t.strip_prefix("fr:") {
                            format!("lv.grid_fr({n})")
                        } else if let Some(n) = t.strip_prefix("px:") {
                            n.to_string()
                        } else {
                            "lv.GRID_CONTENT".to_string()
                        }
                    })
                    .collect();
                items.push("lv.GRID_TEMPLATE_LAST".into());
                self.hoist("grid", format!("[{}]", items.join(", ")))
            }
            Arg::Data(n) => format!("{}_font_data_{}", self.prog.prefix, n),
            Arg::DataLen(n) => format!("len({}_font_data_{})", self.prog.prefix, n),
            Arg::Display => "lv.display_get_default()".into(),
            Arg::Event => "e".into(),
            Arg::Raw(s) => s.clone(),
        }
    }

    fn args(&mut self, a: &[Arg]) -> String {
        a.iter().map(|x| self.arg(x)).collect::<Vec<_>>().join(", ")
    }

    fn assign(&self, c: &Call, expr: String, ind: &str, declare: &mut Vec<String>, out: &mut String) {
        match &c.ret {
            Some(r) => {
                if !declare.contains(r) {
                    declare.push(r.clone());
                }
                let _ = writeln!(out, "{ind}{r} = {expr}");
            }
            None => {
                let _ = writeln!(out, "{ind}{expr}");
            }
        }
    }

    /// Print one IR call. Names assigned to are collected in `declare` (they need a `global` line).
    fn call(&mut self, c: &Call, ind: &str, declare: &mut Vec<String>, out: &mut String) {
        // calls the Python side implements itself: helpers, variables, user functions
        if let Some(expr) = self.native(c) {
            self.assign(c, expr, ind, declare, out);
            return;
        }
        for l in self.t.lower(c) {
            match l {
                Lowered::Line(l) => {
                    let _ = writeln!(out, "{ind}# {}", l.trim_start_matches("/*").trim_end_matches("*/").trim());
                }
                Lowered::Call(c) => {
                    let expr = self.plain(&c);
                    self.assign(&c, expr, ind, declare, out);
                }
            }
        }
    }

    /// A number written to or compared with a variable. Python holds floats as they are, not in thousandths.
    fn number(&mut self, var: &Arg, value: &Arg) -> String {
        match (var, value) {
            (Arg::Var(name), Arg::Int(v)) if self.prog.subjects.iter().any(|s| &s.name == name && s.kind == "float") => {
                format!("{:?}", *v as f64 / crate::float::SCALE as f64)
            }
            _ => self.arg(value),
        }
    }

    fn native(&mut self, c: &Call) -> Option<String> {
        let f = c.func.as_str();
        if self.prog.user_functions.iter().any(|u| u == f) {
            return Some(format!("ui_events.{f}(e)"));
        }
        let a = &c.args;
        Some(match f {
            "ui_flag_add" | "ui_flag_remove" | "ui_flag_toggle" => {
                let (o, fl) = (self.arg(&a[0]), self.arg(&a[1]));
                match f {
                    "ui_flag_add" => format!("{o}.add_flag({fl})"),
                    "ui_flag_remove" => format!("{o}.remove_flag({fl})"),
                    _ => format!("H.flag_toggle({o}, {fl})"),
                }
            }
            "ui_state_toggle" => format!("H.state_toggle({}, {})", self.arg(&a[0]), self.arg(&a[1])),
            "ui_flex_baseline" => format!("H.flex_baseline({})", self.arg(&a[0])),
            "ui_subject_inc" => format!("{}.inc({})", self.arg(&a[0]), self.number(&a[0], &a[1])),
            "lv_subject_set_int" => format!("{}.set({})", self.arg(&a[0]), self.number(&a[0], &a[1])),
            "lv_subject_set_string" => format!("{}.set({})", self.arg(&a[0]), self.arg(&a[1])),
            "ui_label_bind_float" => format!("H.bind_text({}, {}, {})", self.arg(&a[0]), self.arg(&a[1]), self.arg(&a[2])),
            "ui_arc_bind_float" => format!("H.bind_value({}, {}, \"arc\")", self.arg(&a[0]), self.arg(&a[1])),
            "ui_slider_bind_float" => format!("H.bind_value({}, {}, \"slider\")", self.arg(&a[0]), self.arg(&a[1])),
            "lv_label_bind_text" => format!("H.bind_text({}, {}, {})", self.arg(&a[0]), self.arg(&a[1]), self.arg(&a[2])),
            "lv_arc_bind_value" => format!("H.bind_value({}, {}, \"arc\")", self.arg(&a[0]), self.arg(&a[1])),
            "lv_slider_bind_value" => format!("H.bind_value({}, {}, \"slider\")", self.arg(&a[0]), self.arg(&a[1])),
            "lv_roller_bind_value" => format!("H.bind_value({}, {}, \"roller\")", self.arg(&a[0]), self.arg(&a[1])),
            "lv_dropdown_bind_value" => format!("H.bind_value({}, {}, \"dropdown\")", self.arg(&a[0]), self.arg(&a[1])),
            "lv_obj_bind_checked" => format!("H.bind_checked({}, {})", self.arg(&a[0]), self.arg(&a[1])),
            "lv_obj_bind_flag_if_eq" => format!("H.bind_flag_if_eq({}, {}, {}, {})", self.arg(&a[0]), self.arg(&a[1]), self.arg(&a[2]), self.number(&a[1], &a[3])),
            "ui_anim_start" => {
                let prop = match &a[1] {
                    Arg::Const(k) => k.trim_start_matches("UI_ANIM_").to_ascii_lowercase(),
                    _ => "x".into(),
                };
                let rest = self.args(&a[2..]);
                format!("H.anim_start({}, \"{prop}\", {rest})", self.arg(&a[0]))
            }
            "lv_chart_set_series_values" => format!("H.chart_values({}, {}, {})", self.arg(&a[0]), self.arg(&a[1]), self.arg(&a[2])),
            "lv_display_set_theme" => format!("lv.display_get_default().set_theme({})", self.arg(&a[1])),
            "lv_display_get_layer_bottom" => "lv.display_get_default().get_layer_bottom()".into(),
            "lv_display_get_layer_top" => "lv.display_get_default().get_layer_top()".into(),
            "lv_obj_add_event_cb" => format!("{}.add_event_cb({}, {}, None)", self.arg(&a[0]), self.arg(&a[1]), self.arg(&a[2])),
            _ => return None,
        })
    }

    fn plain(&mut self, c: &Call) -> String {
        let Some(rest) = c.func.strip_prefix("lv_") else {
            self.warnings.push(format!("`{}` has no MicroPython equivalent and was left out", c.func));
            return format!("None  # {} is not available", c.func);
        };
        let first_is_object = matches!(c.args.first(), Some(Arg::Obj(_) | Arg::Style(_)));
        if let Some((class, method)) = split_class(rest) {
            if method == "create" {
                let args = self.args(&c.args);
                return format!("lv.{class}({args})");
            }
            if first_is_object {
                let recv = self.arg(&c.args[0]);
                let args = self.args(&c.args[1..]);
                let shadowed = class == "obj" && self.kinds.get(&recv).map(|k| SHADOWED.contains(&(k.as_str(), method))).unwrap_or(false);
                if shadowed {
                    // `lv.obj.set_size(qr, ...)` is refused by the binding (a qrcode is not accepted as an `obj`), the
                    // width and height setters are not hidden
                    let (w, h) = args.split_once(", ").unwrap_or((&args, &args));
                    return format!("{recv}.set_width({w}); {recv}.set_height({h})");
                }
                return format!("{recv}.{method}({args})");
            }
        }
        let args = self.args(&c.args);
        format!("lv.{rest}({args})")
    }

    fn stmts(&mut self, stmts: &[Stmt], ind: &str, declare: &mut Vec<String>, out: &mut String) {
        for s in stmts {
            match s {
                Stmt::Call(c) => self.call(c, ind, declare, out),
                Stmt::Comment(t) => {
                    let _ = writeln!(out, "\n{ind}# {t}");
                }
                Stmt::Blank => out.push('\n'),
            }
        }
    }
}

/// Python source for the helper module: variables, bindings, animations and the few LVGL helpers the C version keeps in
/// `ui_helpers.c`. Written for the `lvgl` module of lv_micropython and of CircuitPython's omnipython-lvgl (LVGL 9.x).
const HELPERS_PY: &str = r#"import lvgl as lv

_keep = []

# 9.3 development snapshots of lv_micropython still call it SCR_LOAD_ANIM
SCREEN_LOAD_ANIM = getattr(lv, "SCREEN_LOAD_ANIM", None) or lv.SCR_LOAD_ANIM


class Var:
    """A variable that widgets can be bound to (what LVGL calls a subject)."""

    def __init__(self, value):
        self.value = value
        self._observers = []

    def get(self):
        return self.value

    def set(self, value):
        self.value = value
        for cb in self._observers:
            cb(value)

    def inc(self, delta):
        value = self.value + delta
        # floats keep three decimals, so that steps like 0.2 do not drift
        self.set(round(value, 3) if isinstance(value, float) else value)

    def observe(self, cb):
        self._observers.append(cb)
        cb(self.value)


def bind_text(label, var, fmt):
    def update(v):
        try:
            label.set_text(fmt % v)
        except (TypeError, ValueError):
            label.set_text(fmt)

    var.observe(update)


def bind_value(obj, var, kind):
    if kind == "arc":
        get, put = obj.get_value, obj.set_value
    elif kind == "slider":
        get, put = obj.get_value, lambda v: obj.set_value(v, False)
    elif kind == "roller":
        get, put = obj.get_selected, lambda v: obj.set_selected(v, False)
    else:
        get, put = obj.get_selected, obj.set_selected

    def update(v):
        # arcs and sliders move in whole numbers: they show the nearest one to a float
        v = int(round(v))
        if get() != v:
            put(v)

    def changed(e):
        var.set(get())

    var.observe(update)
    obj.add_event_cb(changed, lv.EVENT.VALUE_CHANGED, None)


def bind_checked(obj, var):
    def update(v):
        if v:
            obj.add_state(lv.STATE.CHECKED)
        else:
            obj.remove_state(lv.STATE.CHECKED)

    def changed(e):
        var.set(1 if obj.has_state(lv.STATE.CHECKED) else 0)

    var.observe(update)
    obj.add_event_cb(changed, lv.EVENT.VALUE_CHANGED, None)


def bind_flag_if_eq(obj, var, flag, ref):
    def update(v):
        if v == ref:
            obj.add_flag(flag)
        else:
            obj.remove_flag(flag)

    var.observe(update)


def flag_toggle(obj, flag):
    if obj.has_flag(flag):
        obj.remove_flag(flag)
    else:
        obj.add_flag(flag)


def state_toggle(obj, state):
    if obj.has_state(state):
        obj.remove_state(state)
    else:
        obj.add_state(state)


def _baseline(o):
    try:
        if not isinstance(o, lv.label):
            return 0
        font = o.get_style_text_font(lv.PART.MAIN)
        return font.base_line + o.get_style_pad_bottom(lv.PART.MAIN) + o.get_style_border_width(lv.PART.MAIN)
    except Exception:
        return 0


def flex_baseline(row):
    """LVGL has no baseline alignment for flex rows: raise every label by its font's baseline offset."""
    kids = [row.get_child(i) for i in range(row.get_child_count())]
    most = max([_baseline(k) for k in kids] + [0])
    for k in kids:
        k.set_style_margin_bottom(most - _baseline(k), lv.PART.MAIN)


def _set_value(o, v):
    try:
        o.set_value(v)
    except TypeError:
        o.set_value(v, False)


_ANIM_SETTERS = {
    "x": lambda o, v: o.set_x(v),
    "y": lambda o, v: o.set_y(v),
    "width": lambda o, v: o.set_width(v),
    "height": lambda o, v: o.set_height(v),
    "opacity": lambda o, v: o.set_style_opa(v, 0),
    "rotation": lambda o, v: o.set_style_transform_rotation(v, 0),
    "scale": lambda o, v: o.set_style_transform_scale(v, 0),
    "value": _set_value,
}
_anims = {}


def anim_start(obj, prop, start, end, duration, delay, path, repeat, playback):
    setter = _ANIM_SETTERS[prop]
    a = lv.anim_t()
    a.init()
    a.set_var(obj)
    cb = lambda anim, v: setter(obj, v)
    _anims[(id(obj), prop)] = cb  # the binding does not keep the callback alive
    a.set_custom_exec_cb(cb)
    a.set_values(start, end)
    a.set_duration(duration)
    a.set_delay(delay)
    if path:
        a.set_path_cb(path)
    a.set_repeat_count(lv.ANIM_REPEAT_INFINITE if repeat < 0 else repeat)
    if playback:
        if hasattr(a, "set_reverse_duration"):
            a.set_reverse_duration(playback)
        else:
            a.set_playback_duration(playback)
    a.start()


_fonts = {}
_fs_ready = []


def _bin_font(name):
    """A font from a `.bin` file next to the program (LVGL's binary font format, made with lv_font_conv)."""
    create = getattr(lv, "binfont_create", None) or getattr(lv, "font_load", None)
    if create is None:
        return None
    try:
        if not _fs_ready:
            import fs_driver

            fs_driver.register("S")
            _fs_ready.append(1)
        return create("S:assets/" + name + ".bin")
    except Exception:
        return None


def _default_font():
    get = getattr(lv, "font_get_default", None) or getattr(lv, "font_default", None)
    return get() if get else None


def font(name):
    """A built-in font by name (`montserrat_18`). A build only has the sizes its lv_conf.h enables: a missing one is
    loaded from `assets/<name>.bin` when that exists, else the nearest size this build has is used."""
    f = _fonts.get(name)
    if f is not None:
        return f
    f = getattr(lv, "font_" + name, None)
    if f is None:
        f = _bin_font(name)
    if f is None:
        want = name.rsplit("_", 1)[-1]
        want = int(want) if want.isdigit() else 16
        best = None
        for n in dir(lv):
            if n.startswith("font_montserrat_") and n[16:].isdigit():
                d = abs(int(n[16:]) - want)
                if best is None or d < best[0]:
                    best = (d, n)
        if best is not None:
            f = getattr(lv, best[1])
            print("ui_helpers: font " + name + " is not in this lvgl build, using " + best[1][5:])
        else:
            f = _default_font()
    _fonts[name] = f
    return f


def chart_values(chart, series, values):
    for i, v in enumerate(values):
        chart.set_series_value_by_id(series, i, v)


def _read(path):
    with open(path, "rb") as f:
        data = f.read()
    _keep.append(data)
    return data


def ttf(path, px):
    """A TrueType font (needs LV_USE_TINY_TTF in the firmware's lv_conf.h)."""
    if not hasattr(lv, "tiny_ttf_create_data"):
        print("ui_helpers: this lvgl build has no TinyTTF binding, " + path + " is not loaded")
        return _default_font()
    data = _read(path)
    try:
        return lv.tiny_ttf_create_data(data, len(data), px)
    except TypeError:
        return lv.tiny_ttf_create_data(data, px)


def with_fallback(base, fallback):
    """A copy of `base` that draws the characters it lacks (icons) with `fallback`. Built-in fonts are read-only."""
    try:
        f = lv.font_t(base)
        f.fallback = fallback
    except Exception:
        print("ui_helpers: this lvgl build cannot set a font fallback, icons in text will not show")
        return base
    _keep.append(f)
    return f


def image(path, w, h, cf, stride):
    """An image descriptor from a raw pixel file exported next to the UI."""
    data = _read(path)
    return lv.image_dsc_t(
        {
            "header": {"magic": lv.IMAGE_HEADER_MAGIC, "cf": getattr(lv.COLOR_FORMAT, cf), "w": w, "h": h, "stride": stride},
            "data_size": len(data),
            "data": data,
        }
    )
"#;

/// Generate the MicroPython or CircuitPython files.
pub fn generate(p: &Project, project_dir: Option<&Path>, flavor: Flavor) -> Result<(Vec<GeneratedFile>, Vec<String>), String> {
    let prog = build_program(p);
    let mut warnings = prog.warnings.clone();
    warnings.extend(c_only_components(p));
    let mut files: Vec<GeneratedFile> = vec![];
    let prefix = prog.prefix.clone();
    let file_mode = p.export.image_mode == "file";
    let target = Target::parse(&p.export.lvgl_version).unwrap_or_else(|| {
        warnings.push(format!("unknown LVGL version `{}`, generating for {}", p.export.lvgl_version, Target::latest().label()));
        Target::latest()
    });
    let kinds = prog.screens.iter().flat_map(|s| s.widgets.iter()).map(|w| (w.var.clone(), w.kind.clone())).collect();
    let mut py = Py { prog: &prog, p, t: target, file_mode, n: 0, hoisted: String::new(), warnings: vec![], kinds };
    // widgets and features the lv_micropython snapshot tested does not bind (its generator reads `lvgl_private.h`, which
    // does not pull them in): say so instead of letting the board fail at start-up
    if flavor == Flavor::MicroPython {
        for (kind, what) in [("list", "lv.list"), ("spinner", "lv.spinner")] {
            let mut used = false;
            for s in &p.screens {
                s.walk(&mut |w, _| used |= w.kind == kind || w.kind.starts_with(&format!("{kind}_")));
            }
            if used {
                warnings.push(format!("the `{kind}` widget needs `{what}`, which not every lv_micropython build binds (the one this was tested with does not): check it exists in yours"));
            }
        }
    }
    if !prog.fonts.is_empty() {
        warnings.push(match flavor {
            Flavor::MicroPython => "TrueType fonts need `lv.tiny_ttf_create_data`, which not every lv_micropython build binds (the one this was tested with does not): the text falls back to the default font there".into(),
            Flavor::CircuitPython => "TrueType fonts need `lv.tiny_ttf_create_data`, which CircuitPython's lvgl module does not bind: the text uses the default font there (LVGL's own `.bin` fonts, made with lv_font_conv, can be loaded instead)".into(),
        });
    }

    // ---- assets -------------------------------------------------------------------------
    let used_fonts: std::collections::BTreeSet<String> = prog.fonts.iter().map(|f| f.asset.clone()).collect();
    let mut images: BTreeMap<String, (String, u32, u32, &'static str, u32)> = BTreeMap::new();
    for a in &p.assets {
        let path = assets::asset_file(p, project_dir, a);
        match a.kind.as_str() {
            "image" => {
                if file_mode {
                    match crate::vfs::read(&path) {
                        Ok(bytes) => files.push(GeneratedFile { path: format!("assets/{}", path.file_name().unwrap_or_default().to_string_lossy()), content: bytes, overwrite: true }),
                        Err(e) => warnings.push(format!("asset `{}`: {}: {e}", a.name, path.display())),
                    }
                    continue;
                }
                match assets::load_pixels(&path) {
                    Ok(px) => {
                        let dsc = assets::convert(&px, &a.format, &p.display.color_format);
                        let file = format!("assets/{}.bin", a.name);
                        let cf = dsc.cf.trim_start_matches("LV_COLOR_FORMAT_");
                        images.insert(a.name.clone(), (file.clone(), dsc.w, dsc.h, cf, dsc.stride));
                        files.push(GeneratedFile { path: file, content: dsc.data, overwrite: true });
                    }
                    Err(e) => warnings.push(format!("asset `{}`: {e}", a.name)),
                }
            }
            "font" => {
                if !used_fonts.contains(&a.name) {
                    continue;
                }
                match crate::vfs::read(&path) {
                    Ok(bytes) => {
                        let bytes = if a.subset { subset_font_bytes(a, bytes, &prog, &mut warnings) } else { bytes };
                        files.push(GeneratedFile { path: format!("assets/{}.ttf", a.name), content: bytes, overwrite: true });
                    }
                    Err(e) => warnings.push(format!("font asset `{}`: {}: {e}", a.name, path.display())),
                }
            }
            _ => {}
        }
    }

    // ---- screens and handlers -----------------------------------------------------------------
    let mut screens_src = String::new();
    let mut module_names: Vec<String> = vec![];
    for sc in &prog.screens {
        for h in &sc.handlers {
            let _ = writeln!(screens_src, "# {}", h.comment);
            let _ = writeln!(screens_src, "def {}(e):", h.name);
            let mut body = String::new();
            let mut ignored = vec![];
            py.stmts(&h.body, "    ", &mut ignored, &mut body);
            if body.trim().is_empty() {
                body = "    pass\n".into();
            }
            let _ = writeln!(screens_src, "{}\n\n", body.trim_matches('\n'));
        }
        let mut body = String::new();
        let mut declare = vec![];
        py.stmts(&sc.stmts, "    ", &mut declare, &mut body);
        // every name the screen creates is a module level variable, like the `ui_<name>` globals of the C code
        let mut names: Vec<String> = sc.globals.iter().map(|(g, _)| g.clone()).collect();
        for d in declare {
            if !names.contains(&d) {
                names.push(d);
            }
        }
        let list = names.join(", ");
        let _ = writeln!(screens_src, "def {}_screen_init():", sc.var);
        if !names.is_empty() {
            let _ = writeln!(screens_src, "    global {list}");
        }
        let _ = writeln!(screens_src, "{}\n\n", body.trim_end());
        let _ = writeln!(screens_src, "def {}_screen_destroy():", sc.var);
        if !names.is_empty() {
            let _ = writeln!(screens_src, "    global {list}");
            let _ = writeln!(screens_src, "    if {0} is not None:\n        {0}.delete()", sc.var);
            for g in &names {
                let _ = writeln!(screens_src, "    {g} = None");
            }
        } else {
            let _ = writeln!(screens_src, "    pass");
        }
        screens_src.push_str("\n\n");
        module_names.extend(names);
    }

    // ---- styles, theme -------------------------------------------------------------------------
    let mut style_decls = String::new();
    let mut init_styles = String::new();
    let mut ignored = vec![];
    for s in &prog.styles {
        let _ = writeln!(style_decls, "{} = lv.style_t()", s.var);
        for c in &s.calls {
            py.call(c, "    ", &mut ignored, &mut init_styles);
        }
    }
    let mut init_theme = String::new();
    let mut theme_names = vec![];
    for c in &prog.theme {
        py.call(c, "    ", &mut theme_names, &mut init_theme);
    }

    // ---- ui.py -----------------------------------------------------------------------------------
    let mut ui = banner("ui.py");
    let _ = writeln!(ui, "import lvgl as lv\nimport ui_helpers as H\nimport ui_events\n");
    let _ = writeln!(ui, "{prefix}_WIDTH = {}\n{prefix}_HEIGHT = {}\n", p.display.width, p.display.height);
    if !prog.subjects.is_empty() {
        let _ = writeln!(ui, "# Variables: change them with `.set(value)`, bound widgets follow");
        for sj in &prog.subjects {
            let init = match sj.kind.as_str() {
                "string" => py_string(sj.init.as_str().unwrap_or("")),
                "float" => format!("{:?}", sj.init.as_f64().unwrap_or(0.0)),
                _ => sj.init.as_i64().unwrap_or(0).to_string(),
            };
            let _ = writeln!(ui, "{} = H.Var({init})", sj.var);
        }
        ui.push('\n');
    }
    if !style_decls.is_empty() {
        let _ = writeln!(ui, "# Shared styles\n{style_decls}");
    }
    let mut late: Vec<String> = vec![];
    for f in &prog.fonts {
        late.push(f.var.clone());
    }
    late.extend(prog.font_copies.iter().map(|f| f.var.clone()));
    for name in images.keys() {
        late.push(format!("{prefix}_img_{name}"));
    }
    if !late.is_empty() || !module_names.is_empty() {
        let _ = writeln!(ui, "# Fonts, images and widgets are created by init()");
        for n in late.iter().chain(module_names.iter()) {
            let _ = writeln!(ui, "{n} = None");
        }
        ui.push('\n');
    }
    if !py.hoisted.is_empty() {
        let _ = writeln!(ui, "# Tables the binding keeps pointers to\n{}", py.hoisted);
    }
    ui.push_str(&screens_src);
    let _ = writeln!(ui, "def init():");
    if !late.is_empty() {
        let _ = writeln!(ui, "    global {}", late.join(", "));
    }
    for f in &prog.fonts {
        let _ = writeln!(ui, "    {} = H.ttf(\"assets/{}.ttf\", {})", f.var, f.asset, f.px);
    }
    // characters a font lacks (icons) come from its fallback; `with_fallback` returns a new font, so link from the
    // end of each chain
    for f in prog.fonts.iter().rev().filter(|f| f.icon_fallback).chain(prog.fonts.iter().filter(|f| !f.icon_fallback)) {
        if let Some(next) = &f.fallback {
            let _ = writeln!(ui, "    {} = H.with_fallback({}, {next})", f.var, f.var);
        }
    }
    for f in &prog.font_copies {
        let _ = writeln!(ui, "    {} = H.with_fallback(H.font(\"{}\"), {})", f.var, f.name, f.fallback);
    }
    for (name, (file, w, h, cf, stride)) in &images {
        let _ = writeln!(ui, "    {prefix}_img_{name} = H.image(\"{file}\", {w}, {h}, \"{cf}\", {stride})");
    }
    let _ = writeln!(ui, "    # Theme\n{}", init_theme.trim_end());
    if !init_styles.is_empty() {
        let _ = writeln!(ui, "\n    # Shared styles\n{}", init_styles.trim_end());
    }
    let _ = writeln!(ui, "\n    # Screens");
    for sc in &prog.screens {
        let _ = writeln!(ui, "    {}_screen_init()", sc.var);
    }
    if let Some(first) = prog.screens.first() {
        let _ = writeln!(ui, "\n    lv.screen_load({})", first.var);
    }
    let _ = writeln!(ui, "\n\ndef destroy():");
    if prog.screens.is_empty() {
        let _ = writeln!(ui, "    pass");
    }
    for sc in prog.screens.iter().rev() {
        let _ = writeln!(ui, "    {}_screen_destroy()", sc.var);
    }
    files.push(GeneratedFile::text("ui.py", ui));
    files.push(GeneratedFile::text("ui_helpers.py", banner("ui_helpers.py") + HELPERS_PY));

    // ---- ui_events.py (yours) --------------------------------------------------------------------
    if p.export.event_stubs {
        let mut ev = format!("# This file is yours. {GENERATOR} only creates it once and never overwrites it.\n# Add the bodies of the handlers referenced by `Call function` actions here.\n\n");
        for f in &prog.user_functions {
            let _ = writeln!(ev, "def {f}(e):\n    pass  # add your code here\n\n");
        }
        if prog.user_functions.is_empty() {
            ev.push_str("# (no handler is referenced yet)\n");
        }
        files.push(GeneratedFile { path: "ui_events.py".into(), content: ev.into_bytes(), overwrite: false });
    }

    // ---- example entry point ------------------------------------------------------------------
    if p.export.example_main {
        match flavor {
            Flavor::MicroPython => {
                let main = format!(
                    "{}import sys\n\nsys.path.append(\"\")\n\nimport lvgl as lv\nimport lv_utils\n\nlv.init()\nevent_loop = lv_utils.event_loop()\ndisplay = lv.sdl_window_create({}, {})\nmouse = lv.sdl_mouse_create()\n\nimport ui\n\nui.init()\n",
                    banner("main.py").replacen("Do not edit: changes are overwritten on the next export.", "Runs the UI in the lv_micropython unix port (SDL window).", 1),
                    p.display.width,
                    p.display.height
                );
                files.push(GeneratedFile::text("main.py", main));
            }
            Flavor::CircuitPython => {
                let code = format!(
                    "{}# The display and touch screen come from the board's `board_config.py` (OmniPython).\nimport appdev.lvgl\n\napp = appdev.lvgl.start()\n\nimport ui\n\nui.init()\napp.run()\n",
                    banner("code.py").replacen("Do not edit: changes are overwritten on the next export.", "Starts LVGL on the board's display (OmniPython) and shows the UI.", 1)
                );
                files.push(GeneratedFile::text("code.py", code));
            }
        }
    }

    // ---- README -----------------------------------------------------------------------------------
    let has_assets = files.iter().any(|f| f.path.starts_with("assets/"));
    let mut readme = String::new();
    let _ = writeln!(readme, "# {} — generated {} UI\n", p.name, flavor.label());
    match flavor {
        Flavor::MicroPython => {
            let _ = writeln!(
                readme,
                "Generated by {GENERATOR} {} for the `lvgl` module of [lv_micropython](https://github.com/lvgl/lv_micropython) or [lvgl_micropython](https://github.com/lvgl-micropython/lvgl_micropython) ({}x{}, {}). The names follow the LVGL {} API; these builds bundle one fixed LVGL release (9.3 at the time of writing), so pick the matching one in the project's export settings.\n",
                env!("CARGO_PKG_VERSION"),
                p.display.width,
                p.display.height,
                p.display.color_format,
                target.label()
            );
        }
        Flavor::CircuitPython => {
            let _ = writeln!(
                readme,
                "Generated by {GENERATOR} {} for CircuitPython firmware that has the `lvgl` module of [omnipython-lvgl](https://github.com/PyDevices/omnipython-lvgl) ({}x{}, {}). The names follow the LVGL {} API. Stock CircuitPython builds do not include LVGL: build the firmware as described in omnipython-lvgl's guide *Build CircuitPython firmware with LVGL*.\n",
                env!("CARGO_PKG_VERSION"),
                p.display.width,
                p.display.height,
                p.display.color_format,
                target.label()
            );
        }
    }
    let dest = match flavor {
        Flavor::MicroPython => "the board's file system (next to your `main.py`)",
        Flavor::CircuitPython => "the `CIRCUITPY` drive",
    };
    let _ = writeln!(readme, "## Use it\n\n1. Copy this folder's files to {dest}: `ui.py`, `ui_helpers.py`, `ui_events.py`{}.", if has_assets { " and the `assets` folder" } else { "" });
    match flavor {
        Flavor::MicroPython => {
            let _ = writeln!(readme, "2. Set up the display and touch driver of your board as usual, then:\n\n```python\nimport ui\n\nui.init()\n```\n");
        }
        Flavor::CircuitPython => {
            let _ = writeln!(readme, "2. Set up the display and touch screen (OmniPython's `board_config.py` for your board does this and `appdev.lvgl.start()` wires LVGL to it), then in `code.py`:\n\n```python\nimport appdev.lvgl\n\napp = appdev.lvgl.start()\n\nimport ui\n\nui.init()\napp.run()\n```\n");
        }
    }
    let _ = writeln!(readme, "3. Put your own code in `ui_events.py` (never overwritten). Widgets are module level variables named `{prefix}_<widget name>`, for example `ui.{prefix}_{}`.", prog.screens.first().map(|s| s.name.as_str()).unwrap_or("screen1"));
    if !prog.subjects.is_empty() {
        let _ = writeln!(readme, "\nVariables are `ui_helpers.Var` objects named `{prefix}_var_<name>`: `ui.{prefix}_var_<name>.set(value)` updates every bound widget; `.get()` reads the value.");
    }
    if p.export.example_main {
        match flavor {
            Flavor::MicroPython => {
                let _ = writeln!(readme, "\n`main.py` runs the UI in the lv_micropython unix port: `micropython main.py`.");
            }
            Flavor::CircuitPython => {
                let _ = writeln!(readme, "\n`code.py` starts LVGL through OmniPython and shows the UI.");
            }
        }
    }
    let _ = writeln!(readme, "\n## Firmware requirements\n\nThe firmware's LVGL build must have these options on (`lv_conf.h`):\n");
    let mut need = vec![];
    if !prog.fonts.is_empty() && flavor == Flavor::MicroPython {
        need.push("LV_USE_TINY_TTF 1 (TrueType fonts are loaded from `assets/*.ttf` at start-up)".to_string());
    }
    // built-in fonts the UI names (`H.font("montserrat_18")`)
    let mut sizes = std::collections::BTreeSet::new();
    for text in files.iter().filter(|f| f.path == "ui.py").map(|f| f.as_str().to_string()) {
        let mut rest = text.as_str();
        while let Some(i) = rest.find("H.font(\"") {
            rest = &rest[i + 8..];
            if let Some(j) = rest.find('"') {
                sizes.insert(rest[..j].to_string());
            }
        }
    }
    // what omnipython-lvgl's default lv_conf.h compiles in
    const OMNI_FONTS: [&str; 5] = ["montserrat_14", "montserrat_16", "montserrat_24", "montserrat_32", "montserrat_40"];
    let missing: Vec<&String> = if flavor == Flavor::CircuitPython { sizes.iter().filter(|n| !OMNI_FONTS.contains(&n.as_str())).collect() } else { vec![] };
    if flavor == Flavor::MicroPython {
        for f in &sizes {
            need.push(format!("LV_FONT_{} 1", f.to_ascii_uppercase()));
        }
    }
    if need.is_empty() && missing.is_empty() {
        let _ = writeln!(readme, "- nothing beyond the widgets the UI uses");
    }
    for n in need {
        let _ = writeln!(readme, "- `{n}`");
    }
    if !missing.is_empty() {
        let names: Vec<String> = missing.iter().map(|n| format!("`{n}`")).collect();
        let _ = writeln!(
            readme,
            "- the fonts {} are not compiled into the default omnipython-lvgl firmware (it has Montserrat 14, 16, 24, 32 and 40). Enable them in its `lv_conf.h`, or copy the matching `.bin` files from the [`fonts` folder](https://github.com/PyDevices/omnipython-lvgl/tree/main/fonts) to `assets/` on the board: `ui_helpers.font()` loads them from there, and uses the nearest size it has until then.",
            names.join(", ")
        );
    }
    if has_assets {
        let _ = writeln!(readme, "\nLoading a font or an image file needs the file system, so the `assets` folder has to be on the board.");
    }
    files.push(GeneratedFile::text("README.md", readme));

    warnings.extend(py.warnings);
    Ok((files, warnings))
}
