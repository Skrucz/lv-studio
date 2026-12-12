//! The "New project" screen (vendor tabs, display cards, per-display options) and the starter project dialog.

use eframe::egui::{self, Align, Align2, Layout, RichText, Sense, Stroke, Ui, Vec2};

use lvs_core::boards::{self, Board, Choices};
use lvs_core::hw::Framework;
use lvs_core::templates;

use crate::boardimg;
use crate::state::*;
use crate::theme::{self, pal};

const CARD: Vec2 = Vec2::new(150.0, 152.0);

fn window(title: &str, width: f32) -> egui::Window<'static> {
    egui::Window::new(RichText::new(title.to_string()).family(egui::FontFamily::Name(theme::SEMIBOLD.into())).size(14.0))
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .fixed_size(Vec2::new(width, 0.0))
        .order(egui::Order::Foreground)
}

fn row(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(Vec2::new(96.0, 24.0), Layout::left_to_right(Align::Center), |ui| {
            ui.set_min_size(Vec2::new(96.0, 24.0));
            ui.label(theme::muted(ui, label));
        });
        add(ui);
    });
}

/// One display in the grid: photo, name, resolution.
fn card(ui: &mut Ui, cx: &mut Cx, b: &Board, selected: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(CARD, Sense::click());
    let p = pal(ui);
    let hovered = resp.hovered();
    ui.painter().rect_filled(rect, 6.0, if selected { p.hover } else if hovered { p.bg_raised } else { p.bg_input });
    ui.painter().rect_stroke(rect, 6.0, Stroke::new(if selected { 1.5 } else { 1.0 }, if selected { p.accent } else { p.border }), egui::StrokeKind::Inside);
    let img = egui::Rect::from_min_size(rect.min + Vec2::new(8.0, 8.0), Vec2::new(CARD.x - 16.0, 78.0));
    boardimg::paint(ui, &mut cx.ui.thumbs, b.image, img);
    let name_pos = rect.left_top() + Vec2::new(10.0, 94.0);
    let font = egui::FontId::new(12.0, egui::FontFamily::Name(theme::SEMIBOLD.into()));
    let galley = ui.painter().layout(b.name.to_string(), font, p.text, CARD.x - 20.0);
    ui.painter().galley(name_pos, galley, p.text);
    let sub = if b.custom_size { "Any resolution".to_string() } else { format!("{} × {}", b.width, b.height) };
    ui.painter().text(rect.left_bottom() + Vec2::new(10.0, -8.0), Align2::LEFT_BOTTOM, sub, egui::FontId::proportional(11.0), p.text_faint);
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// Everything about the selected display: photo, specs and the options with their defaults.
fn details(ui: &mut Ui, cx: &mut Cx, form: &mut NewProjectForm) {
    let Some(b) = boards::board(form.board) else { return };
    let p = pal(ui);
    ui.spacing_mut().item_spacing.y = 6.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 118.0), Sense::hover());
    ui.painter().rect_filled(rect, 6.0, p.bg_input);
    boardimg::paint(ui, &mut cx.ui.thumbs, b.image, rect.shrink(4.0));
    ui.label(theme::semibold(b.name).size(14.0));
    ui.add(egui::Label::new(theme::muted(ui, b.summary).size(11.5)).wrap());
    if !b.specs.is_empty() {
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            for (k, v) in b.specs {
                ui.horizontal(|ui| {
                ui.allocate_ui_with_layout(Vec2::new(86.0, 16.0), Layout::left_to_right(Align::Min), |ui| {
                    ui.set_min_width(86.0);
                    ui.label(theme::faint(ui, *k).size(11.0));
                });
                ui.add(egui::Label::new(theme::muted(ui, *v).size(11.0)).wrap());
            });
            }
        });
    }
    ui.add_space(2.0);
    ui.separator();

    row(ui, "Project name", |ui| {
        ui.add_sized([ui.available_width(), 24.0], egui::TextEdit::singleline(&mut form.name));
    });
    let c = &mut form.choices;
    row(ui, "Resolution", |ui| {
        if b.custom_size {
            ui.add(egui::DragValue::new(&mut c.width).range(16..=4096).suffix(" px"));
            ui.label("×");
            ui.add(egui::DragValue::new(&mut c.height).range(16..=4096).suffix(" px"));
        } else {
            ui.label(format!("{} × {} px", b.width, b.height));
            ui.label(theme::faint(ui, "fixed by the display").size(10.5));
        }
    });
    if b.custom_size {
        row(ui, "Preset", |ui| {
            egui::ComboBox::from_id_salt("np-preset").width(ui.available_width() - 4.0).truncate().selected_text("Fill in from a common size…").show_ui(ui, |ui| {
                for d in templates::DEVICES {
                    if ui.selectable_label(false, d.name).clicked() {
                        c.width = d.width;
                        c.height = d.height;
                        c.round = d.round;
                        c.color_format = d.color_format.to_string();
                        c.dpi = d.dpi;
                    }
                }
            });
        });
        row(ui, "Shape", |ui| {
            ui.selectable_value(&mut c.round, false, "Rectangle");
            ui.selectable_value(&mut c.round, true, "Round");
        });
    }
    row(ui, "Colours", |ui| {
        if b.color_formats.len() > 1 {
            egui::ComboBox::from_id_salt("np-cf").width(ui.available_width() - 4.0).selected_text(c.color_format.clone()).show_ui(ui, |ui| {
                for f in b.color_formats {
                    ui.selectable_value(&mut c.color_format, f.to_string(), *f);
                }
            });
        } else {
            ui.label(&c.color_format);
            ui.label(theme::faint(ui, "what this display uses").size(10.5));
        }
    });
    row(ui, "Pixel density", |ui| {
        ui.add(egui::DragValue::new(&mut c.dpi).range(40..=600).suffix(" dpi"));
        ui.label(theme::faint(ui, "sizes LVGL's theme").size(10.5));
    });
    row(ui, "Start from", |ui| {
        egui::ComboBox::from_id_salt("np-template").width(ui.available_width() - 4.0).truncate().selected_text(["Blank screen", "Hello world", "Example: thermostat", "Example: 3D printer"][form.template]).show_ui(ui, |ui| {
            for (i, l) in ["Blank screen", "Hello world", "Example: thermostat (480 × 320)", "Example: 3D printer (800 × 480)"].iter().enumerate() {
                ui.selectable_value(&mut form.template, i, *l);
            }
        });
    });
    row(ui, "Theme", |ui| {
        ui.selectable_value(&mut form.dark, false, "Light");
        ui.selectable_value(&mut form.dark, true, "Dark");
    });
    if b.custom_size {
        ui.add_space(4.0);
        ui.separator();
        ui.label(theme::semibold("Starter project hardware (optional)").size(12.5));
        let size = (form.choices.width, form.choices.height);
        let r = crate::hwedit::hw_editor(ui, "np-hw", &mut form.hw, size);
        if let Some((w, h)) = r.new_size {
            form.choices.width = w;
            form.choices.height = h;
        }
    }
}

