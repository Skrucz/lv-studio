//! Modal dialogs.

use eframe::egui::{self, Align2, Layout, RichText, Sense, Stroke, Ui, Vec2};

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

/// Shared modal shell: centred card with a title, a visible Close ✕ button, consistent chrome and
/// Esc-to-close handling by the caller. `width` should be one of `theme::DIALOG_*`; it is clamped
/// to the window so the dialog never overflows a narrow window. The window auto-sizes to its
/// content up to 88% of the screen height; tall bodies scroll inside that bound while the header
/// and footer stay visible. `body` returns true to close it.
pub fn modal(ctx: &egui::Context, title: &str, width: f32, body: impl FnOnce(&mut Ui) -> bool) -> bool {
    let screen = ctx.content_rect();
    let width = width.min((screen.width() - 32.0).max(280.0));
    // Never use `fixed_size(width, 0.0)`: egui 0.38 clamps the Resize inner_rect to that 0 height,
    // so any ScrollArea inside the window is laid out (and clipped) with zero available height.
    // Instead give the window a real maximum height; the ScrollArea's vertical auto-shrink makes
    // short dialogs auto-size to their content, while tall dialogs scroll inside it.
    let max_outer_h = (screen.height() * 0.88).max(160.0);
    let min_outer_h = max_outer_h.min(180.0);
    // Escape closes an open list or popup first
    let mut close = !egui::Popup::is_any_open(ctx) && ctx.input(|i| i.key_pressed(egui::Key::Escape));
    egui::Window::new(theme::title(title))
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .default_size(Vec2::new(width, max_outer_h))
        .min_size(Vec2::new(width, min_outer_h))
        .max_size(Vec2::new(width, max_outer_h))
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = theme::S3;
            ui.horizontal(|ui| {
                if !title.is_empty() {
                    ui.label(theme::title(title));
                }
                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                    if theme::icon_button(ui, icons::X, "Close (Esc)", false).clicked() {
                        close = true;
                    }
                });
            });
            ui.add_space(theme::S2);
            ui.separator();
            if body(ui) {
                close = true;
            }
        });
    close
}

/// The scrolling body of a modal. Its height is capped explicitly from the screen height (leaving
/// room for the title, footer and window margins) and it shrinks to short content so dialogs do
/// not get an empty band; `.auto_shrink([false, true])` is safe here because the modal window
/// now offers a real inner height instead of a zero-height max_rect.
pub fn modal_body(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    let max_h = (ui.ctx().content_rect().height() * 0.88 - 150.0).max(120.0);
    let id = ui.id().with("modal-body");
    egui::ScrollArea::vertical()
        .id_salt(id)
        .max_height(max_h)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        });
}

/// Right-aligned dialog footer. With right-to-left layout add the primary action first, then the
/// secondaries (they appear to its left, slightly separated).
pub fn footer(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    ui.add_space(theme::S2);
    ui.separator();
    ui.add_space(theme::S2);
    // Wrap the right-to-left row in `ui.horizontal`, which bounds the row's height to its content.
    // A bare `with_layout(right_to_left, Align::Center)` inside the modal's tall available rect
    // allocates the whole remaining height and vertically centres the buttons in it, leaving a
    // large blank gap between the body and the footer.
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = theme::S4;
            add(ui);
        });
    });
}

/// Dim the rest of the UI while a dialog is open.
pub fn backdrop(ctx: &egui::Context) {
    let screen = ctx.content_rect();
    egui::Area::new(egui::Id::new("backdrop")).order(egui::Order::Middle).fixed_pos(screen.min).show(ctx, |ui| {
        let (rect, _) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
        ui.painter().rect_filled(rect, 0.0, egui::Color32::from_black_alpha(110));
    });
}

/// The choices of the "what do you want to export?" question, shared by the Choose language dialog
/// and Project settings > Code export.
struct LanguageCard {
    id: &'static str,
    title: &'static str,
    blurb: &'static str,
}

const LANGUAGE_CARDS: &[LanguageCard] = &[
    LanguageCard {
        id: "c",
        title: "C (LVGL)",
        blurb: "LVGL C sources with a CMake or ESP-IDF build file. For ESP-IDF, Arduino and anything else that builds C.",
    },
    LanguageCard {
        id: "micropython",
        title: "MicroPython",
        blurb: "Python for the lvgl module of lv_micropython / lvgl_micropython: ui.py, ui_helpers.py, ui_events.py and the assets folder.",
    },
    LanguageCard {
        id: "circuitpython",
        title: "CircuitPython",
        blurb: "The same Python for CircuitPython firmware built with the lvgl module of omnipython-lvgl (CircuitPython does not include LVGL by default).",
    },
    LanguageCard {
        id: "esphome",
        title: "ESPHome",
        blurb: "YAML for ESPHome's lvgl: component: a package plus a device file and a preview that runs on your computer.",
    },
];

fn language_card(ui: &mut Ui, def: &LanguageCard, selected: bool) -> egui::Response {
    let p = pal(ui);
    let r = egui::Frame::new()
        .fill(if selected { p.accent_soft } else { p.bg_input })
        .stroke(Stroke::new(if selected { 1.5 } else { 1.0 }, if selected { p.accent } else { p.border }))
        .corner_radius(theme::R_MD)
        .inner_margin(egui::Margin::symmetric(theme::S5 as i8, 8))
        .show(ui, |ui| {
            // Constrain the inner width explicitly; `wrap()` on the description then wraps at the
            // card's content width (the check badge takes part in the layout instead of overlapping).
            let inner_w = ui.available_width().max(80.0);
            ui.set_width(inner_w);
            ui.set_max_width(inner_w);
            ui.set_min_height(theme::H_LG + theme::S3);
            ui.vertical(|ui| {
                ui.set_width(inner_w);
                ui.set_max_width(inner_w);
                ui.spacing_mut().item_spacing.y = theme::S1;
                ui.horizontal(|ui| {
                    ui.label(theme::body_medium(def.title));
                    if selected {
                        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                            let (rect, _) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
                            ui.painter().circle_filled(rect.center(), 8.5, p.accent);
                            ui.painter().text(rect.center(), Align2::CENTER_CENTER, icons::CHECK, egui::FontId::new(12.0, egui::FontFamily::Name(theme::ICON_FAMILY.into())), p.on_accent);
                        });
                    }
                });
                ui.add(egui::Label::new(theme::caption(ui, def.blurb)).wrap());
            });
        })
        .response
        .interact(Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    r
}

