//! The application shell: window layout, menus, shortcuts, actions and MCP wiring.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use eframe::egui::{self, Align, Align2, FontFamily, FontId, Key, KeyboardShortcut, Layout, Modifiers, RichText, Sense, Stroke, Ui, Vec2};

use lvs_core::session::Session;
use lvs_core::{codegen, ops, templates};
#[cfg(not(target_arch = "wasm32"))]
use lvs_mcp::{HttpHandle, McpServer};
use lvs_sim::SceneSpec;
#[cfg(not(target_arch = "wasm32"))]
use lvs_sim::Sim;

use crate::preview::{Key as PreviewKey, Preview};
use crate::settings::{self, Settings};
use crate::state::*;
use crate::theme::{self, pal};
use crate::{bottom, canvas, codeview, dialogs, edit, icons, inspector, library, outline, update};

/// The AI-agent server. The browser build has none (a page cannot listen for connections).
pub struct Mcp {
    #[cfg(not(target_arch = "wasm32"))]
    pub server: Option<Arc<McpServer>>,
    #[cfg(not(target_arch = "wasm32"))]
    pub http: Option<HttpHandle>,
    pub error: Option<String>,
}

impl Mcp {
    fn port(&self) -> Option<u16> {
        #[cfg(not(target_arch = "wasm32"))]
        return self.http.as_ref().map(|h| h.port);
        #[cfg(target_arch = "wasm32")]
        None
    }
}

/// The project shown at start-up: an example, not a document (named so, and not "modified": opening something
/// else must not ask whether to discard it).
fn example_project() -> lvs_core::Project {
    let mut p = templates::thermostat();
    p.name = "Thermostat example".into();
    p
}

