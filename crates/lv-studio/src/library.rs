//! Left-bottom library: widgets, assets, styles, data, components.

use std::collections::HashSet;

use eframe::egui::{self, Align2, FontFamily, FontId, Rect, Sense, Stroke, Ui, Vec2};
use serde_json::json;

use lvs_core::model::*;
use lvs_core::{assets, ops, registry};

use crate::glyphfont::GlyphFont;
use crate::edit;
use crate::fields::{self, Refs};
use crate::icons;
use crate::outline::kind_icon;
use crate::state::*;
use crate::theme::{self, pal};
use crate::thumbs::Thumb;

pub fn show(ui: &mut Ui, cx: &mut Cx) {
    let items = [
        (LeftTab::Widgets, "Widgets", Some(icons::SQUARE_STACK)),
        (LeftTab::Assets, "Assets", Some(icons::IMAGES)),
        (LeftTab::Styles, "Styles", Some(icons::PALETTE)),
        (LeftTab::Data, "Data", Some(icons::DATABASE)),
        (LeftTab::Components, "Components", Some(icons::COMPONENT)),
    ];
    theme::tabs(ui, "left-tabs", &items, &mut cx.ui.left_tab);
    match cx.ui.left_tab {
        LeftTab::Widgets => widgets_tab(ui, cx),
        LeftTab::Assets => assets_tab(ui, cx),
        LeftTab::Styles => styles_tab(ui, cx),
        LeftTab::Data => data_tab(ui, cx),
        LeftTab::Components => components_tab(ui, cx),
    }
}

// ---------------------------------------------------------------------------------------------

fn widgets_tab(ui: &mut Ui, cx: &mut Cx) {
    let p = pal(ui);
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        let w = ui.available_width() - 8.0;
        ui.add_sized([w, 22.0], egui::TextEdit::singleline(&mut cx.ui.palette_filter).hint_text(format!("{}  Search widgets", icons::SEARCH)));
    });
    ui.add_space(2.0);
    let filter = cx.ui.palette_filter.to_lowercase();
    egui::ScrollArea::vertical().auto_shrink([false, false]).id_salt("palette-scroll").show(ui, |ui| {
        for (cat, defs) in registry::widget_categories() {
            // (id, label, description, icon kind): real widgets first, then presets of the category
            let mut defs: Vec<(&str, &str, &str, &str)> = defs.into_iter().map(|d| (d.kind, d.label, d.description, d.kind)).collect();
            defs.extend(registry::PRESETS.iter().filter(|pr| pr.category == cat).map(|pr| (pr.id, pr.label, pr.description, pr.base)));
            let defs: Vec<_> = defs.into_iter().filter(|d| filter.is_empty() || d.1.to_lowercase().contains(&filter) || d.0.contains(&filter)).collect();
            if defs.is_empty() {
                continue;
            }
            if !theme::section_header(ui, &format!("pal-{cat}"), cat, true, |_| {}) {
                continue;
            }
            ui.add_space(4.0);
            let avail = ui.available_width() - 16.0;
            let cols = ((avail / 78.0).floor() as usize).max(2);
            let tile_w = avail / cols as f32;
            for chunk in defs.chunks(cols) {
                ui.horizontal(|ui| {
                    ui.add_space(8.0);
                    ui.spacing_mut().item_spacing.x = 0.0;
                    for d in chunk {
                        let (rect, resp) = ui.allocate_exact_size(Vec2::new(tile_w, 62.0), Sense::click_and_drag());
                        let inner = rect.shrink(2.0);
                        if resp.hovered() || resp.dragged() {
                            ui.painter().rect(inner, 4.0, p.bg_raised, Stroke::new(1.0, if resp.dragged() { p.accent } else { p.border_strong }), egui::StrokeKind::Inside);
                        }
                        ui.painter().text(egui::pos2(rect.center().x, rect.top() + 25.0), Align2::CENTER_CENTER, if d.0 == "layout_box" { icons::SQUARE_DASHED } else { kind_icon(d.3) }, FontId::new(20.0, FontFamily::Name(theme::ICON_FAMILY.into())), if resp.hovered() { p.accent } else { p.text_dim });
                        ui.painter().text(egui::pos2(rect.center().x, rect.bottom() - 13.0), Align2::CENTER_CENTER, d.1, FontId::proportional(11.5), p.text);
                        if resp.clicked() {
                            cx.acts.push(Action::AddFromPalette { kind: d.0.to_string(), parent: None, at: None });
                        }
                        resp.dnd_set_drag_payload(PaletteDrag(d.0.to_string()));
                        resp.on_hover_text(format!("{}\nClick to add, or drag onto the canvas", d.2));
                    }
                });
            }
            ui.add_space(6.0);
        }
        ui.add_space(10.0);
    });
}

// ---------------------------------------------------------------------------------------------

fn thumb(ui: &mut Ui, cx: &mut Cx, a: &Asset, size: f32) {
    let key = format!("{}|{}", a.name, a.path);
    if !cx.ui.thumbs.contains_key(&key) {
        let path = assets::resolve_path(cx.s.project_dir().as_deref(), &a.path);
        if let Some(img) = lvs_core::vfs::read(&path).ok().and_then(|b| image::load_from_memory(&b).ok()) {
            let t = img.thumbnail(96, 96).to_rgba8();
            let ci = egui::ColorImage::from_rgba_unmultiplied([t.width() as usize, t.height() as usize], &t);
            let tex = ui.ctx().load_texture(&key, ci, egui::TextureOptions::LINEAR);
            cx.ui.thumbs.insert(key.clone(), tex);
        }
    }
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let p = pal(ui);
    ui.painter().rect_filled(rect, 3.0, p.bg_input);
    if let Some(tex) = cx.ui.thumbs.get(&key) {
        let ts = tex.size_vec2();
        let k = (size - 4.0) / ts.x.max(ts.y);
        let r = Rect::from_center_size(rect.center(), ts * k);
        ui.painter().image(tex.id(), r, Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
    } else {
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, if a.kind == "font" { icons::TYPE } else { icons::IMAGE }, FontId::new(16.0, FontFamily::Name(theme::ICON_FAMILY.into())), p.text_faint);
    }
    ui.painter().rect_stroke(rect, 3.0, Stroke::new(1.0, p.border), egui::StrokeKind::Inside);
}

