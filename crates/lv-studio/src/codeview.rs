//! Generated code viewer with a small C syntax highlighter.

use eframe::egui::{self, text::LayoutJob, Color32, FontId, Sense, Stroke, TextFormat, Ui, Vec2};

use lvs_core::codegen;

use crate::icons;
use crate::state::*;
use crate::theme::{self, pal};

const KEYWORDS: &[&str] = &[
    "static", "const", "void", "int", "char", "unsigned", "return", "if", "else", "for", "while", "struct", "typedef", "enum", "extern", "sizeof", "NULL", "true", "false", "uint8_t", "int32_t",
    "uint32_t", "size_t", "bool",
];

const PY_KEYWORDS: &[&str] = &["def", "import", "from", "as", "global", "return", "if", "elif", "else", "for", "in", "while", "not", "is", "and", "or", "pass", "lambda", "None", "True", "False", "try", "except", "class"];

/// What the file is written in (by its name), for the highlighter.
#[derive(Clone, Copy, PartialEq)]
pub enum Lang {
    C,
    /// `#` starts a comment (Python, YAML, shell).
    Hash,
}

impl Lang {
    pub fn of(path: &str) -> Lang {
        if path.ends_with(".py") || path.ends_with(".yaml") || path.ends_with(".yml") || path.ends_with(".md") || path.ends_with("CMakeLists.txt") {
            Lang::Hash
        } else {
            Lang::C
        }
    }
}

pub fn highlight_as(src: &str, dark: bool, max_lines: usize, lang: Lang) -> LayoutJob {
    let (c_text, c_kw, c_str, c_num, c_com, c_pre, c_lv, c_fn) = if dark {
        (
            Color32::from_rgb(0xd0, 0xd3, 0xd8),
            Color32::from_rgb(0xe0, 0x8f, 0x5a),
            Color32::from_rgb(0x9d, 0xc8, 0x7a),
            Color32::from_rgb(0xd8, 0xb0, 0x5a),
            Color32::from_rgb(0x70, 0x76, 0x7e),
            Color32::from_rgb(0xb5, 0x8c, 0xd0),
            Color32::from_rgb(0x6f, 0xb4, 0xd8),
            Color32::from_rgb(0xe8, 0xcf, 0x8a),
        )
    } else {
        (
            Color32::from_rgb(0x2a, 0x2d, 0x32),
            Color32::from_rgb(0xb0, 0x4a, 0x10),
            Color32::from_rgb(0x2f, 0x7a, 0x25),
            Color32::from_rgb(0x9a, 0x6a, 0x00),
            Color32::from_rgb(0x80, 0x86, 0x8e),
            Color32::from_rgb(0x7a, 0x3f, 0xa0),
            Color32::from_rgb(0x1a, 0x62, 0x90),
            Color32::from_rgb(0x8a, 0x6a, 0x10),
        )
    };
    let font = FontId::monospace(12.0);
    let mut job = LayoutJob::default();
    job.wrap.max_width = f32::INFINITY;
    let fmt = |c: Color32| TextFormat { font_id: font.clone(), color: c, ..Default::default() };
    let mut lines = 0;
    for line in src.lines() {
        lines += 1;
        if lines > max_lines {
            job.append(&format!("… {} more lines", src.lines().count() - max_lines), 0.0, fmt(c_com));
            break;
        }
        let t = line.trim_start();
        if t.starts_with('#') {
            job.append(line, 0.0, fmt(if lang == Lang::Hash { c_com } else { c_pre }));
            job.append("\n", 0.0, fmt(c_text));
            continue;
        }
        let b = line.as_bytes();
        let mut i = 0;
        let mut in_block = false;
        while i < b.len() {
            let c = b[i] as char;
            if lang == Lang::Hash && c == '#' {
                job.append(&line[i..], 0.0, fmt(c_com));
                i = b.len();
            } else if lang == Lang::C && c == '/' && i + 1 < b.len() && b[i + 1] as char == '/' {
                job.append(&line[i..], 0.0, fmt(c_com));
                i = b.len();
            } else if lang == Lang::C && c == '/' && i + 1 < b.len() && b[i + 1] as char == '*' {
                let end = line[i + 2..].find("*/").map(|e| i + 2 + e + 2).unwrap_or(b.len());
                job.append(&line[i..end], 0.0, fmt(c_com));
                i = end;
                in_block = true;
            } else if c == '"' {
                let mut j = i + 1;
                while j < b.len() && !(b[j] as char == '"' && b[j - 1] as char != '\\') {
                    j += 1;
                }
                let end = (j + 1).min(b.len());
                job.append(&line[i..end], 0.0, fmt(c_str));
                i = end;
            } else if c.is_ascii_digit() {
                let mut j = i;
                while j < b.len() && ((b[j] as char).is_ascii_alphanumeric() || b[j] as char == '.') {
                    j += 1;
                }
                job.append(&line[i..j], 0.0, fmt(c_num));
                i = j;
            } else if c.is_ascii_alphabetic() || c == '_' {
                let mut j = i;
                while j < b.len() && ((b[j] as char).is_ascii_alphanumeric() || b[j] as char == '_') {
                    j += 1;
                }
                let word = &line[i..j];
                let next_paren = line[j..].trim_start().starts_with('(');
                let col = if (lang == Lang::C && KEYWORDS.contains(&word)) || (lang == Lang::Hash && PY_KEYWORDS.contains(&word)) {
                    c_kw
                } else if word.starts_with("LV_") || word.starts_with("lv_") && !next_paren {
                    c_lv
                } else if next_paren {
                    c_fn
                } else {
                    c_text
                };
                job.append(word, 0.0, fmt(col));
                i = j;
            } else {
                // copy a run of other characters
                let mut j = i;
                while j < b.len() && !((b[j] as char).is_ascii_alphanumeric() || matches!(b[j] as char, '_' | '"' | '/')) {
                    j += 1;
                }
                if j == i {
                    j = i + 1;
                }
                job.append(&line[i..j], 0.0, fmt(c_text));
                i = j;
            }
        }
        let _ = in_block;
        job.append("\n", 0.0, fmt(c_text));
    }
    job
}