pub struct App {
    session: Arc<Mutex<Session>>,
    ui: UiState,
    preview: Preview,
    set: Settings,
    mcp: Mcp,
    nonce: u32,
    dark_applied: Option<bool>,
    update: update::UpdateCheck,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, path: Option<PathBuf>) -> App {
        theme::install_fonts(&cc.egui_ctx);
        let set = Settings::load();
        let dark = set.prefers_dark(false);
        theme::apply(&cc.egui_ctx, dark);
        let path_given_flag = path.is_some();
        let mut session = match path.as_ref().map(|p| Session::open(p)) {
            Some(Ok(s)) => s,
            Some(Err(e)) => {
                eprintln!("{e}");
                Session::new(example_project())
            }
            None => Session::new(example_project()),
        };
        if let Some(p) = &path {
            let _ = p;
        }
        let first = session.project.screens.first().map(|s| s.id);
        if let Some(f) = first {
            session.select(f);
        }
        let session = Arc::new(Mutex::new(session));
        let preview = Preview::new(&cc.egui_ctx);
        let update = update::UpdateCheck::default();
        update.start(&cc.egui_ctx);
        let mut app = App { session, ui: UiState::default(), preview, set, mcp: Mcp { #[cfg(not(target_arch = "wasm32"))] server: None, #[cfg(not(target_arch = "wasm32"))] http: None, error: None }, nonce: 0, dark_applied: Some(dark), update };
        if let Some(p) = path {
            app.set.add_recent(&p);
        }
        #[cfg(not(target_arch = "wasm32"))]
        if app.set.mcp_enabled {
            app.start_mcp(&cc.egui_ctx);
        }
        #[cfg(target_arch = "wasm32")]
        crate::web::set_context(&cc.egui_ctx);
        app.ui.bottom_tab = BottomTab::Console;
        app.dev_hooks();
        #[cfg(not(target_arch = "wasm32"))]
        {
            if let Some(gl) = &cc.gl {
                use eframe::glow::HasContext;
                // SAFETY: reading a string from the context eframe just made current
                crate::crash::fact("graphics", unsafe { gl.get_parameter_string(eframe::glow::RENDERER) });
            }
            if app.ui.dialog.is_none() {
                if let Some((path, text)) = crate::crash::dir().and_then(|d| crate::crash::take_new(&d)) {
                    app.ui.dialog = Some(Dialog::CrashReport { path, text, welcome: !path_given_flag });
                }
            }
        }
        if path_given_flag { } else if app.ui.dialog.is_none() {
            app.ui.dialog = Some(Dialog::Welcome);
        }
        app
    }

    /// Environment switches used to script screenshots and automated checks.
    fn dev_hooks(&mut self) {
        let var = |n: &str| std::env::var(n).ok();
        let mut s = self.session.lock().unwrap();
        if let Some(name) = var("LVS_SELECT") {
            if let Some(id) = s.project.find_by_name(&name).map(|w| w.id) {
                s.select(id);
            }
        }
        if let Some(n) = var("LVS_SCREEN") {
            if let Some(id) = s.project.screen_by_name(&n).map(|w| w.id) {
                s.select(id);
            }
        }
        drop(s);
        match var("LVS_RIGHT").as_deref() {
            Some("style") => self.ui.right_tab = RightTab::Style,
            Some("events") => self.ui.right_tab = RightTab::Events,
            _ => {}
        }
        match var("LVS_LEFT").as_deref() {
            Some("assets") => self.ui.left_tab = LeftTab::Assets,
            Some("styles") => self.ui.left_tab = LeftTab::Styles,
            Some("data") => self.ui.left_tab = LeftTab::Data,
            Some("components") => self.ui.left_tab = LeftTab::Components,
            _ => {}
        }
        if let Some(n) = var("LVS_ANIM") {
            self.ui.selected_anim = Some(n);
        }
        if var("LVS_CENTER").as_deref() == Some("code") {
            self.ui.center_tab = CenterTab::Code;
        }
        if var("LVS_BOTTOM").is_some() {
            self.set.bottom_open = true;
        }
        if var("LVS_LIGHT").is_some() {
            self.set.dark_ui = Some(false);
        }
        match var("LVS_DIALOG").as_deref() {
            Some("mcp") => self.ui.dialog = Some(Dialog::Mcp),
            Some("new") => self.ui.dialog = Some(Dialog::NewProject(NewProjectForm::default())),
            Some("settings") => self.ui.dialog = Some(Dialog::ProjectSettings(SettingsTab::Display)),
            Some("new-custom") => self.ui.dialog = Some(Dialog::NewProject(NewProjectForm::for_board("My UI", &lvs_core::boards::BOARDS[0]))),
            Some("new-waveshare") => self.ui.dialog = Some(Dialog::NewProject(NewProjectForm::for_board("My UI", lvs_core::boards::board("waveshare-esp32-c6-lcd-1-3").expect("catalog board")))),
            // `LVS_DIALOG=new:<board id>` opens the New project screen on that catalog board
            Some(d) if d.starts_with("new:") => {
                if let Some(b) = lvs_core::boards::board(&d[4..]) {
                    self.ui.dialog = Some(Dialog::NewProject(NewProjectForm::for_board("My UI", b)));
                }
            }
            Some("hardware") => self.ui.dialog = Some(Dialog::ProjectSettings(SettingsTab::Hardware)),
            Some("export-settings") => self.ui.dialog = Some(Dialog::ProjectSettings(SettingsTab::Export)),
            Some("starter") => self.ui.dialog = Some(Dialog::StarterProject(StarterForm {
                framework: lvs_core::hw::Framework::EspIdf,
                board: "elecrow-crowpanel-advance-7".into(),
                parent: settings::documents_dir(),
                prompt: true,
            })),
            Some("shortcuts") => self.ui.dialog = Some(Dialog::Shortcuts),
            #[cfg(not(target_arch = "wasm32"))]
            Some("crash") => {
                if let Some((path, text)) = crate::crash::dir().and_then(|d| crate::crash::latest(&d)) {
                    self.ui.dialog = Some(Dialog::CrashReport { path, text, welcome: false });
                }
            }
            Some("language") => self.ui.dialog = Some(Dialog::ChooseLanguage("c".into())),
            // `LVS_DIALOG=starter:<board id>` offers the starter project of that catalog board
            Some(d) if d.starts_with("starter:") => {
                self.ui.dialog = Some(Dialog::StarterProject(StarterForm {
                    framework: lvs_core::hw::Framework::MicroPython,
                    board: d[8..].into(),
                    parent: settings::documents_dir(),
                    prompt: false,
                }));
            }
            _ => {}
        }
        if var("LVS_CMDK").is_some() {
            self.ui.cmd_open = true;
            self.ui.cmd_focus = true;
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn start_mcp(&mut self, ctx: &egui::Context) {
        self.stop_mcp();
        let c2 = ctx.clone();
        let mut server = McpServer::new(self.session.clone(), Sim::current_exe(), move || c2.request_repaint());
        server.source = "mcp".into();
        let server = Arc::new(server);
        let mut port = self.set.mcp_port;
        let mut last_err = None;
        for _ in 0..12 {
            match lvs_mcp::serve_http(server.clone(), port) {
                Ok(h) => {
                    self.mcp.http = Some(h);
                    self.mcp.error = None;
                    self.mcp.server = Some(server.clone());
                    self.set.mcp_port = port;
                    return;
                }
                Err(e) => {
                    last_err = Some(e);
                    port += 1;
                }
            }
        }
        self.mcp.error = last_err;
        self.mcp.server = None;
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn stop_mcp(&mut self) {
        if let Some(h) = self.mcp.http.take() {
            h.stop();
        }
        self.mcp.server = None;
    }
}

pub fn create_project(cx: &mut Cx, form: &NewProjectForm) {
    let Some(board) = lvs_core::boards::board(form.board) else { return };
    let (w, h) = if board.custom_size { (form.choices.width.max(16), form.choices.height.max(16)) } else { (board.width, board.height) };
    let mut p = match form.template {
        1 => templates::hello(&form.name, w, h),
        2 => {
            let mut p = templates::thermostat();
            p.name = form.name.clone();
            p
        }
        3 => {
            let mut p = templates::printer();
            p.name = form.name.clone();
            p
        }
        _ => templates::blank(&form.name, w, h),
    };
    // the examples are designed for their own display size; apply_board resizes the screens, the widgets keep their size
    lvs_core::boards::apply_board(&mut p, board, &form.choices);
    if form.template < 2 {
        p.theme.dark = form.dark;
    }
    cx.s.replace_project(p, None);
    cx.ui.fit_pending = true;
    cx.ui.collapsed.clear();
    cx.ui.view_pages.clear();
    cx.ui.last_export = None;
    cx.ui.export_warnings.clear();
    if let Some(f) = cx.s.project.screens.first().map(|s| s.id) {
        cx.s.select(f);
    }
    // a language chosen before is the one new projects start with
    if lvs_core::LANGUAGES.iter().any(|(id, _)| *id == cx.set.export_language) {
        let l = cx.set.export_language.clone();
        cx.s.project.export.set_language(&l);
    }
    // custom hardware: remember it in the project (its size is the project's size)
    if board.custom_size {
        if let Some(mut hw) = form.hw.clone() {
            hw.display.width = w;
            hw.display.height = h;
            cx.s.project.display.hw = Some(hw);
        }
    }
    // hardware with a starter project offers a ready-to-build project
    let offer = if board.custom_size {
        cx.s.project.display.hw.as_ref().map(|h| !lvs_core::board_project::available(h).is_empty()).unwrap_or(false)
    } else {
        board.hardware.is_some()
    };
    if offer {
        let id = if board.custom_size { "" } else { board.id };
        cx.ui.dialog = Some(Dialog::StarterProject(starter_form(cx, id, true)));
    }
}

fn starter_form(cx: &Cx, board: &str, prompt: bool) -> StarterForm {
    let last = std::path::PathBuf::from(&cx.set.last_starter_dir);
    let parent = if !cx.set.last_starter_dir.is_empty() && last.is_dir() { last } else { settings::documents_dir() };
    // the language the user works in (the project's, else the one they chose last) picks the framework offered first
    let wanted = if cx.s.project.export.language_chosen { cx.s.project.export.language.clone() } else { cx.set.export_language.clone() };
    let framework = lvs_core::board_project::target(board, &cx.s.project.display)
        .and_then(|t| {
            let avail = lvs_core::board_project::available(&t.hw);
            avail.iter().find(|f| f.language() == wanted).or(avail.first()).copied()
        })
        .unwrap_or(lvs_core::hw::Framework::EspIdf);
    StarterForm { framework, board: board.to_string(), parent, prompt }
}

/// Create the starter project on disk: the generated project, the project file and the exported UI.
pub fn create_starter(cx: &mut Cx, form: &StarterForm) {
    let Some(target) = lvs_core::board_project::target(&form.board, &cx.s.project.display) else { return cx.toast_err("No hardware description for this project") };
    match lvs_core::board_project::create_on_disk(cx.s, &target, form.framework, &form.parent) {
        #[cfg(target_arch = "wasm32")]
        Ok(c) => {
            // no disk in the browser: the project was built in the virtual folder, so download it as a zip
            let base = form.parent.clone();
            match lvs_core::vfs::zip_files(&base, &lvs_core::vfs::files_under(&c.dir)) {
                Ok(zip) => {
                    let name = format!("{}-{}.zip", lvs_core::board_project::slug(&cx.s.project.name), form.framework.label().to_lowercase().replace(' ', "-"));
                    crate::web::download(&name, &zip, "application/zip");
                    let _ = lvs_core::vfs::remove_dir_all(&c.dir);
                    cx.ui.console.push(format!("starter · {} project downloaded as {name}", form.framework.label()));
                    for w in &c.warnings {
                        cx.ui.console.push(format!("export · warning: {w}"));
                    }
                    cx.toast(format!("Downloaded {name}. Unzip it and open its README.md to get started."));
                }
                Err(e) => cx.toast_err(e),
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        Ok(c) => {
            cx.set.add_recent(&c.project_path);
            cx.set.last_starter_dir = form.parent.to_string_lossy().into_owned();
            cx.ui.console.push(format!("starter · created {} project in {}", form.framework.label(), c.dir.display()));
            cx.ui.console.push(format!("export · wrote {} files to {}", c.ui_files, c.ui_dir.display()));
            for w in &c.warnings {
                cx.ui.console.push(format!("export · warning: {w}"));
            }
            cx.toast(format!("Created the {} project in {}. Open its README.md to get started.", form.framework.label(), c.dir.display()));
        }
        Err(e) => cx.toast_err(e),
    }
}

/// Open a folder in the system file manager (desktop only).
#[cfg(not(target_arch = "wasm32"))]
pub fn open_folder(dir: &std::path::Path) {
    #[cfg(target_os = "macos")]
    let cmd = "open";
    #[cfg(target_os = "windows")]
    let cmd = "explorer";
    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    let cmd = "xdg-open";
    let _ = std::process::Command::new(cmd).arg(dir).spawn();
}

/// For every selected widget that sits inside a tab or tile of a tab view / tile view, remember
/// that page so the preview scrolls to it. Selecting the view itself goes back to its start page.
fn track_pages(s: &Session, ui: &mut UiState) {
    let mut chain = vec![];
    for &sel in &s.selection {
        let mut cur = sel;
        while let Some(par) = s.project.parent_of(cur) {
            if let Some(pw) = s.project.find(par) {
                if matches!(pw.kind.as_str(), "tabview" | "tileview") {
                    if let Some(i) = pw.children.iter().position(|c| c.id == cur) {
                        chain.push((par, Some(i)));
                    }
                }
            }
            cur = par;
        }
        if let Some(w) = s.project.find(sel) {
            if matches!(w.kind.as_str(), "tabview" | "tileview") {
                chain.push((sel, None));
            }
        }
    }
    for (tv, idx) in chain {
        match idx {
            Some(i) => {
                ui.view_pages.insert(tv, i);
            }
            None => {
                ui.view_pages.remove(&tv);
            }
        }
    }
    ui.view_pages.retain(|id, _| s.project.find(*id).is_some());
}

pub fn run_pending(cx: &mut Cx, p: Pending) {
    match p {
        Pending::Open(path) => open_path(cx, &path),
        Pending::Quit => cx.acts.push(Action::Quit),
        Pending::NewProject(mut form) => {
            if form.confirmed {
                create_project(cx, &form);
            } else {
                form.confirmed = true;
                cx.ui.dialog = Some(Dialog::NewProject(*form));
            }
        }
        Pending::OpenExample(i) => open_example(cx, i),
    }
}

fn open_example(cx: &mut Cx, i: usize) {
    match templates::example(i) {
        Ok(proj) => {
            // opened untitled so Save asks for a location and never touches the bundled file
            cx.s.replace_project(proj, None);
            cx.ui.fit_pending = true;
            cx.ui.collapsed.clear();
            cx.ui.view_pages.clear();
            cx.ui.thumbs.clear();
            cx.ui.last_export = None;
            cx.ui.export_warnings.clear();
            if let Some(f) = cx.s.project.screens.first().map(|s| s.id) {
                cx.s.select(f);
            }
        }
        Err(e) => cx.toast_err(e),
    }
}

fn open_path(cx: &mut Cx, path: &std::path::Path) {
    match Session::open(path) {
        Ok(new) => {
            let proj = new.project;
            cx.s.replace_project(proj, Some(path.to_path_buf()));
            cx.set.add_recent(path);
            cx.ui.fit_pending = true;
            cx.ui.collapsed.clear();
            cx.ui.view_pages.clear();
    cx.ui.view_pages.clear();
            cx.ui.thumbs.clear();
            cx.ui.last_export = None;
            cx.ui.export_warnings.clear();
            if let Some(f) = cx.s.project.screens.first().map(|s| s.id) {
                cx.s.select(f);
            }
        }
        Err(e) => cx.acts.push(Action::Toast(e, true)),
    }
}

impl eframe::App for App {
    // some platforms end the process without returning from `run_native`
    #[cfg(not(target_arch = "wasm32"))]
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        crate::crash::finish();
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        let dark = self.set.prefers_dark(ctx.input(|i| i.raw.system_theme == Some(egui::Theme::Dark)));
        if self.dark_applied != Some(dark) {
            theme::apply(&ctx, dark);
            self.dark_applied = Some(dark);
        }
        let session = self.session.clone();
        let mut guard = session.lock().unwrap_or_else(|e| e.into_inner());
        let mut acts: Vec<Action> = vec![];
        // files dropped on the page open like picked ones
        #[cfg(target_arch = "wasm32")]
        for f in ctx.input(|i| i.raw.dropped_files.clone()) {
            let name = f.path().file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            wasm_bindgen_futures::spawn_local(async move {
                if let Ok(bytes) = f.bytes_async().await {
                    crate::web::queue_file(&name, bytes);
                }
            });
        }
        #[cfg(target_arch = "wasm32")]
        for p in crate::web::take_picked() {
            acts.push(match p.what {
                crate::web::Pick::Project => Action::OpenBytes(p.name, p.bytes),
                crate::web::Pick::Assets => Action::ImportBytes(p.name, p.bytes),
                crate::web::Pick::Theme => Action::ImportThemeFile(p.name, p.bytes),
                crate::web::Pick::Component => Action::ImportComponentFile(p.name, p.bytes),
            });
        }

        // new agent activity -> console
        {
            let s = &mut *guard;
            if s.log.len() < self.ui.seen_log {
                self.ui.seen_log = 0;
            }
            for e in s.log[self.ui.seen_log..].iter() {
                self.ui.console.push(format!("{} · {}", if e.source == "mcp" { "AI" } else { &e.source }, e.message));
                #[cfg(not(target_arch = "wasm32"))]
                crate::crash::note(if e.source == "mcp" { "AI agent edit" } else { "edit by another source" });
                self.ui.ai_pulse = now;
            }
            self.ui.seen_log = s.log.len();
            if self.ui.console.len() > 400 {
                self.ui.console.drain(0..100);
            }
        }

        let mut cx = Cx { s: &mut *guard, ui: &mut self.ui, pv: &mut self.preview, set: &mut self.set, acts: &mut acts, now };
        let update_info = self.update.info();

        // keep the current screen valid
        if cx.s.current_screen.map(|c| cx.s.project.screen(c).is_none()).unwrap_or(true) {
            cx.s.current_screen = cx.s.project.screens.first().map(|s| s.id);
        }
        // validate every revision so the status bar is truthful even when the bottom dock is closed
        let rev = cx.s.revision;
        if cx.ui.problems.0 != rev {
            cx.ui.problems = (rev, lvs_core::validate::validate(&cx.s.project));
            #[cfg(not(target_arch = "wasm32"))]
            crate::crash::fact("project", project_size(&cx.s.project, rev));
        }

        shortcuts(&ctx, &mut cx);

        // ---- layout ---------------------------------------------------------------------------
        let mcp_state = (self.mcp.port(), self.mcp.error.clone());
        egui::Panel::top("menubar").exact_size(28.0).frame(egui::Frame::NONE.fill(pal(ui).bg_app).inner_margin(egui::Margin { left: 8, right: 8, top: 3, bottom: 0 })).show(ui, |ui| {
            menu_bar(ui, &mut cx);
        });
        egui::Panel::top("toolbar").exact_size(40.0).frame(egui::Frame::NONE.fill(pal(ui).bg_panel).inner_margin(egui::Margin::symmetric(8, 0))).show(ui, |ui| {
            toolbar(ui, &mut cx, update_info.as_ref());
        });
        egui::Panel::bottom("status").exact_size(24.0).frame(egui::Frame::NONE.fill(pal(ui).bg_app).inner_margin(egui::Margin::symmetric(10, 0)).stroke(Stroke::new(1.0, pal(ui).border))).show(ui, |ui| {
            status_bar(ui, &mut cx, &mcp_state);
        });
        if cx.set.bottom_open {
            egui::Panel::bottom("dock").resizable(true).default_size(170.0).min_size(90.0).max_size(500.0).frame(egui::Frame::NONE.fill(pal(ui).bg_panel).stroke(Stroke::new(1.0, pal(ui).border))).show(ui, |ui| {
                bottom::show(ui, &mut cx);
            });
        }
        let left_w = cx.set.left_width;
        egui::Panel::left("left").resizable(true).default_size(left_w).size_range(220.0..=420.0).frame(egui::Frame::NONE.fill(pal(ui).bg_panel).stroke(Stroke::new(1.0, pal(ui).border))).show(ui, |ui| {
            cx.set.left_width = ui.available_width();
            egui::Panel::bottom("left-lib").resizable(true).default_size(330.0).size_range(160.0..=700.0).frame(egui::Frame::NONE.fill(pal(ui).bg_panel)).show(ui, |ui| {
                library::show(ui, &mut cx);
            });
            panel_title(ui, "Hierarchy", icons::LAYERS);
            outline::show(ui, &mut cx);
        });
        let right_w = cx.set.right_width;
        egui::Panel::right("right").resizable(true).default_size(right_w).size_range(280.0..=480.0).frame(egui::Frame::NONE.fill(pal(ui).bg_panel).stroke(Stroke::new(1.0, pal(ui).border))).show(ui, |ui| {
            cx.set.right_width = ui.available_width();
            inspector::show(ui, &mut cx);
        });
        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(pal(ui).bg_canvas)).show(ui, |ui| {
            center_tabs(ui, &mut cx);
            match cx.ui.center_tab {
                CenterTab::Design => canvas::show(ui, &mut cx),
                CenterTab::Code => codeview::show(ui, &mut cx),
            }
        });

        if cx.ui.cmd_open {
            command_palette(&ctx, &mut cx);
        }
        dialogs::show(&ctx, &mut cx, &mcp_state);
        toasts(&ctx, &mut cx);

        // ---- change tracking + preview --------------------------------------------------------
        let interacting = ctx.input(|i| i.pointer.any_down());
        cx.s.sync(interacting);
        if !cx.ui.sim_active {
            let screen = cx.s.current_screen.unwrap_or(0);
            // keep the tab / tile that holds the selection in view
            track_pages(cx.s, cx.ui);
            let view = {
                use std::hash::{Hash, Hasher};
                let mut h = std::collections::hash_map::DefaultHasher::new();
                cx.ui.view_pages.hash(&mut h);
                h.finish()
            };
            let key = PreviewKey { revision: cx.s.revision, screen, nonce: self.nonce, view };
            let (project, dir) = (&cx.s.project, cx.s.project_dir());
            let cur = cx.s.current_screen;
            let pages = &cx.ui.view_pages;
            cx.pv.want(key, || {
                if pages.is_empty() {
                    SceneSpec::from_project(project, dir.as_deref(), cur, false)
                } else {
                    let mut p = project.clone();
                    for (tv, idx) in pages {
                        if let Some(w) = p.find_mut(*tv) {
                            let key = if w.kind == "tileview" { "active_tile" } else { "active_tab" };
                            w.props.insert(key.into(), serde_json::json!(*idx));
                        }
                    }
                    SceneSpec::from_project(&p, dir.as_deref(), cur, false)
                }
            });
        }
        let zoom = cx.ui.zoom;
        cx.pv.poll(&ctx, zoom < 1.0 || (zoom - zoom.round()).abs() > 0.01);
        // simulator messages: user handler calls and errors go to the console, errors also pop up
        let sim_logs = std::mem::take(&mut cx.pv.new_logs);
        let mut first_error: Option<String> = None;
        for l in sim_logs {
            if let Some(e) = l.strip_prefix("error: ") {
                cx.ui.console.push(format!("sim · error: {e}"));
                first_error.get_or_insert_with(|| e.to_string());
            } else if let Some(c) = l.strip_prefix("call ") {
                cx.ui.console.push(format!("sim · called {c}"));
            } else {
                cx.ui.console.push(format!("sim · {l}"));
            }
        }
        if cx.ui.console.len() > 500 {
            cx.ui.console.drain(0..100);
        }
        if let Some(e) = first_error {
            cx.toast_err(format!("Simulator: {e} (see Console)"));
            cx.set.bottom_open = true;
            cx.ui.bottom_tab = BottomTab::Console;
        }

        #[cfg(target_arch = "wasm32")]
        crate::web::set_unsaved(cx.s.dirty);
        // window title
        let title = format!("{}{} — LV Studio", cx.s.project.name, if cx.s.dirty { " •" } else { "" });
        if title != cx.ui.window_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            cx.ui.window_title = title;
        }
        // close request
        if ctx.input(|i| i.viewport().close_requested()) && cx.s.dirty && !cx.ui.quitting && cx.ui.dialog.is_none() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            cx.ui.dialog = Some(Dialog::ConfirmDiscard(Box::new(Pending::Quit)));
        }
        // periodic recovery snapshot
        if cx.s.dirty && now - cx.ui.last_autosave > cx.set.autosave_secs.max(10) as f64 {
            cx.ui.last_autosave = now;
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(p) = settings::recovery_path() {
                if let Some(d) = p.parent() {
                    let _ = std::fs::create_dir_all(d);
                }
                let _ = std::fs::write(p, cx.s.project.to_json());
            }
            #[cfg(target_arch = "wasm32")]
            crate::web::local_set(settings::RECOVERY_KEY, &cx.s.project.to_json());
        }

        // ---- actions ---------------------------------------------------------------------------
        let mut quit = false;
        let mut toggle_mcp = false;
        while !acts.is_empty() {
            let batch: Vec<Action> = std::mem::take(&mut acts);
            let mut cx = Cx { s: &mut *guard, ui: &mut self.ui, pv: &mut self.preview, set: &mut self.set, acts: &mut acts, now };
            for a in batch {
                #[cfg(not(target_arch = "wasm32"))]
                if !matches!(a, Action::Toast(..)) {
                    crate::crash::note(&action_name(&a));
                }
                match a {
                    Action::Quit => quit = true,
                    Action::ToggleMcp => toggle_mcp = true,
                    other => process(&ctx, &mut cx, other),
                }
            }
        }
        drop(guard);
        #[cfg(not(target_arch = "wasm32"))]
        if toggle_mcp {
            if self.set.mcp_enabled {
                self.start_mcp(&ctx);
            } else {
                self.stop_mcp();
            }
            self.set.save();
        }
        #[cfg(target_arch = "wasm32")]
        let _ = toggle_mcp;
        if quit {
            self.ui.quitting = true;
            self.set.save();
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if self.preview.pending || self.ui.toasts.iter().any(|t| now - t.born < 5.0) || now - self.ui.ai_pulse < 2.0 {
            ctx.request_repaint_after(std::time::Duration::from_millis(60));
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Actions
// ---------------------------------------------------------------------------------------------

/// What a crash report calls an action: its name, never its arguments (they can hold paths and project contents).
#[cfg(not(target_arch = "wasm32"))]
fn action_name(a: &Action) -> String {
    match a {
        Action::AddFromPalette { kind, .. } => format!("AddFromPalette {kind}"),
        _ => format!("{a:?}").chars().take_while(|c| c.is_ascii_alphanumeric()).collect(),
    }
}

/// How big the open project is (for crash reports).
#[cfg(not(target_arch = "wasm32"))]
fn project_size(p: &lvs_core::Project, revision: u64) -> String {
    let mut widgets = 0;
    for s in &p.screens {
        s.walk(&mut |_, _| widgets += 1);
    }
    format!("{}x{}, {} screens, {widgets} widgets, {} assets, revision {revision}", p.display.width, p.display.height, p.screens.len(), p.assets.len())
}

fn process(ctx: &egui::Context, cx: &mut Cx, a: Action) {
    match a {
        Action::NewProject => {
            let form = NewProjectForm { name: "My UI".into(), ..Default::default() };
            if cx.s.dirty && cx.ui.after_save.is_none() {
                cx.ui.dialog = Some(Dialog::ConfirmDiscard(Box::new(Pending::NewProject(Box::new(form)))));
            } else {
                cx.ui.dialog = Some(Dialog::NewProject(form));
            }
        }
        Action::StarterProject => {
            // the project's own hardware, else its catalog board, else the first board that has a starter project
            let id = if cx.s.project.display.hw.is_some() {
                Some(String::new())
            } else {
                let cur = lvs_core::boards::board(&cx.s.project.display.board).filter(|b| b.hardware.is_some());
                cur.or_else(|| lvs_core::boards::with_templates().next()).map(|b| b.id.to_string())
            };
            if let Some(id) = id {
                cx.ui.dialog = Some(Dialog::StarterProject(starter_form(cx, &id, false)));
            }
        }
        #[cfg(target_arch = "wasm32")]
        Action::OpenDialog => crate::web::pick(crate::web::Pick::Project, ".lvstudio,.json,.zip", false),
        #[cfg(not(target_arch = "wasm32"))]
        Action::OpenDialog => {
            if let Some(path) = rfd::FileDialog::new().add_filter("LV Studio project", &["lvstudio", "json"]).pick_file() {
                if cx.s.dirty {
                    cx.ui.dialog = Some(Dialog::ConfirmDiscard(Box::new(Pending::Open(path))));
                } else {
                    open_path(cx, &path);
                }
            }
        }
        Action::OpenBytes(name, bytes) => {
            if matches!(cx.ui.dialog, Some(Dialog::Welcome)) {
                cx.ui.dialog = None;
            }
            // every opened file gets its own virtual folder, so cancelling the "discard changes?" question loses nothing
            let dir = std::path::PathBuf::from(format!("/open/{}", cx.ui.opened_files));
            cx.ui.opened_files += 1;
            match lvs_core::vfs::unpack_project(&dir, &name, &bytes) {
                Ok(path) => process(ctx, cx, Action::OpenPath(path)),
                Err(e) => cx.toast_err(e),
            }
        }
        Action::ImportBytes(name, bytes) => {
            let dir = cx.s.project_dir().unwrap_or_else(|| std::path::PathBuf::from(lvs_core::vfs::WEB_PROJECT_DIR)).join("assets");
            let file = dir.join(std::path::Path::new(&name).file_name().unwrap_or_default());
            match lvs_core::vfs::write(&file, &bytes) {
                Ok(_) => import_asset(cx, &file),
                Err(e) => cx.toast_err(e.to_string()),
            }
        }
        Action::OpenExample(i) => {
            if cx.s.dirty && cx.ui.after_save.is_none() {
                cx.ui.dialog = Some(Dialog::ConfirmDiscard(Box::new(Pending::OpenExample(i))));
            } else {
                open_example(cx, i);
            }
        }
        Action::OpenPath(path) => {
            if cx.s.dirty && cx.ui.after_save.is_none() {
                cx.ui.dialog = Some(Dialog::ConfirmDiscard(Box::new(Pending::Open(path))));
            } else {
                open_path(cx, &path);
            }
        }
        #[cfg(target_arch = "wasm32")]
        Action::Save | Action::SaveAs => web_save(cx),
        #[cfg(not(target_arch = "wasm32"))]
        Action::Save => {
            if cx.s.path.is_none() {
                process(ctx, cx, Action::SaveAs);
            } else {
                match cx.s.save() {
                    Ok(p) => {
                        crate::crash::note("saved");
                        cx.set.add_recent(&p);
                        cx.toast(format!("Saved {}", p.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default()));
                        if let Some(pending) = cx.ui.after_save.take() {
                            run_pending(cx, pending);
                        }
                    }
                    Err(e) => cx.toast_err(e),
                }
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        Action::SaveAs => {
            let name = format!("{}.lvstudio", ops::sanitize_name(&cx.s.project.name));
            if let Some(path) = rfd::FileDialog::new().set_file_name(name).add_filter("LV Studio project", &["lvstudio"]).save_file() {
                let path = if path.extension().is_none() { path.with_extension("lvstudio") } else { path };
                // keep asset paths working: copy assets next to the new file
                relocate_assets(cx, &path);
                match cx.s.save_as(&path) {
                    Ok(_) => {
                        crate::crash::note("saved");
                        cx.set.add_recent(&path);
                        cx.toast(format!("Saved {}", path.display()));
                        if let Some(pending) = cx.ui.after_save.take() {
                            run_pending(cx, pending);
                        }
                    }
                    Err(e) => cx.toast_err(e),
                }
            } else {
                cx.ui.after_save = None;
            }
        }
        Action::ExportCode if ask_export_language(cx) => {}
        #[cfg(target_arch = "wasm32")]
        Action::ExportCode => web_export(cx),
        #[cfg(not(target_arch = "wasm32"))]
        Action::ExportCode => {
            // The folder is a project setting: ask only the first time (or when it cannot be resolved), then remember it.
            let base = cx.s.project_dir();
            let dir = match cx.s.project.export.resolved_dir(base.as_deref()).filter(|_| !cx.s.project.export.out_dir.trim().is_empty()) {
                Some(d) => d,
                None => match dialogs::pick_export_dir(base.as_deref(), &cx.s.project.export.out_dir) {
                    Some(d) => {
                        cx.s.project.export.out_dir = lvs_core::model::ExportCfg::store_dir(&d, base.as_deref());
                        d
                    }
                    None => return,
                },
            };
            match codegen::generate(&cx.s.project, base.as_deref()) {
                Ok((mut files, mut warnings)) => {
                    warnings.extend(lvs_core::esphome::adopt_old_layout(&mut files, &dir));
                    match codegen::write_files(&files, &dir) {
                        Ok(written) => {
                            lvs_core::esphome::keep_device_name(&mut cx.s.project);
                            cx.ui.console.push(format!("export · wrote {} files to {}", written.len(), dir.display()));
                            for w in &warnings {
                                cx.ui.console.push(format!("export · warning: {w}"));
                            }
                            cx.ui.last_export = Some(ExportSummary { files: written.len(), dir: Some(dir.clone()), warnings: warnings.clone() });
                            cx.ui.export_warnings = warnings.clone();
                            cx.toast(format!("Exported {} files to {}", written.len(), dir.display()));
                        }
                        Err(e) => cx.toast_err(e),
                    }
                }
                Err(e) => cx.toast_err(e),
            }
        }
        #[cfg(target_arch = "wasm32")]
        Action::ExportScreenPng => {
            if let Some(f) = cx.pv.frame.clone() {
                let name = format!("{}.png", cx.s.current_screen.and_then(|i| cx.s.project.screen(i)).map(|s| s.name.clone()).unwrap_or_else(|| "screen".into()));
                crate::web::download(&name, &f.to_png(), "image/png");
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        Action::ExportScreenPng => {
            if let Some(f) = cx.pv.frame.clone() {
                let name = format!("{}.png", cx.s.current_screen.and_then(|i| cx.s.project.screen(i)).map(|s| s.name.clone()).unwrap_or_else(|| "screen".into()));
                if let Some(path) = rfd::FileDialog::new().set_file_name(name).add_filter("PNG image", &["png"]).save_file() {
                    match std::fs::write(&path, f.to_png()) {
                        Ok(_) => cx.toast(format!("Saved {}", path.display())),
                        Err(e) => cx.toast_err(e.to_string()),
                    }
                }
            }
        }
        Action::Undo => {
            if let Some(l) = cx.s.undo() {
                cx.toast(format!("Undo: {l}"));
            }
        }
        Action::Redo => {
            if let Some(l) = cx.s.redo() {
                cx.toast(format!("Redo: {l}"));
            }
        }
        Action::Delete => edit::delete_selection(cx),
        Action::Duplicate => edit::duplicate_selection(cx),
        // also onto the system clipboard, so Ctrl/⌘ V has something to deliver (and another window can paste it)
        Action::Copy | Action::Cut => {
            let taken = if matches!(a, Action::Cut) { edit::cut_selection(cx) } else { edit::copy_selection(cx) };
            if taken {
                if let Some(json) = &cx.ui.clipboard {
                    ctx.copy_text(json.clone());
                }
            }
        }
        Action::Paste => edit::paste(cx),
        Action::BringFront => edit::bring_front(cx, true),
        Action::SendBack => edit::bring_front(cx, false),
        Action::SelectAll => {
            if let Some(cs) = cx.s.current_screen {
                if let Some(s) = cx.s.project.find(cs) {
                    cx.s.selection = s.children.iter().map(|c| c.id).collect();
                }
            }
        }
        Action::ZoomIn => cx.ui.zoom = (cx.ui.zoom * 1.25).min(16.0),
        Action::ZoomOut => cx.ui.zoom = (cx.ui.zoom / 1.25).max(0.1),
        Action::ZoomFit => cx.ui.fit_pending = true,
        Action::Zoom100 => {
            cx.ui.zoom = 1.0;
            cx.ui.pan = Vec2::ZERO;
        }
        Action::ToggleSim => toggle_sim(cx),
        Action::ToggleBottom => cx.set.bottom_open = !cx.set.bottom_open,
        Action::ShowMcp => cx.ui.dialog = Some(Dialog::Mcp),
        Action::ShowShortcuts => cx.ui.dialog = Some(Dialog::Shortcuts),
        Action::ShowCrashReport => {
            #[cfg(not(target_arch = "wasm32"))]
            if let Some((path, text)) = crate::crash::dir().and_then(|d| crate::crash::latest(&d)) {
                cx.ui.dialog = Some(Dialog::CrashReport { path, text, welcome: false });
            }
        }
        Action::ShowAbout => cx.ui.dialog = Some(Dialog::About),
        Action::ShowSettings(t) => cx.ui.dialog = Some(Dialog::ProjectSettings(t)),
        Action::Validate => {
            cx.set.bottom_open = true;
            cx.ui.bottom_tab = BottomTab::Problems;
        }
        Action::Quit | Action::ToggleMcp => {}
        Action::ToggleTheme => {
            cx.set.dark_ui = Some(!ctx.global_style().visuals.dark_mode);
            cx.set.save();
        }
        Action::Toast(t, err) => {
            if !t.is_empty() {
                cx.ui.toasts.push(Toast { text: t, error: err, born: cx.now });
            }
        }
        Action::NewScreen => edit::add_screen(cx),
        Action::SharedLayer => edit::shared_layer(cx),
        Action::CommandPalette => {
            if matches!(cx.ui.dialog, Some(Dialog::Welcome)) {
                cx.ui.dialog = None;
            }
            cx.ui.cmd_open = true;
            cx.ui.cmd_focus = true;
            cx.ui.cmd_query.clear();
            cx.ui.cmd_index = 0;
        }
        Action::SetTransparent(id, on) => {
            cx.s.label_next_edit(if on { "Make transparent" } else { "Remove transparency" });
            let change = if on { ops::make_transparent } else { ops::remove_transparency };
            if let Err(e) = change(&mut cx.s.project, id) {
                cx.toast_err(e);
            }
        }
        #[cfg(target_arch = "wasm32")]
        Action::ImportAsset => crate::web::pick(crate::web::Pick::Assets, ".png,.jpg,.jpeg,.bmp,.gif,.webp,.ttf,.otf", true),
        #[cfg(not(target_arch = "wasm32"))]
        Action::ImportAsset => {
            let files = rfd::FileDialog::new().add_filter("Images and fonts", &["png", "jpg", "jpeg", "bmp", "gif", "webp", "ttf", "otf"]).pick_files();
            if let Some(files) = files {
                for f in files {
                    import_asset(cx, &f);
                }
            }
        }
        Action::MakeComponent(id) => {
            let name = ops::unique_name(&cx.s.project, "component");
            cx.s.label_next_edit("Make component");
            match ops::make_component(&mut cx.s.project, id, &name) {
                Ok(_) => {
                    cx.ui.left_tab = LeftTab::Components;
                    cx.toast(format!("Created component “{name}”"));
                }
                Err(e) => cx.toast_err(e),
            }
        }
        Action::AddFromPalette { kind, parent, at } => edit::add_from_palette(cx, &kind, parent, at),
        #[cfg(target_arch = "wasm32")]
        Action::ImportTheme => crate::web::pick(crate::web::Pick::Theme, ".lvtheme", false),
        #[cfg(not(target_arch = "wasm32"))]
        Action::ImportTheme => {
            if let Some(path) = rfd::FileDialog::new().add_filter("LV Studio theme", &["lvtheme"]).pick_file() {
                let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                match lvs_core::vfs::read(&path) {
                    Ok(bytes) => import_theme_bytes(cx, &name, bytes),
                    Err(e) => cx.toast_err(format!("{}: {e}", path.display())),
                }
            }
        }
        Action::ImportThemeFile(name, bytes) => import_theme_bytes(cx, &name, bytes),
        Action::ExportTheme => export_theme_file(cx),
        #[cfg(target_arch = "wasm32")]
        Action::ImportComponent => crate::web::pick(crate::web::Pick::Component, ".lvcomp", false),
        #[cfg(not(target_arch = "wasm32"))]
        Action::ImportComponent => {
            if let Some(path) = rfd::FileDialog::new().add_filter("LV Studio component", &["lvcomp"]).pick_file() {
                let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                match lvs_core::vfs::read(&path) {
                    Ok(bytes) => import_component_bytes(cx, &name, bytes),
                    Err(e) => cx.toast_err(format!("{}: {e}", path.display())),
                }
            }
        }
        Action::ImportComponentFile(name, bytes) => import_component_bytes(cx, &name, bytes),
        Action::ExportComponent(name) => export_component_file(cx, &name),
    }
}

/// Browser "Save": write the project into its virtual folder, then download it (a zip when it has assets).
#[cfg(target_arch = "wasm32")]
fn web_save(cx: &mut Cx) {
    let dir = cx.s.project_dir().unwrap_or_else(|| PathBuf::from(lvs_core::vfs::WEB_PROJECT_DIR));
    let path = cx.s.path.clone().unwrap_or_else(|| dir.join(format!("{}.lvstudio", ops::sanitize_name(&cx.s.project.name))));
    if let Err(e) = cx.s.save_as(&path) {
        return cx.toast_err(e);
    }
    let assets: Vec<String> = cx.s.project.assets.iter().map(|a| a.path.clone()).collect();
    match lvs_core::vfs::bundle_project(&dir, &cx.s.project.name, &cx.s.project.to_json(), &assets) {
        Ok((name, bytes)) => {
            crate::web::download(&name, &bytes, if name.ends_with(".zip") { "application/zip" } else { "application/json" });
            crate::web::local_remove(settings::RECOVERY_KEY);
            cx.toast(format!("Downloaded {name}"));
            if let Some(pending) = cx.ui.after_save.take() {
                run_pending(cx, pending);
            }
        }
        Err(e) => cx.toast_err(e),
    }
}

/// The first time a project is exported, ask what it should produce (C, MicroPython, CircuitPython or ESPHome). The
/// answer is stored in the project and remembered as the editor's default for new projects. Returns true when the
/// question was opened: the export continues from the dialog.
fn ask_export_language(cx: &mut Cx) -> bool {
    if !cx.s.project.export.needs_language_choice() {
        return false;
    }
    let remembered = cx.set.export_language.clone();
    let start = if lvs_core::LANGUAGES.iter().any(|(id, _)| *id == remembered) { remembered } else { "c".to_string() };
    cx.ui.dialog = Some(Dialog::ChooseLanguage(start));
    true
}

/// Browser "Export code": generate the files and download them as one zip.
#[cfg(target_arch = "wasm32")]
fn web_export(cx: &mut Cx) {
    let base = cx.s.project_dir();
    match codegen::generate(&cx.s.project, base.as_deref()) {
        Ok((files, warnings)) => {
            let list: Vec<(PathBuf, Vec<u8>)> = files.iter().map(|f| (PathBuf::from(&f.path), f.content.clone())).collect();
            match lvs_core::vfs::zip_files(std::path::Path::new(""), &list) {
                Ok(zip) => {
                    lvs_core::esphome::keep_device_name(&mut cx.s.project);
                    let name = format!("{}-ui.zip", ops::sanitize_name(&cx.s.project.name));
                    crate::web::download(&name, &zip, "application/zip");
                    cx.ui.console.push(format!("export · {} files in {name}", list.len()));
                    for w in &warnings {
                        cx.ui.console.push(format!("export · warning: {w}"));
                    }
                    cx.ui.last_export = Some(ExportSummary { files: list.len(), dir: None, warnings: warnings.clone() });
                    cx.ui.export_warnings = warnings.clone();
                    cx.toast(format!("Downloaded {name} ({} files)", list.len()));
                }
                Err(e) => cx.toast_err(e),
            }
        }
        Err(e) => cx.toast_err(e),
    }
}

#[cfg(not(target_arch = "wasm32"))]
/// Before saving to `new_file`, copy every asset into `<dir>/assets` and make its path relative.
fn relocate_assets(cx: &mut Cx, new_file: &std::path::Path) {
    let Some(new_dir) = new_file.parent() else { return };
    let old_dir = cx.s.project_dir();
    let failed = lvs_core::assets::relocate(&mut cx.s.project, old_dir.as_deref(), new_dir);
    if !failed.is_empty() {
        cx.toast_err(format!("Could not copy asset{}: {}", if failed.len() == 1 { "" } else { "s" }, failed.join(", ")));
    }
}

fn import_asset(cx: &mut Cx, f: &std::path::Path) {
    let kind = lvs_core::assets::kind_for_path(f);
    let stem = f.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "asset".into());
    let mut name = ops::sanitize_name(&stem);
    let mut i = 2;
    while cx.s.project.asset(&name).is_some() {
        name = format!("{}{}", ops::sanitize_name(&stem), i);
        i += 1;
    }
    // copy next to the project when it has a file, otherwise reference the original
    let mut stored = f.to_string_lossy().to_string();
    if let Some(dir) = cx.s.project_dir() {
        let target_dir = dir.join("assets");
        if std::fs::create_dir_all(&target_dir).is_ok() {
            let target = target_dir.join(f.file_name().unwrap_or_default());
            if target != f && std::fs::copy(f, &target).is_ok() {
                stored = format!("assets/{}", target.file_name().unwrap().to_string_lossy());
            } else if target == f {
                stored = format!("assets/{}", target.file_name().unwrap().to_string_lossy());
            }
        }
    }
    let id = cx.s.project.alloc_id();
    cx.s.project.assets.push(lvs_core::Asset::new(id, &name, kind, &stored, "auto"));
    cx.ui.selected_asset = Some(name.clone());
    cx.ui.left_tab = LeftTab::Assets;
    cx.toast(format!("Imported {name}"));
}

fn renames_note(list: &[lvs_core::transfer::OldNew]) -> String {
    if list.is_empty() {
        String::new()
    } else {
        format!(" (renamed: {})", list.iter().map(|r| format!("{} → {}", r.old, r.new)).collect::<Vec<_>>().join(", "))
    }
}

fn summary_counts(parts: &mut Vec<String>, label: &str, added: usize, reused: usize, renamed: &[lvs_core::transfer::OldNew]) {
    if added > 0 {
        parts.push(format!("{added} {label}{} added{}", if added == 1 { "" } else { "s" }, renames_note(renamed)));
    } else if !renamed.is_empty() {
        parts.push(format!("{label}s renamed{}", renames_note(renamed)));
    }
    if reused > 0 {
        parts.push(format!("{reused} {label}{} reused", if reused == 1 { "" } else { "s" }));
    }
}

fn theme_import_toast(s: &lvs_core::transfer::ImportSummary) -> String {
    let mut parts = vec![];
    summary_counts(&mut parts, "style", s.styles_added, s.styles_reused, &s.styles_renamed);
    summary_counts(&mut parts, "asset", s.assets_added, s.assets_reused, &s.assets_renamed);
    let name = if s.theme_name.is_empty() { "theme".to_string() } else { format!("theme “{}”", s.theme_name) };
    if parts.is_empty() {
        format!("Imported {name}")
    } else {
        format!("Imported {name}: {}", parts.join(", "))
    }
}

fn component_import_toast(s: &lvs_core::transfer::ImportSummary) -> String {
    let mut parts = vec![format!("{} widget{}", s.widgets, if s.widgets == 1 { "" } else { "s" })];
    summary_counts(&mut parts, "style", s.styles_added, s.styles_reused, &s.styles_renamed);
    summary_counts(&mut parts, "variable", s.variables_added, s.variables_reused, &s.variables_renamed);
    summary_counts(&mut parts, "animation", s.animations_added, s.animations_reused, &s.animations_renamed);
    summary_counts(&mut parts, "asset", s.assets_added, s.assets_reused, &s.assets_renamed);
    format!("Imported component “{}”: {}", s.component_name, parts.join(", "))
}

fn push_import_warnings(cx: &mut Cx, label: &str, warnings: &[String]) {
    for w in warnings {
        cx.ui.console.push(format!("{label} · warning: {w}"));
    }
}

fn import_toast_with_warnings(mut text: String, warnings: &[String]) -> String {
    if !warnings.is_empty() {
        text.push_str(&format!(
            " ({} warning{} — see console)",
            warnings.len(),
            if warnings.len() == 1 { "" } else { "s" }
        ));
    }
    text
}

fn import_theme_bytes(cx: &mut Cx, name: &str, bytes: Vec<u8>) {
    let text = match String::from_utf8(bytes) {
        Ok(t) => t,
        Err(_) => return cx.toast_err(format!("{name} is not a UTF-8 theme bundle")),
    };
    let bundle = match lvs_core::transfer::parse_theme_bundle(&text) {
        Ok(b) => b,
        Err(e) => return cx.toast_err(e),
    };
    let dir = cx.s.project_dir();
    match cx.s.edit("Import theme", |p| lvs_core::transfer::import_theme(p, &bundle, dir.as_deref())) {
        Ok(summary) => {
            cx.ui.thumbs.clear();
            push_import_warnings(cx, "theme import", &summary.warnings);
            let text = import_toast_with_warnings(theme_import_toast(&summary), &summary.warnings);
            cx.toast(text);
        }
        Err(e) => cx.toast_err(e),
    }
}

fn export_theme_file(cx: &mut Cx) {
    let base = cx.s.project_dir();
    let include_styles = cx.ui.theme_include_styles;
    let bundle = match lvs_core::transfer::export_theme_in(&cx.s.project, base.as_deref(), include_styles) {
        Ok(b) => b,
        Err(e) => return cx.toast_err(e),
    };
    let json = match bundle.to_json() {
        Ok(j) => j,
        Err(e) => return cx.toast_err(e),
    };
    let filename = format!("{}-theme.{}", ops::sanitize_name(&lvs_core::transfer::bundle_theme_name(&cx.s.project)), lvs_core::transfer::THEME_EXTENSION);
    #[cfg(target_arch = "wasm32")]
    {
        crate::web::download(&filename, json.as_bytes(), "application/json");
        cx.toast(format!("Downloaded {filename}"));
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        if let Some(path) = rfd::FileDialog::new().add_filter("LV Studio theme", &["lvtheme"]).set_file_name(&filename).save_file() {
            let path = if path.extension().is_none() { path.with_extension(lvs_core::transfer::THEME_EXTENSION) } else { path };
            match lvs_core::vfs::write(&path, json.as_bytes()) {
                Ok(_) => cx.toast(format!("Exported theme to {}", path.display())),
                Err(e) => cx.toast_err(format!("{}: {e}", path.display())),
            }
        }
    }
}

fn import_component_bytes(cx: &mut Cx, name: &str, bytes: Vec<u8>) {
    let text = match String::from_utf8(bytes) {
        Ok(t) => t,
        Err(_) => return cx.toast_err(format!("{name} is not a UTF-8 component bundle")),
    };
    let bundle = match lvs_core::transfer::parse_component_bundle(&text) {
        Ok(b) => b,
        Err(e) => return cx.toast_err(e),
    };
    let dir = cx.s.project_dir();
    match cx.s.edit("Import component", |p| lvs_core::transfer::import_component(p, &bundle, dir.as_deref())) {
        Ok(summary) => {
            cx.ui.thumbs.clear();
            cx.ui.left_tab = LeftTab::Components;
            push_import_warnings(cx, "component import", &summary.warnings);
            let text = import_toast_with_warnings(component_import_toast(&summary), &summary.warnings);
            cx.toast(text);
        }
        Err(e) => cx.toast_err(e),
    }
}

fn export_component_file(cx: &mut Cx, name: &str) {
    let base = cx.s.project_dir();
    let bundle = match lvs_core::transfer::export_component_in(&cx.s.project, base.as_deref(), name) {
        Ok(b) => b,
        Err(e) => return cx.toast_err(e),
    };
    let json = match bundle.to_json() {
        Ok(j) => j,
        Err(e) => return cx.toast_err(e),
    };
    let filename = format!("{}.{}", ops::sanitize_name(name), lvs_core::transfer::COMPONENT_EXTENSION);
    #[cfg(target_arch = "wasm32")]
    {
        crate::web::download(&filename, json.as_bytes(), "application/json");
        cx.toast(format!("Downloaded {filename}"));
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        if let Some(path) = rfd::FileDialog::new().add_filter("LV Studio component", &["lvcomp"]).set_file_name(&filename).save_file() {
            let path = if path.extension().is_none() { path.with_extension(lvs_core::transfer::COMPONENT_EXTENSION) } else { path };
            match lvs_core::vfs::write(&path, json.as_bytes()) {
                Ok(_) => cx.toast(format!("Exported component to {}", path.display())),
                Err(e) => cx.toast_err(format!("{}: {e}", path.display())),
            }
        }
    }
}

fn toggle_sim(cx: &mut Cx) {
    if cx.ui.sim_active {
        cx.ui.sim_active = false;
        cx.pv.stop_live();
        cx.pv.invalidate();
    } else {
        cx.ui.sim_active = true;
        cx.ui.center_tab = CenterTab::Design;
        let screen = cx.s.current_screen;
        let spec = SceneSpec::from_project(&cx.s.project, cx.s.project_dir().as_deref(), screen, true);
        let key = PreviewKey { revision: cx.s.revision, screen: screen.unwrap_or(0), nonce: u32::MAX, view: 0 };
        cx.pv.start_live(key, spec);
    }
}

// ---------------------------------------------------------------------------------------------
// Shortcuts
// ---------------------------------------------------------------------------------------------

const SC_NONE: Modifiers = Modifiers::NONE;
const SC_CMD: Modifiers = Modifiers::COMMAND;
const SC_SHIFT: Modifiers = Modifiers::SHIFT;
const SC_CMD_SHIFT: Modifiers = Modifiers { alt: false, ctrl: false, shift: true, mac_cmd: false, command: true };

/// Category headings of the keyboard shortcuts dialog.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ShortcutGroup {
    Projects,
    Editing,
    Canvas,
    Panels,
}

impl ShortcutGroup {
    pub const ALL: [ShortcutGroup; 4] = [ShortcutGroup::Projects, ShortcutGroup::Editing, ShortcutGroup::Canvas, ShortcutGroup::Panels];
    pub fn title(self) -> &'static str {
        match self {
            ShortcutGroup::Projects => "Projects & Files",
            ShortcutGroup::Editing => "Editing",
            ShortcutGroup::Canvas => "Canvas & Selection",
            ShortcutGroup::Panels => "Panels & View",
        }
    }
}

#[derive(Clone, Copy)]
pub struct ShortcutChord {
    pub modifiers: Modifiers,
    pub key: &'static str,
}

/// One row of the shared shortcut table: the dialog lists it and menus show the same keys.
pub struct ShortcutDef {
    pub id: &'static str,
    pub group: ShortcutGroup,
    pub chords: &'static [ShortcutChord],
    pub label: &'static str,
}

/// The single, platform-aware list of shortcuts (display labels are built by `theme::shortcut_label`,
/// ⌘ on macOS and Ctrl elsewhere). Only list shortcuts that `shortcuts()` actually handles.
pub static SHORTCUTS: &[ShortcutDef] = &[
    ShortcutDef { id: "new_project", group: ShortcutGroup::Projects, chords: &[ShortcutChord { modifiers: SC_CMD, key: "N" }], label: "New project" },
    ShortcutDef { id: "open_project", group: ShortcutGroup::Projects, chords: &[ShortcutChord { modifiers: SC_CMD, key: "O" }], label: "Open project" },
    ShortcutDef { id: "save", group: ShortcutGroup::Projects, chords: &[ShortcutChord { modifiers: SC_CMD, key: "S" }], label: "Save" },
    ShortcutDef { id: "save_as", group: ShortcutGroup::Projects, chords: &[ShortcutChord { modifiers: SC_CMD_SHIFT, key: "S" }], label: "Save as" },
    ShortcutDef { id: "export_code", group: ShortcutGroup::Projects, chords: &[ShortcutChord { modifiers: SC_CMD, key: "E" }], label: "Export code" },
    ShortcutDef { id: "undo", group: ShortcutGroup::Editing, chords: &[ShortcutChord { modifiers: SC_CMD, key: "Z" }], label: "Undo" },
    ShortcutDef { id: "redo", group: ShortcutGroup::Editing, chords: &[ShortcutChord { modifiers: SC_CMD_SHIFT, key: "Z" }, ShortcutChord { modifiers: SC_CMD, key: "Y" }], label: "Redo" },
    ShortcutDef { id: "cut", group: ShortcutGroup::Editing, chords: &[ShortcutChord { modifiers: SC_CMD, key: "X" }], label: "Cut" },
    ShortcutDef { id: "copy", group: ShortcutGroup::Editing, chords: &[ShortcutChord { modifiers: SC_CMD, key: "C" }], label: "Copy" },
    ShortcutDef { id: "paste", group: ShortcutGroup::Editing, chords: &[ShortcutChord { modifiers: SC_CMD, key: "V" }], label: "Paste" },
    ShortcutDef { id: "duplicate", group: ShortcutGroup::Editing, chords: &[ShortcutChord { modifiers: SC_CMD, key: "D" }], label: "Duplicate selection" },
    ShortcutDef { id: "delete", group: ShortcutGroup::Editing, chords: &[ShortcutChord { modifiers: SC_NONE, key: "Delete" }, ShortcutChord { modifiers: SC_NONE, key: "Backspace" }], label: "Delete selection" },
    ShortcutDef { id: "select_all", group: ShortcutGroup::Editing, chords: &[ShortcutChord { modifiers: SC_CMD, key: "A" }], label: "Select all widgets on the screen" },
    ShortcutDef { id: "rename", group: ShortcutGroup::Editing, chords: &[ShortcutChord { modifiers: SC_NONE, key: "F2" }], label: "Rename the selected widget" },
    ShortcutDef { id: "nudge", group: ShortcutGroup::Editing, chords: &[ShortcutChord { modifiers: SC_NONE, key: "Arrow keys" }, ShortcutChord { modifiers: SC_SHIFT, key: "Arrow keys" }], label: "Nudge selection (Shift = 10 px)" },
    ShortcutDef { id: "inline_edit", group: ShortcutGroup::Editing, chords: &[ShortcutChord { modifiers: SC_NONE, key: "Double-click" }], label: "Edit a widget's text on the canvas" },
    ShortcutDef { id: "align_shift", group: ShortcutGroup::Canvas, chords: &[ShortcutChord { modifiers: SC_SHIFT, key: "Click" }], label: "Align picker: keep the widget where it is on screen" },
    ShortcutDef { id: "run_sim", group: ShortcutGroup::Canvas, chords: &[ShortcutChord { modifiers: SC_NONE, key: "F5" }], label: "Run / stop the simulator" },
    ShortcutDef { id: "zoom_in", group: ShortcutGroup::Canvas, chords: &[ShortcutChord { modifiers: SC_CMD, key: "=" }, ShortcutChord { modifiers: SC_CMD, key: "+" }], label: "Zoom in" },
    ShortcutDef { id: "zoom_out", group: ShortcutGroup::Canvas, chords: &[ShortcutChord { modifiers: SC_CMD, key: "-" }], label: "Zoom out" },
    ShortcutDef { id: "zoom_fit", group: ShortcutGroup::Canvas, chords: &[ShortcutChord { modifiers: SC_CMD, key: "0" }], label: "Zoom to fit" },
    ShortcutDef { id: "zoom_100", group: ShortcutGroup::Canvas, chords: &[ShortcutChord { modifiers: SC_CMD, key: "1" }], label: "Actual size (100 %)" },
    ShortcutDef { id: "zoom_scroll", group: ShortcutGroup::Canvas, chords: &[ShortcutChord { modifiers: SC_CMD, key: "Scroll" }], label: "Zoom with the mouse wheel" },
    ShortcutDef { id: "pan", group: ShortcutGroup::Canvas, chords: &[ShortcutChord { modifiers: SC_NONE, key: "Space" }, ShortcutChord { modifiers: SC_NONE, key: "Middle drag" }], label: "Pan the canvas: hold Space + drag, or middle-drag" },
    ShortcutDef { id: "escape", group: ShortcutGroup::Canvas, chords: &[ShortcutChord { modifiers: SC_NONE, key: "Esc" }], label: "Stop the simulator, cancel inline edits, deselect" },
    ShortcutDef { id: "command_palette", group: ShortcutGroup::Panels, chords: &[ShortcutChord { modifiers: SC_CMD, key: "K" }], label: "Command palette: search actions, widgets and screens" },
    ShortcutDef { id: "shortcuts", group: ShortcutGroup::Panels, chords: &[ShortcutChord { modifiers: SC_CMD, key: "/" }], label: "Show this keyboard shortcut list" },
];

pub fn shortcut_chords(id: &str) -> Option<&'static [ShortcutChord]> {
    SHORTCUTS.iter().find(|s| s.id == id).map(|s| s.chords)
}

/// The first chord of a shortcut, for menu labels.
pub fn shortcut_pair(id: &str) -> Option<(Modifiers, &'static str)> {
    shortcut_chords(id).and_then(|c| c.first()).map(|c| (c.modifiers, c.key))
}

fn shortcuts(ctx: &egui::Context, cx: &mut Cx) {
    let consume = |m: Modifiers, k: Key| ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(m, k)));
    let cmd = Modifiers::COMMAND;
    let cmd_shift = Modifiers::COMMAND | Modifiers::SHIFT;
    if consume(cmd_shift, Key::S) {
        cx.acts.push(Action::SaveAs);
    }
    if consume(cmd, Key::S) {
        cx.acts.push(Action::Save);
    }
    // A dialog owns the keyboard: nothing behind it may be edited. The welcome screen is the exception for
    // the ways out of it that it advertises.
    if !matches!(cx.ui.dialog, None | Some(Dialog::Welcome)) {
        return;
    }
    if consume(cmd, Key::O) {
        cx.acts.push(Action::OpenDialog);
    }
    if consume(cmd, Key::N) {
        cx.acts.push(Action::NewProject);
    }
    if consume(cmd, Key::K) {
        cx.acts.push(Action::CommandPalette);
    }
    // the welcome screen ends here; the command palette handles its own keys
    if cx.ui.dialog.is_some() || cx.ui.cmd_open {
        return;
    }
    if consume(cmd, Key::E) {
        cx.acts.push(Action::ExportCode);
    }
    if consume(Modifiers::NONE, Key::F5) {
        cx.acts.push(Action::ToggleSim);
    }
    if consume(cmd, Key::Num0) {
        cx.acts.push(Action::ZoomFit);
    }
    if consume(cmd, Key::Num1) {
        cx.acts.push(Action::Zoom100);
    }
    if consume(cmd, Key::Equals) || consume(cmd, Key::Plus) {
        cx.acts.push(Action::ZoomIn);
    }
    if consume(cmd, Key::Minus) {
        cx.acts.push(Action::ZoomOut);
    }
    // text editing takes precedence over the rest
    if ctx.egui_wants_keyboard_input() {
        return;
    }
    if consume(cmd_shift, Key::Z) || consume(cmd, Key::Y) {
        cx.acts.push(Action::Redo);
    }
    if consume(cmd, Key::Z) {
        cx.acts.push(Action::Undo);
    }
    if consume(cmd, Key::Slash) {
        cx.acts.push(Action::ShowShortcuts);
    }
    if cx.ui.sim_active {
        if consume(Modifiers::NONE, Key::Escape) {
            cx.acts.push(Action::ToggleSim);
        }
        return;
    }
    if consume(cmd, Key::D) {
        cx.acts.push(Action::Duplicate);
    }
    // Ctrl/⌘ C, X and V never arrive as key presses: the window system integration turns them into clipboard
    // events. Selected text in a label is egui's to copy.
    let text_selected = ctx.with_plugin(|s: &mut egui::text_selection::LabelSelectionState| s.has_selection()).unwrap_or(false);
    for event in ctx.input(|i| i.events.clone()) {
        match event {
            egui::Event::Copy if !text_selected => cx.acts.push(Action::Copy),
            egui::Event::Cut if !text_selected => cx.acts.push(Action::Cut),
            egui::Event::Paste(text) if edit::accept_clipboard(cx, &text) => cx.acts.push(Action::Paste),
            _ => {}
        }
    }
    if consume(cmd, Key::A) {
        cx.acts.push(Action::SelectAll);
    }
    if consume(Modifiers::NONE, Key::Delete) || consume(Modifiers::NONE, Key::Backspace) {
        cx.acts.push(Action::Delete);
    }
    if consume(Modifiers::NONE, Key::F2) {
        if let Some(id) = cx.s.selection.first().copied() {
            if let Some(w) = cx.s.project.find(id) {
                cx.ui.rename = Some((id, w.name.clone()));
            }
        }
    }
    if consume(Modifiers::NONE, Key::Escape) {
        if cx.ui.inline_edit.is_some() {
            cx.ui.inline_edit = None;
        } else if let Some(cs) = cx.s.current_screen {
            cx.s.select(cs);
        }
    }
    for (key, dx, dy) in [(Key::ArrowLeft, -1, 0), (Key::ArrowRight, 1, 0), (Key::ArrowUp, 0, -1), (Key::ArrowDown, 0, 1)] {
        if consume(Modifiers::SHIFT, key) {
            edit::nudge(cx, dx * 10, dy * 10);
        } else if consume(Modifiers::NONE, key) {
            edit::nudge(cx, dx, dy);
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Chrome
// ---------------------------------------------------------------------------------------------

fn panel_title(ui: &mut Ui, title: &str, glyph: &str) {
    let p = pal(ui);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), Sense::hover());
    ui.painter().text(rect.left_center() + Vec2::new(12.0, 0.0), Align2::LEFT_CENTER, glyph, FontId::new(14.0, FontFamily::Name(theme::ICON_FAMILY.into())), p.text_dim);
    ui.painter().text(rect.left_center() + Vec2::new(32.0, 0.0), Align2::LEFT_CENTER, title, FontId::new(12.5, FontFamily::Name(theme::SEMIBOLD.into())), p.text);
    ui.painter().line_segment([rect.left_bottom(), rect.right_bottom()], Stroke::new(1.0, p.border));
}

fn file_menu_contents(ui: &mut Ui, cx: &mut Cx) {
    if theme::menu_item(ui, Some(icons::FILE_PLUS), "New project…", shortcut_pair("new_project"), true).clicked() {
        cx.acts.push(Action::NewProject);
        ui.close();
    }
    if theme::menu_item(ui, Some(icons::FOLDER_OPEN), "Open…", shortcut_pair("open_project"), true).clicked() {
        cx.acts.push(Action::OpenDialog);
        ui.close();
    }
    ui.menu_button(format!("{}  Open example", icons::PLAY), |ui| {
        for (i, (title, desc, _)) in templates::EXAMPLES.iter().enumerate() {
            if theme::menu_item(ui, Some(icons::APP_WINDOW), title, None, true).on_hover_text(*desc).clicked() {
                cx.acts.push(Action::OpenExample(i));
                ui.close();
            }
        }
    });
    #[cfg(not(target_arch = "wasm32"))]
    ui.menu_button(format!("{}  Open recent", icons::FOLDER), |ui| {
        if cx.set.recent.is_empty() {
            ui.label(theme::caption(ui, "No recent projects"));
        }
        for r in cx.set.recent.clone() {
            let label = std::path::Path::new(&r).file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or(r.clone());
            if theme::menu_item(ui, Some(icons::FILE_CODE), &label, None, true).on_hover_text(&r).clicked() {
                cx.acts.push(Action::OpenPath(PathBuf::from(&r)));
                ui.close();
            }
        }
    });
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(rec) = settings::recovery_path().filter(|p| p.exists()) {
        if theme::menu_item(ui, Some(icons::REFRESH_CW), "Recover last session", None, true).clicked() {
            cx.acts.push(Action::OpenPath(rec));
            ui.close();
        }
    }
    #[cfg(target_arch = "wasm32")]
    if let Some(json) = crate::web::local_get(settings::RECOVERY_KEY) {
        if theme::menu_item(ui, Some(icons::REFRESH_CW), "Recover last session", None, true)
            .on_hover_text("The project as it was at the last automatic snapshot (without images and fonts)")
            .clicked()
        {
            cx.acts.push(Action::OpenBytes("recovered.lvstudio".into(), json.into_bytes()));
            ui.close();
        }
    }
    ui.separator();
    if theme::menu_item(ui, Some(icons::SAVE), "Save", shortcut_pair("save"), true).clicked() {
        cx.acts.push(Action::Save);
        ui.close();
    }
    if theme::menu_item(ui, Some(icons::SAVE), "Save as…", shortcut_pair("save_as"), true).clicked() {
        cx.acts.push(Action::SaveAs);
        ui.close();
    }
    ui.separator();
    if theme::menu_item(ui, Some(icons::CODE_XML), "Export code…", shortcut_pair("export_code"), true).clicked() {
        cx.acts.push(Action::ExportCode);
        ui.close();
    }
    if theme::menu_item(ui, Some(icons::IMAGE), "Export screen as PNG…", None, true).clicked() {
        cx.acts.push(Action::ExportScreenPng);
        ui.close();
    }
    if theme::menu_item(ui, Some(icons::FOLDER_PLUS), "Create starter project…", None, true)
        .on_hover_text("An ESP-IDF, Arduino, MicroPython or CircuitPython starter project")
        .clicked()
    {
        cx.acts.push(Action::StarterProject);
        ui.close();
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        ui.separator();
        if theme::menu_item(ui, Some(icons::POWER), "Quit", None, true).clicked() {
            cx.acts.push(Action::Quit);
            ui.close();
        }
    }
}

/// A quiet toolbar control: an optional icon, a label and, for a list, a chevron. It has no box until it is
/// hovered or open, and everything in it is centred on one line.
fn toolbar_button(ui: &mut Ui, icon: Option<&str>, label: egui::WidgetText, chevron: bool, dot: bool) -> egui::Response {
    let p = pal(ui);
    let icon_font = |size| FontId::new(size, FontFamily::Name(theme::ICON_FAMILY.into()));
    let text = label.into_galley(ui, Some(egui::TextWrapMode::Truncate), 220.0, egui::TextStyle::Body);
    let part = |shown: bool, w: f32| if shown { w + theme::S3 } else { 0.0 };
    let width = theme::S4 * 2.0 + part(icon.is_some(), 15.0) + text.size().x + part(dot, 6.0) + part(chevron, 12.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, theme::H_MD), Sense::click());
    let open = chevron && egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&resp));
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if open || resp.hovered() || resp.has_focus() {
        let outline = if resp.has_focus() { Stroke::new(1.0, p.focus) } else { Stroke::NONE };
        ui.painter().rect(rect, theme::R_MD, p.bg_hover, outline, egui::StrokeKind::Inside);
    }
    let mid = rect.center().y;
    let mut x = rect.left() + theme::S4;
    if let Some(glyph) = icon {
        ui.painter().text(egui::pos2(x, mid), Align2::LEFT_CENTER, glyph, icon_font(15.0), p.text_dim);
        x += 15.0 + theme::S3;
    }
    let size = text.size();
    ui.painter().galley(egui::pos2(x, mid - size.y / 2.0), text, p.text);
    x += size.x + theme::S3;
    if dot {
        ui.painter().circle_filled(egui::pos2(x + 3.0, mid), 3.0, p.accent);
        x += 6.0 + theme::S3;
    }
    if chevron {
        ui.painter().text(egui::pos2(x, mid), Align2::LEFT_CENTER, icons::CHEVRON_DOWN, icon_font(12.0), p.text_dim);
    }
    resp
}

fn project_menu_button(ui: &mut Ui, cx: &mut Cx) {
    let name = cx.s.project.name.clone();
    let shown = if name.chars().count() > 20 { format!("{}…", name.chars().take(19).collect::<String>()) } else { name.clone() };
    let dirty = cx.s.dirty;
    let resp = toolbar_button(ui, None, theme::body_medium(shown).into(), true, dirty);
    let unsaved = if dirty { " (unsaved changes)" } else { "" };
    let resp = resp.on_hover_text(format!("{name}{unsaved}\nProject menu: new, open, save, export"));
    egui::Popup::menu(&resp).show(|ui| file_menu_contents(ui, cx));
}

fn device_selector(ui: &mut Ui, cx: &mut Cx) {
    let cur = cx.s.project.display.device.clone();
    let mut chosen = None;
    let resp = toolbar_button(ui, Some(icons::MONITOR), theme::body(cur.clone()).into(), true, false)
        .on_hover_text("Device: the display the project is designed for");
    egui::Popup::menu(&resp).show(|ui| {
        // one line per device, and all of them when the window is tall enough
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
        let room = ui.ctx().content_rect().height() - 120.0;
        // (a popup offers only 400 px to begin with, hence the minimum as well)
        egui::ScrollArea::vertical().max_height(room).min_scrolled_height(room).show(ui, |ui| {
            for (i, d) in templates::DEVICES.iter().enumerate() {
                if ui.selectable_label(cur == d.name, d.name).clicked() {
                    chosen = Some(i);
                }
            }
            ui.separator();
            if ui.button("Custom resolution…").clicked() {
                cx.acts.push(Action::ShowSettings(SettingsTab::Display));
            }
        });
    });
    if let Some(i) = chosen {
        templates::apply_device(&mut cx.s.project, &templates::DEVICES[i]);
        cx.ui.fit_pending = true;
    }
}

fn app_theme_button(ui: &mut Ui, cx: &mut Cx) {
    let dark = cx.s.project.theme.dark;
    let label = if dark { "App theme: Dark" } else { "App theme: Light" };
    let glyph = if dark { icons::MOON } else { icons::SUN };
    if toolbar_button(ui, Some(glyph), theme::body(label).into(), false, false)
        .on_hover_text("The LVGL app theme used by the project (click to switch dark/light)")
        .clicked()
    {
        cx.s.project.theme.dark = !dark;
    }
}

fn menu_bar(ui: &mut Ui, cx: &mut Cx) {
    egui::MenuBar::new().ui(ui, |ui| {
        ui.spacing_mut().button_padding = Vec2::new(8.0, 3.0);
        ui.add_space(2.0);
        ui.label(theme::semibold("LV").size(13.0).color(pal(ui).accent));
        ui.label(theme::semibold("Studio").size(13.0));
        ui.add_space(10.0);
        ui.menu_button("File", |ui| file_menu_contents(ui, cx));
        ui.menu_button("Edit", |ui| {
            if theme::menu_item(ui, Some(icons::UNDO_2), "Undo", shortcut_pair("undo"), cx.s.can_undo()).clicked() {
                cx.acts.push(Action::Undo);
                ui.close();
            }
            if theme::menu_item(ui, Some(icons::REDO_2), "Redo", shortcut_pair("redo"), cx.s.can_redo()).clicked() {
                cx.acts.push(Action::Redo);
                ui.close();
            }
            ui.separator();
            if theme::menu_item(ui, Some(icons::SCISSORS), "Cut", shortcut_pair("cut"), true).clicked() {
                cx.acts.push(Action::Cut);
                ui.close();
            }
            if theme::menu_item(ui, Some(icons::COPY), "Copy", shortcut_pair("copy"), true).clicked() {
                cx.acts.push(Action::Copy);
                ui.close();
            }
            if theme::menu_item(ui, Some(icons::CLIPBOARD_PASTE), "Paste", shortcut_pair("paste"), true).clicked() {
                cx.acts.push(Action::Paste);
                ui.close();
            }
            if theme::menu_item(ui, Some(icons::COPY), "Duplicate", shortcut_pair("duplicate"), true).clicked() {
                cx.acts.push(Action::Duplicate);
                ui.close();
            }
            if theme::menu_item(ui, Some(icons::TRASH_2), "Delete", shortcut_pair("delete"), true).clicked() {
                cx.acts.push(Action::Delete);
                ui.close();
            }
            if theme::menu_item(ui, Some(icons::FOCUS), "Select all", shortcut_pair("select_all"), true).clicked() {
                cx.acts.push(Action::SelectAll);
                ui.close();
            }
            ui.separator();
            if theme::menu_item(ui, Some(icons::BRING_TO_FRONT), "Bring to front", None, true).clicked() {
                cx.acts.push(Action::BringFront);
                ui.close();
            }
            if theme::menu_item(ui, Some(icons::SEND_TO_BACK), "Send to back", None, true).clicked() {
                cx.acts.push(Action::SendBack);
                ui.close();
            }
        });
        ui.menu_button("View", |ui| {
            if theme::menu_item(ui, Some(icons::ZOOM_IN), "Zoom in", shortcut_pair("zoom_in"), true).clicked() {
                cx.acts.push(Action::ZoomIn);
            }
            if theme::menu_item(ui, Some(icons::ZOOM_OUT), "Zoom out", shortcut_pair("zoom_out"), true).clicked() {
                cx.acts.push(Action::ZoomOut);
            }
            if theme::menu_item(ui, Some(icons::SCAN), "Fit to window", shortcut_pair("zoom_fit"), true).clicked() {
                cx.acts.push(Action::ZoomFit);
                ui.close();
            }
            if theme::menu_item(ui, Some(icons::MAXIMIZE), "Actual size", shortcut_pair("zoom_100"), true).clicked() {
                cx.acts.push(Action::Zoom100);
                ui.close();
            }
            ui.separator();
            for (label, v) in [
                ("Rulers", &mut cx.set.show_rulers),
                ("Grid", &mut cx.set.show_grid),
                ("Widget bounds", &mut cx.set.show_bounds),
                ("Console / problems", &mut cx.set.bottom_open),
            ] {
                ui.horizontal(|ui| {
                    ui.set_min_width(theme::MENU_W);
                    theme::toggle(ui, v);
                    ui.label(theme::body(label));
                });
            }
            ui.separator();
            let dark = ui.visuals().dark_mode;
            let label = if dark { "Editor appearance: Dark" } else { "Editor appearance: Light" };
            let glyph = if dark { icons::MOON } else { icons::SUN };
            if theme::menu_item(ui, Some(glyph), label, None, true).clicked() {
                cx.acts.push(Action::ToggleTheme);
                ui.close();
            }
            if cx.set.dark_ui.is_some() && theme::menu_item(ui, Some(icons::MONITOR), "Use system appearance", None, true).clicked() {
                cx.set.dark_ui = None;
                cx.set.save();
                ui.close();
            }
        });
        ui.menu_button("Project", |ui| {
            if theme::menu_item(ui, Some(icons::MONITOR), "Display & device…", None, true).clicked() {
                cx.acts.push(Action::ShowSettings(SettingsTab::Display));
                ui.close();
            }
            if theme::menu_item(ui, Some(icons::CPU), "Hardware…", None, true).clicked() {
                cx.acts.push(Action::ShowSettings(SettingsTab::Hardware));
                ui.close();
            }
            if theme::menu_item(ui, Some(icons::PALETTE), "App theme (LVGL)…", None, true).clicked() {
                cx.acts.push(Action::ShowSettings(SettingsTab::Theme));
                ui.close();
            }
            if theme::menu_item(ui, Some(icons::CODE_XML), "Export settings…", None, true).clicked() {
                cx.acts.push(Action::ShowSettings(SettingsTab::Export));
                ui.close();
            }
            ui.separator();
            let layer_label = if cx.s.project.shared_layer().is_some() { "Edit shared layer" } else { "Add shared layer" };
            if theme::menu_item(ui, Some(icons::LAYERS), layer_label, None, true).clicked() {
                cx.acts.push(Action::SharedLayer);
                ui.close();
            }
            if theme::menu_item(ui, Some(icons::PLUS), "New screen", None, true).clicked() {
                cx.acts.push(Action::NewScreen);
                ui.close();
            }
            if theme::menu_item(ui, Some(icons::CIRCLE_CHECK_BIG), "Check for problems", None, true).clicked() {
                cx.acts.push(Action::Validate);
                ui.close();
            }
        });
        ui.menu_button("Help", |ui| {
            if theme::menu_item(ui, Some(icons::BOT), "AI assistant (MCP)…", None, true).clicked() {
                cx.acts.push(Action::ShowMcp);
                ui.close();
            }
            if theme::menu_item(ui, Some(icons::COMMAND), "Command palette", shortcut_pair("command_palette"), true).clicked() {
                cx.acts.push(Action::CommandPalette);
                ui.close();
            }
            if theme::menu_item(ui, Some(icons::KEYBOARD), "Keyboard shortcuts", shortcut_pair("shortcuts"), true).clicked() {
                cx.acts.push(Action::ShowShortcuts);
                ui.close();
            }
            ui.separator();
            #[cfg(not(target_arch = "wasm32"))]
            {
                let any = crate::crash::dir().is_some_and(|d| crate::crash::latest(&d).is_some());
                if theme::menu_item(ui, Some(icons::BUG), "Last crash report…", None, any).on_disabled_hover_text("LV Studio has not crashed on this computer").clicked() {
                    cx.acts.push(Action::ShowCrashReport);
                    ui.close();
                }
            }
            if theme::menu_item(ui, Some(icons::INFO), "About LV Studio", None, true).clicked() {
                cx.acts.push(Action::ShowAbout);
                ui.close();
            }
        });
    });
}

fn toolbar(ui: &mut Ui, cx: &mut Cx, update_info: Option<&update::UpdateInfo>) {
    // one row: what you are working on flows from the left, building it is pinned to the right
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 40.0), Sense::hover());

    let mut left = ui.new_child(egui::UiBuilder::new().id_salt("toolbar-left").max_rect(rect).layout(Layout::left_to_right(Align::Center)));
    left.spacing_mut().item_spacing.x = theme::S2;
    project_menu_button(&mut left, cx);
    theme::separator_v(&mut left);
    let undo_tip = format!("Undo ({})", theme::shortcut_label(left.ctx(), Modifiers::COMMAND, "Z"));
    let can_undo = cx.s.can_undo();
    if left.add_enabled_ui(can_undo, |ui| theme::icon_button(ui, icons::UNDO_2, &undo_tip, false)).inner.clicked() {
        cx.acts.push(Action::Undo);
    }
    let redo_tip = format!("Redo ({})", theme::shortcut_label(left.ctx(), Modifiers::COMMAND | Modifiers::SHIFT, "Z"));
    let can_redo = cx.s.can_redo();
    if left.add_enabled_ui(can_redo, |ui| theme::icon_button(ui, icons::REDO_2, &redo_tip, false)).inner.clicked() {
        cx.acts.push(Action::Redo);
    }
    theme::separator_v(&mut left);
    device_selector(&mut left, cx);
    app_theme_button(&mut left, cx);

    // ---- build actions zone ----------------------------------------------------------------
    let mut right = ui.new_child(egui::UiBuilder::new().id_salt("toolbar-right").max_rect(rect).layout(Layout::right_to_left(Align::Center)));
    right.spacing_mut().item_spacing.x = theme::S3;
    let export_tip = format!(
        "Generate the code: C, MicroPython, CircuitPython or ESPHome ({})",
        theme::shortcut_label(right.ctx(), Modifiers::COMMAND, "E")
    );
    if theme::button(&mut right, "Export", Some(icons::CODE_XML), theme::Kind::Primary).on_hover_text(export_tip).clicked() {
        cx.acts.push(Action::ExportCode);
    }
    let sim = cx.ui.sim_active;
    let (label, glyph, kind) = if sim { ("Stop", icons::SQUARE, theme::Kind::Primary) } else { ("Run", icons::PLAY, theme::Kind::Secondary) };
    let run_tip = if sim { "Stop the interactive simulator (F5)" } else { "Run the interactive simulator (F5)" };
    if theme::button(&mut right, label, Some(glyph), kind).on_hover_text(run_tip).clicked() {
        cx.acts.push(Action::ToggleSim);
    }
    if let Some(info) = update_info {
        if update_badge(&mut right, info).clicked() {
            let url = if info.url.is_empty() { update::RELEASES_URL } else { info.url.as_str() };
            right.ctx().open_url(egui::OpenUrl::new_tab(url));
        }
    }
}