fn assets_tab(ui: &mut Ui, cx: &mut Cx) {
    let p = pal(ui);
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.add_space(theme::S4);
        if theme::button(ui, "Import…", Some(icons::DOWNLOAD), theme::Kind::Secondary).on_hover_text("PNG · JPG · BMP · GIF · WebP · TTF · OTF").clicked() {
            cx.acts.push(Action::ImportAsset);
        }
        ui.add(egui::Label::new(theme::caption(ui, "Images and fonts")).truncate());
    });
    ui.add_space(4.0);
    let list = cx.s.project.assets.clone();
    egui::ScrollArea::vertical().auto_shrink([false, false]).id_salt("assets-scroll").show(ui, |ui| {
        if list.is_empty() {
            ui.add_space(theme::S7);
            theme::empty_state(ui, icons::IMAGES, "No assets yet", "Import images and fonts to use them in widgets.", |ui| {
                if theme::button(ui, "Import image or font…", Some(icons::DOWNLOAD), theme::Kind::Primary).clicked() {
                    cx.acts.push(Action::ImportAsset);
                }
            });
            ui.add_space(theme::S7);
        }
        for a in &list {
            let selected = cx.ui.selected_asset.as_deref() == Some(&a.name);
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 50.0), Sense::click());
            if selected {
                ui.painter().rect_filled(rect, 0.0, p.bg_selected);
            } else if resp.hovered() {
                ui.painter().rect_filled(rect, 0.0, theme::Palette::tint(p.bg_hover, 0.6));
            }
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(Vec2::new(8.0, 5.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
            thumb(&mut child, cx, a, 40.0);
            child.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.label(theme::body_small_medium(&a.name));
                let dim = if a.kind == "image" { assets::image_dimensions(&assets::resolve_path(cx.s.project_dir().as_deref(), &a.path)).map(|(w, h)| format!("{w} × {h}")).unwrap_or_default() } else { "TrueType font".into() };
                ui.label(theme::caption(ui, format!("{} · {}", dim, a.path.rsplit('/').next().unwrap_or(&a.path))));
            });
            if resp.clicked() {
                cx.ui.selected_asset = Some(a.name.clone());
            }
            resp.context_menu(|ui| {
                if a.kind == "image" && ui.button("Use as image source").clicked() {
                    use_image(cx, &a.name);
                    ui.close();
                }
                if ui.button(format!("{}  Remove", icons::TRASH_2)).clicked() {
                    let name = a.name.clone();
                    match cx.s.edit("Remove asset", |p| ops::remove_asset(p, &name)) {
                        Ok(_) => {
                            if cx.ui.selected_asset.as_deref() == Some(&name) {
                                cx.ui.selected_asset = None;
                            }
                        }
                        Err(e) => cx.toast_err(e),
                    }
                    ui.close();
                }
            });
        }
        // selected asset details
        if let Some(name) = cx.ui.selected_asset.clone() {
            if let Some(idx) = cx.s.project.assets.iter().position(|a| a.name == name) {
                ui.add_space(8.0);
                ui.separator();
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.add_space(8.0);
                    ui.vertical(|ui| {
                        let kind = cx.s.project.assets[idx].kind.clone();
                        if kind == "image" {
                            fields::row(ui, "Pixel format", |ui| {
                                let cur = cx.s.project.assets[idx].format.clone();
                                let label = assets::IMAGE_FORMATS.iter().find(|(v, _)| *v == cur).map(|(_, l)| *l).unwrap_or("Auto");
                                egui::ComboBox::from_id_salt("asset-format").width(ui.available_width() - 14.0).truncate().selected_text(label).show_ui(ui, |ui| {
                                    for (v, l) in assets::IMAGE_FORMATS {
                                        if ui.selectable_label(cur == *v, *l).clicked() {
                                            cx.s.project.assets[idx].format = v.to_string();
                                        }
                                    }
                                });
                            });
                            ui.horizontal(|ui| {
                                if ui.button("Use on selected image").clicked() {
                                    use_image(cx, &name);
                                }
                            });
                        } else {
                            ui.label(theme::caption(ui, format!("Use as  ttf:{name}:<size>  in the Text font style.")));
                            ui.horizontal(|ui| {
                                theme::toggle(ui, &mut cx.s.project.assets[idx].subset);
                                ui.label(theme::body("Export only the characters used"));
                            });
                            if cx.s.project.assets[idx].subset {
                                fields::hint_text(ui, "The exported font keeps the characters in your UI's text (and printable ASCII when the font has it), which is far smaller than the whole file. List any other characters your own code will show.");
                                fields::row(ui, "Extra characters", |ui| {
                                    ui.add_sized([ui.available_width() - 14.0, theme::H_MD], egui::TextEdit::singleline(&mut cx.s.project.assets[idx].keep_chars).hint_text("e.g. äöüß"));
                                });
                            } else {
                                fields::hint_text(ui, "The whole font file is exported (the preview always draws with the whole font).");
                            }
                            let aid = cx.s.project.assets[idx].id;
                            let other_glyphs: Vec<FontGlyph> = cx
                                .s
                                .project
                                .assets
                                .iter()
                                .enumerate()
                                .filter(|(j, _)| *j != idx)
                                .flat_map(|(_, a)| a.glyphs.clone())
                                .collect();
                            let path = assets::resolve_path(cx.s.project_dir().as_deref(), &cx.s.project.assets[idx].path);
                            let font = GlyphFont::load(ui.ctx(), &path);
                            font_glyphs_editor(ui, aid, &mut cx.s.project.assets[idx].glyphs, &other_glyphs, font.as_ref());
                        }
                        ui.horizontal(|ui| {
                            let aid = cx.s.project.assets[idx].id;
                            fields::row(ui, "Name", |ui| {
                                let res = fields::rename_edit(
                                    ui,
                                    ("asset-name", aid),
                                    &name,
                                    |nm| {
                                        let new = ops::rename_asset(&mut cx.s.project, &name, nm)?;
                                        cx.ui.selected_asset = Some(new.clone());
                                        Ok(new)
                                    },
                                    |ui, draft, edit_id| {
                                        ui.add_sized([ui.available_width() - 14.0, theme::H_MD], egui::TextEdit::singleline(draft).id(edit_id))
                                    },
                                );
                                if let Some(Err(e)) = res {
                                    cx.toast_err(e);
                                }
                            });
                        });
                    });
                });
            }
        }
    });
}

fn glyph_draft_ids(aid: Id, gi: usize) -> (egui::Id, egui::Id) {
    (fields::sid(&("font-glyph-name", aid, gi)), fields::sid(&("font-glyph-code", aid, gi)))
}

fn clear_glyph_drafts(ui: &mut Ui, aid: Id, count: usize) {
    for i in 0..count {
        let (name_id, code_id) = glyph_draft_ids(aid, i);
        ui.ctx().data_mut(|d| {
            d.remove::<String>(name_id);
            d.remove::<String>(code_id);
        });
    }
}

/// A text field over a stored value. What was typed stays in egui temp data until it is committed
/// (by leaving the field, if `commit` accepts it) or thrown away with Escape.
fn draft_field(ui: &mut Ui, id: egui::Id, stored: &mut String, width: f32, hint: &str, commit: impl FnOnce(&str) -> Option<String>) -> String {
    let mut draft = ui.ctx().data(|d| d.get_temp::<String>(id)).unwrap_or_else(|| stored.clone());
    let r = ui.add_sized([width, theme::H_MD], egui::TextEdit::singleline(&mut draft).id(id).hint_text(hint));
    if r.changed() {
        ui.ctx().data_mut(|d| d.insert_temp(id, draft.clone()));
    }
    if r.lost_focus() {
        let done = if ui.input(|i| i.key_pressed(egui::Key::Escape)) { Some(stored.clone()) } else { commit(&draft) };
        if let Some(value) = done {
            *stored = value.clone();
            draft = value;
            ui.ctx().data_mut(|d| d.remove::<String>(id));
        }
    }
    draft
}