fn language_cards(ui: &mut Ui, selected: &mut String) -> bool {
    let mut changed = false;
    for def in LANGUAGE_CARDS {
        let is_selected = selected.as_str() == def.id;
        if language_card(ui, def, is_selected).clicked() && !is_selected {
            *selected = def.id.to_string();
            changed = true;
        }
        ui.add_space(theme::S1 + 1.0);
    }
    changed
}

fn export_summary(lang: &str) -> &'static str {
    match lang {
        "micropython" => "Produces ui.py, ui_helpers.py, ui_events.py and an assets folder for lv_micropython / lvgl_micropython.",
        "circuitpython" => "Produces the same Python files for CircuitPython firmware with the omnipython-lvgl lvgl module.",
        "esphome" => "Produces a device file for the ESPHome dashboard, with the UI, hardware and assets in a hidden folder beside it.",
        _ => "Produces LVGL C sources (ui.c, ui.h, screens/) with a CMake or ESP-IDF build file.",
    }
}

const NEW_ISSUE_URL: &str = "https://github.com/georgewoodall82/lv-studio/issues/new?title=Crash%20report";

pub fn show(ctx: &egui::Context, cx: &mut Cx, mcp: &(Option<u16>, Option<String>)) {
    let Some(dialog) = cx.ui.dialog.clone() else { return };
    backdrop(ctx);
    let mut close = false;
    match dialog {
        Dialog::NewProject(mut form) => {
            let (create, cancel) = crate::newproject::new_project(ctx, cx, &mut form);
            if create {
                // create_project replaces the dialog with the starter project offer when the board has one
                cx.ui.dialog = None;
                if cx.s.dirty && !form.confirmed && cx.ui.after_save.is_none() {
                    let mut pending = form.clone();
                    pending.confirmed = true;
                    cx.ui.dialog = Some(Dialog::ConfirmDiscard(Box::new(Pending::NewProject(Box::new(pending)))));
                } else {
                    crate::app::create_project(cx, &form);
                }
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
            let closed = modal(ctx, "Project settings", theme::DIALOG_M, |ui| {
                let mut done = false;
                let tabs: [(SettingsTab, &str, Option<&str>); 4] = [
                    (SettingsTab::Display, "Display", None),
                    (SettingsTab::Theme, "App theme (LVGL)", None),
                    (SettingsTab::Hardware, "Hardware", None),
                    (SettingsTab::Export, "Code export", None),
                ];
                theme::tabs(ui, "settings-tabs", &tabs, &mut tab);
                ui.add_space(theme::S3);
                modal_body(ui, |ui| {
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
                            crate::fields::row_hint(
                                ui,
                                "Pixel density",
                                |ui| {
                                    ui.add(egui::DragValue::new(&mut d.dpi).range(40..=600).suffix(" dpi"));
                                },
                                "Scales LVGL's default font and spacing.",
                            );
                            crate::fields::row_hint(ui, "Color format", |ui| {
                                const FORMATS: [&str; 4] = ["RGB565", "RGB888", "ARGB8888", "XRGB8888"];
                                let mut idx = FORMATS.iter().position(|f| *f == d.color_format).unwrap_or(0);
                                if theme::segmented(
                                    ui,
                                    "ps-cf",
                                    &[(0usize, "RGB565"), (1, "RGB888"), (2, "ARGB8888"), (3, "XRGB8888")],
                                    &mut idx,
                                ) {
                                    d.color_format = FORMATS[idx].to_string();
                                }
                            }, "The preview renders in it, like the device.");
                        }
                        SettingsTab::Theme => {
                            let theme_name = cx.s.project.theme.name.clone();
                            form_row(ui, "Name", |ui| {
                                crate::fields::rename_edit(
                                    ui,
                                    "theme-name",
                                    &theme_name,
                                    |nm| {
                                        let new = nm.trim().to_string();
                                        cx.s.project.theme.name = new.clone();
                                        Ok(new)
                                    },
                                    |ui, draft, edit_id| {
                                        ui.add_sized(
                                            [ui.available_width() - 4.0, 24.0],
                                            egui::TextEdit::singleline(draft).id(edit_id).hint_text("Theme label"),
                                        )
                                    },
                                );
                            });
                            crate::fields::hint_text(ui, "Just a label for this project's theme, not an LVGL theme setting.");
                            let t = &mut cx.s.project.theme;
                            form_row(ui, "Theme", |ui| {
                                const KINDS: [(&str, &str); 4] = [
                                    ("default", "Default — LVGL's standard look"),
                                    ("simple", "Simple — minimal flat styling"),
                                    ("mono", "Mono — single-color theme"),
                                    ("none", "None — no theme, style widgets yourself"),
                                ];
                                let current = KINDS.iter().find(|(id, _)| *id == t.kind).map(|(_, label)| *label).unwrap_or(KINDS[0].1);
                                egui::ComboBox::from_id_salt("ps-theme").width((ui.available_width() - 4.0).max(140.0)).truncate().selected_text(current).show_ui(ui, |ui| {
                                    for (id, label) in KINDS {
                                        if ui.selectable_label(t.kind == id, label).clicked() {
                                            t.kind = id.to_string();
                                        }
                                    }
                                });
                            });
                            crate::fields::hint_text(ui, "Default keeps LVGL's standard look; Simple, Mono and None restyle widgets at runtime.");
                            form_row(ui, "Dark mode", |ui| {
                                theme::toggle(ui, &mut t.dark);
                            });
                            form_row(ui, "Primary", |ui| {
                                crate::fields::color_edit(ui, "theme-primary", &mut t.primary);
                            });
                            form_row(ui, "Secondary", |ui| {
                                crate::fields::color_edit(ui, "theme-secondary", &mut t.secondary);
                            });
                            let refs = crate::fields::Refs::from_project(&cx.s.project, cx.s.project_dir().as_deref());
                            let t = &mut cx.s.project.theme;
                            form_row(ui, "Default font", |ui| {
                                crate::fields::font_edit(ui, "theme-font", &mut t.font, &refs);
                            });
                            ui.horizontal_wrapped(|ui| {
                                if theme::button(ui, "Import theme…", Some(icons::DOWNLOAD), theme::Kind::Secondary).on_hover_text("Import a .lvtheme bundle").clicked() {
                                    cx.acts.push(Action::ImportTheme);
                                }
                                if theme::button(ui, "Export theme…", Some(icons::UPLOAD), theme::Kind::Secondary).on_hover_text("Save the theme, shared styles and their fonts/images as a .lvtheme bundle").clicked() {
                                    cx.acts.push(Action::ExportTheme);
                                }
                                theme::toggle(ui, &mut cx.ui.theme_include_styles);
                                ui.label(theme::body(format!("Include shared styles ({})", cx.s.project.styles.len())));
                            });
                            ui.add(egui::Label::new(theme::caption(ui, "This is LVGL's own theme, evaluated by the real library — the preview is exact.")).wrap());
                        }
                        SettingsTab::Hardware => {
                            // Readiness banner above the Board picker (before Board/Chip) so the
                            // no-chip state is visible without scrolling and board presets list
                            // their starter projects immediately.
                            let effective_hw = lvs_core::boards::effective_hw(&cx.s.project.display);
                            crate::hwedit::status_opt(ui, &effective_hw);
                            ui.add_space(theme::S2);
                            // Board picker: catalog boards (grouped by vendor) plus "Custom display". Choosing a catalog
                            // board applies its preset and clears custom hardware; choosing Custom display keeps the
                            // current resolution and starts a hardware description when there is none.
                            let current_board = lvs_core::boards::board(&cx.s.project.display.board).filter(|b| !b.custom_size);
                            let current_label = current_board.map(|b| b.name).unwrap_or("Custom display");
                            let mut picked: Option<&'static str> = None;
                            form_row(ui, "Board", |ui| {
                                egui::ComboBox::from_id_salt("ps-board").width((ui.available_width() - 4.0).max(140.0)).truncate().selected_text(current_label).show_ui(ui, |ui| {
                                    for v in lvs_core::boards::VENDORS {
                                        let boards: Vec<_> = lvs_core::boards::boards_of(v.id).collect();
                                        if boards.is_empty() {
                                            continue;
                                        }
                                        if v.id != lvs_core::boards::VENDORS[0].id {
                                            ui.separator();
                                        }
                                        ui.label(theme::caption(ui, v.name));
                                        for b in boards {
                                            let selected = match current_board {
                                                Some(c) => c.id == b.id,
                                                None => b.custom_size,
                                            };
                                            if ui.selectable_label(selected, b.name).clicked() {
                                                picked = Some(b.id);
                                            }
                                        }
                                    }
                                });
                            });
                            if let Some(id) = picked {
                                match lvs_core::boards::select_board(&mut cx.s.project, id) {
                                    Ok(()) => cx.ui.fit_pending = true,
                                    Err(e) => cx.toast_err(e),
                                }
                            }

                            let p = &mut cx.s.project;
                            let board = lvs_core::boards::board(&p.display.board).filter(|b| b.hardware.is_some());
                            let preset = board.and_then(|b| b.hardware.map(|f| f()));
                            let explicit = p.display.hw.is_some();
                            let using_preset = !explicit && preset.is_some();
                            if using_preset {
                                if let Some(b) = board {
                                    ui.add(egui::Label::new(theme::caption(ui, format!("Using the {} board preset. Changes here are saved as custom hardware for this project.", b.name))).wrap());
                                }
                            }
                            let size = (p.display.width, p.display.height);
                            // Show the preset in the editor; it only becomes `display.hw` once something is edited.
                            let mut hw = p.display.hw.take().or_else(|| preset.clone());
                            let r = egui::ScrollArea::vertical()
                                .id_salt("ps-hw-scroll")
                                .max_height(400.0)
                                .min_scrolled_height(400.0) // inside an auto-sized window egui would otherwise squeeze it to ~64 px
                                .auto_shrink([false, true])
                                .show(ui, |ui| crate::hwedit::hw_editor(ui, "ps-hw", &mut hw, size, false))
                                .inner;
                            if using_preset {
                                let edited = match (&hw, &preset) {
                                    (Some(h), Some(pr)) => lvs_core::boards::hardware_differs_from_preset(h, pr),
                                    _ => true,
                                };
                                if edited {
                                    p.display.hw = hw;
                                } else {
                                    p.display.hw = None;
                                }
                            } else {
                                p.display.hw = hw;
                            }
                            if let Some((w, h)) = r.new_size {
                                lvs_core::board_project::set_size(p, w, h);
                                if let Some(desc) = &mut p.display.hw {
                                    desc.display.width = w;
                                    desc.display.height = h;
                                }
                            }
                            let ready = lvs_core::boards::effective_hw(&p.display).is_some_and(|h| !lvs_core::board_project::available(&h).is_empty());
                            let reset_to_board = explicit && board.is_some();
                            let remove_hw = explicit && board.is_none();
                            ui.horizontal_wrapped(|ui| {
                                if ready && theme::text_button(ui, "Create starter project…", true).clicked() {
                                    cx.acts.push(Action::StarterProject);
                                    done = true;
                                }
                                if reset_to_board && theme::button(ui, "Reset to board preset", None, theme::Kind::Secondary).clicked() {
                                    p.display.hw = None;
                                }
                                if remove_hw && theme::button(ui, "Remove hardware description", None, theme::Kind::Secondary).clicked() {
                                    p.display.hw = None;
                                }
                            });
                        }
                        SettingsTab::Export => {
                            let export_sc = theme::shortcut_label(ctx, egui::Modifiers::COMMAND, "E");
                            // ---- What to generate --------------------------------------------------------
                            ui.label(theme::heading("What to generate"));
                            let mut lang = cx.s.project.export.language.clone();
                            {
                                let mut chosen = lang.clone();
                                if language_cards(ui, &mut chosen) && chosen != lang {
                                    cx.s.project.export.set_language(&chosen);
                                    cx.set.export_language = chosen.clone();
                                    lang = cx.s.project.export.language.clone();
                                }
                            }
                            ui.add(egui::Label::new(theme::caption(ui, export_summary(&lang))).wrap());
                            if lang == "esphome" {
                                let name = lvs_core::esphome::device_name(&cx.s.project);
                                let default = lvs_core::esphome::device_name_from(&cx.s.project.name);
                                crate::fields::row_hint(
                                    ui,
                                    "Device name",
                                    |ui| {
                                        ui.add_sized([ui.available_width() - 4.0, theme::H_MD], egui::TextEdit::singleline(&mut cx.s.project.export.esphome_name).hint_text(default));
                                    },
                                    &format!("Writes {name}.yaml, with everything else in the hidden folder .{name}/. Export into your ESPHome configuration folder. The first export saves the name, so renaming the project keeps it."),
                                );
                                crate::fields::row_hint(
                                    ui,
                                    "Sleep after",
                                    |ui| {
                                        ui.add_sized([80.0, theme::H_MD], egui::DragValue::new(&mut cx.s.project.export.esphome_sleep_s).range(0..=3600).suffix(" s"));
                                    },
                                    "Seconds without a touch before the backlight turns off and LVGL pauses; 0 = never sleep (touch wakes it). Needs a board with hardware settings.",
                                );
                                let pages: Vec<String> = cx.s.project.pages().map(|s| s.name.clone()).collect();
                                let e = &mut cx.s.project.export;
                                crate::fields::row_hint(
                                    ui,
                                    "Offline screen",
                                    |ui| {
                                        let shown = match e.esphome_offline_screen.as_str() {
                                            "" => "None".to_string(),
                                            name if pages.iter().any(|p| p == name) => name.to_string(),
                                            name => format!("{name} (missing)"),
                                        };
                                        egui::ComboBox::from_id_salt("ps-offline-screen")
                                            .width((ui.available_width() - 4.0).max(120.0))
                                            .truncate()
                                            .selected_text(shown)
                                            .show_ui(ui, |ui| {
                                                ui.selectable_value(&mut e.esphome_offline_screen, String::new(), "None");
                                                for name in &pages {
                                                    ui.selectable_value(&mut e.esphome_offline_screen, name.clone(), name);
                                                }
                                            });
                                    },
                                    "A boot screen: shown at start-up and while Home Assistant is not connected. The first other screen opens when it connects. Needs Wi-Fi and api: in your device file.",
                                );
                            }
                            ui.add_space(theme::S4);
                            // ---- Where -------------------------------------------------------------------------
                            ui.label(theme::heading("Where"));
                            #[cfg(target_arch = "wasm32")]
                            ui.add(egui::Label::new(theme::caption(ui, format!("Export ({export_sc}) downloads the generated code as a zip file."))).wrap());
                            #[cfg(not(target_arch = "wasm32"))]
                            {
                                let base = cx.s.project_dir();
                                let e = &mut cx.s.project.export;
                                form_row(ui, "Output folder", |ui| {
                                    ui.add_sized([(ui.available_width() - 112.0).max(60.0), theme::H_MD], egui::TextEdit::singleline(&mut e.out_dir).hint_text("Not set: asked on the next export"));
                                    let browse = theme::button(ui, "Browse…", Some(icons::FOLDER_OPEN), theme::Kind::Secondary).on_hover_text("Choose the folder the generated code is written to");
                                    if browse.clicked() {
                                        if let Some(dir) = pick_export_dir(base.as_deref(), &e.out_dir) {
                                            e.out_dir = lvs_core::model::ExportCfg::store_dir(&dir, base.as_deref());
                                        }
                                    }
                                });
                                crate::fields::hint_text(ui, format!("Export ({export_sc}) writes here without asking. Relative paths are relative to the project file."));
                            }
                            ui.add_space(theme::S4);
                            // ---- Advanced (collapsed by default) ------------------------------------------------
                            let e = &mut cx.s.project.export;
                            egui::CollapsingHeader::new(theme::heading("Advanced"))
                                .id_salt("ps-export-advanced")
                                .default_open(false)
                                .show(ui, |ui| {
                                    ui.spacing_mut().item_spacing.y = 6.0;
                                    if lang != "esphome" {
                                        crate::fields::row_hint(
                                            ui,
                                            "LVGL version",
                                            |ui| {
                                                egui::ComboBox::from_id_salt("ps-lvgl-version")
                                                    .width((ui.available_width() - 4.0).max(120.0))
                                                    .truncate()
                                                    .selected_text(format!("LVGL {}", e.lvgl_version))
                                                    .show_ui(ui, |ui| {
                                                        for v in lvs_core::compat::SUPPORTED.iter().rev() {
                                                            ui.selectable_value(&mut e.lvgl_version, v.to_string(), format!("LVGL {v}"));
                                                        }
                                                    });
                                            },
                                            match lang.as_str() {
                                                "circuitpython" => "omnipython-lvgl bundles the newest release (9.6).",
                                                "micropython" => "The release your firmware bundles: 9.3 for lv_micropython, 9.4 for lvgl_micropython.",
                                                _ => "The LVGL release the exported C is written for (API compatibility).",
                                            },
                                        );
                                        if lvs_core::compat::Target::parse(&e.lvgl_version).map(|t| !t.has("observer")).unwrap_or(false) && !cx.s.project.variables.is_empty() && lang == "c" {
                                            ui.add(egui::Label::new(theme::caption(ui, "Variables and bindings need LVGL 9.1+ and are left out of the export.")).wrap());
                                        }
                                    }
                                    crate::fields::row_hint(
                                        ui,
                                        "Symbol prefix",
                                        |ui| {
                                            let mut p = e.prefix.clone();
                                            if ui.add_sized([ui.available_width() - 4.0, theme::H_MD], egui::TextEdit::singleline(&mut p)).changed() && lvs_core::ops::is_c_ident(&p) {
                                                e.prefix = p;
                                            }
                                        },
                                        "Prefix for every generated C symbol (e.g. ui_).",
                                    );
                                    if lang == "c" {
                                        crate::fields::row_hint(
                                            ui,
                                            "LVGL include",
                                            |ui| {
                                                ui.add_sized([ui.available_width() - 4.0, theme::H_MD], egui::TextEdit::singleline(&mut e.lvgl_include));
                                            },
                                            "Header the generated files include for LVGL (usually lvgl.h).",
                                        );
                                    }
                                    if lang != "esphome" {
                                        crate::fields::row_hint(
                                            ui,
                                            "Images",
                                            |ui| {
                                                let mut mode = e.image_mode == "file";
                                                let raw_label = if lang == "c" { "C arrays" } else { "Raw pixels" };
                                                if theme::segmented(ui, "ps-images", &[(false, raw_label), (true, "Files")], &mut mode) {
                                                    e.image_mode = if mode { "file" } else { "c_array" }.to_string();
                                                }
                                            },
                                            "C arrays embed images in the code; Files keep separate image files referenced by path.",
                                        );
                                        if e.image_mode == "file" {
                                            crate::fields::row_hint(
                                                ui,
                                                "File prefix",
                                                |ui| {
                                                    ui.add_sized([ui.available_width() - 4.0, theme::H_MD], egui::TextEdit::singleline(&mut e.file_prefix).hint_text("S:"));
                                                },
                                                "Drive or path prefix for image files, e.g. S: on a filesystem.",
                                            );
                                        }
                                    }
                                    if lang == "c" {
                                        crate::fields::row_hint(
                                            ui,
                                            "Build files",
                                            |ui| {
                                                let mut idx = match e.build_system.as_str() {
                                                    "esp_idf" => 1,
                                                    "none" => 2,
                                                    _ => 0,
                                                };
                                                if theme::segmented(ui, "ps-build", &[(0usize, "CMake"), (1, "ESP-IDF"), (2, "None")], &mut idx) {
                                                    e.build_system = ["cmake", "esp_idf", "none"][idx].to_string();
                                                }
                                            },
                                            "Write a CMake library, an ESP-IDF component, or no build files at all.",
                                        );
                                        if e.build_system == "esp_idf" {
                                            crate::fields::row_hint(
                                                ui,
                                                "LVGL component",
                                                |ui| {
                                                    ui.add_sized([ui.available_width() - 4.0, theme::H_MD], egui::TextEdit::singleline(&mut e.lvgl_component).hint_text("lvgl__lvgl"));
                                                },
                                                "lvgl__lvgl: LVGL from the component registry. lvgl: LVGL copied into components/.",
                                            );
                                        }
                                        crate::fields::row_hint(
                                            ui,
                                            "Split screens",
                                            |ui| {
                                                theme::toggle(ui, &mut e.split_screens);
                                            },
                                            "Write one source file per screen instead of one combined file.",
                                        );
                                    }
                                    crate::fields::row_hint(
                                        ui,
                                        "Event stubs",
                                        |ui| {
                                            theme::toggle(ui, &mut e.event_stubs);
                                        },
                                        if lang == "c" {
                                            "On: export creates ui_events.c with empty handler bodies. Off: define your handlers in your own C/C++ files; prototypes stay in ui_events.h."
                                        } else {
                                            "Create an event handler stub file for Call function handlers; off keeps your own handlers only."
                                        },
                                    );
                                });
                        }
                    }
                });
                footer(ui, |ui| {
                    if theme::button(ui, "Done", None, theme::Kind::Primary).clicked() {
                        done = true;
                    }
                });
                done
            });
            if closed {
                close = true;
            } else {
                cx.ui.dialog = Some(Dialog::ProjectSettings(tab));
            }
        }
        Dialog::ChooseLanguage(mut choice) => {
            let mut go = false;
            let mut cancel = false;
            let closed = modal(ctx, "What do you want to export?", theme::DIALOG_M, |ui| {
                modal_body(ui, |ui| {
                    ui.add(egui::Label::new(theme::caption(ui, "Pick the language of the generated code. You are asked once: the choice is saved with the project and used for new projects. Change it any time under Project, Export settings.")).wrap());
                    ui.add_space(theme::S3);
                    language_cards(ui, &mut choice);
                });
                footer(ui, |ui| {
                    if theme::button(ui, "Export", None, theme::Kind::Primary).clicked() {
                        go = true;
                    }
                    if theme::button(ui, "Cancel", None, theme::Kind::Secondary).clicked() {
                        cancel = true;
                    }
                });
                go || cancel
            });
            if go {
                cx.s.project.export.set_language(&choice);
                cx.set.export_language = choice;
                cx.acts.push(Action::ExportCode);
                close = true;
            } else if cancel || closed {
                close = true;
            } else {
                cx.ui.dialog = Some(Dialog::ChooseLanguage(choice));
            }
        }
        Dialog::Mcp => {
            let closed = modal(ctx, "AI assistant (MCP)", theme::DIALOG_L, |ui| {
                let mut done = false;
                modal_body(ui, |ui| {
                    ui.add(egui::Label::new(theme::body("Let an AI assistant design with the same project you have open: add widgets, change styles, take preview screenshots, test interactions and export code.")).wrap());
                    ui.add_space(theme::S2);
                    if cfg!(target_arch = "wasm32") {
                        theme::banner(
                            ui,
                            theme::Tone::Info,
                            "A web page cannot run the assistant server. Install the desktop app (it is the same editor) to connect an agent, or use `lv-studio mcp project.lvstudio` to let an agent edit a project file without the GUI. Projects open in both: Save here, then open the file there.",
                        );
                        let _ = (mcp, &done);
                    } else {
                        let port = cx.set.mcp_port;
                        let (tone, status) = if !cx.set.mcp_enabled {
                            (theme::Tone::Neutral, format!("Off — no server is listening on 127.0.0.1:{port}"))
                        } else if let Some(p) = mcp.0 {
                            (theme::Tone::Ok, format!("Running on 127.0.0.1:{p}"))
                        } else if let Some(e) = &mcp.1 {
                            (theme::Tone::Warn, format!("Could not start on 127.0.0.1:{port}: {e}"))
                        } else {
                            (theme::Tone::Info, format!("Starting on 127.0.0.1:{port}…"))
                        };
                        theme::banner(ui, tone, &status);
                        ui.add_space(theme::S2);
                        ui.horizontal(|ui| {
                            let mut on = cx.set.mcp_enabled;
                            if theme::toggle(ui, &mut on).changed() {
                                cx.set.mcp_enabled = on;
                                cx.acts.push(Action::ToggleMcp);
                            }
                            ui.label(theme::body(if cx.set.mcp_enabled { "Live server enabled — local connections only" } else { "Live server disabled" }));
                        });
                        ui.add_space(theme::S4);
                        ui.label(theme::heading("What an AI agent can do"));
                        ui.add_space(theme::S1);
                        for line in [
                            "Add, arrange, restyle and rename widgets in this open project",
                            "Render screenshots and test interactions in the real LVGL preview",
                            "Export code for C, MicroPython, CircuitPython or ESPHome",
                        ] {
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = theme::S2;
                                ui.label(theme::icon_text(icons::CHECK, 12.0).color(pal(ui).ok));
                                ui.add(egui::Label::new(theme::body_small(line)).wrap());
                            });
                        }
                        ui.add_space(theme::S4);
                        egui::ScrollArea::vertical().id_salt("mcp-snippets").max_height(260.0).auto_shrink([false, true]).show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 8.0;
                            ui.label(theme::body_small("Live — agents edit this open project").color(pal(ui).text_dim));
                            snippet(ui, "claude", &format!("claude mcp add --transport http lv-studio http://127.0.0.1:{port}/mcp"));
                            ui.label(theme::body_small("Generic JSON config (clients with HTTP support)").color(pal(ui).text_dim));
                            snippet(ui, "http-json", &format!("{{\n  \"mcpServers\": {{\n    \"lv-studio\": {{ \"type\": \"http\", \"url\": \"http://127.0.0.1:{port}/mcp\" }}\n  }}\n}}"));
                            ui.label(theme::body_small("Headless — agents edit a project file without the GUI").color(pal(ui).text_dim));
                            let exe = std::env::current_exe().map(|p| p.to_string_lossy().to_string()).unwrap_or_else(|_| "lv-studio".into());
                            snippet(ui, "headless-json", &format!("{{\n  \"mcpServers\": {{\n    \"lv-studio\": {{ \"command\": \"{exe}\", \"args\": [\"mcp\", \"/path/to/project.lvstudio\"] }}\n  }}\n}}"));
                        });
                        ui.add(egui::Label::new(theme::caption(ui, "The endpoint only accepts local connections and rejects browser cross-origin requests.")).wrap());
                    }
                });
                footer(ui, |ui| {
                    if theme::button(ui, "Close", None, theme::Kind::Secondary).clicked() {
                        done = true;
                    }
                });
                done
            });
            if closed {
                close = true;
            }
        }
        Dialog::Shortcuts => {
            let closed = modal(ctx, "Keyboard shortcuts", theme::DIALOG_M, |ui| {
                let mut done = false;
                modal_body(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    for group in crate::app::ShortcutGroup::ALL {
                        let defs: Vec<&crate::app::ShortcutDef> = crate::app::SHORTCUTS.iter().filter(|s| s.group == group).collect();
                        if defs.is_empty() {
                            continue;
                        }
                        ui.add_space(theme::S2);
                        ui.label(theme::heading(group.title()));
                        ui.add_space(theme::S1);
                        egui::Grid::new(("shortcuts-grid", group.title())).num_columns(2).min_col_width(210.0).spacing([16.0, 6.0]).show(ui, |ui| {
                            for def in defs {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = theme::S2;
                                    for (i, chord) in def.chords.iter().enumerate() {
                                        if i > 0 {
                                            ui.label(theme::caption(ui, "/"));
                                        }
                                        let label = theme::shortcut_label(ui.ctx(), chord.modifiers, chord.key);
                                        theme::kbd(ui, &label);
                                    }
                                });
                                ui.add(egui::Label::new(theme::body_small(def.label)).wrap());
                                ui.end_row();
                            }
                        });
                    }
                });
                footer(ui, |ui| {
                    if theme::button(ui, "Close", None, theme::Kind::Secondary).clicked() {
                        done = true;
                    }
                });
                done
            });
            if closed {
                close = true;
            }
        }
        Dialog::About => {
            let closed = modal(ctx, "About LV Studio", theme::DIALOG_S, |ui| {
                let mut done = false;
                modal_body(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    ui.label(theme::display("LV Studio"));
                    ui.label(theme::muted(ui, format!("Version {} · a visual UI designer for LVGL", env!("CARGO_PKG_VERSION"))));
                    ui.add_space(4.0);
                    ui.add(egui::Label::new(theme::body("The canvas is rendered by the real LVGL 9.6 library running in a sandboxed worker process, so what you design is what your device shows. Generated code uses the same instructions the preview executes.")).wrap());
                    ui.add_space(4.0);
                    ui.add(egui::Label::new(theme::caption(ui, "LVGL is © LVGL Kft., MIT licensed. Inter (OFL), JetBrains Mono (OFL) and Lucide icons (ISC) are bundled.")).wrap());
                });
                footer(ui, |ui| {
                    if theme::button(ui, "Close", None, theme::Kind::Secondary).clicked() {
                        done = true;
                    }
                });
                done
            });
            if closed {
                close = true;
            }
        }
        Dialog::ConfirmDiscard(pending) => {
            let pending = *pending;
            let mut save = false;
            let mut discard = false;
            let mut cancel = false;
            let closed = modal(ctx, "Unsaved changes", theme::DIALOG_S, |ui| {
                modal_body(ui, |ui| {
                    ui.add(egui::Label::new(theme::body(format!("“{}” has unsaved changes.", cx.s.project.name))).wrap());
                    ui.add_space(theme::S2);
                    ui.add(egui::Label::new(theme::caption(ui, "Save your work before continuing, or discard the changes.")).wrap());
                });
                footer(ui, |ui| {
                    if theme::button(ui, "Save", Some(icons::SAVE), theme::Kind::Primary).clicked() {
                        save = true;
                    }
                    if theme::button(ui, "Cancel", None, theme::Kind::Secondary).clicked() {
                        cancel = true;
                    }
                    if theme::button(ui, "Discard", Some(icons::TRASH_2), theme::Kind::Danger).clicked() {
                        discard = true;
                    }
                });
                save || discard || cancel
            });
            if save {
                cx.ui.after_save = Some(pending.clone());
                cx.acts.push(Action::Save);
                close = true;
            } else if discard {
                cx.ui.dialog = None;
                crate::app::run_pending(cx, pending.clone());
                // leave `close` false so a dialog opened by run_pending survives
            } else if cancel || closed {
                if let Pending::NewProject(form) = &pending {
                    if form.confirmed {
                        let mut f = (**form).clone();
                        f.confirmed = false;
                        cx.ui.dialog = Some(Dialog::NewProject(f));
                    } else {
                        close = true;
                    }
                } else {
                    close = true;
                }
            }
        }
        Dialog::CrashReport { path, text, welcome } => {
            let closed = modal(ctx, "Crash report", theme::DIALOG_L, |ui| {
                let mut done = false;
                modal_body(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    ui.add(egui::Label::new(theme::body("LV Studio ran into a problem. Nothing has been sent anywhere: if you would like it fixed, copy this report into a GitHub issue and say what you were doing.")).wrap());
                    egui::ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
                        ui.add(egui::TextEdit::multiline(&mut text.as_str()).font(egui::TextStyle::Monospace).desired_width(f32::INFINITY));
                    });
                    ui.add(egui::Label::new(theme::caption(ui, format!("Saved as {}", path.display()))).selectable(true).wrap());
                });
                footer(ui, |ui| {
                    if theme::button(ui, "Copy and open GitHub", Some(icons::BUG), theme::Kind::Primary).clicked() {
                        ui.ctx().copy_text(text.clone());
                        ui.ctx().open_url(egui::OpenUrl::new_tab(NEW_ISSUE_URL));
                    }
                    if theme::button(ui, "Copy", Some(icons::COPY), theme::Kind::Secondary).clicked() {
                        ui.ctx().copy_text(text.clone());
                        cx.toast("Crash report copied");
                    }
                    if theme::button(ui, "Close", None, theme::Kind::Secondary).clicked() {
                        done = true;
                    }
                });
                done
            });
            if closed {
                if welcome {
                    cx.ui.dialog = Some(Dialog::Welcome);
                } else {
                    close = true;
                }
            }
        }
        Dialog::Welcome => {
            let recent = cx.set.recent.clone();
            let mut flags = WelcomeFlags::default();
            let closed = modal(ctx, "Welcome to LV Studio", theme::DIALOG_L, |ui| {
                modal_body(ui, |ui| {
                    ui.add(egui::Label::new(theme::muted(ui, "Design LVGL user interfaces visually. Rendered by the real LVGL library. Exported as C, MicroPython, CircuitPython or ESPHome.")).wrap());
                    ui.add_space(theme::S4);
                    let avail = ui.available_width();
                    if avail < 560.0 {
                        welcome_start(ui, avail, &recent, &mut flags);
                        ui.add_space(theme::S6);
                        welcome_learn(ui, avail, &mut flags);
                    } else {
                        let gap = theme::S6;
                        let col_w = (avail - gap) / 2.0;
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            welcome_start(ui, col_w, &recent, &mut flags);
                            welcome_learn(ui, col_w, &mut flags);
                        });
                    }
                });
                ui.add_space(theme::S3);
                ui.separator();
                ui.add_space(theme::S2);
                let palette_sc = theme::shortcut_label(ui.ctx(), egui::Modifiers::COMMAND, "K");
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = theme::S4;
                    ui.label(theme::caption(ui, format!("v{} · {palette_sc} opens the command palette", env!("CARGO_PKG_VERSION"))));
                    if ui.link(theme::body_small("Keyboard shortcuts")).clicked() {
                        flags.shortcuts = true;
                    }
                    if ui.link(theme::body_small("AI assistant (MCP)")).on_hover_text("Connect an AI agent to edit this open project").clicked() {
                        flags.mcp = true;
                    }
                });
                false
            });
            if let Some(i) = flags.open_example {
                cx.acts.push(Action::OpenExample(i));
            }
            if let Some(p) = flags.open_path.clone() {
                cx.acts.push(Action::OpenPath(p));
            }
            if flags.new_project {
                cx.acts.push(Action::NewProject);
            }
            if flags.open_project {
                cx.acts.push(Action::OpenDialog);
            }
            if flags.shortcuts {
                cx.acts.push(Action::ShowShortcuts);
            }
            if flags.mcp {
                cx.acts.push(Action::ShowMcp);
            }
            let acted = flags.open_example.is_some()
                || flags.open_path.is_some()
                || flags.new_project
                || flags.open_project
                || flags.continue_example
                || flags.shortcuts
                || flags.mcp;
            if acted || closed {
                close = true;
            }
        }
    }
    if close {
        cx.ui.dialog = None;
    }
}