pub fn show(ui: &mut Ui, cx: &mut Cx) {
    let p = pal(ui);
    // (re)generate when the project changed
    let rev = cx.s.revision;
    let stale = cx.ui.code_cache.as_ref().map(|c| c.0 != rev).unwrap_or(true);
    if stale {
        match codegen::generate(&cx.s.project, cx.s.project_dir().as_deref()) {
            Ok((files, warnings)) => cx.ui.code_cache = Some((rev, files, warnings)),
            Err(e) => cx.ui.code_cache = Some((rev, vec![], vec![e])),
        }
        cx.ui.code_job = None;
    }
    let Some((_, files, warnings)) = cx.ui.code_cache.as_ref() else { return };
    let names: Vec<(String, usize, bool)> = files.iter().map(|f| (f.path.clone(), f.content.len(), !f.overwrite)).collect();
    if cx.ui.code_file >= names.len() {
        cx.ui.code_file = 0;
    }
    let warnings = warnings.clone();
    let sel = cx.ui.code_file;
    let text = files.get(sel).map(|f| f.as_str()).unwrap_or_default();

    ui.horizontal(|ui| {
        ui.add_space(8.0);
        ui.label(theme::semibold("Generated code").size(12.5));
        let heading = match cx.s.project.export.language.as_str() {
            "micropython" => "lv_micropython · Python",
            "circuitpython" => "CircuitPython · Python",
            "esphome" => "ESPHome · YAML",
            _ => "LVGL 9 · C",
        };
        ui.label(theme::faint(ui, heading).size(11.0));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(8.0);
            if theme::text_button(ui, "Export…", true).clicked() {
                cx.acts.push(Action::ExportCode);
            }
            if ui.button(format!("{}  Copy file", icons::COPY)).clicked() {
                ui.ctx().copy_text(text.clone());
                cx.acts.push(Action::Toast("Copied to clipboard".into(), false));
            }
        });
    });
    ui.add_space(2.0);
    let rect = ui.available_rect_before_wrap();
    let list_w = 210.0;
    let list_rect = egui::Rect::from_min_size(rect.min, Vec2::new(list_w, rect.height()));
    let code_rect = egui::Rect::from_min_max(egui::pos2(rect.left() + list_w, rect.top()), rect.max);
    ui.painter().rect_filled(list_rect, 0.0, p.bg_panel);
    ui.painter().line_segment([list_rect.right_top(), list_rect.right_bottom()], Stroke::new(1.0, p.border));
    ui.painter().rect_filled(code_rect, 0.0, p.bg_input);
    let mut list_ui = ui.new_child(egui::UiBuilder::new().max_rect(list_rect));
    egui::ScrollArea::vertical().id_salt("code-files").auto_shrink([false, false]).show(&mut list_ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for (i, (name, size, user)) in names.iter().enumerate() {
            let (r, resp) = ui.allocate_exact_size(Vec2::new(list_w, 24.0), Sense::click());
            if i == sel {
                ui.painter().rect_filled(r, 0.0, p.accent.gamma_multiply(0.2));
            } else if resp.hovered() {
                ui.painter().rect_filled(r, 0.0, p.hover.gamma_multiply(0.6));
            }
            let glyph = if name.ends_with(".h") { icons::FILE_CODE } else if name.ends_with(".c") { icons::CODE_XML } else { icons::FILE_CODE };
            ui.painter().text(egui::pos2(r.left() + 10.0, r.center().y), egui::Align2::LEFT_CENTER, glyph, FontId::new(12.0, egui::FontFamily::Name(theme::ICON_FAMILY.into())), if i == sel { p.accent } else { p.text_faint });
            let clip = ui.painter().with_clip_rect(egui::Rect::from_min_max(r.min, egui::pos2(r.right() - 40.0, r.bottom())));
            clip.text(egui::pos2(r.left() + 28.0, r.center().y), egui::Align2::LEFT_CENTER, name, FontId::proportional(12.0), if i == sel { p.text } else { p.text_dim });
            let sz = if *size > 1024 { format!("{:.0}K", *size as f32 / 1024.0) } else { format!("{size}B") };
            ui.painter().text(egui::pos2(r.right() - 8.0, r.center().y), egui::Align2::RIGHT_CENTER, if *user { "yours".to_string() } else { sz }, FontId::proportional(10.0), p.text_faint);
            if resp.clicked() {
                cx.ui.code_file = i;
                cx.ui.code_job = None;
            }
        }
        if !warnings.is_empty() {
            ui.add_space(10.0);
            for w in &warnings {
                ui.horizontal_wrapped(|ui| {
                    ui.add_space(8.0);
                    ui.label(egui::RichText::new(format!("{}  {}", icons::TRIANGLE_ALERT, w)).color(p.warn).size(11.0));
                });
            }
        }
    });
    let mut code_ui = ui.new_child(egui::UiBuilder::new().max_rect(code_rect.shrink2(Vec2::new(10.0, 6.0))));
    let job_ok = cx.ui.code_job.as_ref().map(|(f, r, _)| *f == sel && *r == rev).unwrap_or(false);
    if !job_ok {
        let lang = Lang::of(names.get(sel).map(|n| n.0.as_str()).unwrap_or(""));
        let job = highlight_as(&text, ui.visuals().dark_mode, 2500, lang);
        cx.ui.code_job = Some((sel, rev, job));
    }
    let job = cx.ui.code_job.as_ref().map(|(_, _, j)| j.clone()).unwrap();
    egui::ScrollArea::both().id_salt(("code-view", sel)).auto_shrink([false, false]).show(&mut code_ui, |ui| {
        ui.add(egui::Label::new(job).selectable(true).extend());
    });
    ui.allocate_rect(rect, Sense::hover());
}