/// The font asset's named glyphs. Name and code are committed one by one, each as soon as it is
/// valid, so that a new row keeps its name while the code is still empty.
fn font_glyphs_editor(ui: &mut Ui, aid: Id, glyphs: &mut Vec<FontGlyph>, others: &[FontGlyph], font: Option<&GlyphFont>) {
    let p = pal(ui);
    ui.add_space(4.0);
    ui.label(theme::heading("Glyphs"));
    fields::hint_text(ui, "Give a glyph a name and its code, then type \\N in a label to pick it, or write the code as \\U000F0643.");
    let mut remove: Option<usize> = None;
    let mut add = false;
    let n = glyphs.len();
    for gi in 0..n {
        let (name_id, code_id) = glyph_draft_ids(aid, gi);
        let taken: Vec<String> = others.iter().chain(glyphs.iter().enumerate().filter(|(j, _)| *j != gi).map(|(_, g)| g)).map(|g| g.name.clone()).collect();
        let name_problem = |name: &str| {
            if !lvs_core::glyphs::is_valid_name(name) {
                Some("Name: use letters, digits, _ or -".to_string())
            } else if taken.iter().any(|t| t == name) {
                Some("Name: used by another glyph".to_string())
            } else {
                None
            }
        };
        let glyph = &mut glyphs[gi];
        let mut draft_name = String::new();
        let mut draft_code = String::new();
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            let preview = theme::H_MD;
            let w = ((ui.available_width() - 80.0 - preview) / 2.0).max(50.0);
            draft_name = draft_field(ui, name_id, &mut glyph.name, w, "name", |d| name_problem(d.trim()).is_none().then(|| d.trim().to_string()));
            draft_code = draft_field(ui, code_id, &mut glyph.code, w, "U+F0643", |d| {
                lvs_core::glyphs::parse_codepoint(d).ok().map(lvs_core::glyphs::format_codepoint)
            });
            match (font, lvs_core::glyphs::parse_codepoint(&draft_code)) {
                (Some(f), Ok(c)) => {
                    f.show(ui, c, preview, p.text);
                }
                _ => {
                    ui.allocate_exact_size(egui::Vec2::splat(preview), egui::Sense::hover());
                }
            }
            if theme::tiny_icon(ui, icons::X, "Remove glyph", p.text_faint).clicked() {
                remove = Some(gi);
            }
        });
        // a row nothing was typed into yet is not an error
        if draft_name.is_empty() && draft_code.is_empty() {
            continue;
        }
        let code = lvs_core::glyphs::parse_codepoint(&draft_code);
        let problem = name_problem(draft_name.trim()).or_else(|| match &code {
            Err(e) => Some(format!("Code: {e}")),
            Ok(c) => font.filter(|f| !f.has(*c)).map(|_| "This font has no glyph with that code".to_string()),
        });
        if let Some(msg) = problem {
            ui.horizontal(|ui| {
                ui.add_space(8.0);
                fields::warn_label(ui, &msg);
            });
        }
    }
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        if ui.button(format!("{}  Add glyph", icons::PLUS)).clicked() {
            add = true;
        }
    });
    if let Some(i) = remove {
        glyphs.remove(i);
        clear_glyph_drafts(ui, aid, n + 1);
    } else if add {
        let gi = glyphs.len();
        clear_glyph_drafts(ui, aid, gi + 1);
        glyphs.push(FontGlyph { name: String::new(), code: String::new() });
    }
}

fn use_image(cx: &mut Cx, name: &str) {
    if let Some(id) = cx.s.selection.first().copied() {
        if let Some(w) = cx.s.project.find_mut(id) {
            match w.kind.as_str() {
                "image" => {
                    w.props.insert("src".into(), json!(name));
                }
                "list_button" => {
                    w.props.insert("icon".into(), json!(name));
                }
                _ => {
                    w.styles.entry("main".into()).or_default().insert("bg_image_src".into(), json!(name));
                }
            }
            return;
        }
    }
    cx.acts.push(Action::Toast("Select an image widget first".into(), true));
}

// ---------------------------------------------------------------------------------------------

fn create_style(cx: &mut Cx) {
    let name = edit::free_name("style", |n| cx.s.project.style(n).is_some());
    cx.s.label_next_edit("Add style");
    match ops::add_style(&mut cx.s.project, &name) {
        Ok(_) => {
            let name = cx.s.project.styles.last().map(|s| s.name.clone());
            cx.ui.inspect_style = name;
            cx.ui.right_tab = RightTab::Style;
        }
        Err(e) => cx.toast_err(e),
    }
}

fn styles_tab(ui: &mut Ui, cx: &mut Cx) {
    let p = pal(ui);
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.add_space(theme::S4);
        if theme::button(ui, "New shared style", Some(icons::PLUS), theme::Kind::Secondary).clicked() {
            create_style(cx);
        }
    });
    ui.add_space(theme::S2);
    ui.horizontal(|ui| {
        ui.add_space(theme::S4);
        let w = (ui.available_width() - theme::S4).max(60.0);
        ui.add_sized([w, theme::H_SM], egui::TextEdit::singleline(&mut cx.ui.styles_filter).hint_text(format!("{}  Search styles", icons::SEARCH)));
    });
    ui.add_space(theme::S2);
    let filter = cx.ui.styles_filter.to_lowercase();
    let all = cx.s.project.styles.clone();
    let list: Vec<_> = all
        .iter()
        .filter(|s| filter.is_empty() || s.name.to_lowercase().contains(&filter) || s.blocks.keys().any(|k| k.to_lowercase().contains(&filter)))
        .cloned()
        .collect();
    egui::ScrollArea::vertical().auto_shrink([false, false]).id_salt("styles-scroll").show(ui, |ui| {
        if all.is_empty() {
            ui.add_space(theme::S7);
            theme::empty_state(ui, icons::PALETTE, "No shared styles", "Shared styles are reusable looks you can apply to many widgets.", |ui| {
                if theme::button(ui, "New shared style", Some(icons::PLUS), theme::Kind::Primary).clicked() {
                    create_style(cx);
                }
            });
            ui.add_space(theme::S7);
        } else if list.is_empty() {
            ui.add_space(theme::S7);
            theme::empty_state(ui, icons::SEARCH, "No matching styles", "Nothing matches the current search.", |ui| {
                if theme::button(ui, "Clear search", None, theme::Kind::Secondary).clicked() {
                    cx.ui.styles_filter.clear();
                }
            });
            ui.add_space(theme::S7);
        }
        for s in &list {
            let selected = cx.ui.inspect_style.as_deref() == Some(&s.name);
            let uses = count_uses(&cx.s.project, &s.name);
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 34.0), Sense::click());
            if selected {
                ui.painter().rect_filled(rect, 0.0, p.bg_selected);
            } else if resp.hovered() {
                ui.painter().rect_filled(rect, 0.0, theme::Palette::tint(p.bg_hover, 0.6));
            }
            // preview swatch
            let sw = Rect::from_min_size(rect.min + Vec2::new(10.0, 7.0), Vec2::new(30.0, 20.0));
            let bg = s.props.get("bg_color").and_then(|v| v.as_str()).and_then(lvs_core::palette::parse_color).unwrap_or(0x888888);
            let radius = s.props.get("radius").and_then(|v| v.as_i64()).unwrap_or(0).min(10) as f32;
            ui.painter().rect(sw, radius, egui::Color32::from_rgb((bg >> 16) as u8, (bg >> 8) as u8, bg as u8), Stroke::new(1.0, p.border_strong), egui::StrokeKind::Inside);
            ui.painter().text(egui::pos2(rect.left() + 50.0, rect.center().y - 6.0), Align2::LEFT_CENTER, &s.name, FontId::new(theme::FS_BODY_SMALL, FontFamily::Name(theme::MEDIUM.into())), p.text);
            let total_props = s.props.len() + s.blocks.values().map(|p| p.len()).sum::<usize>();
            let detail = if s.blocks.is_empty() {
                format!("{} propert{} · {} use{}", total_props, if total_props == 1 { "y" } else { "ies" }, uses, if uses == 1 { "" } else { "s" })
            } else {
                let blocks = s.block_selectors().len();
                format!("{} block{} · {} props · {} use{}", blocks, if blocks == 1 { "" } else { "s" }, total_props, uses, if uses == 1 { "" } else { "s" })
            };
            ui.painter().text(egui::pos2(rect.left() + 50.0, rect.center().y + 8.0), Align2::LEFT_CENTER, detail, FontId::proportional(theme::FS_CAPTION), p.text_dim);
            if resp.clicked() {
                cx.ui.inspect_style = Some(s.name.clone());
                cx.ui.right_tab = RightTab::Style;
            }
            resp.context_menu(|ui| {
                if ui.button("Apply to selection").clicked() {
                    apply_style_to_selection(cx, &s.name, "main");
                    ui.close();
                }
                if ui.button(format!("{}  Duplicate", icons::COPY)).clicked() {
                    let base = format!("{}_copy", s.name);
                    let copy = if cx.s.project.style(&base).is_none() { base } else { edit::free_name(&base, |n| cx.s.project.style(n).is_some()) };
                    if let Err(e) = ops::duplicate_style(&mut cx.s.project, &s.name, &copy) {
                        cx.toast_err(e);
                    }
                    ui.close();
                }
                if ui.button(format!("{}  Delete", icons::TRASH_2)).clicked() {
                    delete_style(cx, &s.name);
                    ui.close();
                }
            });
        }
    });
}

