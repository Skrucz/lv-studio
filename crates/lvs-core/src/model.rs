//! The LV Studio document model.
//!
//! Everything in here is plain data (serde friendly) so it can be shared by the editor, the
//! code generator, the simulator and the MCP server.

use std::collections::BTreeMap;

use serde::{de, Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

pub type Id = u32;
pub type Props = BTreeMap<String, Value>;

pub const FORMAT_VERSION: u32 = 1;

// ---------------------------------------------------------------------------------------------
// Dimensions
// ---------------------------------------------------------------------------------------------

/// A width / height value.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dim {
    Px(i32),
    Pct(i32),
    Content,
}

impl Default for Dim {
    fn default() -> Self {
        Dim::Content
    }
}

impl Dim {
    pub fn parse(s: &str) -> Option<Dim> {
        let s = s.trim();
        if s.eq_ignore_ascii_case("content") || s.eq_ignore_ascii_case("auto") {
            return Some(Dim::Content);
        }
        if let Some(p) = s.strip_suffix('%') {
            return p.trim().parse::<i32>().ok().map(Dim::Pct);
        }
        s.trim_end_matches("px").trim().parse::<i32>().ok().map(Dim::Px)
    }
}

impl std::fmt::Display for Dim {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Dim::Px(v) => write!(f, "{v}"),
            Dim::Pct(v) => write!(f, "{v}%"),
            Dim::Content => write!(f, "content"),
        }
    }
}

impl Serialize for Dim {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Dim::Px(v) => s.serialize_i32(*v),
            other => s.serialize_str(&other.to_string()),
        }
    }
}

