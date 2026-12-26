//! Icons in ordinary text.
//!
//! A label such as `\N{lamp} Lamps` uses a text font for the words, which has no icon. Every text
//! font the UI uses therefore gets the icon font(s) as its LVGL `fallback`, at the same size.
//! Built-in fonts are `const`, so a writable copy takes their place.

use std::collections::BTreeSet;

use crate::ir::*;
use crate::model::{Asset, Project};

/// Code points where icon fonts put their glyphs: the private use areas.
fn is_private_use(c: char) -> bool {
    matches!(c as u32, 0xE000..=0xF8FF | 0xF0000..=0x10FFFD)
}

/// The font assets text may need icons from: those with a named glyph that the UI uses, then, if the
/// UI has an icon code point that no asset names (typed as `\U000F0643`), all the others.
fn icon_assets<'a>(p: &'a Project, used: &BTreeSet<char>) -> Vec<&'a Asset> {
    let fonts: Vec<&Asset> = p.assets.iter().filter(|a| a.kind == "font").collect();
    let declared = |a: &Asset| a.glyphs.iter().filter_map(|g| crate::glyphs::parse_codepoint(&g.code).ok()).collect::<Vec<_>>();
    let wanted: BTreeSet<char> = used.iter().copied().chain(fonts.iter().flat_map(|a| a.keep_chars.chars())).collect();
    let (mut out, rest): (Vec<&Asset>, Vec<&Asset>) = fonts.iter().copied().partition(|a| declared(a).iter().any(|c| wanted.contains(c)));
    let named: BTreeSet<char> = fonts.iter().flat_map(|a| declared(a)).collect();
    // LVGL's own symbols (`{wifi}`) are already in the built-in fonts
    if wanted.iter().any(|c| is_private_use(*c) && !named.contains(c) && crate::palette::symbol_name(*c).is_none()) {
        out.extend(rest);
    }
    out
}

/// The pixel size in a built-in font name (`montserrat_28_compressed` is 28).
fn builtin_px(name: &str) -> Option<u32> {
    name.split('_').find_map(|s| s.parse().ok())
}

fn all_calls(prog: &Program) -> impl Iterator<Item = &Call> {
    let stmts = prog.screens.iter().flat_map(|s| s.stmts.iter().chain(s.handlers.iter().flat_map(|h| h.body.iter())));
    let stmts = stmts.chain(prog.components.iter().flat_map(|c| c.stmts.iter()));
    let stmts = stmts.filter_map(|s| if let Stmt::Call(c) = s { Some(c) } else { None });
    prog.theme.iter().chain(prog.styles.iter().flat_map(|s| s.calls.iter())).chain(stmts)
}

/// The default and mono themes set the font on every screen; without them text uses `LV_FONT_DEFAULT`, which cannot
/// be given a fallback, so screens without a font of their own are given `montserrat_14`.
fn set_screen_fonts(p: &Project, prog: &mut Program) {
    if !matches!(p.theme.kind.as_str(), "none" | "simple") {
        return;
    }
    for (screen, sp) in p.screens_pages_first().zip(prog.screens.iter_mut()) {
        let styled = screen.styles.get("main").is_some_and(|m| m.contains_key("text_font"))
            || screen.style_refs.iter().any(|r| p.style(&r.style).is_some_and(|s| s.props.contains_key("text_font") || s.blocks.values().any(|b| b.contains_key("text_font"))));
        if styled {
            continue;
        }
        let at = sp.stmts.iter().position(|s| matches!(s, Stmt::Call(c) if c.ret.as_deref() == Some(sp.var.as_str())));
        if let Some(at) = at {
            let args = vec![Arg::Obj(sp.var.clone()), Arg::Font("montserrat_14".into()), Arg::Const("LV_PART_MAIN | LV_STATE_DEFAULT".into())];
            sp.stmts.insert(at + 1, Stmt::Call(Call::new("lv_obj_set_style_text_font", args)));
        }
    }
}

/// Give the program's text fonts their icon fallbacks.
pub fn apply(p: &Project, prog: &mut Program) {
    let used = prog.used_chars();
    let icons = icon_assets(p, &used);
    if icons.is_empty() {
        return;
    }
    set_screen_fonts(p, prog);

    let builtins: BTreeSet<String> = all_calls(prog)
        .flat_map(|c| c.args.iter())
        .filter_map(|a| match a {
            Arg::Font(r) if !r.starts_with("ttf:") => Some(r.clone()),
            _ => None,
        })
        .collect();
    let mut sizes: BTreeSet<u32> = prog.fonts.iter().map(|f| f.px).collect();
    sizes.extend(builtins.iter().filter_map(|n| builtin_px(n)));

    let prefix = prog.prefix.clone();
    let var = |asset: &str, px: u32| format!("{prefix}_fontfb_{asset}_{px}");
    let mut chains = vec![];
    for &px in &sizes {
        for (n, a) in icons.iter().enumerate() {
            let fallback = icons.get(n + 1).map(|next| var(&next.name, px));
            chains.push(FontDecl { var: var(&a.name, px), asset: a.name.clone(), px, fallback, icon_fallback: true });
        }
    }
    for f in &mut prog.fonts {
        // an icon font used directly needs no copy of itself behind it
        if icons.len() > 1 || icons[0].name != f.asset {
            f.fallback = Some(var(&icons[0].name, f.px));
        }
    }
    prog.font_copies = builtins
        .into_iter()
        .filter_map(|name| {
            let px = builtin_px(&name)?;
            Some(FontCopy { var: format!("{prefix}_fontcopy_{name}"), fallback: var(&icons[0].name, px), name })
        })
        .collect();
    // drop the chains of sizes nothing points at (an icon font used directly at its own size)
    let pointed: BTreeSet<u32> = prog.fonts.iter().filter(|f| f.fallback.is_some()).map(|f| f.px).chain(prog.font_copies.iter().filter_map(|f| builtin_px(&f.name))).collect();
    prog.fonts.extend(chains.into_iter().filter(|f| pointed.contains(&f.px)));
}