pub fn apply_style_to_selection(cx: &mut Cx, name: &str, selector: &str) {
    let mut removed: Vec<String> = vec![];
    let mut applied = 0usize;
    for id in cx.s.selection.clone() {
        if cx.s.project.find(id).is_none() {
            continue;
        }
        match ops::apply_style(&mut cx.s.project, id, name, selector) {
            Ok(mut r) => {
                applied += 1;
                removed.append(&mut r);
            }
            Err(e) => {
                cx.toast_err(e);
                return;
            }
        }
    }
    if applied == 0 {
        return;
    }
    removed.sort();
    removed.dedup();
    let widgets = format!("{applied} widget{}", if applied == 1 { "" } else { "s" });
    if removed.is_empty() {
        cx.toast(format!("Applied {name} to {widgets}"));
    } else {
        cx.toast(format!(
            "Applied {name} to {widgets} · removed {} local override{}: {}",
            removed.len(),
            if removed.len() == 1 { "" } else { "s" },
            removed.join(", ")
        ));
    }
}

fn count_uses(p: &Project, name: &str) -> usize {
    let mut n = 0;
    for s in &p.screens {
        s.walk(&mut |w, _| n += w.style_refs.iter().filter(|r| r.style == name).count());
    }
    n
}

pub fn delete_style(cx: &mut Cx, name: &str) {
    cx.s.project.styles.retain(|s| s.name != name);
    fn strip(w: &mut Widget, name: &str) {
        w.style_refs.retain(|r| r.style != name);
        for c in w.children.iter_mut() {
            strip(c, name);
        }
    }
    for s in cx.s.project.screens.iter_mut() {
        strip(s, name);
    }
    for c in cx.s.project.components.iter_mut() {
        strip(&mut c.root, name);
    }
    if cx.ui.inspect_style.as_deref() == Some(name) {
        cx.ui.inspect_style = None;
    }
}

// ---------------------------------------------------------------------------------------------

/// Shared by Data and the inspector so editing either changes the same subscription.
pub fn home_assistant_editor(ui: &mut Ui, v: &mut Variable) {
    ui.push_id(("ha", v.id), |ui| {
        let mut enabled = v.home_assistant.is_some();
        let changed = ui
            .horizontal(|ui| {
                let r = theme::toggle(ui, &mut enabled);
                ui.label(theme::body("Link to Home Assistant"));
                r
            })
            .inner;
        if changed.changed() {
            v.home_assistant = enabled.then(HomeAssistant::default);
        }
        let Some(h) = &mut v.home_assistant else { return };
        let hint = |ui: &mut Ui, s: &str| fields::hint_text(ui, s);
        hint(ui, "Shared by all widgets using this variable. Enables the ESPHome API. Configure encryption on the panel.");
        ui.label("Entity ID");
        let example = match v.kind.as_str() {
            "int" => "input_number.brightness or switch.desk_lamp",
            "float" => "input_number.target or climate.living_room",
            _ => "sensor.living_room",
        };
        if ui.add(egui::TextEdit::singleline(&mut h.entity).desired_width(f32::INFINITY).hint_text(example)).changed() {
            h.entity = h.entity.trim().to_owned();
        }
        ui.label("Attribute (optional)");
        ui.add(egui::TextEdit::singleline(&mut h.attribute).desired_width(f32::INFINITY).hint_text("Blank reads the state"));
        if h.entity.starts_with("climate.") {
            ui.horizontal_wrapped(|ui| {
                for (attr, title) in [("temperature", "Setpoint"), ("current_temperature", "Room"), ("hvac_action", "Status")] {
                    if ui.button(title).on_hover_text(attr).clicked() {
                        h.attribute = attr.into();
                    }
                }
            });
        }
        let number = v.kind != "string";
        if number && (h.can_write() || h.write) {
            ui.horizontal(|ui| {
                theme::toggle(ui, &mut h.write);
                ui.label(theme::body("Send changes to Home Assistant"));
            });
            if h.write {
                hint(ui, "Allow the panel to perform actions in Home Assistant. Edits are sent after a short pause.");
                if h.brightness() {
                    hint(ui, "Brightness is 0-100%. With Send changes on, 0 sends light.turn_off and other levels send light.turn_on with brightness_pct.");
                }
            } else {
                hint(ui, "Read only. Tick Send changes to let the panel control it.");
                if h.brightness() {
                    hint(ui, "Brightness is 0-100%.");
                }
            }
        } else if number {
            hint(ui, "Read only. To send edits, use an input_number state, climate setpoint, light brightness, or a switch/light/input_boolean/fan state.");
        }
        if let Some(problem) = h.problem(&v.kind) {
            fields::warn_label(ui, problem);
        } else if v.kind == "int" {
            hint(ui, "Rounded to whole numbers. Match the control range to the entity. Use Float to keep decimals.");
        }
    });
}