fn form_row(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui)) {
    crate::fields::row(ui, label, add);
}

/// Clickable code snippet with a Copy button that briefly confirms "Copied".
fn snippet(ui: &mut Ui, key: &str, text: &str) {
    let p = pal(ui);
    let copied_id = crate::fields::sid(&("mcp-copied", key));
    let now = ui.input(|i| i.time);
    let copied_at: Option<f64> = ui.data(|d| d.get_temp(copied_id));
    let just = copied_at.map(|t| now - t < 1.6).unwrap_or(false);
    if just {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
    }
    egui::Frame::NONE.fill(p.bg_input).stroke(egui::Stroke::new(1.0, p.border)).corner_radius(theme::R_SM).inner_margin(egui::Margin::same(theme::S4 as i8)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.add(egui::Label::new(RichText::new(text).monospace().size(theme::FS_CAPTION)).wrap().selectable(true));
        });
        ui.with_layout(Layout::right_to_left(egui::Align::Min), |ui| {
            let (label, glyph) = if just { ("Copied", icons::CHECK) } else { ("Copy", icons::COPY) };
            if theme::button(ui, label, Some(glyph), theme::Kind::Ghost).clicked() {
                ui.ctx().copy_text(text.to_string());
                ui.data_mut(|d| d.insert_temp(copied_id, now));
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
            }
        });
    });
}

