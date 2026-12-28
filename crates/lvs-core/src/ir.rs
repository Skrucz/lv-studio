//! A tiny intermediate representation of "what to call in LVGL".
//!
//! The project is lowered to a [`Program`] once.  The same program is then
//! * printed as C source by [`crate::codegen`], and
//! * executed against the real LVGL library by the simulator (`lvs-sim`),
//!
//! so the preview and the exported code can never drift apart.

use serde::{Deserialize, Serialize};

use crate::model::{HomeAssistantAction, Id};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Arg {
    /// A widget / object variable.
    Obj(String),
    Null,
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(String),
    Color(u32),
    /// LVGL constant (or `A | B` combination of constants).
    Const(String),
    Pct(i32),
    /// `LV_SIZE_CONTENT`
    Content,
    /// A font reference: `montserrat_14`, `unscii_8` or `ttf:<asset>:<px>`.
    Font(String),
    /// An image asset by name.
    Asset(String),
    /// A shared `lv_style_t` by name.
    Style(String),
    /// A subject (variable) by name.
    Var(String),
    /// A function used as callback.
    FnPtr(String),
    StrArray(Vec<String>),
    IntArray(Vec<i64>),
    PointArray(Vec<(i32, i32)>),
    /// Grid track template, entries are `px:100`, `fr:1` or `content`.
    GridDsc(Vec<String>),
    /// Raw bytes of an asset (fonts).
    Data(String),
    DataLen(String),
    /// `lv_display_get_default()`
    Display,
    /// The `lv_event_t *e` parameter in handlers.
    Event,
    /// Raw C expression (never executed by the simulator).
    Raw(String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Call {
    /// Name of the global the result is stored in.
    pub ret: Option<String>,
    /// C type of `ret` (e.g. `lv_obj_t *`).
    #[serde(skip)]
    pub ret_ty: &'static str,
    pub func: String,
    pub args: Vec<Arg>,
    /// Editor widget this call creates (used to map ids to LVGL objects).
    pub widget: Option<Id>,
}

impl Call {
    pub fn new(func: &str, args: Vec<Arg>) -> Call {
        Call { ret: None, ret_ty: "", func: func.to_string(), args, widget: None }
    }
    pub fn ret(mut self, name: &str, ty: &'static str) -> Call {
        self.ret = Some(name.to_string());
        self.ret_ty = ty;
        self
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Stmt {
    Call(Call),
    Comment(String),
    Blank,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WidgetInfo {
    pub id: Id,
    pub var: String,
    pub kind: String,
    pub name: String,
    pub parent: Option<Id>,
    #[serde(default)]
    pub esphome_tap: bool,
    /// ESPHome only: action called on click (carried on the expanded widget so component root
    /// actions reach every instance).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home_assistant_action: Option<HomeAssistantAction>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Handler {
    pub name: String,
    pub comment: String,
    pub body: Vec<Stmt>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScreenProg {
    pub id: Id,
    pub name: String,
    pub var: String,
    pub stmts: Vec<Stmt>,
    pub handlers: Vec<Handler>,
    pub widgets: Vec<WidgetInfo>,
    /// Globals declared by this screen: (name, C type).
    #[serde(skip)]
    pub globals: Vec<(String, &'static str)>,
    /// This is the shared layer: `var` is a container on the display's top layer, not a screen that can be loaded.
    #[serde(default)]
    pub shared: bool,
    /// What showing this screen does to the shared layer. The same calls run in a `screen load start` handler; the
    /// preview runs them when it shows a screen without events.
    #[serde(default)]
    pub layer_state: Vec<Stmt>,
}

/// A component exported as a C function that creates it below any parent. Only the C printer uses it: the statements
/// refer to the function's parameters (`parent`, `out->name`), so the simulator must not run them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ComponentProg {
    pub name: String,
    /// Prefixed name: the function is `<var>_create`, the struct `<var>_t`.
    pub var: String,
    pub stmts: Vec<Stmt>,
    /// Members of the struct, one per call result: (name, C type).
    #[serde(skip)]
    pub fields: Vec<(String, &'static str)>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StyleDecl {
    pub var: String,
    pub name: String,
    pub calls: Vec<Call>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SubjectDecl {
    pub var: String,
    pub name: String,
    pub kind: String,
    pub init: serde_json::Value,
}

impl SubjectDecl {
    /// The initial value of the integer subject behind a number variable (a float's is in thousandths).
    pub fn int_init(&self) -> i64 {
        if self.kind == "float" { crate::float::thousandths(self.init.as_f64().unwrap_or(0.0)) } else { self.init.as_i64().unwrap_or(0) }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FontDecl {
    pub var: String,
    pub asset: String,
    pub px: u32,
    /// Variable of the font to search for characters this one lacks (`lv_font_t::fallback`).
    #[serde(default)]
    pub fallback: Option<String>,
    /// Only ever used as a fallback: no [`Arg::Font`] refers to it.
    #[serde(default)]
    pub icon_fallback: bool,
}

/// A writable copy of a built-in font, used in its place so that it can have a fallback (the originals are `const`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FontCopy {
    pub var: String,
    /// The built-in font, e.g. `montserrat_14`.
    pub name: String,
    pub fallback: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Program {
    pub project_name: String,
    pub prefix: String,
    pub width: u32,
    pub height: u32,
    pub dpi: u32,
    pub theme: Vec<Call>,
    pub fonts: Vec<FontDecl>,
    /// Built-in fonts that need an icon fallback.
    #[serde(default)]
    pub font_copies: Vec<FontCopy>,
    pub subjects: Vec<SubjectDecl>,
    pub styles: Vec<StyleDecl>,
    /// Emitted style identifier -> name of the shared style it was generated from (selector blocks
    /// have generated identifiers such as `button_pressed`). Used for understandable warnings.
    #[serde(default)]
    pub style_sources: std::collections::BTreeMap<String, String>,
    pub screens: Vec<ScreenProg>,
    /// Components exported as functions (C only).
    #[serde(default)]
    pub components: Vec<ComponentProg>,
    /// Names of user supplied C functions referenced from `call_function` actions.
    pub user_functions: Vec<String>,
    pub warnings: Vec<String>,
}

impl Program {
    /// Every character that appears in a string the program passes to LVGL (label text, options, tab names,
    /// format strings, variable start values) and so may be drawn with a custom font. Used to subset fonts.
    pub fn used_chars(&self) -> std::collections::BTreeSet<char> {
        fn arg(out: &mut std::collections::BTreeSet<char>, a: &Arg) {
            match a {
                Arg::Str(s) => out.extend(s.chars()),
                Arg::StrArray(v) => v.iter().for_each(|s| out.extend(s.chars())),
                _ => {}
            }
        }
        fn calls(out: &mut std::collections::BTreeSet<char>, v: &[Stmt]) {
            for s in v {
                if let Stmt::Call(c) = s {
                    c.args.iter().for_each(|a| arg(out, a));
                }
            }
        }
        let mut out = std::collections::BTreeSet::new();
        self.theme.iter().chain(self.styles.iter().flat_map(|s| s.calls.iter())).for_each(|c| c.args.iter().for_each(|a| arg(&mut out, a)));
        for s in &self.screens {
            calls(&mut out, &s.stmts);
            for h in &s.handlers {
                calls(&mut out, &h.body);
            }
        }
        for c in &self.components {
            calls(&mut out, &c.stmts);
        }
        for s in &self.subjects {
            if let Some(t) = s.init.as_str() {
                out.extend(t.chars());
            }
        }
        out
    }
    pub fn font_var(&self, reference: &str) -> Option<&FontDecl> {
        self.fonts.iter().find(|f| !f.icon_fallback && format!("ttf:{}:{}", f.asset, f.px) == reference)
    }
    pub fn font_copy(&self, name: &str) -> Option<&FontCopy> {
        self.font_copies.iter().find(|f| f.name == name)
    }
}

/// Helper C source required by generated code (`ui_helpers.h`).
///
/// Written against the newest LVGL; [`helpers_h`] / [`helpers_c`] port it to the project's target
/// version. Blocks between `//@subjects` and `//@end` are only kept when the project has variables
/// and the target has the observer, `//@floats` blocks when one of them is a float.
const HELPERS_H: &str = r#"#ifndef UI_HELPERS_H
#define UI_HELPERS_H

#ifdef __cplusplus
extern "C" {
#endif

#include "lvgl.h"

/* Animated property ids for ui_anim_start() */
typedef enum {
    UI_ANIM_X, UI_ANIM_Y, UI_ANIM_WIDTH, UI_ANIM_HEIGHT, UI_ANIM_OPACITY,
    UI_ANIM_ROTATION, UI_ANIM_SCALE, UI_ANIM_VALUE,
} ui_anim_prop_t;

void ui_state_toggle(lv_obj_t * obj, lv_state_t state);
void ui_flex_baseline(lv_obj_t * row);
//@subjects
void ui_subject_inc(lv_subject_t * subject, int32_t delta);
//@end
//@floats
/* Float variables are integer subjects holding thousandths: use these to read and change them in your own code. */
void ui_subject_set_float(lv_subject_t * subject, float value);
float ui_subject_get_float(lv_subject_t * subject);
void ui_label_bind_float(lv_obj_t * label, lv_subject_t * subject, const char * fmt);
void ui_arc_bind_float(lv_obj_t * arc, lv_subject_t * subject);
void ui_slider_bind_float(lv_obj_t * slider, lv_subject_t * subject);
//@end
void ui_anim_start(lv_obj_t * obj, ui_anim_prop_t prop, int32_t from, int32_t to, uint32_t duration,
                   uint32_t delay, lv_anim_path_cb_t path, int32_t repeat, uint32_t playback);

#ifdef __cplusplus
}
#endif

#endif /* UI_HELPERS_H */
"#;

const HELPERS_C: &str = r#"#include "ui_helpers.h"

void ui_state_toggle(lv_obj_t * obj, lv_state_t state)
{
    if(lv_obj_has_state(obj, state)) lv_obj_remove_state(obj, state);
    else lv_obj_add_state(obj, state);
}

/* LVGL has no baseline alignment for flex rows. The children are bottom aligned; this raises every
 * label by the difference between its font's baseline offset and the largest one in the row, so the
 * text sits on a common baseline. Children that are not labels count as having their baseline at
 * their bottom edge. Call it again after changing fonts or adding children. */
static int32_t ui_baseline_of(lv_obj_t * o)
{
    if(!lv_obj_check_type(o, &lv_label_class)) return 0;
    const lv_font_t * f = lv_obj_get_style_text_font(o, LV_PART_MAIN);
    return (f ? f->base_line : 0) + lv_obj_get_style_pad_bottom(o, LV_PART_MAIN) + lv_obj_get_style_border_width(o, LV_PART_MAIN);
}

void ui_flex_baseline(lv_obj_t * row)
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

//@subjects
void ui_subject_inc(lv_subject_t * subject, int32_t delta)
{
    lv_subject_set_int(subject, lv_subject_get_int(subject) + delta);
}
//@end

//@floats
void ui_subject_set_float(lv_subject_t * subject, float value)
{
    lv_subject_set_int(subject, (int32_t)(value * 1000.0f + (value < 0 ? -0.5f : 0.5f)));
}

float ui_subject_get_float(lv_subject_t * subject)
{
    return (float)lv_subject_get_int(subject) / 1000.0f;
}

/* Writes `value` thousandths into `out` as the label format asks: "%g" as short as it goes, "%.2f" with two decimals.
 * It uses integers only, because LVGL's printf knows no floats unless LV_USE_FLOAT is set. */
static void ui_format_float(char * out, uint32_t size, const char * fmt, int32_t value)
{
    uint32_t n = 0;
    while(*fmt && n + 1 < size) {
        if(*fmt != '%') {
            out[n++] = *fmt++;
            continue;
        }
        fmt++;
        if(*fmt == '%') {
            out[n++] = *fmt++;
            continue;
        }
        int32_t places = -1;
        for(; *fmt && *fmt != 'f' && *fmt != 'g'; fmt++) {
            if(*fmt == '.') places = 0;
            else if(places >= 0 && places < 9 && *fmt >= '0' && *fmt <= '9') places = places * 10 + (*fmt - '0');
        }
        if(*fmt) fmt++;

        const int32_t shown = places < 0 || places > 3 ? 3 : places;
        uint32_t step = 1, one = 1;
        for(int32_t i = shown; i < 3; i++) step *= 10;
        for(int32_t i = 0; i < shown; i++) one *= 10;
        uint32_t magnitude = value < 0 ? 0u - (uint32_t)value : (uint32_t)value;
        magnitude = (magnitude + step / 2) / step;

        char num[24];
        uint32_t len = 0;
        if(value < 0 && magnitude) num[len++] = '-';
        len += (uint32_t)lv_snprintf(num + len, sizeof(num) - len, "%u", (unsigned)(magnitude / one));
        if(shown) {
            const uint32_t fraction = magnitude % one;
            num[len++] = '.';
            for(uint32_t d = one / 10; d; d /= 10) num[len++] = (char)('0' + (fraction / d) % 10);
            if(places < 0) {
                while(num[len - 1] == '0') len--;
                if(num[len - 1] == '.') len--;
            }
        }
        for(uint32_t i = 0; i < len && n + 1 < size; i++) out[n++] = num[i];
    }
    out[n] = '\0';
}

static uint32_t ui_float_event;

/* The label keeps its format as the user data of an event of our own: reading an observer's user data differs between
 * LVGL versions. */
static void ui_float_text_event(lv_event_t * e)
{
    char text[128];
    lv_subject_t * subject = (lv_subject_t *)lv_event_get_param(e);
    ui_format_float(text, sizeof(text), (const char *)lv_event_get_user_data(e), lv_subject_get_int(subject));
    lv_label_set_text((lv_obj_t *)lv_event_get_target(e), text);
}

static void ui_float_text_cb(lv_observer_t * observer, lv_subject_t * subject)
{
    lv_obj_send_event((lv_obj_t *)lv_observer_get_target(observer), (lv_event_code_t)ui_float_event, subject);
}

void ui_label_bind_float(lv_obj_t * label, lv_subject_t * subject, const char * fmt)
{
    if(!ui_float_event) ui_float_event = lv_event_register_id();
    lv_obj_add_event_cb(label, ui_float_text_event, (lv_event_code_t)ui_float_event, (void *)fmt);
    lv_subject_add_observer_obj(subject, ui_float_text_cb, label, NULL);
}

/* arcs and sliders move in whole numbers: they show the nearest one */
static int32_t ui_float_nearest(lv_subject_t * subject)
{
    const int32_t v = lv_subject_get_int(subject);
    return (v + (v < 0 ? -500 : 500)) / 1000;
}

static void ui_float_arc_cb(lv_observer_t * observer, lv_subject_t * subject)
{
    lv_arc_set_value((lv_obj_t *)lv_observer_get_target(observer), ui_float_nearest(subject));
}

static void ui_float_arc_changed(lv_event_t * e)
{
    lv_subject_set_int((lv_subject_t *)lv_event_get_user_data(e), lv_arc_get_value((lv_obj_t *)lv_event_get_target(e)) * 1000);
}

void ui_arc_bind_float(lv_obj_t * arc, lv_subject_t * subject)
{
    lv_subject_add_observer_obj(subject, ui_float_arc_cb, arc, NULL);
    lv_obj_add_event_cb(arc, ui_float_arc_changed, LV_EVENT_VALUE_CHANGED, subject);
}

static void ui_float_slider_cb(lv_observer_t * observer, lv_subject_t * subject)
{
    lv_slider_set_value((lv_obj_t *)lv_observer_get_target(observer), ui_float_nearest(subject), LV_ANIM_OFF);
}

static void ui_float_slider_changed(lv_event_t * e)
{
    lv_subject_set_int((lv_subject_t *)lv_event_get_user_data(e), lv_slider_get_value((lv_obj_t *)lv_event_get_target(e)) * 1000);
}

void ui_slider_bind_float(lv_obj_t * slider, lv_subject_t * subject)
{
    lv_subject_add_observer_obj(subject, ui_float_slider_cb, slider, NULL);
    lv_obj_add_event_cb(slider, ui_float_slider_changed, LV_EVENT_VALUE_CHANGED, subject);
}
//@end

static void anim_x(void * o, int32_t v) { lv_obj_set_x(o, v); }
static void anim_y(void * o, int32_t v) { lv_obj_set_y(o, v); }
static void anim_w(void * o, int32_t v) { lv_obj_set_width(o, v); }
static void anim_h(void * o, int32_t v) { lv_obj_set_height(o, v); }
static void anim_opa(void * o, int32_t v) { lv_obj_set_style_opa(o, (lv_opa_t)v, 0); }
static void anim_rot(void * o, int32_t v) { lv_obj_set_style_transform_rotation(o, v, 0); }
static void anim_scale(void * o, int32_t v) { lv_obj_set_style_transform_scale(o, v, 0); }
static void anim_value(void * o, int32_t v)
{
    if(lv_obj_check_type(o, &lv_arc_class)) lv_arc_set_value(o, v);
    else if(lv_obj_check_type(o, &lv_slider_class)) lv_slider_set_value(o, v, LV_ANIM_OFF);
    else if(lv_obj_check_type(o, &lv_bar_class)) lv_bar_set_value(o, v, LV_ANIM_OFF);
}

void ui_anim_start(lv_obj_t * obj, ui_anim_prop_t prop, int32_t from, int32_t to, uint32_t duration,
                   uint32_t delay, lv_anim_path_cb_t path, int32_t repeat, uint32_t playback)
{
    static lv_anim_exec_xcb_t const cbs[] = {anim_x, anim_y, anim_w, anim_h, anim_opa, anim_rot, anim_scale, anim_value};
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

fn helper_source(text: &str, subjects: bool, floats: bool, t: &crate::compat::Target) -> String {
    let subjects = subjects && t.has("observer");
    let mut out = String::new();
    let mut skipping = false;
    for line in text.lines() {
        match line.trim() {
            "//@subjects" => skipping = !subjects,
            "//@floats" => skipping = !(subjects && floats),
            "//@end" => skipping = false,
            _ if skipping => {}
            _ => {
                out.push_str(line);
                out.push('\n');
            }
        }
    }
    t.port_source(&out)
}

/// `ui_helpers.h` for LVGL `t`. `subjects`: the project has variables, `floats`: one of them is a float.
pub fn helpers_h(t: &crate::compat::Target, subjects: bool, floats: bool) -> String {
    helper_source(HELPERS_H, subjects, floats, t)
}

/// `ui_helpers.c` for LVGL `t`.
pub fn helpers_c(t: &crate::compat::Target, subjects: bool, floats: bool) -> String {
    helper_source(HELPERS_C, subjects, floats, t)
}