fn thermostat_preset(ui: &mut Ui, cx: &mut Cx) {
    let p = &cx.s.project;
    if !p.variable("target_temp").is_some_and(|v| v.kind == "int" && v.home_assistant.is_none())
        || !p.variable("status").is_some_and(|v| v.kind == "string" && v.home_assistant.is_none()) {
        return;
    }
    ui.collapsing("Connect thermostat", |ui| {
        fields::hint_text(ui, "Read status and send whole-degree setpoint changes. Allow this panel to perform actions in Home Assistant.");
        let id = ui.id().with("climate");
        let mut entity = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_default();
        ui.add(egui::TextEdit::singleline(&mut entity).hint_text("climate.living_room").desired_width(f32::INFINITY));
        if ui.button("Link setpoint and status").clicked() {
            match lvs_core::templates::connect_thermostat(&mut cx.s.project, entity.trim()) {
                Ok(()) => cx.toast("Linked target_temp and status"),
                Err(_) => cx.toast_err("Enter a climate entity ID, for example climate.living_room"),
            }
        }
        ui.data_mut(|d| d.insert_temp(id, entity));
    });
}

fn data_tab(ui: &mut Ui, cx: &mut Cx) {
    let refs = Refs::from_project(&cx.s.project, cx.s.project_dir().as_deref());
    egui::ScrollArea::vertical().auto_shrink([false, false]).id_salt("data-scroll").show(ui, |ui| {
        // ---- variables --------------------------------------------------------------------
        let add = |ui: &mut Ui| {
            theme::icon_button(ui, icons::PLUS, "New variable", false).clicked()
        };
        let mut want_add = false;
        let open = theme::section_header(ui, "data-vars", "Variables", true, |ui| want_add = add(ui));
        if want_add {
            let name = edit::free_name("var", |n| cx.s.project.variable(n).is_some());
            cx.s.label_next_edit("Add variable");
            if let Err(e) = ops::add_variable(&mut cx.s.project, &name, "int", json!(0)) {
                cx.toast_err(e);
            }
        }
        if open {
            let esphome = cx.s.project.export.language == "esphome";
            let mut remove: Option<usize> = None;
            let mut rename: Option<(Id, String)> = None;
            egui::Frame::NONE
                .inner_margin(egui::Margin { left: theme::S4 as i8, right: theme::S4 as i8, top: 0, bottom: 0 })
                .show(ui, |ui| {
                    if esphome {
                        thermostat_preset(ui, cx);
                    }
                    if cx.s.project.variables.is_empty() {
                        ui.add_space(6.0);
                        crate::fields::hint_text(ui, "Variables hold state (LVGL subjects) that widgets can bind to.");
                    }
                    let ids: HashSet<Id> = cx.s.project.variables.iter().map(|v| v.id).collect();
                    cx.ui.variable_name_edits.retain(|id, _| ids.contains(id));
                    cx.ui.variables_collapsed.retain(|id| ids.contains(id));
                    ui.spacing_mut().item_spacing.y = theme::S2;
                    // the values take what the widest one needs, so short numbers leave the room to the names; one
                    // width for every row keeps the columns lined up
                    let value_text_w = cx.s.project.variables.iter().fold(0.0f32, |widest, v| {
                        let value = v.value.as_str().map(str::to_string).unwrap_or_else(|| v.value.to_string());
                        widest.max(ui.painter().layout_no_wrap(value, FontId::proportional(theme::FS_BODY), pal(ui).text).size().x)
                    });
                    for i in 0..cx.s.project.variables.len() {
                        let id = cx.s.project.variables[i].id;
                        let collapsed = cx.ui.variables_collapsed.contains(&id);
                        let warning = if collapsed {
                            cx.s.project.variables[i]
                                .home_assistant
                                .as_ref()
                                .and_then(|h| h.problem(&cx.s.project.variables[i].kind))
                                .map(str::to_string)
                        } else {
                            None
                        };
                        ui.add_space(theme::S2);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = theme::S2;
                            ui.spacing_mut().interact_size.y = theme::H_MD;
                            let avail = (ui.available_width() - 2.0).max(120.0);
                            let chev_w = if esphome { theme::TINY_ICON_HIT } else { 0.0 };
                            let warn_w = if warning.is_some() { 16.0 } else { 0.0 };
                            let kind_w = 70.0;
                            let gaps = theme::S2 * if esphome { 4.0 } else { 3.0 };
                            let rest = avail - chev_w - warn_w - kind_w - theme::TINY_ICON_HIT - gaps;
                            let value_w = (value_text_w + 18.0).clamp(40.0, (rest * 0.45).max(40.0));
                            let name_w = (rest - value_w).max(32.0);
                            if esphome {
                                let chevron = if collapsed { icons::CHEVRON_RIGHT } else { icons::CHEVRON_DOWN };
                                let tip = if collapsed { "Expand variable" } else { "Collapse variable" };
                                let r = theme::tiny_icon(ui, chevron, tip, pal(ui).text_faint);
                                if r.clicked() {
                                    if !cx.ui.variables_collapsed.insert(id) {
                                        cx.ui.variables_collapsed.remove(&id);
                                    }
                                }
                            }
                            if let Some(problem) = &warning {
                                ui.label(egui::RichText::new(icons::TRIANGLE_ALERT).color(pal(ui).warn).size(12.0)).on_hover_text(problem.as_str());
                            }
                            let edit_id = fields::sid(&id).with("variable-name");
                            let focused = ui.ctx().memory(|m| m.has_focus(edit_id));
                            let v = &mut cx.s.project.variables[i];
                            let name = cx.ui.variable_name_edits.entry(id).or_insert_with(|| v.name.clone());
                            if !focused && *name != v.name {
                                *name = v.name.clone(); // renamed or reset elsewhere
                            }
                            let r = ui
                                .add_sized(
                                    [name_w, theme::H_MD],
                                    egui::TextEdit::singleline(&mut *name).id(edit_id).hint_text("Name"),
                                )
                                .on_hover_text("Variable name");
                            if ui.input(|i| i.key_pressed(egui::Key::Escape)) && r.has_focus() {
                                *name = v.name.clone();
                                r.surrender_focus();
                            } else if r.lost_focus() && *name != v.name {
                                // A singleline TextEdit surrenders focus on Enter, so this covers Enter and clicking away.
                                rename = Some((id, name.clone()));
                            }
                            let mut kind = v.kind.clone();
                            let kind_resp = ui
                                .allocate_ui_with_layout(Vec2::new(kind_w, theme::H_MD), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                    ui.set_width(kind_w);
                                    egui::ComboBox::from_id_salt(("var-kind", v.id))
                                        .width(kind_w)
                                        .truncate()
                                        .selected_text(match kind.as_str() {
                                            "int" => "Int",
                                            "float" => "Float",
                                            _ => "Text",
                                        })
                                        .show_ui(ui, |ui| {
                                            ui.selectable_value(&mut kind, "int".to_string(), "Integer");
                                            ui.selectable_value(&mut kind, "float".to_string(), "Float (decimals)");
                                            ui.selectable_value(&mut kind, "string".to_string(), "Text (string)");
                                        })
                                })
                                .inner;
                            let _ = kind_resp.response.on_hover_text("Variable type");
                            if kind != v.kind {
                                v.kind = kind.clone();
                                if let Some(h) = &mut v.home_assistant {
                                    h.write = false;
                                }
                                // numbers keep their value when switching between whole and decimal
                                let n = v.value.as_f64().unwrap_or(0.0);
                                v.value = match kind.as_str() {
                                    "int" => json!(n.round() as i64),
                                    "float" => json!(lvs_core::float::round(n)),
                                    _ => json!(""),
                                };
                            }
                            if v.kind == "int" {
                                let mut n = v.value.as_i64().unwrap_or(0);
                                let rv = ui.add_sized([value_w, theme::H_MD], egui::DragValue::new(&mut n));
                                if rv.changed() {
                                    v.value = json!(n);
                                }
                                let _ = rv.on_hover_text("Default value");
                            } else if v.kind == "float" {
                                let mut n = v.value.as_f64().unwrap_or(0.0);
                                let limit = lvs_core::float::LIMIT;
                                let rv = ui.add_sized([value_w, theme::H_MD], egui::DragValue::new(&mut n).speed(0.1).range(-limit..=limit).max_decimals(3));
                                if rv.changed() {
                                    v.value = json!(lvs_core::float::round(n));
                                }
                                let _ = rv.on_hover_text("Default value");
                            } else {
                                let mut s = v.value.as_str().unwrap_or("").to_string();
                                let rv = ui.add_sized([value_w, theme::H_MD], egui::TextEdit::singleline(&mut s));
                                if rv.changed() {
                                    v.value = json!(s);
                                }
                                let _ = rv.on_hover_text("Default value");
                            }
                            if theme::tiny_icon(ui, icons::X, "Delete variable", pal(ui).text_faint).clicked() {
                                remove = Some(i);
                                rename = None;
                            }
                        });
                        if !collapsed && esphome {
                            home_assistant_editor(ui, &mut cx.s.project.variables[i]);
                            ui.separator();
                        }
                    }
                });
            if let Some((id, new)) = rename {
                if cx.s.project.variables.iter().any(|v| v.id == id) {
                    cx.s.label_next_edit("Rename variable");
                    if let Err(e) = ops::rename_variable(&mut cx.s.project, id, &new) {
                        cx.toast_err(e);
                    }
                }
                let current = cx.s.project.variables.iter().find(|v| v.id == id).map(|v| v.name.clone()).unwrap_or_default();
                cx.ui.variable_name_edits.insert(id, current);
            }
            if let Some(i) = remove {
                let id = cx.s.project.variables[i].id;
                let name = cx.s.project.variables[i].name.clone();
                cx.s.project.variables.remove(i);
                strip_variable_refs(&mut cx.s.project, &name);
                cx.ui.variable_name_edits.remove(&id);
                cx.ui.variables_collapsed.remove(&id);
            }
            ui.add_space(8.0);
        }

        // ---- animations -------------------------------------------------------------------
        let mut add_anim = false;
        let open = theme::section_header(ui, "data-anims", "Animations", true, |ui| add_anim = theme::icon_button(ui, icons::PLUS, "New animation", false).clicked());
        if add_anim {
            let name = edit::free_name("anim", |n| cx.s.project.animations.iter().any(|a| a.name == n));
            cx.s.label_next_edit("Add animation");
            match ops::add_animation(&mut cx.s.project, &name) {
                Ok(_) => cx.ui.selected_anim = cx.s.project.animations.last().map(|a| a.name.clone()),
                Err(e) => cx.toast_err(e),
            }
        }
        if open {
            if cx.s.project.animations.is_empty() {
                ui.add_space(6.0);
                crate::fields::hint_text(ui, "Animations tween widget properties. Start them from an event or when a screen loads.");
            }
            let names: Vec<String> = cx.s.project.animations.iter().map(|a| a.name.clone()).collect();
            for name in names {
                let selected = cx.ui.selected_anim.as_deref() == Some(&name);
                ui.horizontal(|ui| {
                    ui.add_space(8.0);
                    let r = ui.selectable_label(selected, format!("{}  {}", icons::FILM, name));
                    if r.clicked() {
                        cx.ui.selected_anim = if selected { None } else { Some(name.clone()) };
                    }
                    if theme::tiny_icon(ui, icons::X, "Delete animation", pal(ui).text_faint).clicked() {
                        cx.s.project.animations.retain(|a| a.name != name);
                    }
                });
                if selected {
                    animation_editor(ui, cx, &name, &refs);
                }
            }
        }
        ui.add_space(20.0);
    });
}

