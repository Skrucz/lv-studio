//! Font subsetting for TrueType fonts embedded in exported code.
//!
//! A TTF can be several hundred kilobytes (a CJK font several megabytes) and LVGL's TinyTTF draws straight
//! from the bytes that are linked into the firmware. Only the glyphs the UI can show are needed, so on export
//! the font is cut down to the characters used by the project's text plus printable ASCII (for text set at
//! run time) plus whatever the asset lists in `keep_chars`.
//!
//! The work is done by `skera` (the fontations subsetter), which keeps the `cmap` TinyTTF needs, the outlines,
//! metrics and kerning. Layout features TinyTTF never reads (substitution, mark positioning) and hinting
//! instructions (stb_truetype ignores them) are dropped.

use read_fonts::{
    collections::IntSet,
    types::{GlyphId, NameId, Tag},
    FontRef, TableProvider,
};
use skera::{subset_font, Plan, SubsetFlags, DEFAULT_DROP_TABLES};
use std::collections::BTreeSet;

/// The characters every subset keeps, so text assembled at run time (numbers, units, `%d°`) still works.
pub fn base_chars() -> BTreeSet<char> {
    (0x20u32..0x7F).filter_map(char::from_u32).collect()
}

/// The characters of `chars` that the font maps to a glyph. Fails for fonts it cannot read (collections, broken files).
pub fn chars_in_font(data: &[u8], chars: &BTreeSet<char>) -> Result<BTreeSet<char>, String> {
    if data.starts_with(b"ttcf") {
        return Err("font collections (.ttc) are not read".into());
    }
    let font = FontRef::new(data).map_err(|e| format!("cannot read the font: {e}"))?;
    let cmap = font.cmap().map_err(|e| format!("the font has no usable cmap table: {e}"))?;
    Ok(chars.iter().copied().filter(|&c| cmap.map_codepoint(c as u32).map(|g| g != GlyphId::NOTDEF).unwrap_or(false)).collect())
}

/// The result of subsetting one font.
#[derive(Debug)]
pub struct Subset {
    pub bytes: Vec<u8>,
    /// How many of the requested characters the font actually has (and so were kept).
    pub kept: usize,
    /// Characters that were requested but are not in the font, in code point order.
    pub missing: Vec<char>,
}

/// Keep only the glyphs for `chars` (and `.notdef`). Fails for fonts it cannot handle (collections, broken files).
pub fn subset_ttf(data: &[u8], chars: &BTreeSet<char>) -> Result<Subset, String> {
    if data.starts_with(b"ttcf") {
        return Err("font collections (.ttc) are not subset".into());
    }
    let font = FontRef::new(data).map_err(|e| format!("cannot read the font: {e}"))?;
    let cmap = font.cmap().map_err(|e| format!("the font has no usable cmap table: {e}"))?;

    let mut unicodes = IntSet::<u32>::empty();
    let mut missing = vec![];
    for &c in chars {
        // control characters and the replacement space of line breaks are never drawn
        if (c as u32) < 0x20 {
            continue;
        }
        let has = cmap.map_codepoint(c as u32).map(|g| g != GlyphId::NOTDEF).unwrap_or(false);
        if has {
            unicodes.insert(c as u32);
        } else {
            missing.push(c);
        }
    }
    let kept = unicodes.len() as usize;

    // Everything the default plan drops, but keep the old `kern` table (stb_truetype reads it) and lose GSUB.
    let mut drop_tables = IntSet::<Tag>::empty();
    for t in DEFAULT_DROP_TABLES {
        if *t != Tag::new(b"kern") {
            drop_tables.insert(*t);
        }
    }
    drop_tables.insert(Tag::new(b"GSUB"));
    let mut features = IntSet::<Tag>::empty();
    features.insert(Tag::new(b"kern"));
    let mut name_ids = IntSet::<NameId>::empty();
    name_ids.insert_range(NameId::from(0)..=NameId::from(6));
    let mut languages = IntSet::<u16>::empty();
    languages.insert(0x0409);

    let plan = Plan::new(
        &IntSet::<GlyphId>::empty(),
        &unicodes,
        &font,
        SubsetFlags::SUBSET_FLAGS_NO_HINTING,
        &drop_tables,
        &IntSet::<Tag>::all(),
        &features,
        &name_ids,
        &languages,
    );
    let bytes = subset_font(&font, &plan).map_err(|e| format!("{e}"))?;
    Ok(Subset { bytes, kept, missing })
}