/// Compact accent pill announcing a newer release; clicking opens the release page.
fn update_badge(ui: &mut Ui, info: &update::UpdateInfo) -> egui::Response {
    let p = pal(ui);
    let label = format!("v{} available", info.version);
    let font = FontId::new(theme::FS_BODY_SMALL, FontFamily::Name(theme::MEDIUM.into()));
    let glyph = icons::ARROW_UP;
    let text_w = ui.painter().layout_no_wrap(label.clone(), font.clone(), p.accent).size().x;
    let icon_w = 13.0;
    let gap = theme::S3;
    let pad_x = theme::S4;
    let w = text_w + icon_w + gap + pad_x * 2.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, theme::H_MD), Sense::click());
    let enabled = ui.is_enabled();
    let hovered = resp.hovered() && enabled;
    let focused = resp.has_focus();
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if ui.is_rect_visible(rect) {
        let (bg, border) = if hovered || focused {
            (theme::Palette::tint(p.accent, 0.22), theme::Palette::tint(p.accent, 0.85))
        } else {
            (p.accent_soft, theme::Palette::tint(p.accent, 0.55))
        };
        let radius = egui::CornerRadius::same((theme::H_MD / 2.0) as u8);
        ui.painter().rect(rect, radius, bg, Stroke::new(1.0, border), egui::StrokeKind::Inside);
        if focused {
            ui.painter().rect_stroke(rect.shrink(0.75), radius, Stroke::new(1.5, p.focus), egui::StrokeKind::Inside);
        }
        let total = icon_w + gap + text_w;
        let start = rect.center().x - total / 2.0;
        ui.painter().text(
            egui::pos2(start + icon_w / 2.0, rect.center().y),
            Align2::CENTER_CENTER,
            glyph,
            FontId::new(icon_w, FontFamily::Name(theme::ICON_FAMILY.into())),
            p.accent,
        );
        ui.painter().text(egui::pos2(start + icon_w + gap, rect.center().y), Align2::LEFT_CENTER, &label, font, p.accent);
    }
    resp.on_hover_text("Open the release on GitHub")
}