fn animation_editor(ui: &mut Ui, cx: &mut Cx, name: &str, refs: &Refs) {
    let Some(idx) = cx.s.project.animations.iter().position(|a| a.name == name) else { return };
    ui.indent("anim-ed", |ui| {
        fields::row(ui, "Play on load", |ui| {
            let mut s = cx.s.project.animations[idx].on_screen_load.clone();
            if fields::name_combo(ui, ("anim-load", idx), &refs.screens, &mut s, true) {
                cx.s.project.animations[idx].on_screen_load = s;
            }
        });
        let mut remove = None;
        for si in 0..cx.s.project.animations[idx].steps.len() {
            let p = pal(ui);
            egui::Frame::NONE.fill(p.bg_raised).corner_radius(4).inner_margin(egui::Margin::same(6)).stroke(Stroke::new(1.0, p.border)).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                let st = &mut cx.s.project.animations[idx].steps[si];
                ui.horizontal(|ui| {
                    ui.label(theme::muted(ui, format!("Step {}", si + 1)));
                    if !st.target.is_empty() {
                        ui.label(theme::caption_plain(format!("· {}", st.target)));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if theme::tiny_icon(ui, icons::X, "Remove step", p.text_faint).clicked() {
                            remove = Some(si);
                        }
                    });
                });
                fields::row(ui, "Target", |ui| fields::name_combo(ui, ("anim-t", idx, si), &refs.widgets, &mut st.target, false));
                fields::row(ui, "Property", |ui| {
                    let mut s = st.prop.clone();
                    if fields::enum_combo(ui, ("anim-p", idx, si), "anim_prop", &mut s) {
                        st.prop = s;
                    }
                });
                let (u, shown) = anim_unit(&st.prop);
                fields::row(ui, "From → To", |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        let w = (ui.available_width() - 4.0 * 2.0 - 12.0) / 2.0;
                        unit_drag(ui, w, &mut st.from, &u);
                        ui.label(theme::caption_plain("→"));
                        unit_drag(ui, w, &mut st.to, &u);
                    });
                });
                if let Some(t) = shown {
                    crate::fields::hint_text(ui, t);
                }
                fields::row(ui, "Duration", |ui| {
                    let w = (ui.available_width() - 2.0).max(40.0);
                    ui.add_sized([w, 22.0], egui::DragValue::new(&mut st.duration).suffix(" ms").speed(10.0).range(0..=600_000));
                });
                fields::row(ui, "Delay", |ui| {
                    let w = (ui.available_width() - 2.0).max(40.0);
                    ui.add_sized([w, 22.0], egui::DragValue::new(&mut st.delay).suffix(" ms").speed(10.0).range(0..=600_000));
                });
                fields::row(ui, "Easing", |ui| {
                    let mut s = st.easing.clone();
                    if fields::enum_combo(ui, ("anim-e", idx, si), "easing", &mut s) {
                        st.easing = s;
                    }
                });
                // repeat: 0 = once, -1 = forever, n = play n times
                fields::row(ui, "Repeat", |ui| {
                    let w = (ui.available_width() - 2.0).max(40.0);
                    let label = if st.repeat < 0 { "Forever" } else if st.repeat == 0 { "Once" } else { "A set number of times" };
                    egui::ComboBox::from_id_salt(fields::sid(&("anim-r", idx, si))).width(w - 4.0).truncate().selected_text(label).show_ui(ui, |ui| {
                        if ui.selectable_label(st.repeat == 0, "Once").clicked() {
                            st.repeat = 0;
                        }
                        if ui.selectable_label(st.repeat < 0, "Forever").clicked() {
                            st.repeat = -1;
                        }
                        if ui.selectable_label(st.repeat > 0, "A set number of times").clicked() && st.repeat <= 0 {
                            st.repeat = 2;
                        }
                    });
                });
                if st.repeat > 0 {
                    fields::row(ui, "Play", |ui| {
                        let w = (ui.available_width() - 2.0).max(40.0);
                        ui.add_sized([w, 22.0], egui::DragValue::new(&mut st.repeat).suffix(" times").range(1..=1000));
                    });
                }
                fields::row(ui, "Reverse", |ui| {
                    let mut on = st.playback > 0;
                    if theme::toggle(ui, &mut on).changed() {
                        st.playback = if on { st.duration.max(1) } else { 0 };
                    }
                });
                if st.playback > 0 {
                    fields::row(ui, "Back time", |ui| {
                        let w = (ui.available_width() - 2.0).max(40.0);
                        ui.add_sized([w, 22.0], egui::DragValue::new(&mut st.playback).suffix(" ms").speed(10.0).range(1..=600_000));
                    });
                }
            });
            ui.add_space(3.0);
        }
        if let Some(i) = remove {
            cx.s.project.animations[idx].steps.remove(i);
        }
        if ui.button(format!("{}  Add step", icons::PLUS)).clicked() {
            let target = refs.widgets.get(1).cloned().unwrap_or_default();
            cx.s.project.animations[idx].steps.push(AnimStep { target, prop: "opacity".into(), from: 0, to: 255, duration: 500, delay: 0, easing: "ease_out".into(), repeat: 0, playback: 0 });
        }
    });
    ui.add_space(6.0);
}

