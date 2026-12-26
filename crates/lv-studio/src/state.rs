//! Editor UI state that is not part of the document.

use std::collections::{BTreeMap, HashMap, HashSet};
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

/// The result of the last successful export, kept so the Code view / status bar can show a
/// persistent banner after the toast has gone.
#[derive(Clone, Debug)]
pub struct ExportSummary {
    pub files: usize,
    /// Folder written on desktop; `None` for the browser download.
    pub dir: Option<PathBuf>,
    pub warnings: Vec<String>,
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
    /// A report of an earlier crash (desktop). `welcome`: show the welcome screen after it.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    CrashReport { path: PathBuf, text: String, welcome: bool },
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
    /// Build and open a new project from this form once unsaved changes are resolved.
    /// `form.confirmed` distinguishes "open the New project dialog" (after choosing New project)
    /// from "create this project now" (after confirming the dialog).
    NewProject(Box<NewProjectForm>),
    OpenExample(usize),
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
    /// True once the unsaved-changes question has been answered for this form.
    pub confirmed: bool,
    /// Board search text, kept in the form so it survives across frames.
    pub board_search: String,
}

impl NewProjectForm {
    pub fn for_board(name: &str, b: &'static lvs_core::boards::Board) -> NewProjectForm {
        NewProjectForm { name: name.into(), vendor: b.vendor, board: b.id, choices: lvs_core::boards::Choices::for_board(b), template: 0, dark: false, hw: None, confirmed: false, board_search: String::new() }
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
    /// Widget whose Style tab selector (`style_part`/`style_states`) is active; reset when it changes.
    pub style_widget: Option<Id>,
    /// Selector of the shared style editor's current block.
    pub shared_style_part: String,
    pub shared_style_states: Vec<String>,
    /// Shared style whose selector is active in `shared_style_part`/`shared_style_states`; reset when it changes.
    pub shared_style_name: Option<String>,
    pub inspect_style: Option<String>,
    pub collapsed: HashSet<Id>,
    /// Variables whose Home Assistant link editor is collapsed (session only; new ones start expanded).
    pub variables_collapsed: HashSet<Id>,
    /// In-progress variable name drafts, kept while a name is being edited (session only).
    pub variable_name_edits: BTreeMap<Id, String>,
    /// Tab view / tile view -> index of the page shown in the editor (follows the selection; not saved).
    pub view_pages: std::collections::BTreeMap<Id, usize>,
    pub rename: Option<(Id, String)>,
    pub tree_filter: String,
    pub palette_filter: String,
    /// Session-only search boxes for the Styles and Components library tabs.
    pub styles_filter: String,
    pub components_filter: String,
    /// The component being renamed in the library: its id, the text so far and whether the box has taken focus.
    pub component_rename: Option<(Id, String, bool)>,
    pub clipboard: Option<String>,
    pub cmd_open: bool,
    /// Request keyboard focus for the command palette once, on the first frame it opens.
    pub cmd_focus: bool,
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
    /// Last successful export (persistent feedback banner in the Code view and status bar).
    pub last_export: Option<ExportSummary>,
    /// Warnings from the last export, kept visible in the Problems panel/pill after the toast fades.
    pub export_warnings: Vec<String>,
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
    /// Theme export: include the project's shared styles (and the assets they use).
    pub theme_include_styles: bool,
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
            style_widget: None,
            shared_style_part: "main".into(),
            shared_style_states: vec![],
            shared_style_name: None,
            inspect_style: None,
            collapsed: HashSet::new(),
            variables_collapsed: HashSet::new(),
            variable_name_edits: BTreeMap::new(),
            rename: None,
            tree_filter: String::new(),
            palette_filter: String::new(),
            styles_filter: String::new(),
            components_filter: String::new(),
            component_rename: None,
            clipboard: None,
            cmd_open: false,
            cmd_focus: false,
            cmd_query: String::new(),
            cmd_index: 0,
            toasts: vec![],
            dialog: None,
            tree_drag: None,
            tree_drop: None,
            code_cache: None,
            code_file: 0,
            code_job: None,
            last_export: None,
            export_warnings: vec![],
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
            theme_include_styles: true,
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
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    ShowCrashReport,
    ShowSettings(SettingsTab),
    Validate,
    Quit,
    ToggleTheme,
    Toast(String, bool),
    NewScreen,
    /// Add the shared layer, or show it if the project has one.
    SharedLayer,
    CommandPalette,
    ImportAsset,
    ImportTheme,
    ExportTheme,
    ImportComponent,
    ExportComponent(String),
    /// A `.lvtheme` bundle the browser build was handed.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    ImportThemeFile(String, Vec<u8>),
    /// A `.lvcomp` bundle the browser build was handed.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    ImportComponentFile(String, Vec<u8>),
    SelectAll,
    BringFront,
    SendBack,
    MakeComponent(Id),
    ToggleMcp,
    AddFromPalette { kind: String, parent: Option<Id>, at: Option<(i32, i32)> },
    SetTransparent(Id, bool),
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
