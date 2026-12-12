//! Editor UI state that is not part of the document.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use eframe::egui::{self, Vec2};

use lvs_core::codegen::GeneratedFile;
use lvs_core::model::Id;
use lvs_core::validate::Issue;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LeftTab {
    Widgets,
    Assets,
    Styles,
    Data,
    Components,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RightTab {
    Design,
    Style,
    Events,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CenterTab {
    Design,
    Code,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BottomTab {
    Console,
    Problems,
}

#[derive(Clone, Debug)]
pub enum Drag {
    Move { items: Vec<(Id, i32, i32, lvs_sim::Rect)>, start: egui::Pos2, moved: bool },
    Resize { id: Id, hx: i32, hy: i32, rect: lvs_sim::Rect, x0: i32, y0: i32, ax: f32, ay: f32, start: egui::Pos2 },
}

#[derive(Clone, Debug)]
pub struct PaletteDrag(pub String);

#[derive(Clone, Debug)]
pub struct Toast {
    pub text: String,
    pub error: bool,
    pub born: f64,
}

#[derive(Clone, Debug)]
pub enum Dialog {
    NewProject(NewProjectForm),
    /// Create a starter project (ESP-IDF / Arduino) for the current board.
    StarterProject(StarterForm),
    ProjectSettings(SettingsTab),
    /// The first export of a project: what should it produce? Holds the selected language id.
    ChooseLanguage(String),
    Mcp,
    Shortcuts,
    About,
    ConfirmDiscard(Box<Pending>),
    Welcome,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsTab {
    Display,
    Theme,
    Export,
    Hardware,
}

#[derive(Clone, Debug)]
pub enum Pending {
    Open(PathBuf),
    Quit,
}

#[derive(Clone, Debug)]
pub struct NewProjectForm {
    pub name: String,
    /// Vendor tab.
    pub vendor: &'static str,
    /// Selected catalog board.
    pub board: &'static str,
    pub choices: lvs_core::boards::Choices,
    pub template: usize,
    pub dark: bool,
    /// Hardware description for the starter project (custom displays only).
    pub hw: Option<lvs_core::hw::Hw>,
}

impl NewProjectForm {
    pub fn for_board(name: &str, b: &'static lvs_core::boards::Board) -> NewProjectForm {
        NewProjectForm { name: name.into(), vendor: b.vendor, board: b.id, choices: lvs_core::boards::Choices::for_board(b), template: 0, dark: false, hw: None }
    }
}

impl Default for NewProjectForm {
    fn default() -> Self {
        // first start on a real board: that is what most people are here for
        let b = lvs_core::boards::with_templates().next().unwrap_or(&lvs_core::boards::BOARDS[0]);
        NewProjectForm::for_board("My UI", b)
    }
}

/// The "create a starter project" dialog.
#[derive(Clone, Debug)]
pub struct StarterForm {
    pub framework: lvs_core::hw::Framework,
    /// Catalog board id; empty when the project carries its own hardware description.
    pub board: String,
    /// Parent folder; the project gets its own sub-folder named after it.
    pub parent: PathBuf,
    /// `true` right after creating a project (offers "No thanks"), `false` when opened from the menu.
    pub prompt: bool,
}

pub struct InlineEdit {
    pub id: Id,
    pub prop: String,
    pub text: String,
    pub first: bool,
}

pub struct UiState {
    pub left_tab: LeftTab,
    pub right_tab: RightTab,
    pub center_tab: CenterTab,
    pub bottom_tab: BottomTab,
    pub zoom: f32,
    pub pan: Vec2,
    pub fit_pending: bool,
    pub hover: Option<Id>,
    pub drag: Option<Drag>,
    pub sim_active: bool,
    pub style_part: String,
    pub style_states: Vec<String>,
    pub inspect_style: Option<String>,
    pub collapsed: HashSet<Id>,
    /// Tab view / tile view -> index of the page shown in the editor (follows the selection; not saved).
    pub view_pages: std::collections::BTreeMap<Id, usize>,
    pub rename: Option<(Id, String)>,
    pub tree_filter: String,
    pub palette_filter: String,
    pub clipboard: Option<String>,
    pub cmd_open: bool,
    pub cmd_query: String,
    pub cmd_index: usize,
    pub toasts: Vec<Toast>,
    pub dialog: Option<Dialog>,
    pub tree_drag: Option<Id>,
    /// Drop target while dragging in the outline: (widget, -1 before / 0 inside / 1 after).
    pub tree_drop: Option<(Id, i8)>,
    pub code_cache: Option<(u64, Vec<GeneratedFile>, Vec<String>)>,
    pub code_file: usize,
    pub code_job: Option<(usize, u64, egui::text::LayoutJob)>,
    pub problems: (u64, Vec<Issue>),
    pub thumbs: HashMap<String, egui::TextureHandle>,
    pub inline_edit: Option<InlineEdit>,
    pub console: Vec<String>,
    pub seen_log: usize,
    pub ai_pulse: f64,
    pub pending_scroll_to: Option<Id>,
    pub last_autosave: f64,
    pub snap_lines: Vec<(bool, f32)>,
    pub selected_asset: Option<String>,
    pub selected_anim: Option<String>,
    pub after_save: Option<Pending>,
    /// Set once the user chose to quit (e.g. Discard), so the close request is not intercepted again.
    pub quitting: bool,
    pub window_title: String,
    /// Files opened so far in the browser build (each gets its own virtual folder).
    pub opened_files: usize,
}

impl Default for UiState {
    fn default() -> Self {
        UiState {
            view_pages: Default::default(),
            left_tab: LeftTab::Widgets,
            right_tab: RightTab::Design,
            center_tab: CenterTab::Design,
            bottom_tab: BottomTab::Console,
            zoom: 1.0,
            pan: Vec2::ZERO,
            fit_pending: true,
            hover: None,
            drag: None,
            sim_active: false,
            style_part: "main".into(),
            style_states: vec![],
            inspect_style: None,
            collapsed: HashSet::new(),
            rename: None,
            tree_filter: String::new(),
            palette_filter: String::new(),
            clipboard: None,
            cmd_open: false,
            cmd_query: String::new(),
            cmd_index: 0,
            toasts: vec![],
            dialog: None,
            tree_drag: None,
            tree_drop: None,
            code_cache: None,
            code_file: 0,
            code_job: None,
            problems: (0, vec![]),
            thumbs: HashMap::new(),
            inline_edit: None,
            console: vec![],
            seen_log: 0,
            ai_pulse: -10.0,
            pending_scroll_to: None,
            last_autosave: 0.0,
            snap_lines: vec![],
            selected_asset: None,
            selected_anim: None,
            after_save: None,
            quitting: false,
            window_title: String::new(),
            opened_files: 0,
        }
    }
}

/// Things panels ask the application to do after the frame's UI pass.
#[derive(Clone, Debug)]
pub enum Action {
    NewProject,
    StarterProject,
    OpenDialog,
    OpenPath(PathBuf),
    /// A project file (or zip bundle) the browser build was handed: unpacked into a virtual folder, then opened.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    OpenBytes(String, Vec<u8>),
    /// An image or font the browser build was handed.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    ImportBytes(String, Vec<u8>),
    OpenExample(usize),
    Save,
    SaveAs,
    ExportCode,
    ExportScreenPng,
    Undo,
    Redo,
    Delete,
    Duplicate,
    Copy,
    Cut,
    Paste,
    ZoomIn,
    ZoomOut,
    ZoomFit,
    Zoom100,
    ToggleSim,
    ToggleBottom,
    ShowMcp,
    ShowShortcuts,
    ShowAbout,
    ShowSettings(SettingsTab),
    Validate,
    Quit,
    ToggleTheme,
    Toast(String, bool),
    NewScreen,
    CommandPalette,
    ImportAsset,
    SelectAll,
    BringFront,
    SendBack,
    MakeComponent(Id),
    ToggleMcp,
    AddFromPalette { kind: String, parent: Option<Id>, at: Option<(i32, i32)> },
    MakeTransparent(Id),
}

/// Everything a panel needs to draw itself and request changes.
pub struct Cx<'a> {
    pub s: &'a mut lvs_core::Session,
    pub ui: &'a mut UiState,
    pub pv: &'a mut crate::preview::Preview,
    pub set: &'a mut crate::settings::Settings,
    pub acts: &'a mut Vec<Action>,
    pub now: f64,
}

impl Cx<'_> {
    pub fn toast(&mut self, text: impl Into<String>) {
        self.acts.push(Action::Toast(text.into(), false));
    }
    pub fn toast_err(&mut self, text: impl Into<String>) {
        self.acts.push(Action::Toast(text.into(), true));
    }
}