/// How an animation property's raw integer is shown to the user: `display = raw * factor`.
struct AnimUnit {
    factor: f64,
    suffix: &'static str,
    min: f64,
    max: f64,
    speed: f64,
}

/// Unit for an animation property plus an optional note explaining the unit.
fn anim_unit(prop: &str) -> (AnimUnit, Option<&'static str>) {
    match prop {
        "opacity" => (AnimUnit { factor: 100.0 / 255.0, suffix: " %", min: 0.0, max: 100.0, speed: 0.5 }, None),
        "rotation" => (AnimUnit { factor: 0.1, suffix: "°", min: -3600.0, max: 3600.0, speed: 1.0 }, None),
        "scale" => (AnimUnit { factor: 100.0 / 256.0, suffix: " %", min: 0.0, max: 1000.0, speed: 1.0 }, None),
        "value" => (AnimUnit { factor: 1.0, suffix: "", min: -100_000.0, max: 100_000.0, speed: 0.5 }, Some("Uses the widget's own value range.")),
        _ => (AnimUnit { factor: 1.0, suffix: " px", min: -10_000.0, max: 10_000.0, speed: 0.5 }, None),
    }
}

/// Drag field that edits a raw integer through a unit conversion. The raw value is only rewritten on change.
fn unit_drag(ui: &mut Ui, w: f32, raw: &mut i64, u: &AnimUnit) -> bool {
    let mut d = *raw as f64 * u.factor;
    let r = ui.add_sized([w.max(30.0), 22.0], egui::DragValue::new(&mut d).suffix(u.suffix).range(u.min..=u.max).max_decimals(0).speed(u.speed));
    if r.changed() {
        *raw = (d / u.factor).round() as i64;
        true
    } else {
        false
    }
}

fn strip_variable_refs(p: &mut Project, name: &str) {
    fn strip(w: &mut Widget, name: &str) {
        w.bindings.retain(|b| b.variable != name);
        for c in w.children.iter_mut() {
            strip(c, name);
        }
    }
    for s in p.screens.iter_mut() {
        strip(s, name);
    }
    for c in p.components.iter_mut() {
        strip(&mut c.root, name);
    }
}

// ---------------------------------------------------------------------------------------------