fn center_tabs(ui: &mut Ui, cx: &mut Cx) {
    let p = pal(ui);
    // the canvas (and its rulers) starts right under the strip: no strip of background in between
    let gap = std::mem::take(&mut ui.spacing_mut().item_spacing.y);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 32.0), Sense::hover());
    ui.spacing_mut().item_spacing.y = gap;
    ui.painter().rect_filled(rect, 0.0, p.bg_panel);
    ui.painter().line_segment([rect.left_bottom(), rect.right_bottom()], Stroke::new(1.0, p.border));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(Vec2::new(theme::S4, 0.0))).layout(Layout::left_to_right(Align::Center)));
    child.spacing_mut().item_spacing.x = theme::S2;
    // Design / Code switch (compact segmented control)
    child.allocate_ui_with_layout(Vec2::new(150.0, theme::H_LG), Layout::left_to_right(Align::Center), |ui| {
        ui.set_width(150.0);
        theme::segmented(ui, "center-mode", &[(CenterTab::Design, "Design"), (CenterTab::Code, "Code")], &mut cx.ui.center_tab);
    });
    if cx.ui.center_tab == CenterTab::Design {
        theme::separator_v(&mut child);
        // screen tabs
        let screens: Vec<(u32, String, bool)> = cx.s.project.screens_pages_first().map(|s| (s.id, s.name.clone(), s.shared_layer)).collect();
        for (id, name, layer) in screens {
            let on = cx.s.current_screen == Some(id);
            let label = if layer { format!("{}  {name}", icons::LAYERS) } else { name.clone() };
            if layer {
                theme::separator_v(&mut child);
            }
            let (r, resp) = child.allocate_exact_size(
                Vec2::new(child.painter().layout_no_wrap(label.clone(), FontId::proportional(theme::FS_BODY_SMALL), p.text).size().x + 22.0, theme::H_SM + 2.0),
                Sense::click(),
            );
            if on {
                child.painter().rect(r, theme::R_MD, p.bg_selected, Stroke::new(1.0, theme::Palette::tint(p.accent, 0.7)), egui::StrokeKind::Inside);
            } else if resp.hovered() {
                child.painter().rect_filled(r, theme::R_MD, p.bg_hover);
            }
            if resp.hovered() {
                child.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            child.painter().text(
                r.center(),
                Align2::CENTER_CENTER,
                &label,
                if on { FontId::new(theme::FS_BODY_SMALL, FontFamily::Name(theme::SEMIBOLD.into())) } else { FontId::proportional(theme::FS_BODY_SMALL) },
                if on { p.text } else { p.text_dim },
            );
            if resp.clicked() && !on {
                if cx.ui.sim_active {
                    cx.acts.push(Action::ToggleSim);
                }
                cx.s.select(id);
                cx.ui.inline_edit = None;
            }
            resp.context_menu(|ui| {
                if ui.button("Rename").clicked() {
                    cx.ui.rename = Some((id, name.clone()));
                    ui.close();
                }
                if !layer && ui.button("Duplicate").clicked() {
                    let _ = ops::duplicate_widget(&mut cx.s.project, id);
                    ui.close();
                }
                if edit::can_delete_screen(&cx.s.project, id) && ui.button("Delete").clicked() {
                    cx.s.selection = vec![id];
                    cx.acts.push(Action::Delete);
                    ui.close();
                }
            });
        }
        if theme::icon_button(&mut child, icons::PLUS, "New screen", false).clicked() {
            cx.acts.push(Action::NewScreen);
        }
        if cx.s.project.shared_layer().is_none() && theme::icon_button(&mut child, icons::LAYERS, "Add shared layer (navigation or status bar on every screen)", false).clicked() {
            cx.acts.push(Action::SharedLayer);
        }
    }
}

