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
use crate::{bottom, canvas, codeview, dialogs, edit, icons, inspector, library, outline};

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
        let mut app = App { session, ui: UiState::default(), preview, set, mcp: Mcp { #[cfg(not(target_arch = "wasm32"))] server: None, #[cfg(not(target_arch = "wasm32"))] http: None, error: None }, nonce: 0, dark_applied: Some(dark) };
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
            if let Some(f) = cx.s.project.screens.first().map(|s| s.id) {
                cx.s.select(f);
            }
        }
        Err(e) => cx.acts.push(Action::Toast(e, true)),
    }
}

impl eframe::App for App {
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
                self.ui.ai_pulse = now;
            }
            self.ui.seen_log = s.log.len();
            if self.ui.console.len() > 400 {
                self.ui.console.drain(0..100);
            }
        }

        let mut cx = Cx { s: &mut *guard, ui: &mut self.ui, pv: &mut self.preview, set: &mut self.set, acts: &mut acts, now };

        // keep the current screen valid
        if cx.s.current_screen.map(|c| cx.s.project.screen(c).is_none()).unwrap_or(true) {
            cx.s.current_screen = cx.s.project.screens.first().map(|s| s.id);
        }

        shortcuts(&ctx, &mut cx);

        // ---- layout ---------------------------------------------------------------------------
        let mcp_state = (self.mcp.port(), self.mcp.error.clone());
        egui::Panel::top("menubar").exact_size(28.0).frame(egui::Frame::NONE.fill(pal(ui).bg_app).inner_margin(egui::Margin::symmetric(8, 0))).show(ui, |ui| {
            menu_bar(ui, &mut cx);
        });
        egui::Panel::top("toolbar").exact_size(40.0).frame(egui::Frame::NONE.fill(pal(ui).bg_panel).inner_margin(egui::Margin::symmetric(8, 0)).stroke(Stroke::new(1.0, pal(ui).border))).show(ui, |ui| {
            toolbar(ui, &mut cx);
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
        dialogs::show(&ctx, &mut cx);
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
        if self.preview.pending || self.ui.toasts.iter().any(|t| now - t.born < 4.0) || now - self.ui.ai_pulse < 2.0 {
            ctx.request_repaint_after(std::time::Duration::from_millis(60));
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Actions
// ---------------------------------------------------------------------------------------------

fn process(ctx: &egui::Context, cx: &mut Cx, a: Action) {
    match a {
        Action::NewProject => {
            let form = NewProjectForm { name: "My UI".into(), ..Default::default() };
            if cx.s.dirty {
                cx.ui.dialog = Some(Dialog::NewProject(form));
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
        Action::OpenExample(i) => match templates::example(i) {
            Ok(proj) => {
                // opened untitled so Save asks for a location and never touches the bundled file
                cx.s.replace_project(proj, None);
                cx.ui.fit_pending = true;
                cx.ui.collapsed.clear();
                cx.ui.view_pages.clear();
            cx.ui.view_pages.clear();
    cx.ui.view_pages.clear();
                cx.ui.thumbs.clear();
                if let Some(f) = cx.s.project.screens.first().map(|s| s.id) {
                    cx.s.select(f);
                }
            }
            Err(e) => cx.toast_err(e),
        },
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
                Ok((files, warnings)) => match codegen::write_files(&files, &dir) {
                    Ok(written) => {
                        cx.ui.console.push(format!("export · wrote {} files to {}", written.len(), dir.display()));
                        for w in &warnings {
                            cx.ui.console.push(format!("export · warning: {w}"));
                        }
                        cx.toast(format!("Exported {} files to {}", written.len(), dir.display()));
                    }
                    Err(e) => cx.toast_err(e),
                },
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
        Action::Copy => edit::copy_selection(cx),
        Action::Cut => edit::cut_selection(cx),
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
        Action::CommandPalette => {
            cx.ui.cmd_open = true;
            cx.ui.cmd_query.clear();
            cx.ui.cmd_index = 0;
        }
        Action::MakeTransparent(id) => {
            cx.s.label_next_edit("Make transparent");
            if let Err(e) = ops::make_transparent(&mut cx.s.project, id) {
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
                    let name = format!("{}-ui.zip", ops::sanitize_name(&cx.s.project.name));
                    crate::web::download(&name, &zip, "application/zip");
                    cx.ui.console.push(format!("export · {} files in {name}", list.len()));
                    for w in &warnings {
                        cx.ui.console.push(format!("export · warning: {w}"));
                    }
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
    if consume(cmd, Key::O) {
        cx.acts.push(Action::OpenDialog);
    }
    if consume(cmd, Key::N) {
        cx.acts.push(Action::NewProject);
    }
    if consume(cmd, Key::K) {
        cx.acts.push(Action::CommandPalette);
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
    if cx.ui.sim_active {
        if consume(Modifiers::NONE, Key::Escape) {
            cx.acts.push(Action::ToggleSim);
        }
        return;
    }
    if consume(cmd, Key::D) {
        cx.acts.push(Action::Duplicate);
    }
    if consume(cmd, Key::C) {
        cx.acts.push(Action::Copy);
    }
    if consume(cmd, Key::X) {
        cx.acts.push(Action::Cut);
    }
    if consume(cmd, Key::V) {
        cx.acts.push(Action::Paste);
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
        } else if cx.ui.cmd_open {
            cx.ui.cmd_open = false;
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

fn menu_bar(ui: &mut Ui, cx: &mut Cx) {
    egui::MenuBar::new().ui(ui, |ui| {
        ui.spacing_mut().button_padding = Vec2::new(8.0, 3.0);
        ui.add_space(2.0);
        ui.label(theme::semibold("LV").size(13.0).color(pal(ui).accent));
        ui.label(theme::semibold("Studio").size(13.0));
        ui.add_space(10.0);
        ui.menu_button("File", |ui| {
            if ui.button(format!("{}  New project…          Ctrl+N", icons::FILE_PLUS)).clicked() {
                cx.acts.push(Action::NewProject);
                ui.close();
            }
            if ui.button(format!("{}  Open…                   Ctrl+O", icons::FOLDER_OPEN)).clicked() {
                cx.acts.push(Action::OpenDialog);
                ui.close();
            }
            ui.menu_button("Open example", |ui| {
                for (i, (title, desc, _)) in templates::EXAMPLES.iter().enumerate() {
                    if ui.button(*title).on_hover_text(*desc).clicked() {
                        cx.acts.push(Action::OpenExample(i));
                        ui.close();
                    }
                }
            });
            #[cfg(not(target_arch = "wasm32"))]
            ui.menu_button("Open recent", |ui| {
                if cx.set.recent.is_empty() {
                    ui.label(theme::faint(ui, "No recent projects"));
                }
                for r in cx.set.recent.clone() {
                    let label = std::path::Path::new(&r).file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or(r.clone());
                    if ui.button(label).on_hover_text(&r).clicked() {
                        cx.acts.push(Action::OpenPath(PathBuf::from(&r)));
                        ui.close();
                    }
                }
            });
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(rec) = settings::recovery_path().filter(|p| p.exists()) {
                if ui.button("Recover last session").clicked() {
                    cx.acts.push(Action::OpenPath(rec));
                    ui.close();
                }
            }
            #[cfg(target_arch = "wasm32")]
            if let Some(json) = crate::web::local_get(settings::RECOVERY_KEY) {
                if ui.button("Recover last session").on_hover_text("The project as it was at the last automatic snapshot (without images and fonts)").clicked() {
                    cx.acts.push(Action::OpenBytes("recovered.lvstudio".into(), json.into_bytes()));
                    ui.close();
                }
            }
            ui.separator();
            if ui.button(format!("{}  Save                    Ctrl+S", icons::SAVE)).clicked() {
                cx.acts.push(Action::Save);
                ui.close();
            }
            if ui.button("Save as…            Ctrl+Shift+S").clicked() {
                cx.acts.push(Action::SaveAs);
                ui.close();
            }
            ui.separator();
            if ui.button(format!("{}  Export code…           Ctrl+E", icons::CODE_XML)).clicked() {
                cx.acts.push(Action::ExportCode);
                ui.close();
            }
            if ui.button(format!("{}  Export screen as PNG…", icons::IMAGE)).clicked() {
                cx.acts.push(Action::ExportScreenPng);
                ui.close();
            }
            if ui.button(format!("{}  Create starter project…", icons::FOLDER_PLUS)).on_hover_text("An ESP-IDF or Arduino project with the display and touch working").clicked() {
                cx.acts.push(Action::StarterProject);
                ui.close();
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                ui.separator();
                if ui.button("Quit").clicked() {
                    cx.acts.push(Action::Quit);
                    ui.close();
                }
            }
        });
        ui.menu_button("Edit", |ui| {
            if ui.add_enabled(cx.s.can_undo(), egui::Button::new(format!("{}  Undo        Ctrl+Z", icons::UNDO_2))).clicked() {
                cx.acts.push(Action::Undo);
                ui.close();
            }
            if ui.add_enabled(cx.s.can_redo(), egui::Button::new(format!("{}  Redo        Ctrl+Shift+Z", icons::REDO_2))).clicked() {
                cx.acts.push(Action::Redo);
                ui.close();
            }
            ui.separator();
            for (label, act) in [("Cut          Ctrl+X", Action::Cut), ("Copy         Ctrl+C", Action::Copy), ("Paste        Ctrl+V", Action::Paste), ("Duplicate   Ctrl+D", Action::Duplicate), ("Delete        Del", Action::Delete), ("Select all   Ctrl+A", Action::SelectAll)] {
                if ui.button(label).clicked() {
                    cx.acts.push(act);
                    ui.close();
                }
            }
            ui.separator();
            if ui.button("Bring to front").clicked() {
                cx.acts.push(Action::BringFront);
                ui.close();
            }
            if ui.button("Send to back").clicked() {
                cx.acts.push(Action::SendBack);
                ui.close();
            }
        });
        ui.menu_button("View", |ui| {
            if ui.button("Zoom in         Ctrl +").clicked() {
                cx.acts.push(Action::ZoomIn);
            }
            if ui.button("Zoom out        Ctrl -").clicked() {
                cx.acts.push(Action::ZoomOut);
            }
            if ui.button("Fit to window   Ctrl 0").clicked() {
                cx.acts.push(Action::ZoomFit);
                ui.close();
            }
            if ui.button("Actual size     Ctrl 1").clicked() {
                cx.acts.push(Action::Zoom100);
                ui.close();
            }
            ui.separator();
            ui.checkbox(&mut cx.set.show_rulers, "Rulers");
            ui.checkbox(&mut cx.set.show_grid, "Grid");
            ui.checkbox(&mut cx.set.show_bounds, "Widget bounds");
            ui.checkbox(&mut cx.set.bottom_open, "Console / problems");
            ui.separator();
            if ui.button(if ui.visuals().dark_mode { "Switch to light interface" } else { "Switch to dark interface" }).clicked() {
                cx.acts.push(Action::ToggleTheme);
                ui.close();
            }
            if cx.set.dark_ui.is_some() && ui.button("Use system interface theme").clicked() {
                cx.set.dark_ui = None;
                cx.set.save();
                ui.close();
            }
        });
        ui.menu_button("Project", |ui| {
            if ui.button(format!("{}  Display & device…", icons::MONITOR)).clicked() {
                cx.acts.push(Action::ShowSettings(SettingsTab::Display));
                ui.close();
            }
            if ui.button(format!("{}  LVGL theme…", icons::PALETTE)).clicked() {
                cx.acts.push(Action::ShowSettings(SettingsTab::Theme));
                ui.close();
            }
            if ui.button(format!("{}  Export settings…", icons::CODE_XML)).clicked() {
                cx.acts.push(Action::ShowSettings(SettingsTab::Export));
                ui.close();
            }
            ui.separator();
            if ui.button(format!("{}  New screen", icons::PLUS)).clicked() {
                cx.acts.push(Action::NewScreen);
                ui.close();
            }
            if ui.button(format!("{}  Check for problems", icons::CIRCLE_CHECK_BIG)).clicked() {
                cx.acts.push(Action::Validate);
                ui.close();
            }
        });
        ui.menu_button("Help", |ui| {
            if ui.button(format!("{}  AI agents (MCP)…", icons::BOT)).clicked() {
                cx.acts.push(Action::ShowMcp);
                ui.close();
            }
            if ui.button(format!("{}  Command palette     Ctrl+K", icons::COMMAND)).clicked() {
                cx.acts.push(Action::CommandPalette);
                ui.close();
            }
            if ui.button("Keyboard shortcuts").clicked() {
                cx.acts.push(Action::ShowShortcuts);
                ui.close();
            }
            ui.separator();
            if ui.button("About LV Studio").clicked() {
                cx.acts.push(Action::ShowAbout);
                ui.close();
            }
        });
    });
}

fn toolbar(ui: &mut Ui, cx: &mut Cx) {
    let p = pal(ui);
    ui.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        // project name
        ui.label(theme::semibold(&cx.s.project.name).size(13.0));
        if cx.s.dirty {
            ui.label(RichText::new("●").color(p.accent).size(9.0)).on_hover_text("Unsaved changes");
        }
        theme::separator_v(ui);
        if theme::icon_button(ui, icons::UNDO_2, "Undo (Ctrl+Z)", false).clicked() && cx.s.can_undo() {
            cx.acts.push(Action::Undo);
        }
        if theme::icon_button(ui, icons::REDO_2, "Redo (Ctrl+Shift+Z)", false).clicked() && cx.s.can_redo() {
            cx.acts.push(Action::Redo);
        }
        theme::separator_v(ui);
        if theme::icon_button(ui, icons::ZOOM_OUT, "Zoom out", false).clicked() {
            cx.acts.push(Action::ZoomOut);
        }
        if ui.add(egui::Button::new(RichText::new(format!("{:.0}%", cx.ui.zoom * 100.0)).monospace().size(12.0)).min_size(Vec2::new(52.0, 22.0)).frame(false)).on_hover_text("Click to fit to window").clicked() {
            cx.acts.push(Action::ZoomFit);
        }
        if theme::icon_button(ui, icons::ZOOM_IN, "Zoom in", false).clicked() {
            cx.acts.push(Action::ZoomIn);
        }
        if theme::icon_button(ui, icons::SCAN, "Fit to window (Ctrl+0)", false).clicked() {
            cx.acts.push(Action::ZoomFit);
        }
        theme::separator_v(ui);
        if theme::icon_button(ui, icons::RULER, "Rulers", cx.set.show_rulers).clicked() {
            cx.set.show_rulers = !cx.set.show_rulers;
        }
        if theme::icon_button(ui, icons::GRID_3X3, "Grid", cx.set.show_grid).clicked() {
            cx.set.show_grid = !cx.set.show_grid;
        }
        if theme::icon_button(ui, icons::SQUARE_DASHED, "Show widget bounds", cx.set.show_bounds).clicked() {
            cx.set.show_bounds = !cx.set.show_bounds;
        }
        ui.label(theme::faint(ui, "Snap").size(11.5));
        egui::ComboBox::from_id_salt("snap").width(48.0).selected_text(if cx.set.snap <= 1 { "off".to_string() } else { format!("{} px", cx.set.snap) }).show_ui(ui, |ui| {
            for s in [1u32, 2, 4, 5, 8, 10, 16] {
                ui.selectable_value(&mut cx.set.snap, s, if s == 1 { "off".to_string() } else { format!("{s} px") });
            }
        });

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if theme::text_button(ui, &format!("{}  Export", icons::CODE_XML), true).on_hover_text("Generate the code: C, MicroPython, CircuitPython or ESPHome (Ctrl+E)").clicked() {
                cx.acts.push(Action::ExportCode);
            }
            let sim = cx.ui.sim_active;
            let label = if sim { format!("{}  Stop", icons::SQUARE) } else { format!("{}  Run", icons::PLAY) };
            let btn = egui::Button::new(RichText::new(label).color(if sim { p.accent_text } else { p.text })).fill(if sim { p.accent } else { p.bg_raised }).stroke(Stroke::new(1.0, if sim { p.accent } else { p.border_strong }));
            if ui.add(btn).on_hover_text("Run the interactive simulator (F5)").clicked() {
                cx.acts.push(Action::ToggleSim);
            }
            theme::separator_v(ui);
            // device selector
            let cur = cx.s.project.display.device.clone();
            let mut chosen = None;
            egui::ComboBox::from_id_salt("device").width(215.0).selected_text(format!("{}  {}", icons::MONITOR, cur)).show_ui(ui, |ui| {
                for (i, d) in templates::DEVICES.iter().enumerate() {
                    if ui.selectable_label(cur == d.name, d.name).clicked() {
                        chosen = Some(i);
                    }
                }
                ui.separator();
                if ui.button("Custom resolution…").clicked() {
                    cx.acts.push(Action::ShowSettings(SettingsTab::Display));
                    ui.close();
                }
            });
            if let Some(i) = chosen {
                templates::apply_device(&mut cx.s.project, &templates::DEVICES[i]);
                cx.ui.fit_pending = true;
            }
            // dark / light preview of LVGL theme
            let dark = cx.s.project.theme.dark;
            if theme::icon_button(ui, if dark { icons::LIGHTBULB } else { icons::LIGHTBULB }, if dark { "LVGL theme: dark (click for light)" } else { "LVGL theme: light (click for dark)" }, dark).clicked() {
                cx.s.project.theme.dark = !dark;
            }
        });
    });
}

fn center_tabs(ui: &mut Ui, cx: &mut Cx) {
    let p = pal(ui);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 32.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, p.bg_panel);
    ui.painter().line_segment([rect.left_bottom(), rect.right_bottom()], Stroke::new(1.0, p.border));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(Vec2::new(8.0, 0.0))).layout(Layout::left_to_right(Align::Center)));
    child.spacing_mut().item_spacing.x = 4.0;
    // Design / Code switch
    for (tab, label, glyph) in [(CenterTab::Design, "Design", icons::FRAME), (CenterTab::Code, "Code", icons::CODE_XML)] {
        let on = cx.ui.center_tab == tab;
        let r = child.add(egui::Button::new(RichText::new(format!("{glyph}  {label}")).color(if on { p.text } else { p.text_dim })).fill(if on { p.bg_raised } else { egui::Color32::TRANSPARENT }).stroke(Stroke::new(1.0, if on { p.border_strong } else { egui::Color32::TRANSPARENT })));
        if r.clicked() {
            cx.ui.center_tab = tab;
        }
    }
    theme::separator_v(&mut child);
    if cx.ui.center_tab == CenterTab::Design {
        // screen tabs
        let screens: Vec<(u32, String)> = cx.s.project.screens.iter().map(|s| (s.id, s.name.clone())).collect();
        for (id, name) in screens {
            let on = cx.s.current_screen == Some(id);
            let (r, resp) = child.allocate_exact_size(Vec2::new(child.painter().layout_no_wrap(name.clone(), FontId::proportional(12.5), p.text).size().x + 22.0, 24.0), Sense::click());
            if on {
                child.painter().rect(r, 4.0, p.accent.gamma_multiply(0.18), Stroke::new(1.0, p.accent.gamma_multiply(0.7)), egui::StrokeKind::Inside);
            } else if resp.hovered() {
                child.painter().rect_filled(r, 4.0, p.hover);
            }
            child.painter().text(r.center(), Align2::CENTER_CENTER, &name, if on { FontId::new(12.5, FontFamily::Name(theme::MEDIUM.into())) } else { FontId::proportional(12.5) }, if on { p.text } else { p.text_dim });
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
                if ui.button("Duplicate").clicked() {
                    let _ = ops::duplicate_widget(&mut cx.s.project, id);
                    ui.close();
                }
                if cx.s.project.screens.len() > 1 && ui.button("Delete").clicked() {
                    cx.s.selection = vec![id];
                    cx.acts.push(Action::Delete);
                    ui.close();
                }
            });
        }
        if theme::icon_button(&mut child, icons::PLUS, "New screen", false).clicked() {
            cx.acts.push(Action::NewScreen);
        }
    }
    child.with_layout(Layout::right_to_left(Align::Center), |ui| {
        if cx.ui.center_tab == CenterTab::Design {
            if cx.pv.pending {
                ui.label(theme::faint(ui, "rendering…").size(11.0));
            } else {
                ui.label(theme::faint(ui, format!("LVGL · {:.1} ms", cx.pv.last_ms)).size(11.0));
            }
        }
    });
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
        ui.label(theme::muted(ui, format!("{} × {}{}", d.width, d.height, if d.round { " round" } else { "" })).size(11.5));
        let n = cx.s.project.total_widgets();
        ui.label(theme::faint(ui, format!("{} widget{} · {} screen{}", n, if n == 1 { "" } else { "s" }, cx.s.project.screens.len(), if cx.s.project.screens.len() == 1 { "" } else { "s" })).size(11.5));
        if let Some(id) = cx.s.selection.first().copied() {
            if let Some(w) = cx.s.project.find(id) {
                let extra = if cx.s.selection.len() > 1 { format!(" +{}", cx.s.selection.len() - 1) } else { String::new() };
                ui.label(theme::muted(ui, format!("{} ({}){}", w.name, w.kind, extra)).size(11.5));
            }
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            // MCP pill (desktop only: a browser tab cannot run the agent server)
            if !cfg!(target_arch = "wasm32") {
                let (txt, col) = match mcp {
                    (Some(port), _) => (format!("MCP :{port}"), p.ok),
                    (None, Some(_)) => ("MCP error".to_string(), p.danger),
                    _ => ("MCP off".to_string(), p.text_faint),
                };
                let active = cx.now - cx.ui.ai_pulse < 2.0;
                let r = status_button(ui, RichText::new(format!("{}  {}", if active { "◉" } else { "●" }, txt)).color(if active { p.accent } else { col }).size(11.5));
                if r.on_hover_text(match mcp {
                    (Some(_), _) => "An AI agent can connect to this open project. Click for setup.".to_string(),
                    (None, Some(e)) => e.clone(),
                    _ => "MCP server is off. Click to enable.".to_string(),
                }).clicked() {
                    cx.acts.push(Action::ShowMcp);
                }
                if active {
                    ui.label(RichText::new("AI is editing…").color(p.accent).size(11.5));
                }
            }
            // problems
            let (errors, warns) = (cx.ui.problems.1.iter().filter(|i| i.level == lvs_core::validate::Level::Error).count(), cx.ui.problems.1.iter().filter(|i| i.level == lvs_core::validate::Level::Warning).count());
            let (glyph, col, txt) = if errors > 0 { (icons::TRIANGLE_ALERT, p.danger, format!("{errors} error{}", if errors == 1 { "" } else { "s" })) } else if warns > 0 { (icons::TRIANGLE_ALERT, p.warn, format!("{warns} warning{}", if warns == 1 { "" } else { "s" })) } else { (icons::CIRCLE_CHECK_BIG, p.ok, "No problems".to_string()) };
            if status_button(ui, RichText::new(format!("{glyph}  {txt}")).color(col).size(11.5)).on_hover_text("Check the project for problems").clicked() {
                cx.acts.push(Action::Validate);
            }
            if status_button(ui, theme::muted(ui, format!("{}  Console", icons::TERMINAL)).size(11.5)).on_hover_text("Show or hide the console and problems panel").clicked() {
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
    cx.ui.toasts.retain(|t| now - t.born < 4.2);
    let p = palette_of(ctx);
    let screen = ctx.content_rect();
    for (i, t) in cx.ui.toasts.iter().rev().take(4).enumerate() {
        let age = (now - t.born) as f32;
        let alpha = if age > 3.6 { ((4.2 - age) / 0.6).clamp(0.0, 1.0) } else { (age / 0.15).clamp(0.0, 1.0) };
        egui::Area::new(egui::Id::new(("toast", t.born.to_bits(), i))).order(egui::Order::Tooltip).fixed_pos(egui::pos2(screen.center().x, screen.bottom() - 54.0 - i as f32 * 40.0)).pivot(Align2::CENTER_BOTTOM).show(ctx, |ui| {
            egui::Frame::NONE.fill(if t.error { p.danger.gamma_multiply(0.95 * alpha) } else { p.bg_raised.gamma_multiply(alpha) }).stroke(Stroke::new(1.0, if t.error { p.danger } else { p.border_strong }.gamma_multiply(alpha))).corner_radius(5).inner_margin(egui::Margin::symmetric(12, 7)).show(ui, |ui| {
                ui.label(RichText::new(&t.text).color(if t.error { egui::Color32::WHITE } else { p.text }.gamma_multiply(alpha)).size(12.5));
            });
        });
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
    cmds.extend([
        a("Save project", "Ctrl+S", Action::Save),
        a("Open project…", "Ctrl+O", Action::OpenDialog),
        a("New project…", "Ctrl+N", Action::NewProject),
        a("Open example: Forge X1 3D printer", "", Action::OpenExample(0)),
        a("Open example: Thermostat", "", Action::OpenExample(1)),
        a("Open example: Widget gallery", "", Action::OpenExample(2)),
        a("Export code…", "Ctrl+E", Action::ExportCode),
        a("Export screen as PNG…", "", Action::ExportScreenPng),
        a("Create starter project (ESP-IDF / Arduino)…", "", Action::StarterProject),
        a("Run simulator", "F5", Action::ToggleSim),
        a("Undo", "Ctrl+Z", Action::Undo),
        a("Redo", "Ctrl+Shift+Z", Action::Redo),
        a("Duplicate selection", "Ctrl+D", Action::Duplicate),
        a("Delete selection", "Del", Action::Delete),
        a("Zoom to fit", "Ctrl+0", Action::ZoomFit),
        a("Actual size", "Ctrl+1", Action::Zoom100),
        a("New screen", "", Action::NewScreen),
        a("Project display settings", "", Action::ShowSettings(SettingsTab::Display)),
        a("LVGL theme settings", "", Action::ShowSettings(SettingsTab::Theme)),
        a("Export settings", "", Action::ShowSettings(SettingsTab::Export)),
        a("AI agents (MCP) setup", "", Action::ShowMcp),
        a("Toggle interface theme", "", Action::ToggleTheme),
        a("Toggle console", "", Action::ToggleBottom),
        a("Check for problems", "", Action::Validate),
        a("Import asset…", "", Action::ImportAsset),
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
    let mut filtered: Vec<&Cmd> = cmds.iter().filter(|c| q.is_empty() || q.split_whitespace().all(|w| c.label.to_lowercase().contains(w))).take(12).collect();
    if cx.ui.cmd_index >= filtered.len() {
        cx.ui.cmd_index = filtered.len().saturating_sub(1);
    }
    let mut run: Option<usize> = None;
    let screen = ctx.content_rect();
    dialogs::backdrop(ctx);
    egui::Area::new(egui::Id::new("cmdk")).order(egui::Order::Foreground).fixed_pos(egui::pos2(screen.center().x, screen.top() + 90.0)).pivot(Align2::CENTER_TOP).show(ctx, |ui| {
        egui::Frame::NONE.fill(p.bg_panel).stroke(Stroke::new(1.0, p.border_strong)).corner_radius(8).shadow(egui::epaint::Shadow { offset: [0, 10], blur: 30, spread: 0, color: egui::Color32::from_black_alpha(140) }).inner_margin(egui::Margin::same(6)).show(ui, |ui| {
            ui.set_width(520.0);
            let r = ui.add_sized([508.0, 30.0], egui::TextEdit::singleline(&mut cx.ui.cmd_query).hint_text("Type a command, widget or screen…").font(FontId::proportional(14.0)).margin(Vec2::new(8.0, 6.0)));
            r.request_focus();
            if r.changed() {
                cx.ui.cmd_index = 0;
            }
            ui.add_space(4.0);
            for (i, c) in filtered.iter().enumerate() {
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(508.0, 26.0), Sense::click());
                if i == cx.ui.cmd_index {
                    ui.painter().rect_filled(rect, 4.0, p.accent.gamma_multiply(0.2));
                } else if resp.hovered() {
                    ui.painter().rect_filled(rect, 4.0, p.hover);
                }
                ui.painter().text(rect.left_center() + Vec2::new(10.0, 0.0), Align2::LEFT_CENTER, &c.label, FontId::proportional(13.0), p.text);
                ui.painter().text(rect.right_center() - Vec2::new(10.0, 0.0), Align2::RIGHT_CENTER, &c.hint, FontId::proportional(11.5), p.text_faint);
                if resp.clicked() {
                    run = Some(i);
                }
            }
            if filtered.is_empty() {
                ui.label(theme::faint(ui, "  No matches"));
            }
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
    filtered.clear();
}