/// Returns `(create, close)`.
pub fn new_project(ctx: &egui::Context, cx: &mut Cx, form: &mut NewProjectForm) -> (bool, bool) {
    let (mut create, mut close) = (false, false);
    window("New project", 900.0).show(ctx, |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        // vendor tabs
        ui.horizontal(|ui| {
            for v in boards::VENDORS {
                if boards::boards_of(v.id).next().is_none() {
                    continue;
                }
                if theme::chip(ui, v.name, form.vendor == v.id).clicked() && form.vendor != v.id {
                    form.vendor = v.id;
                    if let Some(first) = boards::boards_of(v.id).next() {
                        select(form, first);
                    }
                }
            }
        });
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            // grid of displays
            ui.allocate_ui_with_layout(Vec2::new(480.0, 520.0), Layout::top_down(Align::Min), |ui| {
                ui.set_min_size(Vec2::new(480.0, 520.0));
                egui::ScrollArea::vertical().id_salt("np-grid").auto_shrink([false, false]).show(ui, |ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(10.0);
                    ui.horizontal_wrapped(|ui| {
                        for b in boards::boards_of(form.vendor) {
                            if card(ui, cx, b, form.board == b.id).clicked() {
                                select(form, b);
                            }
                        }
                    });
                });
            });
            ui.allocate_ui_with_layout(Vec2::new(376.0, 520.0), Layout::top_down(Align::Min), |ui| {
                ui.set_min_width(376.0);
                egui::ScrollArea::vertical().id_salt("np-details").auto_shrink([false, true]).show(ui, |ui| details(ui, cx, form));
            });
        });
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if theme::text_button(ui, "Create project", true).clicked() {
                    create = true;
                }
                if ui.button("Cancel").clicked() {
                    close = true;
                }
            });
        });
    });
    (create, close)
}