/// A clickable item in the status bar: highlights on hover and shows the hand cursor.
fn status_button(ui: &mut Ui, text: RichText) -> egui::Response {
    ui.scope(|ui| {
        ui.spacing_mut().button_padding = Vec2::new(6.0, 1.0);
        let r = ui.add(egui::Button::new(text).frame_when_inactive(false));
        r.on_hover_cursor(egui::CursorIcon::PointingHand)
    })
    .inner
}

fn status_bar(ui: &mut Ui, cx: &mut Cx, mcp: &(Option<u16>, Option<String>)) {
    let p = pal(ui);
    ui.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing.x = 14.0;
        let d = &cx.s.project.display;
        ui.label(theme::caption(ui, format!("{} × {}{}", d.width, d.height, if d.round { " round" } else { "" })));
        let n = cx.s.project.total_widgets();
        ui.label(theme::caption(ui, format!("{} widget{} · {} screen{}", n, if n == 1 { "" } else { "s" }, cx.s.project.pages().count(), if cx.s.project.pages().count() == 1 { "" } else { "s" })));
        if let Some(id) = cx.s.selection.first().copied() {
            if let Some(w) = cx.s.project.find(id) {
                let extra = if cx.s.selection.len() > 1 { format!(" +{}", cx.s.selection.len() - 1) } else { String::new() };
                ui.label(theme::caption(ui, format!("{} ({}){}", w.name, w.kind, extra)));
            }
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            // AI assistant pill (desktop only: a browser tab cannot run the agent server)
            if !cfg!(target_arch = "wasm32") {
                let active = cx.now - cx.ui.ai_pulse < 2.0;
                let (col, tip) = match mcp {
                    (Some(port), _) if active => (p.accent, format!("AI assistant is editing this project (live on 127.0.0.1:{port}). Click for setup.")),
                    (Some(port), _) => (p.text_dim, format!("AI assistant can connect on 127.0.0.1:{port}. Click for setup.")),
                    (None, Some(e)) => (p.warn, format!("AI assistant server: {e}. Click for setup.")),
                    _ => (p.text_dim, "AI assistant is off. Click to enable.".to_string()),
                };
                let r = status_button(ui, RichText::new(format!("{}  AI assistant", icons::SPARKLES)).color(col).size(theme::FS_CAPTION));
                if r.on_hover_text(tip).clicked() {
                    cx.acts.push(Action::ShowMcp);
                }
                if active {
                    ui.label(RichText::new("AI is editing…").color(p.accent).size(theme::FS_CAPTION));
                }
            }
            // last export
            if let Some(exp) = cx.ui.last_export.clone() {
                let txt = format!("{}  Exported {} file{}", icons::CIRCLE_CHECK_BIG, exp.files, if exp.files == 1 { "" } else { "s" });
                let tip = match &exp.dir {
                    Some(d) => format!("Exported to {}. Click to view the generated code.", d.display()),
                    None => "Downloaded as a zip archive. Click to view the generated code.".to_string(),
                };
                if status_button(ui, RichText::new(txt).color(p.ok).size(theme::FS_CAPTION)).on_hover_text(tip).clicked() {
                    cx.ui.center_tab = CenterTab::Code;
                }
            }
            // problems (validation issues plus warnings from the last export)
            let (errors, warns) = (
                cx.ui.problems.1.iter().filter(|i| i.level == lvs_core::validate::Level::Error).count(),
                cx.ui.problems.1.iter().filter(|i| i.level == lvs_core::validate::Level::Warning).count() + cx.ui.export_warnings.len(),
            );
            let (glyph, col, txt) = if errors > 0 { (icons::TRIANGLE_ALERT, p.danger, format!("{errors} error{}", if errors == 1 { "" } else { "s" })) } else if warns > 0 { (icons::TRIANGLE_ALERT, p.warn, format!("{warns} warning{}", if warns == 1 { "" } else { "s" })) } else { (icons::CIRCLE_CHECK_BIG, p.ok, "No problems".to_string()) };
            if status_button(ui, RichText::new(format!("{glyph}  {txt}")).color(col).size(theme::FS_CAPTION)).on_hover_text("Check the project for problems").clicked() {
                cx.acts.push(Action::Validate);
            }
            if status_button(ui, theme::muted(ui, format!("{}  Console", icons::TERMINAL)).size(theme::FS_CAPTION)).on_hover_text("Show or hide the console and problems panel").clicked() {
                cx.acts.push(Action::ToggleBottom);
            }
        });
    });
}

