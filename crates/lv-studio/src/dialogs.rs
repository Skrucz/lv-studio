//! Modal dialogs.

use eframe::egui::{self, Align2, RichText, Ui, Vec2};

use lvs_core::templates;

use crate::icons;
use crate::state::*;
use crate::theme::{self, pal};

/// Folder picker for the export folder. Starts at the current setting when it exists, else at the project folder.
#[cfg(not(target_arch = "wasm32"))]
pub fn pick_export_dir(project_dir: Option<&std::path::Path>, current: &str) -> Option<std::path::PathBuf> {
    let mut dlg = rfd::FileDialog::new().set_title("Choose the output folder for the generated code");
    let current = std::path::Path::new(current.trim());
    let start = if current.as_os_str().is_empty() {
        None
    } else if current.is_absolute() {
        Some(current.to_path_buf())
    } else {
        project_dir.map(|b| b.join(current))
    };
    match (start, project_dir) {
        (Some(s), _) if s.exists() => dlg = dlg.set_directory(s),
        (_, Some(d)) => dlg = dlg.set_directory(d),
        _ => {}
    }
    dlg.pick_folder()
}

fn window(_ctx: &egui::Context, title: &str, width: f32) -> egui::Window<'static> {
    egui::Window::new(RichText::new(title.to_string()).family(egui::FontFamily::Name(theme::SEMIBOLD.into())).size(14.0))
        .title_bar(!title.is_empty())
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .fixed_size(Vec2::new(width, 0.0))
        .order(egui::Order::Foreground)
}

/// Dim the rest of the UI while a dialog is open.
pub fn backdrop(ctx: &egui::Context) {
    let screen = ctx.content_rect();
    egui::Area::new(egui::Id::new("backdrop")).order(egui::Order::Middle).fixed_pos(screen.min).show(ctx, |ui| {
        let (rect, _) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
        ui.painter().rect_filled(rect, 0.0, egui::Color32::from_black_alpha(110));
    });
}

/// The choices of the "what do you want to export?" question: `(language id, title, what it produces)`.
const LANGUAGE_CARDS: &[(&str, &str, &str)] = &[
    ("c", "C (LVGL)", "LVGL C sources with a CMake or ESP-IDF build file. For ESP-IDF, Arduino and anything else that builds C."),
    ("micropython", "MicroPython", "Python for the lvgl module of lv_micropython / lvgl_micropython: ui.py, ui_helpers.py, ui_events.py and the assets folder."),
    ("circuitpython", "CircuitPython", "The same Python for CircuitPython firmware built with the lvgl module of omnipython-lvgl (CircuitPython does not include LVGL by default)."),
    ("esphome", "ESPHome", "YAML for ESPHome's lvgl: component: a package plus a device file and a preview that runs on your computer."),
];