fn select(form: &mut NewProjectForm, b: &'static Board) {
    form.board = b.id;
    form.choices = Choices::for_board(b);
}

// ---------------------------------------------------------------------------------------------
// Starter project
// ---------------------------------------------------------------------------------------------

fn framework_card(ui: &mut Ui, fw: Framework, selected: bool, blurb: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width().min(250.0), 86.0), Sense::click());
    let p = pal(ui);
    ui.painter().rect_filled(rect, 6.0, if selected { p.hover } else if resp.hovered() { p.bg_raised } else { p.bg_input });
    ui.painter().rect_stroke(rect, 6.0, Stroke::new(if selected { 1.5 } else { 1.0 }, if selected { p.accent } else { p.border }), egui::StrokeKind::Inside);
    ui.painter().text(rect.left_top() + Vec2::new(12.0, 10.0), Align2::LEFT_TOP, fw.label(), egui::FontId::new(14.0, egui::FontFamily::Name(theme::SEMIBOLD.into())), p.text);
    let g = ui.painter().layout(blurb.to_string(), egui::FontId::proportional(11.0), p.text_dim, rect.width() - 24.0);
    ui.painter().galley(rect.left_top() + Vec2::new(12.0, 32.0), g, p.text_dim);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

#[cfg(not(target_arch = "wasm32"))]
/// Where the starter project will be created: `<parent>/<slug>`.
pub fn starter_dir(cx: &Cx, form: &StarterForm) -> std::path::PathBuf {
    form.parent.join(lvs_core::board_project::slug(&cx.s.project.name))
}