#[derive(Default)]
struct WelcomeFlags {
    new_project: bool,
    open_project: bool,
    open_path: Option<std::path::PathBuf>,
    open_example: Option<usize>,
    continue_example: bool,
    shortcuts: bool,
    mcp: bool,
}

fn welcome_start(ui: &mut Ui, width: f32, recent: &[String], flags: &mut WelcomeFlags) {
    ui.vertical(|ui| {
        ui.set_width(width);
        ui.label(theme::heading("Start"));
        ui.add_space(theme::S2);
        if theme::button(ui, "New project", Some(icons::FILE_PLUS), theme::Kind::Primary).clicked() {
            flags.new_project = true;
        }
        if theme::button(ui, "Open project…", Some(icons::FOLDER_OPEN), theme::Kind::Secondary).clicked() {
            flags.open_project = true;
        }
        ui.add_space(theme::S4);
        let existing: Vec<&String> = recent.iter().filter(|r| std::path::Path::new(r.as_str()).exists()).take(5).collect();
        if !existing.is_empty() {
            ui.label(theme::body_small_medium("Recent"));
            ui.add_space(theme::S1);
            for r in existing {
                let name = std::path::Path::new(r).file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_else(|| r.clone());
                // a list reads from the left: the empty growing atom takes the rest of the row
                let resp = ui.add(
                    egui::Button::new((theme::body_small(format!("{}  {}", icons::FILE_CODE, name)), egui::Atom::grow()))
                        .frame_when_inactive(false)
                        .truncate()
                        .min_size(Vec2::new(width, 28.0)),
                );
                if resp.on_hover_text(r).clicked() {
                    flags.open_path = Some(std::path::PathBuf::from(r));
                }
            }
        } else {
            ui.add(egui::Label::new(theme::caption(ui, "No recent projects yet.")).wrap());
        }
    });
}