pub fn show(ctx: &egui::Context, cx: &mut Cx) {
    let Some(dialog) = cx.ui.dialog.clone() else { return };
    backdrop(ctx);
    let mut close = false;
    match dialog {
        Dialog::NewProject(mut form) => {
            let (create, cancel) = crate::newproject::new_project(ctx, cx, &mut form);
            if create {
                // create_project replaces the dialog with the starter project offer when the board has one
                cx.ui.dialog = None;
                crate::app::create_project(cx, &form);
            } else if cancel {
                close = true;
            } else {
                cx.ui.dialog = Some(Dialog::NewProject(form));
            }
        }
        Dialog::StarterProject(mut form) => {
            let (create, cancel) = crate::newproject::starter(ctx, cx, &mut form);
            if create {
                close = true;
                crate::app::create_starter(cx, &form);
            } else if cancel {
                close = true;
            } else {
                cx.ui.dialog = Some(Dialog::StarterProject(form));
            }
        }
        Dialog::ProjectSettings(mut tab) => {
            window(ctx, "Project settings", 520.0).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    for (t, l) in [(SettingsTab::Display, "Display"), (SettingsTab::Theme, "LVGL theme"), (SettingsTab::Hardware, "Hardware"), (SettingsTab::Export, "Code export")] {
                        if theme::chip(ui, l, tab == t).clicked() {
                            tab = t;
                        }
                    }
                });
                ui.add_space(6.0);
                ui.spacing_mut().item_spacing.y = 8.0;
                match tab {
                    SettingsTab::Display => {
                        let cur = cx.s.project.display.device.clone();
                        let mut chosen: Option<usize> = None;
                        form_row(ui, "Preset", |ui| {
                            egui::ComboBox::from_id_salt("ps-device").width(ui.available_width() - 4.0).truncate().selected_text(cur.clone()).show_ui(ui, |ui| {
                                for (i, dev) in templates::DEVICES.iter().enumerate() {
                                    if ui.selectable_label(cur == dev.name, dev.name).clicked() {
                                        chosen = Some(i);
                                    }
                                }
                            });
                        });
                        if let Some(i) = chosen {
                            templates::apply_device(&mut cx.s.project, &templates::DEVICES[i]);
                            cx.ui.fit_pending = true;
                        }
                        let d = &mut cx.s.project.display;
                        form_row(ui, "Resolution", |ui| {
                            let (mut w, mut h) = (d.width, d.height);
                            ui.add(egui::DragValue::new(&mut w).range(16..=8192).suffix(" px"));
                            ui.label("×");
                            ui.add(egui::DragValue::new(&mut h).range(16..=8192).suffix(" px"));
                            if (w, h) != (d.width, d.height) {
                                d.width = w;
                                d.height = h;
                                d.device = format!("Custom {w}x{h}");
                                for s in cx.s.project.screens.iter_mut() {
                                    s.w = lvs_core::Dim::Px(w as i32);
                                    s.h = lvs_core::Dim::Px(h as i32);
                                }
                                cx.ui.fit_pending = true;
                            }
                        });
                        let d = &mut cx.s.project.display;
                        form_row(ui, "Round display", |ui| {
                            theme::toggle(ui, &mut d.round);
                        });
                        form_row(ui, "DPI", |ui| {
                            ui.add(egui::DragValue::new(&mut d.dpi).range(40..=600));
                            ui.label(theme::faint(ui, "LV_DPI_DEF · affects theme sizes").size(11.0));
                        });
                        form_row(ui, "Color format", |ui| {
                            fn label(f: &str) -> String {
                                match f {
                                    "RGB565" => "RGB565 · 16-bit".into(),
                                    "RGB888" => "RGB888 · 24-bit".into(),
                                    "ARGB8888" => "ARGB8888 · 32-bit".into(),
                                    "XRGB8888" => "XRGB8888 · 32-bit".into(),
                                    other => other.to_string(),
                                }
                            }
                            egui::ComboBox::from_id_salt("ps-cf").selected_text(label(&d.color_format)).show_ui(ui, |ui| {
                                for f in ["RGB565", "RGB888", "ARGB8888", "XRGB8888"] {
                                    ui.selectable_value(&mut d.color_format, f.to_string(), label(f));
                                }
                            });
                            ui.label(theme::faint(ui, "the preview renders in it, like the device").size(11.0));
                        });
                    }
                    SettingsTab::Theme => {
                        let t = &mut cx.s.project.theme;
                        form_row(ui, "Theme", |ui| {
                            egui::ComboBox::from_id_salt("ps-theme").selected_text(t.kind.clone()).show_ui(ui, |ui| {
                                for k in ["default", "simple", "mono", "none"] {
                                    ui.selectable_value(&mut t.kind, k.to_string(), k);
                                }
                            });
                        });
                        form_row(ui, "Dark mode", |ui| {
                            theme::toggle(ui, &mut t.dark);
                        });
                        form_row(ui, "Primary", |ui| {
                            crate::fields::color_edit(ui, "theme-primary", &mut t.primary);
                        });
                        form_row(ui, "Secondary", |ui| {
                            crate::fields::color_edit(ui, "theme-secondary", &mut t.secondary);
                        });
                        let refs = crate::fields::Refs::from_project(&cx.s.project);
                        let t = &mut cx.s.project.theme;
                        form_row(ui, "Default font", |ui| {
                            crate::fields::font_edit(ui, "theme-font", &mut t.font, &refs);
                        });
                        ui.label(theme::faint(ui, "This is LVGL's own theme, evaluated by the real library — the preview is exact.").size(11.0));
                    }
                    SettingsTab::Hardware => {
                        let board = lvs_core::boards::board(&cx.s.project.display.board).filter(|b| b.hardware.is_some());
                        let has_hw = cx.s.project.display.hw.is_some();
                        if let (Some(b), false) = (board, has_hw) {
                            ui.add(egui::Label::new(format!("This project is for the {}. Its starter projects use the board's own hardware description.", b.name)).wrap());
                            ui.horizontal(|ui| {
                                if ui.button("Customise the hardware").clicked() {
                                    cx.s.project.display.hw = b.hardware.map(|f| f());
                                }
                                if theme::text_button(ui, "Create starter project…", true).clicked() {
                                    cx.acts.push(Action::StarterProject);
                                    close = true;
                                }
                            });
                        } else {
                            let size = (cx.s.project.display.width, cx.s.project.display.height);
                            let mut hw = cx.s.project.display.hw.take();
                            let r = egui::ScrollArea::vertical()
                                .max_height(460.0)
                                .min_scrolled_height(460.0) // inside an auto-sized window egui would otherwise squeeze it to ~64 px
                                .auto_shrink([false, true])
                                .show(ui, |ui| crate::hwedit::hw_editor(ui, "ps-hw", &mut hw, size))
                                .inner;
                            cx.s.project.display.hw = hw;
                            if let Some((w, h)) = r.new_size {
                                lvs_core::board_project::set_size(&mut cx.s.project, w, h);
                            }
                            let ready = cx.s.project.display.hw.as_ref().map(|h| !lvs_core::board_project::available(h).is_empty()).unwrap_or(false);
                            ui.horizontal(|ui| {
                                if ready && theme::text_button(ui, "Create starter project…", true).clicked() {
                                    cx.acts.push(Action::StarterProject);
                                    close = true;
                                }
                                if has_hw && ui.button("Remove hardware description").clicked() {
                                    cx.s.project.display.hw = None;
                                }
                            });
                        }
                    }
                    SettingsTab::Export => {
                        let e = &mut cx.s.project.export;
                        let before = e.language.clone();
                        let mut chosen = before.clone();
                        form_row(ui, "Export as", |ui| {
                            for (id, label) in lvs_core::LANGUAGES {
                                ui.selectable_value(&mut chosen, id.to_string(), *label);
                            }
                        });
                        if chosen != before {
                            e.set_language(&chosen);
                        }
                        let lang = e.language.clone();
                        ui.label(theme::faint(
                            ui,
                            match lang.as_str() {
                                "micropython" => "Python for the lvgl module of lv_micropython: ui.py, ui_helpers.py, ui_events.py and the assets folder.",
                                "circuitpython" => "The same Python for CircuitPython firmware with the lvgl module of omnipython-lvgl (LVGL 9.6): ui.py, ui_helpers.py, ui_events.py and the assets folder.",
                                "esphome" => "YAML for ESPHome's lvgl: component: ui.yaml (a package), device.yaml, preview.yaml (runs on your computer). ESPHome bundles LVGL 9.6.",
                                _ => "LVGL C sources with a CMake or ESP-IDF build file.",
                            },
                        ).size(10.5));
                        if lang != "esphome" {
                            form_row(ui, "LVGL version", |ui| {
                                egui::ComboBox::from_id_salt("ps-lvgl-version").selected_text(format!("LVGL {}", e.lvgl_version)).show_ui(ui, |ui| {
                                    for v in lvs_core::compat::SUPPORTED.iter().rev() {
                                        ui.selectable_value(&mut e.lvgl_version, v.to_string(), format!("LVGL {v}"));
                                    }
                                });
                                ui.label(theme::faint(ui, match lang.as_str() { "c" => "the exported C uses this release's API", "circuitpython" => "omnipython-lvgl bundles the newest release (9.6)", _ => "the release your firmware bundles: 9.3 for lv_micropython, 9.4 for lvgl_micropython" }).size(11.0));
                            });
                            if lvs_core::compat::Target::parse(&e.lvgl_version).map(|t| !t.has("observer")).unwrap_or(false) && !cx.s.project.variables.is_empty() && lang == "c" {
                                ui.label(theme::faint(ui, "Variables and bindings need LVGL 9.1+ and are left out of the export.").size(10.5));
                            }
                        }
                        #[cfg(target_arch = "wasm32")]
                        ui.label(theme::faint(ui, "Export (Ctrl+E) downloads the generated code as a zip file.").size(10.5));
                        #[cfg(not(target_arch = "wasm32"))]
                        let base = cx.s.project_dir();
                        let e = &mut cx.s.project.export;
                        #[cfg(not(target_arch = "wasm32"))]
                        form_row(ui, "Output folder", |ui| {
                            ui.add_sized([(ui.available_width() - 104.0).max(60.0), 24.0], egui::TextEdit::singleline(&mut e.out_dir).hint_text("Not set: asked on the next export"));
                            let browse = ui.button(format!("{}  Browse…", icons::FOLDER_OPEN)).on_hover_text("Choose the folder the generated code is written to");
                            if browse.clicked() {
                                if let Some(dir) = pick_export_dir(base.as_deref(), &e.out_dir) {
                                    e.out_dir = lvs_core::model::ExportCfg::store_dir(&dir, base.as_deref());
                                }
                            }
                        });
                        #[cfg(not(target_arch = "wasm32"))]
                        ui.label(theme::faint(ui, "Export (Ctrl+E) writes here without asking. Relative paths are relative to the project file.").size(10.5));
                        form_row(ui, "Symbol prefix", |ui| {
                            let mut p = e.prefix.clone();
                            if ui.add_sized([ui.available_width() - 4.0, 24.0], egui::TextEdit::singleline(&mut p)).changed() && lvs_core::ops::is_c_ident(&p) {
                                e.prefix = p;
                            }
                        });
                        if lang == "c" {
                        form_row(ui, "LVGL include", |ui| {
                            ui.add_sized([ui.available_width() - 4.0, 24.0], egui::TextEdit::singleline(&mut e.lvgl_include));
                        });
                        }
                        if lang != "esphome" {
                        form_row(ui, "Images", |ui| {
                            ui.selectable_value(&mut e.image_mode, "c_array".to_string(), if lang == "c" { "C arrays" } else { "Raw pixels" });
                            ui.selectable_value(&mut e.image_mode, "file".to_string(), "Files");
                        });
                        if e.image_mode == "file" {
                            form_row(ui, "File prefix", |ui| {
                                ui.add_sized([ui.available_width() - 4.0, 24.0], egui::TextEdit::singleline(&mut e.file_prefix).hint_text("S:"));
                            });
                        }
                        }
                        if lang == "c" {
                        form_row(ui, "Build files", |ui| {
                            ui.selectable_value(&mut e.build_system, "cmake".to_string(), "CMake");
                            ui.selectable_value(&mut e.build_system, "esp_idf".to_string(), "ESP-IDF");
                            ui.selectable_value(&mut e.build_system, "none".to_string(), "None");
                        });
                        if e.build_system == "esp_idf" {
                            form_row(ui, "LVGL component", |ui| {
                                ui.add_sized([ui.available_width() - 4.0, 24.0], egui::TextEdit::singleline(&mut e.lvgl_component).hint_text("lvgl__lvgl"));
                            });
                            ui.label(theme::faint(ui, "lvgl__lvgl: LVGL from the component registry. lvgl: LVGL copied into components/.").size(10.5));
                        }
                        form_row(ui, "Split screens", |ui| {
                            theme::toggle(ui, &mut e.split_screens);
                        });
                        }
                        form_row(ui, "Event stubs", |ui| {
                            theme::toggle(ui, &mut e.event_stubs);
                        });
                        if lang == "c" {
                            ui.label(theme::faint(ui, "On: export creates ui_events.c with empty handler bodies. Off: define your handlers in your own C/C++ files; prototypes stay in ui_events.h.").size(10.5));
                        }
                    }
                }
                ui.add_space(6.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if theme::text_button(ui, "Done", true).clicked() {
                        close = true;
                    }
                });
            });
            if !close {
                cx.ui.dialog = Some(Dialog::ProjectSettings(tab));
            }
        }
        Dialog::ChooseLanguage(mut choice) => {
            let mut go = false;
            let mut cancel = false;
            window(ctx, "What do you want to export?", 500.0).show(ctx, |ui| {
                let p = pal(ui);
                ui.label(theme::faint(ui, "Pick the language of the generated code. You are asked once: the choice is saved with the project and used for new projects. Change it any time under Project, Export settings.").size(11.0));
                ui.add_space(6.0);
                for (id, title, text) in LANGUAGE_CARDS {
                    let selected = choice == *id;
                    let r = egui::Frame::new()
                        .fill(if selected { p.bg_raised } else { p.bg_panel })
                        .stroke(egui::Stroke::new(if selected { 1.5 } else { 1.0 }, if selected { p.accent } else { p.border }))
                        .corner_radius(6.0)
                        .inner_margin(egui::Margin::symmetric(10, 7))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(RichText::new(*title).family(egui::FontFamily::Name(theme::SEMIBOLD.into())).size(13.0));
                            ui.label(theme::faint(ui, *text).size(11.0));
                        })
                        .response
                        .interact(egui::Sense::click())
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    if r.clicked() {
                        choice = id.to_string();
                    }
                    ui.add_space(3.0);
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if theme::text_button(ui, "Export", true).clicked() {
                        go = true;
                    }
                    if ui.button("Cancel").clicked() {
                        cancel = true;
                    }
                });
            });
            if go {
                cx.s.project.export.set_language(&choice);
                cx.set.export_language = choice;
                cx.acts.push(Action::ExportCode);
                close = true;
            } else if cancel {
                close = true;
            } else {
                cx.ui.dialog = Some(Dialog::ChooseLanguage(choice));
            }
        }
        Dialog::Mcp => {
            window(ctx, "AI agents · MCP server", 560.0).show(ctx, |ui| {
                let p = pal(ui);
                ui.spacing_mut().item_spacing.y = 8.0;
                let port = cx.set.mcp_port;
                if cfg!(target_arch = "wasm32") {
                    ui.label("LV Studio speaks the Model Context Protocol, so AI agents can design with the same document you have open: add widgets, restyle, render screenshots, test interactions and export code.");
                    ui.label(theme::muted(ui, "A web page cannot run that server. Install the desktop app (it is the same editor) to connect an agent, or use `lv-studio mcp project.lvstudio` to let an agent edit a project file without the GUI. Projects open in both: Save here, then open the file there.").size(12.0));
                    let _ = (port, &p);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if theme::text_button(ui, "Close", true).clicked() {
                            close = true;
                        }
                    });
                    return;
                }
                ui.label("LV Studio speaks the Model Context Protocol, so AI agents can design with the same document you have open: add widgets, restyle, render screenshots, test interactions and export code.");
                ui.horizontal(|ui| {
                    let mut on = cx.set.mcp_enabled;
                    if theme::toggle(ui, &mut on).changed() {
                        cx.set.mcp_enabled = on;
                        cx.acts.push(Action::ToggleMcp);
                    }
                    ui.label(if cx.set.mcp_enabled { "Live server enabled on 127.0.0.1 (local only)" } else { "Live server disabled" });
                });
                ui.label(theme::muted(ui, "Live — agents edit this open project").size(12.0));
                snippet(ui, cx, &format!("claude mcp add --transport http lv-studio http://127.0.0.1:{port}/mcp"));
                ui.label(theme::muted(ui, "Generic JSON config (clients with HTTP support)").size(12.0));
                snippet(ui, cx, &format!("{{\n  \"mcpServers\": {{\n    \"lv-studio\": {{ \"type\": \"http\", \"url\": \"http://127.0.0.1:{port}/mcp\" }}\n  }}\n}}"));
                ui.label(theme::muted(ui, "Headless — agents edit a project file without the GUI").size(12.0));
                let exe = std::env::current_exe().map(|p| p.to_string_lossy().to_string()).unwrap_or_else(|_| "lv-studio".into());
                snippet(ui, cx, &format!("{{\n  \"mcpServers\": {{\n    \"lv-studio\": {{ \"command\": \"{exe}\", \"args\": [\"mcp\", \"/path/to/project.lvstudio\"] }}\n  }}\n}}"));
                ui.label(theme::faint(ui, "The endpoint only accepts local connections and rejects browser cross-origin requests.").size(11.0));
                let _ = p;
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if theme::text_button(ui, "Close", true).clicked() {
                        close = true;
                    }
                });
            });
        }
        Dialog::Shortcuts => {
            window(ctx, "Keyboard shortcuts", 480.0).show(ctx, |ui| {
                let rows: &[(&str, &str)] = &[
                    ("Ctrl+N / O / S", "New / open / save project"),
                    ("Ctrl+Shift+S", "Save as"),
                    ("Ctrl+Z / Ctrl+Shift+Z", "Undo / redo"),
                    ("Ctrl+C / X / V", "Copy / cut / paste widget"),
                    ("Ctrl+D", "Duplicate"),
                    ("Delete", "Delete selection"),
                    ("Arrow keys (Shift = ×10)", "Nudge selection"),
                    ("F2", "Rename"),
                    ("Double-click", "Edit text in place"),
                    ("Ctrl+K", "Command palette"),
                    ("F5", "Run / stop the simulator"),
                    ("Esc", "Deselect · stop simulator"),
                    ("Ctrl + scroll, Ctrl +/-", "Zoom"),
                    ("Middle drag / Space + drag", "Pan the canvas"),
                    ("Ctrl+0 / Ctrl+1", "Zoom to fit / 100 %"),
                    ("Ctrl+E", "Export code"),
                ];
                egui::Grid::new("shortcuts").num_columns(2).spacing([20.0, 6.0]).show(ui, |ui| {
                    for (k, d) in rows {
                        ui.label(RichText::new(*k).monospace().size(12.0).color(pal(ui).accent));
                        ui.label(*d);
                        ui.end_row();
                    }
                });
                ui.add_space(6.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if theme::text_button(ui, "Close", true).clicked() {
                        close = true;
                    }
                });
            });
        }
        Dialog::About => {
            window(ctx, "About LV Studio", 440.0).show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                ui.label(theme::semibold("LV Studio").size(20.0));
                ui.label(theme::muted(ui, format!("Version {} · a visual UI designer for LVGL", env!("CARGO_PKG_VERSION"))));
                ui.add_space(4.0);
                ui.label("The canvas is rendered by the real LVGL 9.6 library running in a sandboxed worker process, so what you design is what your device shows. Generated C code uses the same instructions the preview executes.");
                ui.add_space(4.0);
                ui.label(theme::faint(ui, "LVGL is © LVGL Kft., MIT licensed. Inter (OFL), JetBrains Mono (OFL) and Lucide icons (ISC) are bundled.").size(11.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if theme::text_button(ui, "Close", true).clicked() {
                        close = true;
                    }
                });
            });
        }
        Dialog::ConfirmDiscard(pending) => {
            window(ctx, "Unsaved changes", 420.0).show(ctx, |ui| {
                ui.label(format!("“{}” has unsaved changes.", cx.s.project.name));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if theme::text_button(ui, "Save", true).clicked() {
                        cx.ui.after_save = Some(*pending.clone());
                        cx.acts.push(Action::Save);
                        close = true;
                    }
                    if ui.button("Discard").clicked() {
                        crate::app::run_pending(cx, *pending.clone());
                        close = true;
                    }
                    if ui.button("Cancel").clicked() {
                        close = true;
                    }
                });
            });
        }
        Dialog::Welcome => {
            window(ctx, "", 560.0).show(ctx, |ui| {
                let p = pal(ui);
                ui.spacing_mut().item_spacing.y = 8.0;
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(theme::semibold("LV").size(30.0).color(p.accent));
                    ui.label(theme::semibold("Studio").size(30.0));
                });
                ui.label(theme::muted(ui, "Design LVGL user interfaces visually. Rendered by the real LVGL library, exported as clean C.").size(13.0));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if ui.add_sized([170.0, 56.0], egui::Button::new(RichText::new(format!("{}  New project", icons::FILE_PLUS)).size(14.0))).clicked() {
                        cx.acts.push(Action::NewProject);
                        close = true;
                    }
                    if ui.add_sized([170.0, 56.0], egui::Button::new(RichText::new(format!("{}  Open project…", icons::FOLDER_OPEN)).size(14.0))).clicked() {
                        cx.acts.push(Action::OpenDialog);
                        close = true;
                    }
                });
                ui.add_space(6.0);
                ui.label(theme::semibold("Examples").size(12.5));
                for (i, (title, desc, _)) in templates::EXAMPLES.iter().enumerate() {
                    ui.horizontal(|ui| {
                        if ui.link(format!("{}  {}", icons::PLAY, title)).clicked() {
                            cx.acts.push(Action::OpenExample(i));
                            close = true;
                        }
                        ui.label(theme::faint(ui, *desc).size(11.0));
                    });
                }
                if !cx.set.recent.is_empty() {
                    ui.add_space(6.0);
                    ui.label(theme::semibold("Recent").size(12.5));
                    for r in cx.set.recent.clone().into_iter().filter(|r| std::path::Path::new(r).exists()).take(5) {
                        let name = std::path::Path::new(&r).file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or(r.clone());
                        ui.horizontal(|ui| {
                            if ui.link(format!("{}  {}", icons::FILE_CODE, name)).clicked() {
                                cx.acts.push(Action::OpenPath(std::path::PathBuf::from(&r)));
                                close = true;
                            }
                            ui.label(theme::faint(ui, &r).size(11.0));
                        });
                    }
                }
                ui.add_space(6.0);
                ui.label(theme::faint(ui, format!("v{} · Ctrl+K opens the command palette · Help ▸ AI agents shows how to connect an MCP client", env!("CARGO_PKG_VERSION"))).size(11.0));
            });
        }
    }
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        close = true;
    }
    if close {
        cx.ui.dialog = None;
    }
}

fn form_row(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(Vec2::new(110.0, 24.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_min_size(Vec2::new(110.0, 24.0));
            ui.label(theme::muted(ui, label));
        });
        add(ui);
    });
}

fn snippet(ui: &mut Ui, cx: &mut Cx, text: &str) {
    let p = pal(ui);
    egui::Frame::NONE.fill(p.bg_input).stroke(egui::Stroke::new(1.0, p.border)).corner_radius(4).inner_margin(egui::Margin::same(8)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.add(egui::Label::new(RichText::new(text).monospace().size(11.5)).wrap().selectable(true));
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
            if ui.small_button(format!("{}  Copy", icons::COPY)).clicked() {
                ui.ctx().copy_text(text.to_string());
                cx.acts.push(Action::Toast("Copied".into(), false));
            }
        });
    });
}