impl<'de> Deserialize<'de> for Dim {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = Value::deserialize(d)?;
        match v {
            Value::Number(n) => Ok(Dim::Px(n.as_f64().unwrap_or(0.0).round() as i32)),
            Value::String(s) => Dim::parse(&s).ok_or_else(|| de::Error::custom(format!("bad dimension `{s}`"))),
            _ => Err(de::Error::custom("dimension must be a number or string")),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Project
// ---------------------------------------------------------------------------------------------

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Project {
    #[serde(default = "default_format")]
    pub format: u32,
    pub name: String,
    #[serde(default)]
    pub display: Display,
    #[serde(default)]
    pub theme: ThemeCfg,
    #[serde(default)]
    pub export: ExportCfg,
    #[serde(default)]
    pub screens: Vec<Widget>,
    #[serde(default)]
    pub components: Vec<Component>,
    #[serde(default)]
    pub styles: Vec<StyleDef>,
    #[serde(default)]
    pub assets: Vec<Asset>,
    #[serde(default)]
    pub variables: Vec<Variable>,
    #[serde(default)]
    pub animations: Vec<AnimDef>,
    #[serde(default = "one")]
    pub next_id: Id,
}

fn default_format() -> u32 {
    FORMAT_VERSION
}
fn one() -> Id {
    1
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Display {
    pub width: u32,
    pub height: u32,
    /// Circular displays are previewed with a round mask.
    #[serde(default)]
    pub round: bool,
    #[serde(default = "default_dpi")]
    pub dpi: u32,
    /// Informational: the colour format of the target framebuffer (e.g. `RGB565`).
    #[serde(default = "default_cf")]
    pub color_format: String,
    #[serde(default)]
    pub device: String,
    /// Id of the catalog board this project was made for (`boards::BOARDS`); empty for a custom display.
    #[serde(default)]
    pub board: String,
    /// Hardware description for starter projects when the project is not for a catalog board (`hw.rs`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hw: Option<crate::hw::Hw>,
}
fn default_dpi() -> u32 {
    130
}
fn default_cf() -> String {
    "RGB565".into()
}
impl Default for Display {
    fn default() -> Self {
        Display { width: 480, height: 320, round: false, dpi: 130, color_format: "RGB565".into(), device: "Generic 480x320".into(), board: String::new(), hw: None }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct ThemeCfg {
    /// `default`, `simple` or `mono`.
    #[serde(default = "default_theme_kind")]
    pub kind: String,
    #[serde(default)]
    pub dark: bool,
    #[serde(default = "default_primary")]
    pub primary: String,
    #[serde(default = "default_secondary")]
    pub secondary: String,
    /// Default font of the theme, see [`crate::registry::BUILTIN_FONTS`].
    #[serde(default = "default_font")]
    pub font: String,
}
fn default_theme_kind() -> String {
    "default".into()
}
fn default_primary() -> String {
    "#2196F3".into()
}
fn default_secondary() -> String {
    "#F44336".into()
}
fn default_font() -> String {
    "montserrat_14".into()
}
impl Default for ThemeCfg {
    fn default() -> Self {
        ThemeCfg { kind: default_theme_kind(), dark: false, primary: default_primary(), secondary: default_secondary(), font: default_font() }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct ExportCfg {
    /// Output folder for the generated code: relative to the project file, or absolute. Empty = not chosen yet
    /// (the editor asks on the first export and remembers the answer; the CLI and MCP then use `ui`).
    #[serde(default = "default_out_dir")]
    pub out_dir: String,
    /// Prefix used for every generated C symbol.
    #[serde(default = "default_prefix")]
    pub prefix: String,
    /// The include used to pull in LVGL.
    #[serde(default = "default_include")]
    pub lvgl_include: String,
    /// `c_array` embeds images into C files, `file` references them by path.
    #[serde(default = "default_image_mode")]
    pub image_mode: String,
    /// Drive prefix used for `file` images, e.g. `S:` (-> `S:/img/foo.png`).
    #[serde(default)]
    pub file_prefix: String,
    /// Write one source file per screen.
    #[serde(default = "yes")]
    pub split_screens: bool,
    /// Add a minimal `main.c` / CMake example (host simulator).
    #[serde(default)]
    pub example_main: bool,
    /// Create a starter `ui_events.c` with empty bodies for `Call C function` handlers.
    /// Turn off to define the handlers in your own files (the prototypes stay in `ui_events.h`).
    #[serde(default = "yes")]
    pub event_stubs: bool,
    /// Build file to write next to the sources: `cmake` (a plain CMake library), `esp_idf`
    /// (an ESP-IDF component using `idf_component_register`) or `none`.
    #[serde(default = "default_build_system")]
    pub build_system: String,
    /// ESP-IDF only: name of the LVGL component to require. `lvgl__lvgl` when LVGL comes from the
    /// component registry (`idf.py add-dependency "lvgl/lvgl"`), `lvgl` when it sits in `components/`.
    #[serde(default = "default_lvgl_component")]
    pub lvgl_component: String,
    /// LVGL release the generated code is written for, one of [`crate::compat::SUPPORTED`].
    #[serde(default = "default_lvgl_version")]
    pub lvgl_version: String,
    /// What the export produces: `c` (LVGL C sources), `micropython` (Python for the lv_micropython
    /// bindings), `circuitpython` (Python for the CircuitPython firmware that has the `lvgl` module) or `esphome`
    /// (a YAML package for ESPHome's `lvgl:` component).
    #[serde(default = "default_language")]
    pub language: String,
    /// The user has picked the language (the editor asks once, the first time a project is exported). Projects
    /// saved before the question existed, with a language other than C, count as picked.
    #[serde(default)]
    pub language_chosen: bool,
}
/// The LVGL release the lv_micropython builds bundle (at the time of writing).
pub const MICROPYTHON_LVGL: &str = "9.3";
/// The export targets, as `(id, label)`.
pub const LANGUAGES: &[(&str, &str)] = &[("c", "C (LVGL)"), ("micropython", "MicroPython"), ("circuitpython", "CircuitPython"), ("esphome", "ESPHome (YAML)")];
fn default_language() -> String {
    "c".into()
}
fn default_lvgl_version() -> String {
    crate::compat::SUPPORTED[crate::compat::SUPPORTED.len() - 1].into()
}
fn default_build_system() -> String {
    "cmake".into()
}
fn default_lvgl_component() -> String {
    "lvgl__lvgl".into()
}
fn default_out_dir() -> String {
    String::new()
}
fn default_prefix() -> String {
    "ui".into()
}
fn default_include() -> String {
    "lvgl.h".into()
}
fn default_image_mode() -> String {
    "c_array".into()
}
fn yes() -> bool {
    true
}
impl ExportCfg {
    /// Switch the export target (and remember that the user picked one). lv_micropython bundles an older LVGL than
    /// the newest one, so a project that still targets the newest release moves to [`MICROPYTHON_LVGL`] when it
    /// switches to MicroPython (and back). CircuitPython's LVGL build follows the newest release.
    pub fn set_language(&mut self, language: &str) {
        self.language_chosen = true;
        let newest = crate::compat::SUPPORTED[crate::compat::SUPPORTED.len() - 1];
        if language == "micropython" && self.language != "micropython" && self.lvgl_version == newest {
            self.lvgl_version = MICROPYTHON_LVGL.into();
        } else if self.language == "micropython" && language != "micropython" && self.lvgl_version == MICROPYTHON_LVGL {
            self.lvgl_version = newest.into();
        }
        self.language = language.into();
    }

    /// Has the user not said yet what to export? (The editor asks the first time.)
    pub fn needs_language_choice(&self) -> bool {
        !self.language_chosen && self.language == "c"
    }

    /// The export is Python (MicroPython or CircuitPython).
    pub fn is_python(&self) -> bool {
        matches!(self.language.as_str(), "micropython" | "circuitpython")
    }

    /// Folder name used when none was chosen.
    pub const FALLBACK_DIR: &'static str = "ui";

    /// The export folder on disk: `out_dir` (or `ui` when unset) resolved against the project's folder.
    /// `None` when the path is relative and the project has no file yet.
    pub fn resolved_dir(&self, project_dir: Option<&std::path::Path>) -> Option<std::path::PathBuf> {
        let d = if self.out_dir.trim().is_empty() { Self::FALLBACK_DIR } else { self.out_dir.trim() };
        let p = std::path::Path::new(d);
        if p.is_absolute() {
            Some(p.to_path_buf())
        } else {
            project_dir.map(|b| b.join(p))
        }
    }

    /// How to store a folder picked by the user: relative to the project when it lies inside it (so the project stays
    /// portable), absolute otherwise. Always uses `/` separators.
    pub fn store_dir(picked: &std::path::Path, project_dir: Option<&std::path::Path>) -> String {
        let rel = project_dir.and_then(|b| picked.strip_prefix(b).ok());
        match rel {
            Some(r) if r.as_os_str().is_empty() => ".".into(),
            Some(r) => r.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/"),
            None => picked.to_string_lossy().replace('\\', "/"),
        }
    }
}

impl Default for ExportCfg {
    fn default() -> Self {
        ExportCfg {
            out_dir: default_out_dir(),
            prefix: default_prefix(),
            lvgl_include: default_include(),
            image_mode: default_image_mode(),
            file_prefix: String::new(),
            split_screens: true,
            example_main: false,
            event_stubs: true,
            build_system: default_build_system(),
            lvgl_component: default_lvgl_component(),
            lvgl_version: default_lvgl_version(),
            language: default_language(),
            language_chosen: false,
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Widgets
// ---------------------------------------------------------------------------------------------

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, Default)]
pub struct Widget {
    pub id: Id,
    pub name: String,
    pub kind: String,
    #[serde(default)]
    pub x: i32,
    #[serde(default)]
    pub y: i32,
    #[serde(default = "dim_content")]
    pub w: Dim,
    #[serde(default = "dim_content")]
    pub h: Dim,
    #[serde(default = "default_align", skip_serializing_if = "is_default_align")]
    pub align: String,
    /// Widget specific properties (text, value, range, ...).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub props: Props,
    /// Local style properties, keyed by selector (`main`, `main:checked`, `indicator:pressed+focused`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub styles: BTreeMap<String, Props>,
    /// Shared styles applied to the widget.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub style_refs: Vec<StyleRef>,
    /// Explicit flag overrides (`hidden: true`, `scrollable: false`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub flags: BTreeMap<String, bool>,
    /// Initial states (`checked`, `disabled`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub states: Vec<String>,
    #[serde(default, skip_serializing_if = "Layout::is_none")]
    pub layout: Layout,
    #[serde(default, skip_serializing_if = "Cell::is_default")]
    pub cell: Cell,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub events: Vec<EventHandler>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bindings: Vec<Binding>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<Widget>,
    /// Editor only: locked widgets cannot be moved on the canvas.
    #[serde(default, skip_serializing_if = "is_false")]
    pub locked: bool,
    /// Editor only: hide the widget in the editor (it is still exported).
    #[serde(default, skip_serializing_if = "is_false")]
    pub editor_hidden: bool,
    /// Instances of a component reference it by name (children are generated).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
}

fn is_false(b: &bool) -> bool {
    !*b
}
fn dim_content() -> Dim {
    Dim::Content
}
pub fn default_align() -> String {
    "top_left".into()
}
fn is_default_align(s: &String) -> bool {
    s == "top_left"
}

impl Widget {
    pub fn new(id: Id, name: impl Into<String>, kind: impl Into<String>) -> Widget {
        Widget {
            id,
            name: name.into(),
            kind: kind.into(),
            x: 0,
            y: 0,
            w: Dim::Content,
            h: Dim::Content,
            align: default_align(),
            props: Props::new(),
            styles: BTreeMap::new(),
            style_refs: vec![],
            flags: BTreeMap::new(),
            states: vec![],
            layout: Layout::default(),
            cell: Cell::default(),
            events: vec![],
            bindings: vec![],
            children: vec![],
            locked: false,
            editor_hidden: false,
            component: None,
            note: String::new(),
        }
    }

    pub fn prop_str(&self, key: &str) -> Option<&str> {
        self.props.get(key).and_then(|v| v.as_str())
    }
    pub fn prop_i64(&self, key: &str) -> Option<i64> {
        self.props.get(key).and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)))
    }
    pub fn prop_bool(&self, key: &str) -> Option<bool> {
        self.props.get(key).and_then(|v| v.as_bool())
    }

    /// Depth first search for a widget.
    pub fn find(&self, id: Id) -> Option<&Widget> {
        if self.id == id {
            return Some(self);
        }
        self.children.iter().find_map(|c| c.find(id))
    }
    pub fn find_mut(&mut self, id: Id) -> Option<&mut Widget> {
        if self.id == id {
            return Some(self);
        }
        self.children.iter_mut().find_map(|c| c.find_mut(id))
    }
    /// Visit every widget (pre-order).
    pub fn walk<'a>(&'a self, f: &mut impl FnMut(&'a Widget, usize)) {
        self.walk_depth(0, f)
    }
    fn walk_depth<'a>(&'a self, d: usize, f: &mut impl FnMut(&'a Widget, usize)) {
        f(self, d);
        for c in &self.children {
            c.walk_depth(d + 1, f);
        }
    }
    pub fn count(&self) -> usize {
        1 + self.children.iter().map(|c| c.count()).sum::<usize>()
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct StyleRef {
    /// Name of a shared style.
    pub style: String,
    /// `main`, `indicator:checked`, ...
    #[serde(default = "default_selector")]
    pub selector: String,
}
fn default_selector() -> String {
    "main".into()
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Layout {
    /// `none`, `flex` or `grid`.
    #[serde(default = "none_str")]
    pub kind: String,
    /// row, column, row_wrap, row_reverse, column_wrap, column_reverse, row_wrap_reverse, column_wrap_reverse
    #[serde(default = "row_str")]
    pub flow: String,
    /// start, end, center, space_evenly, space_around, space_between
    #[serde(default = "start_str")]
    pub main: String,
    #[serde(default = "start_str")]
    pub cross: String,
    /// Where the track(s) sit across the container. `auto` follows `cross` for a single line and
    /// is `start` for wrapped flows. (Files written before `auto` existed keep their value.)
    #[serde(default = "start_str")]
    pub track: String,
    /// Grid column templates: `100`, `1fr`, `2fr`, `content`.
    #[serde(default)]
    pub cols: Vec<String>,
    #[serde(default)]
    pub rows: Vec<String>,
    /// Grid alignment of the grid itself inside the container.
    #[serde(default = "start_str")]
    pub grid_col_align: String,
    #[serde(default = "start_str")]
    pub grid_row_align: String,
}
fn none_str() -> String {
    "none".into()
}
fn row_str() -> String {
    "row".into()
}
fn start_str() -> String {
    "start".into()
}
impl Default for Layout {
    fn default() -> Self {
        Layout {
            kind: none_str(),
            flow: row_str(),
            main: start_str(),
            cross: start_str(),
            track: "auto".into(),
            cols: vec![],
            rows: vec![],
            grid_col_align: start_str(),
            grid_row_align: start_str(),
        }
    }
}
impl Layout {
    pub fn is_none(&self) -> bool {
        self.kind == "none"
    }
}

/// Per child layout data (flex grow / grid cell placement).
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Cell {
    #[serde(default)]
    pub grow: u8,
    #[serde(default)]
    pub col: i32,
    #[serde(default)]
    pub row: i32,
    #[serde(default = "one_i32")]
    pub col_span: i32,
    #[serde(default = "one_i32")]
    pub row_span: i32,
    #[serde(default = "start_str")]
    pub x_align: String,
    #[serde(default = "start_str")]
    pub y_align: String,
}
fn one_i32() -> i32 {
    1
}
impl Default for Cell {
    fn default() -> Self {
        Cell { grow: 0, col: 0, row: 0, col_span: 1, row_span: 1, x_align: start_str(), y_align: start_str() }
    }
}
impl Cell {
    pub fn is_default(&self) -> bool {
        *self == Cell::default()
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct EventHandler {
    /// `clicked`, `value_changed`, `screen_loaded`, ...
    pub trigger: String,
    /// Action kind from [`crate::registry::actions`].
    pub action: String,
    #[serde(default)]
    pub args: Props,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Binding {
    /// `text`, `value`, `checked`, `hidden`.
    pub prop: String,
    pub variable: String,
    /// printf style format for text bindings.
    #[serde(default)]
    pub format: String,
    /// For `hidden`: the compared value.
    #[serde(default)]
    pub value: i64,
}

// ---------------------------------------------------------------------------------------------
// Shared definitions
// ---------------------------------------------------------------------------------------------

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct StyleDef {
    pub id: Id,
    pub name: String,
    #[serde(default)]
    pub props: Props,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Component {
    pub id: Id,
    pub name: String,
    pub root: Widget,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Variable {
    pub id: Id,
    pub name: String,
    /// `int`, `string` or `color`.
    pub kind: String,
    #[serde(default)]
    pub value: Value,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Asset {
    pub id: Id,
    pub name: String,
    /// `image` or `font`.
    pub kind: String,
    /// Path relative to the project file (or absolute).
    pub path: String,
    /// For images: `argb8888`, `rgb565`, `rgb565a8`, `rgb888`, `l8`, `a8`.
    #[serde(default = "default_img_fmt")]
    pub format: String,
    /// For fonts: export only the glyphs the UI uses (see [`crate::fontsub`]). On by default.
    #[serde(default = "yes")]
    pub subset: bool,
    /// For fonts: extra characters to keep on top of the text in the project and printable ASCII, for text your own
    /// code sets at run time (for example `äöüß` or a whole alphabet).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub keep_chars: String,
}
impl Asset {
    pub fn new(id: Id, name: &str, kind: &str, path: &str, format: &str) -> Asset {
        Asset { id, name: name.into(), kind: kind.into(), path: path.into(), format: format.into(), subset: true, keep_chars: String::new() }
    }
}
fn default_img_fmt() -> String {
    "auto".into()
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct AnimDef {
    pub id: Id,
    pub name: String,
    #[serde(default)]
    pub steps: Vec<AnimStep>,
    /// Start automatically when this screen is loaded (screen name), empty for manual.
    #[serde(default)]
    pub on_screen_load: String,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct AnimStep {
    /// Widget name.
    pub target: String,
    /// `x`, `y`, `width`, `height`, `opacity`, `rotation`, `scale`, `value`.
    pub prop: String,
    pub from: i64,
    pub to: i64,
    #[serde(default = "default_dur")]
    pub duration: u32,
    #[serde(default)]
    pub delay: u32,
    #[serde(default = "default_easing")]
    pub easing: String,
    /// 0 = once, -1 = infinite, n = repeat n times.
    #[serde(default)]
    pub repeat: i32,
    /// Play back (reverse) time in ms, 0 = none.
    #[serde(default)]
    pub playback: u32,
}
fn default_dur() -> u32 {
    500
}
fn default_easing() -> String {
    "ease_out".into()
}

// ---------------------------------------------------------------------------------------------
// Convenience accessors
// ---------------------------------------------------------------------------------------------

impl Project {
    pub fn new(name: &str, width: u32, height: u32) -> Project {
        let mut p = Project {
            format: FORMAT_VERSION,
            name: name.to_string(),
            display: Display { width, height, ..Display::default() },
            theme: ThemeCfg::default(),
            export: ExportCfg::default(),
            screens: vec![],
            components: vec![],
            styles: vec![],
            assets: vec![],
            variables: vec![],
            animations: vec![],
            next_id: 1,
        };
        p.display.device = format!("Custom {width}x{height}");
        p
    }

    pub fn alloc_id(&mut self) -> Id {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub fn screen(&self, id: Id) -> Option<&Widget> {
        self.screens.iter().find(|s| s.id == id)
    }
    pub fn screen_by_name(&self, name: &str) -> Option<&Widget> {
        self.screens.iter().find(|s| s.name == name)
    }

    /// Find any widget (also inside components) by id.
    pub fn find(&self, id: Id) -> Option<&Widget> {
        self.screens
            .iter()
            .find_map(|s| s.find(id))
            .or_else(|| self.components.iter().find_map(|c| c.root.find(id)))
    }
    pub fn find_mut(&mut self, id: Id) -> Option<&mut Widget> {
        // Two passes keep the borrow checker happy.
        if self.screens.iter().any(|s| s.find(id).is_some()) {
            return self.screens.iter_mut().find_map(|s| s.find_mut(id));
        }
        self.components.iter_mut().find_map(|c| c.root.find_mut(id))
    }
    pub fn find_by_name(&self, name: &str) -> Option<&Widget> {
        let mut found = None;
        for s in &self.screens {
            s.walk(&mut |w, _| {
                if found.is_none() && w.name == name {
                    found = Some(w);
                }
            });
        }
        found
    }

    /// The screen that contains the widget with `id`.
    pub fn screen_of(&self, id: Id) -> Option<&Widget> {
        self.screens.iter().find(|s| s.find(id).is_some())
    }

    /// Path of ids from the screen to the widget (inclusive).
    pub fn path_to(&self, id: Id) -> Vec<Id> {
        fn rec(w: &Widget, id: Id, out: &mut Vec<Id>) -> bool {
            out.push(w.id);
            if w.id == id {
                return true;
            }
            for c in &w.children {
                if rec(c, id, out) {
                    return true;
                }
            }
            out.pop();
            false
        }
        for s in self.screens.iter().chain(self.components.iter().map(|c| &c.root)) {
            let mut out = vec![];
            if rec(s, id, &mut out) {
                return out;
            }
        }
        vec![]
    }

    pub fn parent_of(&self, id: Id) -> Option<Id> {
        let p = self.path_to(id);
        if p.len() >= 2 {
            Some(p[p.len() - 2])
        } else {
            None
        }
    }

    pub fn style(&self, name: &str) -> Option<&StyleDef> {
        self.styles.iter().find(|s| s.name == name)
    }
    pub fn asset(&self, name: &str) -> Option<&Asset> {
        self.assets.iter().find(|a| a.name == name)
    }
    pub fn variable(&self, name: &str) -> Option<&Variable> {
        self.variables.iter().find(|v| v.name == name)
    }
    pub fn component(&self, name: &str) -> Option<&Component> {
        self.components.iter().find(|c| c.name == name)
    }
    pub fn total_widgets(&self) -> usize {
        self.screens.iter().map(|s| s.count()).sum()
    }

    /// Serialize as pretty JSON.
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }
    pub fn from_json(s: &str) -> Result<Project, String> {
        let mut p: Project = serde_json::from_str(s).map_err(|e| e.to_string())?;
        p.repair_ids();
        Ok(p)
    }

    /// Ensure `next_id` is larger than every id in use.
    pub fn repair_ids(&mut self) {
        let mut max = 0;
        for s in &self.screens {
            s.walk(&mut |w, _| max = max.max(w.id));
        }
        for c in &self.components {
            max = max.max(c.id);
            c.root.walk(&mut |w, _| max = max.max(w.id));
        }
        for s in &self.styles {
            max = max.max(s.id);
        }
        for a in &self.assets {
            max = max.max(a.id);
        }
        for v in &self.variables {
            max = max.max(v.id);
        }
        for a in &self.animations {
            max = max.max(a.id);
        }
        if self.next_id <= max {
            self.next_id = max + 1;
        }
    }
}