// ---------------------------------------------------------------------------------------------
// Toasts & command palette
// ---------------------------------------------------------------------------------------------

fn toasts(ctx: &egui::Context, cx: &mut Cx) {
    let now = cx.now;
    let life = 5.0;
    cx.ui.toasts.retain(|t| now - t.born < life);
    let p = palette_of(ctx);
    let screen = ctx.content_rect();
    let mut dismiss: Option<usize> = None;
    let count = cx.ui.toasts.len();
    for (i, t) in cx.ui.toasts.iter().rev().take(4).enumerate() {
        let idx = count.saturating_sub(1 + i);
        let age = (now - t.born) as f32;
        let alpha = if age > life as f32 - 0.6 { ((life as f32 - age) / 0.6).clamp(0.0, 1.0) } else { (age / 0.15).clamp(0.0, 1.0) };
        egui::Area::new(egui::Id::new(("toast", t.born.to_bits(), i))).order(egui::Order::Tooltip).fixed_pos(egui::pos2(screen.center().x, screen.bottom() - 54.0 - i as f32 * 40.0)).pivot(Align2::CENTER_BOTTOM).show(ctx, |ui| {
            egui::Frame::NONE
                .fill(if t.error { theme::Palette::tint(p.danger, 0.95 * alpha) } else { theme::Palette::tint(p.bg_overlay, alpha) })
                .stroke(Stroke::new(1.0, theme::Palette::tint(if t.error { p.danger } else { p.border_strong }, alpha)))
                .corner_radius(theme::R_MD)
                .inner_margin(egui::Margin::symmetric(theme::S5 as i8, 7))
                .show(ui, |ui| {
                    ui.set_max_width(460.0);
                    let r = ui.add(
                        egui::Label::new(
                            RichText::new(&t.text)
                                .color(theme::Palette::tint(if t.error { egui::Color32::from_rgb(0xff, 0xff, 0xff) } else { p.text }, alpha))
                                .size(theme::FS_BODY),
                        )
                        .sense(Sense::click()),
                    );
                    if r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Click to dismiss").clicked() {
                        dismiss = Some(idx);
                    }
                });
        });
    }
    if let Some(idx) = dismiss {
        if idx < cx.ui.toasts.len() {
            cx.ui.toasts.remove(idx);
        }
    }
}