fn components_tab(ui: &mut Ui, cx: &mut Cx) {
    let p = pal(ui);
    ui.add_space(theme::S4);
    ui.horizontal(|ui| {
        ui.add_space(theme::S4);
        if theme::button(ui, "Import component…", Some(icons::DOWNLOAD), theme::Kind::Secondary).on_hover_text("Import a .lvcomp bundle").clicked() {
            cx.acts.push(Action::ImportComponent);
        }
    });
    ui.add_space(theme::S2);
    ui.horizontal(|ui| {
        ui.add_space(theme::S4);
        let w = (ui.available_width() - theme::S4).max(60.0);
        ui.add_sized([w, theme::H_SM], egui::TextEdit::singleline(&mut cx.ui.components_filter).hint_text(format!("{}  Search components", icons::SEARCH)));
    });
    ui.add_space(theme::S2);
    crate::fields::hint_text(ui, "Components are reusable widget groups. Edits to the definition update every instance.");
    ui.add_space(theme::S2);
    let filter = cx.ui.components_filter.to_lowercase();
    let all = cx.s.project.components.clone();
    let comps: Vec<_> = all
        .iter()
        .filter(|c| filter.is_empty() || c.name.to_lowercase().contains(&filter) || c.root.kind.to_lowercase().contains(&filter))
        .cloned()
        .collect();
    let selected_widget = cx.s.selection.first().copied().filter(|id| cx.s.project.find(*id).map(|w| w.kind != "screen").unwrap_or(false));
    egui::ScrollArea::vertical().auto_shrink([false, false]).id_salt("comp-scroll").show(ui, |ui| {
        if all.is_empty() {
            ui.add_space(theme::S7);
            theme::empty_state(ui, icons::COMPONENT, "No components yet", "Select a widget on the canvas, right-click it and choose Make component.", |ui| {
                if let Some(id) = selected_widget {
                    if theme::button(ui, "Make component", Some(icons::COMPONENT), theme::Kind::Primary).clicked() {
                        cx.acts.push(Action::MakeComponent(id));
                    }
                }
            });
            ui.add_space(theme::S7);
        } else if comps.is_empty() {
            ui.add_space(theme::S7);
            theme::empty_state(ui, icons::SEARCH, "No matching components", "Nothing matches the current search.", |ui| {
                if theme::button(ui, "Clear search", None, theme::Kind::Secondary).clicked() {
                    cx.ui.components_filter.clear();
                }
            });
            ui.add_space(theme::S7);
        }
        for c in &comps {
            let uses: usize = cx.s.project.screens.iter().map(|s| {
                let mut n = 0;
                s.walk(&mut |w, _| {
                    if w.component.as_deref() == Some(c.name.as_str()) {
                        n += 1
                    }
                });
                n
            }).sum();
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 40.0), Sense::click_and_drag());
            if resp.hovered() {
                ui.painter().rect_filled(rect, 0.0, theme::Palette::tint(p.bg_hover, 0.6));
            }
            ui.painter().text(egui::pos2(rect.left() + 14.0, rect.center().y), Align2::LEFT_CENTER, icons::COMPONENT, FontId::new(16.0, FontFamily::Name(theme::ICON_FAMILY.into())), p.guide);
            let renaming = cx.ui.component_rename.as_ref().is_some_and(|(id, _, _)| *id == c.id);
            if !renaming {
                ui.painter().text(egui::pos2(rect.left() + 40.0, rect.center().y - 6.0), Align2::LEFT_CENTER, &c.name, FontId::new(theme::FS_BODY_SMALL, FontFamily::Name(theme::MEDIUM.into())), p.text);
            }
            ui.painter().text(egui::pos2(rect.left() + 40.0, rect.center().y + 8.0), Align2::LEFT_CENTER, format!("{} · {} instance{}", c.root.kind, uses, if uses == 1 { "" } else { "s" }), FontId::proportional(theme::FS_CAPTION), p.text_dim);
            if resp.clicked() {
                cx.acts.push(Action::AddFromPalette { kind: c.name.clone(), parent: None, at: None });
            }
            resp.dnd_set_drag_payload(PaletteDrag(c.name.clone()));
            let mut over_button = false;
            if renaming {
                rename_box(ui, cx, c, egui::Rect::from_min_max(egui::pos2(rect.left() + 36.0, rect.top() + 3.0), egui::pos2(rect.right() - 8.0, rect.center().y + 1.0)));
            } else if ui.rect_contains_pointer(rect) {
                let at = egui::Rect::from_center_size(egui::pos2(rect.right() - 20.0, rect.center().y), Vec2::splat(theme::TINY_ICON_HIT));
                // drawn in a child of its own: `scope_builder` and `put` would also move where the next row starts
                let button = theme::tiny_icon(&mut ui.new_child(egui::UiBuilder::new().max_rect(at)), icons::PENCIL, "Rename component", p.text_dim);
                over_button = button.hovered();
                if button.clicked() {
                    cx.ui.component_rename = Some((c.id, c.name.clone(), false));
                }
            }
            let resp = if renaming || over_button { resp } else { resp.on_hover_ui(|ui| component_tip(ui, cx, &c.name)) };
            resp.context_menu(|ui| {
                if ui.button(format!("{}  Rename component", icons::PENCIL)).clicked() {
                    cx.ui.component_rename = Some((c.id, c.name.clone(), false));
                    ui.close();
                }
                if ui.button(format!("{}  Export component…", icons::UPLOAD)).clicked() {
                    cx.acts.push(Action::ExportComponent(c.name.clone()));
                    ui.close();
                }
                let mark = if c.export_function { icons::CHECK } else { icons::CODE_XML };
                if ui.button(format!("{mark}  Export as a function")).on_hover_text("The C export also gets a function that creates this component at run time").clicked() {
                    cx.s.label_next_edit("Export component as a function");
                    if let Err(e) = ops::set_component_function(&mut cx.s.project, &c.name, !c.export_function) {
                        cx.toast_err(e);
                    }
                    ui.close();
                }
                ui.separator();
                if ui.button(format!("{}  Delete component", icons::TRASH_2)).clicked() {
                    let ids: Vec<Id> = {
                        let mut v = vec![];
                        for s in &cx.s.project.screens {
                            s.walk(&mut |w, _| {
                                if w.component.as_deref() == Some(c.name.as_str()) {
                                    v.push(w.id)
                                }
                            });
                        }
                        v
                    };
                    for id in ids {
                        let _ = ops::detach_component(&mut cx.s.project, id);
                    }
                    cx.s.project.components.retain(|x| x.id != c.id);
                    ui.close();
                }
            });
        }
    });
}

/// The name of a component being renamed: Enter or clicking away keeps it, Escape does not.
fn rename_box(ui: &mut Ui, cx: &mut Cx, component: &Component, at: egui::Rect) {
    let Some((_, text, focused)) = &mut cx.ui.component_rename else { return };
    let id = fields::sid(&component.id).with("component-name");
    let edit = ui.new_child(egui::UiBuilder::new().max_rect(at)).add_sized(at.size(), egui::TextEdit::singleline(text).id(id).hint_text("Name"));
    if !*focused {
        edit.request_focus();
        *focused = true;
        return;
    }
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        cx.ui.component_rename = None;
    } else if edit.lost_focus() {
        let new = text.clone();
        cx.ui.component_rename = None;
        if new != component.name {
            cx.s.label_next_edit("Rename component");
            if let Err(e) = ops::rename_component(&mut cx.s.project, &component.name, &new) {
                cx.toast_err(e);
            }
        }
    }
}

/// What a component looks like, shown while the pointer rests on it.
fn component_tip(ui: &mut Ui, cx: &mut Cx, name: &str) {
    // in the browser the picture is drawn by the engine that is running the simulation
    let busy = cfg!(target_arch = "wasm32") && cx.ui.sim_active;
    if !busy {
        let dir = cx.s.project_dir();
        match cx.pv.thumbs.get(ui.ctx(), &cx.s.project, dir.as_deref(), cx.s.revision, cx.s.current_screen, name) {
            Thumb::Ready(picture) => {
                let size = picture.size_vec2();
                let fit = (280.0 / size.x).min(240.0 / size.y).min(1.0);
                ui.add(egui::Image::new((picture.id(), size * fit)).corner_radius(4));
            }
            Thumb::Drawing => {
                ui.spinner();
            }
            Thumb::Failed(e) => {
                ui.label(theme::caption(ui, e));
            }
        }
    }
    ui.label(theme::caption(ui, "Click to insert, or drag onto the canvas"));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A new row's name survives leaving the field while its code is still empty.
    #[test]
    fn name_then_code_are_both_kept() {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let aid: Id = 7;
        let mut glyphs = vec![FontGlyph { name: String::new(), code: String::new() }];
        let (name_id, code_id) = glyph_draft_ids(aid, 0);
        let mut frame = |focus: Option<egui::Id>, text: Option<&str>| {
            let events = text.map(|t| egui::Event::Text(t.into())).into_iter().collect();
            let mut out = ctx.run_ui(egui::RawInput { events, ..Default::default() }, |ui| {
                if let Some(id) = focus {
                    ui.ctx().memory_mut(|m| m.request_focus(id));
                }
                font_glyphs_editor(ui, aid, &mut glyphs, &[], None);
            });
            out.textures_delta.clear();
        };
        frame(Some(name_id), None);
        frame(None, Some("lightbulb"));
        frame(Some(code_id), None);
        frame(None, None);
        frame(None, Some("f0643"));
        frame(Some(egui::Id::new("elsewhere")), None);
        frame(None, None);
        assert_eq!(glyphs, vec![FontGlyph { name: "lightbulb".into(), code: "U+F0643".into() }]);
    }
}