fn welcome_learn(ui: &mut Ui, width: f32, flags: &mut WelcomeFlags) {
    ui.vertical(|ui| {
        ui.set_width(width);
        ui.label(theme::heading("Learn"));
        ui.add_space(theme::S2);
        for (i, (title, desc, _)) in templates::EXAMPLES.iter().enumerate() {
            let p = pal(ui);
            let resp = egui::Frame::new()
                .fill(p.bg_raised)
                .stroke(Stroke::new(1.0, p.border))
                .corner_radius(theme::R_MD)
                .inner_margin(egui::Margin::symmetric(theme::S4 as i8, theme::S3 as i8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = theme::S2;
                            ui.label(theme::icon_text(icons::PLAY, 13.0).color(p.accent));
                            ui.label(theme::body_medium(*title));
                            ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(theme::icon_text(icons::ARROW_RIGHT, 13.0).color(p.text_faint));
                            });
                        });
                        ui.add(egui::Label::new(theme::caption(ui, *desc)).wrap());
                    });
                })
                .response
                .interact(Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if resp.on_hover_text("Open this example").clicked() {
                flags.open_example = Some(i);
            }
            ui.add_space(theme::S2);
        }
        ui.add_space(theme::S2);
        if theme::button(ui, "Continue with the example", None, theme::Kind::Ghost)
            .on_hover_text("Close this dialog and explore the Thermostat example that is already loaded")
            .clicked()
        {
            flags.continue_example = true;
        }
    });
}