fn palette_of(ctx: &egui::Context) -> theme::Palette {
    theme::palette(ctx)
}

struct Cmd {
    label: String,
    hint: String,
    act: CmdAct,
}
enum CmdAct {
    Act(Action),
    Select(u32),
    Screen(u32),
}

fn command_palette(ctx: &egui::Context, cx: &mut Cx) {
    let p = palette_of(ctx);
    let mut cmds: Vec<Cmd> = vec![];
    let a = |label: &str, hint: &str, act: Action| Cmd { label: label.into(), hint: hint.into(), act: CmdAct::Act(act) };
    let cmd = Modifiers::COMMAND;
    let cmd_shift = Modifiers::COMMAND | Modifiers::SHIFT;
    let sc = |m: Modifiers, k: &str| theme::shortcut_label(ctx, m, k);
    cmds.extend([
        a("Save project", &sc(cmd, "S"), Action::Save),
        a("Save project as…", &sc(cmd_shift, "S"), Action::SaveAs),
        a("Open project…", &sc(cmd, "O"), Action::OpenDialog),
        a("New project…", &sc(cmd, "N"), Action::NewProject),
        a("Open example: Forge X1 3D printer", "", Action::OpenExample(0)),
        a("Open example: Thermostat", "", Action::OpenExample(1)),
        a("Open example: Widget gallery", "", Action::OpenExample(2)),
        a("Export code…", &sc(cmd, "E"), Action::ExportCode),
        a("Export screen as PNG…", "", Action::ExportScreenPng),
        a("Starter project…", "", Action::StarterProject),
        a("Run simulator", "F5", Action::ToggleSim),
        a("Undo", &sc(cmd, "Z"), Action::Undo),
        a("Redo", &sc(cmd_shift, "Z"), Action::Redo),
        a("Duplicate selection", &sc(cmd, "D"), Action::Duplicate),
        a("Delete selection", "Delete", Action::Delete),
        a("Zoom to fit", &sc(cmd, "0"), Action::ZoomFit),
        a("Actual size", &sc(cmd, "1"), Action::Zoom100),
        a("New screen", "", Action::NewScreen),
        a("Shared layer (navigation / status bar)", "", Action::SharedLayer),
        a("Project display settings", "", Action::ShowSettings(SettingsTab::Display)),
        a("Project hardware settings", "", Action::ShowSettings(SettingsTab::Hardware)),
        a("App theme (LVGL) settings", "", Action::ShowSettings(SettingsTab::Theme)),
        a("Export settings", "", Action::ShowSettings(SettingsTab::Export)),
        a("AI assistant (MCP) setup", "", Action::ShowMcp),
        a("Toggle editor appearance", "", Action::ToggleTheme),
        a("Toggle console", "", Action::ToggleBottom),
        a("Check for problems", "", Action::Validate),
        a("Import asset…", "", Action::ImportAsset),
        a("Import theme…", "", Action::ImportTheme),
        a("Export theme…", "", Action::ExportTheme),
        a("Import component…", "", Action::ImportComponent),
        a("Keyboard shortcuts", "", Action::ShowShortcuts),
    ]);
    for d in lvs_core::registry::widget_defs() {
        if d.only_in.is_none() && d.kind != "screen" {
            cmds.push(a(&format!("Add {}", d.label), "widget", Action::AddFromPalette { kind: d.kind.to_string(), parent: None, at: None }));
        }
    }
    for pr in lvs_core::registry::PRESETS {
        cmds.push(a(&format!("Add {}", pr.label), "widget", Action::AddFromPalette { kind: pr.id.to_string(), parent: None, at: None }));
    }
    for s in &cx.s.project.screens {
        cmds.push(Cmd { label: format!("Go to screen: {}", s.name), hint: "screen".into(), act: CmdAct::Screen(s.id) });
        s.walk(&mut |w, depth| {
            if depth > 0 {
                cmds.push(Cmd { label: format!("Select: {}", w.name), hint: w.kind.clone(), act: CmdAct::Select(w.id) });
            }
        });
    }
    let q = cx.ui.cmd_query.to_lowercase();
    let filtered: Vec<&Cmd> = cmds.iter().filter(|c| q.is_empty() || q.split_whitespace().all(|w| c.label.to_lowercase().contains(w))).take(12).collect();
    if cx.ui.cmd_index >= filtered.len() {
        cx.ui.cmd_index = filtered.len().saturating_sub(1);
    }
    let mut run: Option<usize> = None;
    let screen = ctx.content_rect();
    dialogs::backdrop(ctx);
    egui::Area::new(egui::Id::new("cmdk")).order(egui::Order::Foreground).fixed_pos(egui::pos2(screen.center().x, screen.top() + 90.0)).pivot(Align2::CENTER_TOP).show(ctx, |ui| {
        egui::Frame::NONE.fill(p.bg_panel).stroke(Stroke::new(1.0, p.border_strong)).corner_radius(theme::R_LG).shadow(egui::epaint::Shadow { offset: [0, 10], blur: 30, spread: 0, color: egui::Color32::from_black_alpha(140) }).inner_margin(egui::Margin::same(theme::S3 as i8)).show(ui, |ui| {
            ui.set_width(520.0);
            let r = ui.add_sized([508.0, 30.0], egui::TextEdit::singleline(&mut cx.ui.cmd_query).hint_text("Type a command, widget or screen…").font(FontId::proportional(theme::FS_TITLE)).margin(Vec2::new(8.0, 6.0)));
            if cx.ui.cmd_focus {
                r.request_focus();
                cx.ui.cmd_focus = false;
            }
            if r.changed() {
                cx.ui.cmd_index = 0;
            }
            ui.add_space(theme::S2);
            for (i, c) in filtered.iter().enumerate() {
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(508.0, 26.0), Sense::click());
                if resp.hovered() {
                    cx.ui.cmd_index = i;
                }
                if i == cx.ui.cmd_index {
                    ui.painter().rect_filled(rect, theme::R_MD, theme::Palette::tint(p.accent, 0.2));
                } else if resp.hovered() {
                    ui.painter().rect_filled(rect, theme::R_MD, p.bg_hover);
                }
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                ui.painter().text(rect.left_center() + Vec2::new(10.0, 0.0), Align2::LEFT_CENTER, &c.label, FontId::proportional(theme::FS_BODY), p.text);
                ui.painter().text(rect.right_center() - Vec2::new(10.0, 0.0), Align2::RIGHT_CENTER, &c.hint, FontId::proportional(theme::FS_CAPTION), p.text_faint);
                if resp.clicked() {
                    run = Some(i);
                }
            }
            if filtered.is_empty() {
                ui.add_space(theme::S3);
                let hint = if cx.ui.cmd_query.trim().is_empty() {
                    "Type to search actions, widgets and screens — try “save”, “export”, “button” or a screen name."
                } else {
                    "No matches — try a different word, like “save”, “export” or “button”."
                };
                ui.add(egui::Label::new(theme::body_small(hint).color(p.text_dim)).wrap());
                ui.add_space(theme::S3);
            }
            ui.add_space(theme::S2);
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(theme::caption(ui, "↑↓ navigate · Enter run · Esc close"));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(theme::caption(ui, format!("{} result{}", filtered.len(), if filtered.len() == 1 { "" } else { "s" })));
                });
            });
        });
    });
    let (down, up, enter, esc) = ctx.input(|i| (i.key_pressed(Key::ArrowDown), i.key_pressed(Key::ArrowUp), i.key_pressed(Key::Enter), i.key_pressed(Key::Escape)));
    if down {
        cx.ui.cmd_index = (cx.ui.cmd_index + 1).min(filtered.len().saturating_sub(1));
    }
    if up {
        cx.ui.cmd_index = cx.ui.cmd_index.saturating_sub(1);
    }
    if enter {
        run = Some(cx.ui.cmd_index);
    }
    if esc {
        cx.ui.cmd_open = false;
    }
    if let Some(i) = run {
        if let Some(c) = filtered.get(i) {
            match &c.act {
                CmdAct::Act(act) => cx.acts.push(act.clone()),
                CmdAct::Select(id) => {
                    cx.s.select(*id);
                    cx.ui.pending_scroll_to = Some(*id);
                }
                CmdAct::Screen(id) => cx.s.select(*id),
            }
        }
        cx.ui.cmd_open = false;
    }
}