/// Returns `(create, close)`.
pub fn starter(ctx: &egui::Context, cx: &mut Cx, form: &mut StarterForm) -> (bool, bool) {
    let (mut create, mut close) = (false, false);
    window("Create a starter project", 560.0).show(ctx, |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        let target = lvs_core::board_project::target(&form.board, &cx.s.project.display);
        if form.prompt {
            ui.add(egui::Label::new(theme::muted(ui, "Want a ready-to-build project for this display? It has the screen (and touch, if there is any) working and your exported UI wired in, so you can flash it straight away.").size(12.0)).wrap());
        } else {
            ui.add(egui::Label::new(theme::muted(ui, "Creates a ready-to-build project with the screen (and touch, if there is any) working and this UI wired in. The UI is exported into it, and later exports go there too.").size(12.0)).wrap());
        }
        // a project for a catalog board offers only that board; any other project picks the hardware here
        if cx.s.project.display.hw.is_none() && cx.s.project.display.board != form.board {
            row(ui, "Hardware", |ui| {
                let label = boards::board(&form.board).map(|b| b.name).unwrap_or("—");
                egui::ComboBox::from_id_salt("sp-board").width(ui.available_width() - 4.0).truncate().selected_text(label).show_ui(ui, |ui| {
                    for b in boards::with_templates() {
                        if ui.selectable_label(form.board == b.id, b.name).clicked() {
                            form.board = b.id.to_string();
                        }
                    }
                    ui.separator();
                    if ui.selectable_label(false, "Custom hardware…").clicked() {
                        // describe the board (microcontroller, display and touch drivers, pins) in Project settings
                        cx.acts.push(Action::ShowSettings(SettingsTab::Hardware));
                        close = true;
                    }
                });
            });
        }
        if let Some(t) = &target {
            let (w, h) = (t.hw.display.width, t.hw.display.height);
            if (w, h) != (cx.s.project.display.width, cx.s.project.display.height) {
                ui.label(theme::faint(ui, format!("This project is {} × {} but the {} is {} × {}: the UI will not fill the screen.", cx.s.project.display.width, cx.s.project.display.height, t.name, w, h)).size(11.0).color(pal(ui).warn));
            }
        }
        let avail = target.as_ref().map(|t| lvs_core::board_project::available(&t.hw)).unwrap_or_default();
        if !avail.contains(&form.framework) {
            if let Some(f) = avail.first() {
                form.framework = *f;
            }
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(10.0, 10.0);
            for (fw, blurb) in [
                (Framework::EspIdf, "C. Espressif's own framework. Best for bigger projects. Needs ESP-IDF installed."),
                (Framework::Arduino, "C. The easiest start. Open the .ino in the Arduino IDE and press Upload."),
                (Framework::MicroPython, "Python. MicroPython with LVGL: build the firmware once, then copy Python files to the board."),
                (Framework::CircuitPython, "Python. CircuitPython with LVGL (omnipython-lvgl): build the firmware once, then copy files to the CIRCUITPY drive."),
            ] {
                if !avail.contains(&fw) {
                    continue;
                }
                if framework_card(ui, fw, form.framework == fw, blurb).clicked() {
                    form.framework = fw;
                }
            }
        });
        if let Some(t) = &target {
            if avail.is_empty() {
                crate::hwedit::status(ui, &t.hw);
            } else {
                // say why the others are not offered, so a missing choice is not a mystery
                let why: Vec<String> = Framework::ALL.iter().filter(|f| !avail.contains(f)).filter_map(|&f| lvs_core::board_project::supported(&t.hw, f).err().map(|e| format!("{}: {e}", f.label()))).collect();
                if !why.is_empty() {
                    ui.collapsing(theme::faint(ui, "Why not the others?").size(11.0), |ui| {
                        for w in &why {
                            ui.add(egui::Label::new(theme::faint(ui, w).size(11.0)).wrap());
                        }
                    });
                }
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        row(ui, "Location", |ui| {
            if ui.button(format!("{}  Browse…", crate::icons::FOLDER_OPEN)).clicked() {
                if let Some(d) = rfd::FileDialog::new().set_title("Choose where to create the project").set_directory(&form.parent).pick_folder() {
                    form.parent = d;
                }
            }
            ui.add(egui::Label::new(theme::muted(ui, form.parent.display().to_string()).size(11.5)).truncate());
        });
        #[cfg(not(target_arch = "wasm32"))]
        {
            let dir = starter_dir(cx, form);
            ui.add(egui::Label::new(theme::faint(ui, format!("A new folder is created: {}", dir.display())).size(11.0)).wrap());
        }
        #[cfg(target_arch = "wasm32")]
        ui.add(egui::Label::new(theme::faint(ui, "The project is downloaded as a zip file; unzip it to get the folder.").size(11.0)).wrap());
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.add_enabled(!avail.is_empty(), egui::Button::new(egui::RichText::new("Create starter project").color(pal(ui).accent_text)).fill(pal(ui).accent)).clicked() {
                    create = true;
                }
                if ui.button(if form.prompt { "No thanks" } else { "Cancel" }).clicked() {
                    close = true;
                }
            });
        });
    });
    (create, close)
}
