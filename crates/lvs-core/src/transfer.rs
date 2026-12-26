//! Import and export of shareable theme and component bundles (`.lvtheme` / `.lvcomp`).
//!
//! A bundle is a pretty-printed JSON document with `format` ([`TRANSFER_FORMAT`]) and `kind`
//! (`"theme"` or `"component"`). Assets (images and fonts) travel inside it as base64 so a bundle
//! is self-contained; styles and variables reference them by name and the import rewrites those
//! names when something is renamed to avoid a collision.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::Path;

use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::model::*;
use crate::registry::{self, PropKind};
use crate::{assets, ops, palette, vfs};

pub const TRANSFER_FORMAT: u32 = 1;
pub const THEME_EXTENSION: &str = "lvtheme";
pub const COMPONENT_EXTENSION: &str = "lvcomp";

fn default_asset_format() -> String {
    "auto".into()
}
fn default_true() -> bool {
    true
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, Default)]
pub struct OldNew {
    pub old: String,
    pub new: String,
}

/// What an import changed or renamed. Returned by the core, the GUI toast and the MCP tools.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, Default)]
pub struct ImportSummary {
    #[serde(default)]
    pub theme_name: String,
    #[serde(default)]
    pub styles_added: usize,
    #[serde(default)]
    pub styles_reused: usize,
    #[serde(default)]
    pub styles_renamed: Vec<OldNew>,
    #[serde(default)]
    pub assets_added: usize,
    #[serde(default)]
    pub assets_reused: usize,
    #[serde(default)]
    pub assets_renamed: Vec<OldNew>,
    #[serde(default)]
    pub variables_added: usize,
    #[serde(default)]
    pub variables_reused: usize,
    #[serde(default)]
    pub variables_renamed: Vec<OldNew>,
    #[serde(default)]
    pub animations_added: usize,
    #[serde(default)]
    pub animations_reused: usize,
    #[serde(default)]
    pub animations_renamed: Vec<OldNew>,
    #[serde(default)]
    pub component_name: String,
    #[serde(default)]
    pub widgets: usize,
    #[serde(default)]
    pub warnings: Vec<String>,
}

/// An asset embedded in a bundle.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct TransferAsset {
    #[serde(default)]
    pub name: String,
    /// `image` or `font`.
    #[serde(default)]
    pub kind: String,
    #[serde(default = "default_asset_format")]
    pub format: String,
    #[serde(default = "default_true")]
    pub subset: bool,
    #[serde(default)]
    pub keep_chars: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub glyphs: Vec<FontGlyph>,
    /// File name the asset should have in the project's `assets/` folder.
    #[serde(default)]
    pub filename: String,
    #[serde(default)]
    pub data_base64: String,
}

/// A shared style without its file-local id.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct TransferStyle {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub props: Props,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub blocks: BTreeMap<String, Props>,
}

/// A variable without its file-local id.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct TransferVariable {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub value: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home_assistant: Option<HomeAssistant>,
}

/// An animation without its file-local id.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct TransferAnimation {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub steps: Vec<AnimStep>,
    #[serde(default)]
    pub on_screen_load: String,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct ThemeBundle {
    #[serde(default)]
    pub format: u32,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub name: String,
    pub theme: ThemeCfg,
    #[serde(default)]
    pub styles: Vec<TransferStyle>,
    #[serde(default)]
    pub assets: Vec<TransferAsset>,
}

impl ThemeBundle {
    pub fn to_json(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self).map_err(|e| format!("cannot serialise theme bundle: {e}"))
    }
    pub fn from_json(s: &str) -> Result<ThemeBundle, String> {
        let value = parse_envelope(s, "theme", "theme bundle")?;
        serde_json::from_value(value).map_err(|e| format!("not a valid theme bundle: {e}"))
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct ComponentBundle {
    #[serde(default)]
    pub format: u32,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub name: String,
    pub root: Widget,
    /// [`Component::export_function`]; left out of the bundle when off.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub export_function: bool,
    #[serde(default)]
    pub styles: Vec<TransferStyle>,
    #[serde(default)]
    pub variables: Vec<TransferVariable>,
    #[serde(default)]
    pub animations: Vec<TransferAnimation>,
    #[serde(default)]
    pub assets: Vec<TransferAsset>,
}

impl ComponentBundle {
    pub fn to_json(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self).map_err(|e| format!("cannot serialise component bundle: {e}"))
    }
    pub fn from_json(s: &str) -> Result<ComponentBundle, String> {
        let value = parse_envelope(s, "component", "component bundle")?;
        serde_json::from_value(value).map_err(|e| format!("not a valid component bundle: {e}"))
    }
}

/// Parse the JSON and check `format`/`kind` before requiring the bundle's own fields, so a
/// component file handed to the theme importer (or the reverse) gets a clear wrong-kind error.
fn parse_envelope(s: &str, expected: &str, label: &str) -> Result<Value, String> {
    let value: Value = serde_json::from_str(s).map_err(|e| format!("not a valid {label}: {e}"))?;
    let obj = value.as_object().ok_or_else(|| format!("not a valid {label}: expected a JSON object"))?;
    let format = match obj.get("format") {
        None | Some(Value::Null) => 0,
        Some(Value::Number(n)) => {
            if let Some(u) = n.as_u64() {
                u32::try_from(u).map_err(|_| format!("not a valid {label}: `format` {u} is too large"))?
            } else if let Some(i) = n.as_i64() {
                return Err(format!("not a valid {label}: `format` must be a non-negative integer, got {i}"));
            } else {
                return Err(format!("not a valid {label}: `format` must be an integer, got {n}"));
            }
        }
        Some(_) => return Err(format!("not a valid {label}: `format` must be a number")),
    };
    let kind = match obj.get("kind") {
        None | Some(Value::Null) => "",
        Some(Value::String(k)) => k.as_str(),
        Some(_) => return Err(format!("not a valid {label}: `kind` must be a string")),
    };
    check_envelope(format, kind, expected)?;
    Ok(value)
}

pub fn parse_theme_bundle(s: &str) -> Result<ThemeBundle, String> {
    ThemeBundle::from_json(s)
}

pub fn parse_component_bundle(s: &str) -> Result<ComponentBundle, String> {
    ComponentBundle::from_json(s)
}

fn check_envelope(format: u32, kind: &str, expected: &str) -> Result<(), String> {
    if format != TRANSFER_FORMAT {
        if format > TRANSFER_FORMAT {
            return Err(format!(
                "bundle format {format} is newer than this version supports (format {TRANSFER_FORMAT}); update LV Studio to import it"
            ));
        }
        return Err(format!("unsupported bundle format {format} (expected {TRANSFER_FORMAT})"));
    }
    if kind != expected {
        let msg = match kind {
            "theme" if expected == "component" => "this is a theme bundle, not a component bundle".to_string(),
            "component" if expected == "theme" => "this is a component bundle, not a theme bundle".to_string(),
            other => format!("expected a {expected} bundle (`kind: \"{expected}\"`), got `{other}`"),
        };
        return Err(msg);
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Export
// ---------------------------------------------------------------------------------------------

/// Theme name for the bundle and file: the theme's label when set, else the project name.
pub fn bundle_theme_name(project: &Project) -> String {
    let n = project.theme.name.trim();
    if n.is_empty() {
        project.name.trim().to_string()
    } else {
        n.to_string()
    }
}

/// Export the project's theme. Assets are resolved relative to the current working directory;
/// the editor and MCP use [`export_theme_in`] with the project folder.
pub fn export_theme(project: &Project, include_styles: bool) -> Result<ThemeBundle, String> {
    export_theme_in(project, None, include_styles)
}

/// Export the project's theme, resolving relative asset paths against `project_dir`.
pub fn export_theme_in(project: &Project, project_dir: Option<&Path>, include_styles: bool) -> Result<ThemeBundle, String> {
    let mut asset_names = BTreeSet::new();
    collect_font_asset(&project.theme.font, project, &mut asset_names)?;
    let styles: Vec<TransferStyle> = if include_styles {
        for sd in &project.styles {
            collect_style_assets(&sd.props, project, &mut asset_names)?;
            for props in sd.blocks.values() {
                collect_style_assets(props, project, &mut asset_names)?;
            }
        }
        project.styles.iter().map(|s| TransferStyle { name: s.name.clone(), props: s.props.clone(), blocks: s.blocks.clone() }).collect()
    } else {
        vec![]
    };
    let mut assets_out = vec![];
    for name in asset_names {
        let a = project.asset(&name).ok_or_else(|| format!("asset `{name}` not found"))?;
        assets_out.push(embed_asset(project_dir, a)?);
    }
    Ok(ThemeBundle {
        format: TRANSFER_FORMAT,
        kind: "theme".into(),
        name: bundle_theme_name(project),
        theme: project.theme.clone(),
        styles,
        assets: assets_out,
    })
}

/// Export one component. Assets are resolved relative to the current working directory; the editor
/// and MCP use [`export_component_in`] with the project folder.
pub fn export_component(project: &Project, component_name: &str) -> Result<ComponentBundle, String> {
    export_component_in(project, None, component_name)
}

/// Export one component, resolving relative asset paths against `project_dir`.
pub fn export_component_in(project: &Project, project_dir: Option<&Path>, component_name: &str) -> Result<ComponentBundle, String> {
    let comp = project.component(component_name).ok_or_else(|| format!("no component named `{component_name}`"))?;
    let mut nested: Option<String> = None;
    comp.root.walk(&mut |w, _| {
        if nested.is_none() {
            if let Some(other) = &w.component {
                nested = Some(other.clone());
            }
        }
    });
    if let Some(other) = nested {
        return Err(format!("Component '{component_name}' uses another component ('{other}'); detach it before exporting"));
    }

    let mut style_names: Vec<String> = vec![];
    let mut var_names = BTreeSet::new();
    let mut anim_names = BTreeSet::new();
    comp.root.walk(&mut |w, _| {
        for r in &w.style_refs {
            if !style_names.contains(&r.style) {
                style_names.push(r.style.clone());
            }
        }
        for b in &w.bindings {
            if !b.variable.is_empty() {
                var_names.insert(b.variable.clone());
            }
        }
        for e in &w.events {
            if let Some(def) = registry::action_def(&e.action) {
                for a in &def.args {
                    match &a.kind {
                        PropKind::Variable => {
                            if let Some(s) = e.args.get(a.key).and_then(|v| v.as_str()) {
                                if !s.is_empty() {
                                    var_names.insert(s.to_string());
                                }
                            }
                        }
                        PropKind::Animation => {
                            if let Some(s) = e.args.get(a.key).and_then(|v| v.as_str()) {
                                if !s.is_empty() {
                                    anim_names.insert(s.to_string());
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    });

    let mut styles = vec![];
    for name in style_names {
        let sd = project.style(&name).ok_or_else(|| format!("component `{component_name}` uses missing style `{name}`"))?;
        styles.push(TransferStyle { name: sd.name.clone(), props: sd.props.clone(), blocks: sd.blocks.clone() });
    }
    let mut variables = vec![];
    for name in var_names {
        let v = project.variable(&name).ok_or_else(|| format!("component `{component_name}` references missing variable `{name}`"))?;
        variables.push(TransferVariable { name: v.name.clone(), kind: v.kind.clone(), value: v.value.clone(), home_assistant: v.home_assistant.clone() });
    }
    let mut animations = vec![];
    for name in anim_names {
        let a = project.animations.iter().find(|a| a.name == name).ok_or_else(|| format!("component `{component_name}` references missing animation `{name}`"))?;
        animations.push(TransferAnimation { name: a.name.clone(), steps: a.steps.clone(), on_screen_load: a.on_screen_load.clone() });
    }
    check_internal_animation_targets(&comp.root, &animations)?;

    let mut asset_names = BTreeSet::new();
    collect_widget_assets(&comp.root, project, &mut asset_names)?;
    for st in &styles {
        collect_style_assets(&st.props, project, &mut asset_names)?;
        for props in st.blocks.values() {
            collect_style_assets(props, project, &mut asset_names)?;
        }
    }
    let mut assets_out = vec![];
    for name in asset_names {
        let a = project.asset(&name).ok_or_else(|| format!("asset `{name}` not found"))?;
        assets_out.push(embed_asset(project_dir, a)?);
    }

    Ok(ComponentBundle {
        format: TRANSFER_FORMAT,
        kind: "component".into(),
        name: component_name.to_string(),
        root: comp.root.clone(),
        export_function: comp.export_function,
        styles,
        variables,
        animations,
        assets: assets_out,
    })
}

/// Animations that target widgets inside the exported/imported component cannot be emitted
/// (their targets are prefixed per instance), so bundles reject them instead of half-supporting
/// them.
fn check_internal_animation_targets(root: &Widget, animations: &[TransferAnimation]) -> Result<(), String> {
    let mut names = HashSet::new();
    root.walk(&mut |w, _| {
        names.insert(w.name.clone());
    });
    for a in animations {
        for st in &a.steps {
            if names.contains(&st.target) {
                return Err(format!(
                    "Animation '{}' targets a widget inside the component ('{}'); animations on internal widgets aren't supported yet — point the step at a widget outside the component or remove it",
                    a.name, st.target
                ));
            }
        }
    }
    Ok(())
}

fn collect_font_asset(font: &str, project: &Project, out: &mut BTreeSet<String>) -> Result<(), String> {
    if let Some((asset, _px)) = ops::split_ttf(font) {
        if asset.is_empty() {
            return Err(format!("font `{font}` does not name an asset"));
        }
        if project.asset(asset).is_none() {
            return Err(format!("font `{font}` references missing asset `{asset}`"));
        }
        out.insert(asset.to_string());
    }
    Ok(())
}

fn collect_style_assets(props: &Props, project: &Project, out: &mut BTreeSet<String>) -> Result<(), String> {
    for (key, v) in props {
        let Some(def) = registry::style_prop(key) else { continue };
        match &def.kind {
            PropKind::Image => {
                if let Some(s) = v.as_str() {
                    if !s.is_empty() && project.asset(s).is_some() {
                        out.insert(s.to_string());
                    }
                }
            }
            PropKind::Font => {
                if let Some(s) = v.as_str() {
                    collect_font_asset(s, project, out)?;
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn collect_widget_assets(w: &Widget, project: &Project, out: &mut BTreeSet<String>) -> Result<(), String> {
    if let Some(def) = registry::widget_def(&w.kind) {
        for p in &def.props {
            let Some(v) = w.props.get(p.key) else { continue };
            match &p.kind {
                PropKind::Image => {
                    if let Some(s) = v.as_str() {
                        if !s.is_empty() && project.asset(s).is_some() {
                            out.insert(s.to_string());
                        }
                    }
                }
                PropKind::Font => {
                    if let Some(s) = v.as_str() {
                        collect_font_asset(s, project, out)?;
                    }
                }
                _ => {}
            }
        }
    }
    for props in w.styles.values() {
        collect_style_assets(props, project, out)?;
    }
    for c in &w.children {
        collect_widget_assets(c, project, out)?;
    }
    Ok(())
}

fn embed_asset(project_dir: Option<&Path>, a: &Asset) -> Result<TransferAsset, String> {
    let path = assets::resolve_path(project_dir, &a.path);
    let bytes = vfs::read(&path).map_err(|e| format!("asset `{}`: cannot read {}: {e}", a.name, path.display()))?;
    let filename = path
        .file_name()
        .and_then(|f| f.to_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("{}.{}", a.name, a.kind));
    Ok(TransferAsset {
        name: a.name.clone(),
        kind: a.kind.clone(),
        format: a.format.clone(),
        subset: a.subset,
        keep_chars: a.keep_chars.clone(),
        glyphs: a.glyphs.clone(),
        filename,
        data_base64: base64::engine::general_purpose::STANDARD.encode(&bytes),
    })
}

// ---------------------------------------------------------------------------------------------
// Import planning (never mutates the project)
// ---------------------------------------------------------------------------------------------

struct PreparedAsset {
    original: String,
    base_name: String,
    kind: String,
    format: String,
    subset: bool,
    keep_chars: String,
    glyphs: Vec<FontGlyph>,
    filename: String,
    bytes: Vec<u8>,
}

struct PlannedNewAsset {
    id: Id,
    name: String,
    kind: String,
    format: String,
    subset: bool,
    keep_chars: String,
    glyphs: Vec<FontGlyph>,
    filename: String,
    bytes: Vec<u8>,
}

impl PlannedNewAsset {
    fn into_asset(self) -> Asset {
        let mut a = Asset::new(self.id, &self.name, &self.kind, &format!("assets/{}", self.filename), &self.format);
        a.subset = self.subset;
        a.keep_chars = self.keep_chars;
        a.glyphs = self.glyphs;
        a
    }
}

struct AssetPlan {
    map: BTreeMap<String, String>,
    added: Vec<PlannedNewAsset>,
    reused: usize,
    renamed: Vec<OldNew>,
}

struct StylePlan {
    map: BTreeMap<String, String>,
    new_styles: Vec<StyleDef>,
    reused: usize,
    renamed: Vec<OldNew>,
}

struct VariablePlan {
    map: BTreeMap<String, String>,
    new_vars: Vec<Variable>,
    reused: usize,
    renamed: Vec<OldNew>,
}

struct AnimationPlan {
    map: BTreeMap<String, String>,
    new_anims: Vec<AnimDef>,
    reused: usize,
    renamed: Vec<OldNew>,
}

fn alloc_id(next_id: &mut Id) -> Id {
    let id = *next_id;
    *next_id += 1;
    id
}

fn safe_filename(name: &str) -> Option<String> {
    let normalized = name.replace('\\', "/");
    let leaf = normalized.split('/').last().unwrap_or("").trim();
    if leaf.is_empty() || leaf == "." || leaf == ".." {
        return None;
    }
    Some(leaf.to_string())
}

/// `card` -> `card2`, `card3`, ... avoiding `used`.
fn unique_numbered(base: &str, used: &HashSet<String>) -> String {
    if !used.contains(base) {
        return base.to_string();
    }
    for i in 2.. {
        let n = format!("{base}{i}");
        if !used.contains(&n) {
            return n;
        }
    }
    unreachable!()
}

fn dedupe_filename(filename: &str, used: &HashSet<String>) -> String {
    if !used.contains(filename) {
        return filename.to_string();
    }
    let p = Path::new(filename);
    let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or(filename);
    let ext = p.extension().and_then(|s| s.to_str());
    for i in 2.. {
        let n = match ext {
            Some(e) => format!("{stem}{i}.{e}"),
            None => format!("{stem}{i}"),
        };
        if !used.contains(&n) {
            return n;
        }
    }
    unreachable!()
}

fn prepare_assets(bundle_assets: &[TransferAsset]) -> Result<Vec<PreparedAsset>, String> {
    let mut out = vec![];
    let mut seen = HashSet::new();
    for ta in bundle_assets {
        let base_name = ops::sanitize_name(&ta.name);
        if !seen.insert(base_name.clone()) {
            return Err(format!("the bundle contains more than one asset named `{base_name}`"));
        }
        if !matches!(ta.kind.as_str(), "image" | "font") {
            return Err(format!("asset `{}` has unknown kind `{}` (expected image or font)", ta.name, ta.kind));
        }
        let format = if ta.format.trim().is_empty() { "auto".to_string() } else { ta.format.trim().to_string() };
        if ta.kind == "image" && !assets::IMAGE_FORMATS.iter().any(|(v, _)| *v == format) {
            return Err(format!("asset `{}` has unknown image format `{format}`", ta.name));
        }
        let filename = safe_filename(&ta.filename).ok_or_else(|| format!("asset `{}` has an invalid filename `{}`", ta.name, ta.filename))?;
        let base64 = ta.data_base64.trim();
        if base64.is_empty() {
            return Err(format!("asset `{}` has no data (empty data_base64)", ta.name));
        }
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(base64)
            .map_err(|e| format!("asset `{}`: invalid base64 data: {e}", ta.name))?;
        if bytes.is_empty() {
            return Err(format!("asset `{}` decoded to an empty file", ta.name));
        }
        out.push(PreparedAsset {
            original: ta.name.clone(),
            base_name,
            kind: ta.kind.clone(),
            format,
            subset: ta.subset,
            keep_chars: ta.keep_chars.clone(),
            glyphs: ta.glyphs.clone(),
            filename,
            bytes,
        });
    }
    Ok(out)
}

fn plan_assets(project: &Project, base_dir: Option<&Path>, assets_in: &[TransferAsset], next_id: &mut Id) -> Result<AssetPlan, String> {
    let prepared = prepare_assets(assets_in)?;
    let mut used_names: HashSet<String> = project.assets.iter().map(|a| a.name.clone()).collect();
    let mut used_files: HashSet<String> = project
        .assets
        .iter()
        .filter_map(|a| Path::new(&a.path).file_name().and_then(|f| f.to_str()).map(|s| s.to_string()))
        .collect();
    if let Some(dir) = base_dir {
        for (path, _) in vfs::files_under(&dir.join("assets")) {
            if let Some(n) = path.file_name().and_then(|f| f.to_str()) {
                used_files.insert(n.to_string());
            }
        }
    }
    let mut plan = AssetPlan { map: BTreeMap::new(), added: vec![], reused: 0, renamed: vec![] };
    for pa in prepared {
        if let Some(ex) = project.asset(&pa.base_name) {
            let same = ex.kind == pa.kind
                && ex.format == pa.format
                && ex.subset == pa.subset
                && ex.keep_chars == pa.keep_chars
                && ex.glyphs == pa.glyphs
                && {
                    let path = assets::resolve_path(base_dir, &ex.path);
                    vfs::read(&path).map(|b| b == pa.bytes).unwrap_or(false)
                };
            if same {
                plan.map.insert(pa.original.clone(), ex.name.clone());
                plan.reused += 1;
                if pa.original != ex.name {
                    plan.renamed.push(OldNew { old: pa.original.clone(), new: ex.name.clone() });
                }
                continue;
            }
            let final_name = unique_numbered(&pa.base_name, &used_names);
            used_names.insert(final_name.clone());
            plan.map.insert(pa.original.clone(), final_name.clone());
            plan.renamed.push(OldNew { old: pa.original.clone(), new: final_name.clone() });
            let filename = dedupe_filename(&pa.filename, &used_files);
            used_files.insert(filename.clone());
            let id = alloc_id(next_id);
            plan.added.push(PlannedNewAsset {
                id,
                name: final_name,
                kind: pa.kind,
                format: pa.format,
                subset: pa.subset,
                keep_chars: pa.keep_chars,
                glyphs: pa.glyphs,
                filename,
                bytes: pa.bytes,
            });
        } else {
            let final_name = if used_names.contains(&pa.base_name) {
                unique_numbered(&pa.base_name, &used_names)
            } else {
                pa.base_name.clone()
            };
            used_names.insert(final_name.clone());
            plan.map.insert(pa.original.clone(), final_name.clone());
            if pa.original != final_name {
                plan.renamed.push(OldNew { old: pa.original.clone(), new: final_name.clone() });
            }
            let filename = dedupe_filename(&pa.filename, &used_files);
            used_files.insert(filename.clone());
            let id = alloc_id(next_id);
            plan.added.push(PlannedNewAsset {
                id,
                name: final_name,
                kind: pa.kind,
                format: pa.format,
                subset: pa.subset,
                keep_chars: pa.keep_chars,
                glyphs: pa.glyphs,
                filename,
                bytes: pa.bytes,
            });
        }
    }
    if !plan.added.is_empty() && base_dir.is_none() {
        return Err("Save the project first so imported assets have a folder".into());
    }
    Ok(plan)
}

/// New asset files written for an import. They are removed (best effort) unless committed, so a
/// failed write or a later error never leaves partial asset files behind.
struct WrittenAssets {
    files: Vec<std::path::PathBuf>,
    committed: bool,
}

impl WrittenAssets {
    fn write_all(base_dir: &Path, added: &[PlannedNewAsset]) -> Result<Self, String> {
        let dir = base_dir.join("assets");
        vfs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let mut written = WrittenAssets { files: vec![], committed: false };
        for pa in added {
            let target = dir.join(&pa.filename);
            written.files.push(target.clone());
            vfs::write(&target, &pa.bytes).map_err(|e| format!("{}: {e}", target.display()))?;
        }
        Ok(written)
    }

    fn commit(mut self) {
        self.committed = true;
    }
}

impl Drop for WrittenAssets {
    fn drop(&mut self) {
        if !self.committed {
            for f in &self.files {
                let _ = vfs::remove_file(f);
            }
        }
    }
}

fn write_new_assets(base_dir: &Path, added: &[PlannedNewAsset]) -> Result<WrittenAssets, String> {
    WrittenAssets::write_all(base_dir, added)
}

fn plan_styles(project: &Project, styles_in: &[TransferStyle], asset_map: &BTreeMap<String, String>, next_id: &mut Id) -> Result<StylePlan, String> {
    let mut seen = HashSet::new();
    let mut used: HashSet<String> = project.styles.iter().map(|s| s.name.clone()).collect();
    let mut plan = StylePlan { map: BTreeMap::new(), new_styles: vec![], reused: 0, renamed: vec![] };
    for st in styles_in {
        let base = ops::sanitize_name(&st.name);
        if !seen.insert(base.clone()) {
            return Err(format!("the bundle contains more than one style named `{base}`"));
        }
        for k in st.props.keys() {
            if registry::style_prop(k).is_none() {
                return Err(format!("style `{}` has unknown style property `{k}`", st.name));
            }
        }
        let mut props = st.props.clone();
        ops::rewrite_style_asset_refs(&mut props, asset_map);
        let mut blocks: BTreeMap<String, Props> = BTreeMap::new();
        let mut block_keys: Vec<&String> = st.blocks.keys().collect();
        // Merge exact canonical selectors before aliases so an alias cannot override the canonical key.
        block_keys.sort_by(|a, b| {
            let a_exact = ops::validate_selector(a).map(|c| c == **a).unwrap_or(false);
            let b_exact = ops::validate_selector(b).map(|c| c == **b).unwrap_or(false);
            b_exact.cmp(&a_exact).then_with(|| a.cmp(b))
        });
        for sel in block_keys {
            let block = &st.blocks[sel];
            let canonical = ops::validate_selector(sel).map_err(|e| format!("style `{}` has invalid selector `{sel}`: {e}", st.name))?;
            if canonical == "main" {
                return Err(format!(
                    "style `{}` has selector `{sel}` in `blocks` that canonicalises to `main`; put the main block in `props`",
                    st.name
                ));
            }
            for k in block.keys() {
                if registry::style_prop(k).is_none() {
                    return Err(format!("style `{}` block `{sel}` has unknown style property `{k}`", st.name));
                }
            }
            let mut block = block.clone();
            ops::rewrite_style_asset_refs(&mut block, asset_map);
            if !block.is_empty() {
                let entry = blocks.entry(canonical).or_default();
                for (k, v) in block {
                    entry.entry(k).or_insert(v);
                }
            }
        }
        if let Some(existing) = project.style(&base) {
            if existing.props == props && existing.blocks == blocks {
                plan.map.insert(st.name.clone(), base.clone());
                plan.reused += 1;
                if st.name != base {
                    plan.renamed.push(OldNew { old: st.name.clone(), new: base.clone() });
                }
            } else {
                let new_name = unique_numbered(&base, &used);
                used.insert(new_name.clone());
                plan.map.insert(st.name.clone(), new_name.clone());
                plan.renamed.push(OldNew { old: st.name.clone(), new: new_name.clone() });
                let id = alloc_id(next_id);
                plan.new_styles.push(StyleDef { id, name: new_name, props, blocks });
            }
        } else {
            let final_name = if used.contains(&base) {
                unique_numbered(&base, &used)
            } else {
                base.clone()
            };
            used.insert(final_name.clone());
            plan.map.insert(st.name.clone(), final_name.clone());
            if st.name != final_name {
                plan.renamed.push(OldNew { old: st.name.clone(), new: final_name.clone() });
            }
            let id = alloc_id(next_id);
            plan.new_styles.push(StyleDef { id, name: final_name, props, blocks });
        }
    }
    Ok(plan)
}

fn plan_variables(project: &Project, vars_in: &[TransferVariable], next_id: &mut Id) -> Result<VariablePlan, String> {
    let mut seen = HashSet::new();
    let mut used: HashSet<String> = project.variables.iter().map(|v| v.name.clone()).collect();
    let mut plan = VariablePlan { map: BTreeMap::new(), new_vars: vec![], reused: 0, renamed: vec![] };
    for tv in vars_in {
        let base = ops::sanitize_name(&tv.name);
        if !seen.insert(base.clone()) {
            return Err(format!("the bundle contains more than one variable named `{base}`"));
        }
        if !matches!(tv.kind.as_str(), "int" | "float" | "string") {
            return Err(format!("variable `{}` has unknown kind `{}` (expected int, float or string)", tv.name, tv.kind));
        }
        let value = if tv.kind == "float" {
            ops::variable_value("float", &tv.value).map_err(|e| format!("variable `{}`: {e}", tv.name))?
        } else if tv.kind == "int" {
            if tv.value.is_null() {
                Value::from(0)
            } else if let Some(n) = tv.value.as_i64().or_else(|| tv.value.as_f64().map(|f| f.round() as i64)) {
                Value::from(n)
            } else {
                return Err(format!("int variable `{}` needs a number value", tv.name));
            }
        } else if tv.value.is_null() {
            Value::from("")
        } else if let Some(s) = tv.value.as_str() {
            Value::from(s)
        } else {
            return Err(format!("string variable `{}` needs a string value", tv.name));
        };
        if let Some(existing) = project.variable(&base) {
            if existing.kind == tv.kind && existing.value == value && existing.home_assistant == tv.home_assistant {
                plan.map.insert(tv.name.clone(), base.clone());
                plan.reused += 1;
                if tv.name != base {
                    plan.renamed.push(OldNew { old: tv.name.clone(), new: base.clone() });
                }
            } else {
                let new_name = unique_numbered(&base, &used);
                used.insert(new_name.clone());
                plan.map.insert(tv.name.clone(), new_name.clone());
                plan.renamed.push(OldNew { old: tv.name.clone(), new: new_name.clone() });
                let id = alloc_id(next_id);
                plan.new_vars.push(Variable { id, name: new_name, kind: tv.kind.clone(), value, home_assistant: tv.home_assistant.clone() });
            }
        } else {
            let final_name = if used.contains(&base) {
                unique_numbered(&base, &used)
            } else {
                base.clone()
            };
            used.insert(final_name.clone());
            plan.map.insert(tv.name.clone(), final_name.clone());
            if tv.name != final_name {
                plan.renamed.push(OldNew { old: tv.name.clone(), new: final_name.clone() });
            }
            let id = alloc_id(next_id);
            plan.new_vars.push(Variable { id, name: final_name, kind: tv.kind.clone(), value, home_assistant: tv.home_assistant.clone() });
        }
    }
    Ok(plan)
}

fn plan_animations(
    project: &Project,
    anims_in: &[TransferAnimation],
    widget_map: &BTreeMap<String, String>,
    next_id: &mut Id,
) -> Result<AnimationPlan, String> {
    let mut seen = HashSet::new();
    let mut used: HashSet<String> = project.animations.iter().map(|a| a.name.clone()).collect();
    let mut plan = AnimationPlan { map: BTreeMap::new(), new_anims: vec![], reused: 0, renamed: vec![] };
    for ta in anims_in {
        let base = ops::sanitize_name(&ta.name);
        if !seen.insert(base.clone()) {
            return Err(format!("the bundle contains more than one animation named `{base}`"));
        }
        let mut steps = ta.steps.clone();
        for st in steps.iter_mut() {
            let prop_ok = registry::enum_def("anim_prop").map(|d| d.items.iter().any(|(v, _)| *v == st.prop)).unwrap_or(false);
            if !prop_ok {
                return Err(format!("animation `{}` has unknown property `{}`", ta.name, st.prop));
            }
            let ease_ok = registry::enum_def("easing").map(|d| d.items.iter().any(|(v, _)| *v == st.easing)).unwrap_or(false);
            if !ease_ok {
                return Err(format!("animation `{}` has unknown easing `{}`", ta.name, st.easing));
            }
            if let Some(n) = widget_map.get(&st.target) {
                st.target = n.clone();
            }
        }
        if let Some(existing) = project.animations.iter().find(|a| a.name == base) {
            if existing.steps == steps && existing.on_screen_load == ta.on_screen_load {
                plan.map.insert(ta.name.clone(), base.clone());
                plan.reused += 1;
                if ta.name != base {
                    plan.renamed.push(OldNew { old: ta.name.clone(), new: base.clone() });
                }
            } else {
                let new_name = unique_numbered(&base, &used);
                used.insert(new_name.clone());
                plan.map.insert(ta.name.clone(), new_name.clone());
                plan.renamed.push(OldNew { old: ta.name.clone(), new: new_name.clone() });
                let id = alloc_id(next_id);
                plan.new_anims.push(AnimDef { id, name: new_name, steps, on_screen_load: ta.on_screen_load.clone() });
            }
        } else {
            let final_name = if used.contains(&base) {
                unique_numbered(&base, &used)
            } else {
                base.clone()
            };
            used.insert(final_name.clone());
            plan.map.insert(ta.name.clone(), final_name.clone());
            if ta.name != final_name {
                plan.renamed.push(OldNew { old: ta.name.clone(), new: final_name.clone() });
            }
            let id = alloc_id(next_id);
            plan.new_anims.push(AnimDef { id, name: final_name, steps, on_screen_load: ta.on_screen_load.clone() });
        }
    }
    Ok(plan)
}

// ---------------------------------------------------------------------------------------------
// Theme import
// ---------------------------------------------------------------------------------------------

fn validate_theme(t: &ThemeCfg) -> Result<(), String> {
    if !matches!(t.kind.as_str(), "default" | "simple" | "mono" | "none") {
        return Err(format!("unknown theme kind `{}` (expected default, simple, mono or none)", t.kind));
    }
    for (label, c) in [("primary", &t.primary), ("secondary", &t.secondary)] {
        if palette::parse_color(c).is_none() {
            return Err(format!("invalid theme {label} colour `{c}`"));
        }
    }
    Ok(())
}

/// Replace the project's theme and merge the bundle's shared styles and assets. Screens, widgets,
/// variables, animations and components are never touched.
pub fn import_theme(project: &mut Project, bundle: &ThemeBundle, base_dir: Option<&Path>) -> Result<ImportSummary, String> {
    check_envelope(bundle.format, &bundle.kind, "theme")?;
    let mut theme = bundle.theme.clone();
    validate_theme(&theme)?;

    let mut next_id = project.next_id;
    let asset_plan = plan_assets(project, base_dir, &bundle.assets, &mut next_id)?;
    let style_plan = plan_styles(project, &bundle.styles, &asset_plan.map, &mut next_id)?;

    if let Some((asset, px)) = ops::split_ttf(&theme.font) {
        if let Some(new) = asset_plan.map.get(asset) {
            theme.font = format!("ttf:{new}:{px}");
        }
    }
    let mut warnings = vec![];
    if let Some((asset, _)) = ops::split_ttf(&theme.font) {
        let known = project.asset(asset).is_some() || asset_plan.map.values().any(|n| n == asset);
        if !asset.is_empty() && !known {
            warnings.push(format!("theme font `{}` references missing asset `{asset}`", theme.font));
        }
    }

    let written = if !asset_plan.added.is_empty() {
        let dir = base_dir.ok_or("Save the project first so imported assets have a folder")?;
        Some(write_new_assets(dir, &asset_plan.added)?)
    } else {
        None
    };

    let summary = ImportSummary {
        theme_name: if !theme.name.trim().is_empty() { theme.name.clone() } else { bundle.name.clone() },
        styles_added: style_plan.new_styles.len(),
        styles_reused: style_plan.reused,
        styles_renamed: style_plan.renamed,
        assets_added: asset_plan.added.len(),
        assets_reused: asset_plan.reused,
        assets_renamed: asset_plan.renamed,
        warnings,
        ..Default::default()
    };
    project.theme = theme;
    project.next_id = next_id;
    for pa in asset_plan.added {
        project.assets.push(pa.into_asset());
    }
    project.styles.extend(style_plan.new_styles);
    if let Some(w) = written {
        w.commit();
    }
    Ok(summary)
}

// ---------------------------------------------------------------------------------------------
// Component import
// ---------------------------------------------------------------------------------------------

fn prepare_root(root: &Widget) -> Result<Widget, String> {
    let mut root = root.clone();
    let mut names = HashSet::new();
    validate_widget(&mut root, &mut names)?;
    Ok(root)
}

fn validate_widget(w: &mut Widget, names: &mut HashSet<String>) -> Result<(), String> {
    let def = match registry::widget_def(&w.kind) {
        Some(d) => d,
        None => return Err(format!("widget `{}` has unknown type `{}`", w.name, w.kind)),
    };
    if w.kind == "screen" {
        return Err("a component cannot contain a screen".into());
    }
    if !names.insert(w.name.clone()) {
        return Err(format!("the bundle contains more than one widget named `{}`", w.name));
    }
    for (key, value) in &w.props {
        let pdef = def
            .prop(key)
            .ok_or_else(|| format!("widget `{}` has unknown property `{key}` for `{}`", w.name, w.kind))?;
        ops::coerce_prop(&pdef.kind, value)
            .map_err(|e| format!("widget `{}` property `{key}`: {e}", w.name))?;
    }
    for (enum_name, value, field) in [
        ("layout_kind", w.layout.kind.as_str(), "kind"),
        ("flex_flow", w.layout.flow.as_str(), "flow"),
        ("flex_align", w.layout.main.as_str(), "main"),
        ("flex_cross", w.layout.cross.as_str(), "cross"),
        ("flex_track", w.layout.track.as_str(), "track"),
        ("grid_align", w.layout.grid_col_align.as_str(), "grid_col_align"),
        ("grid_align", w.layout.grid_row_align.as_str(), "grid_row_align"),
    ] {
        let ok = registry::enum_def(enum_name).map(|d| d.items.iter().any(|(v, _)| *v == value)).unwrap_or(false);
        if !ok {
            return Err(format!("widget `{}` has invalid layout {field} `{value}`", w.name));
        }
    }
    let old_styles = std::mem::take(&mut w.styles);
    for (sel, props) in old_styles {
        let sel = ops::validate_selector(&sel)?;
        for k in props.keys() {
            if registry::style_prop(k).is_none() {
                return Err(format!("widget `{}` has unknown style property `{k}`", w.name));
            }
        }
        w.styles.entry(sel).or_default().extend(props);
    }
    for r in w.style_refs.iter_mut() {
        r.selector = ops::validate_selector(&r.selector)?;
    }
    for b in &w.bindings {
        let ok = registry::enum_def("bind_prop").map(|d| d.items.iter().any(|(v, _)| *v == b.prop)).unwrap_or(false);
        if !ok {
            return Err(format!("widget `{}` has unknown binding property `{}`", w.name, b.prop));
        }
    }
    for e in &w.events {
        let trigger_ok = registry::enum_def("event").map(|d| d.items.iter().any(|(v, _)| *v == e.trigger)).unwrap_or(false);
        if !trigger_ok {
            return Err(format!("widget `{}` has unknown event trigger `{}`", w.name, e.trigger));
        }
        let adef = registry::action_def(&e.action).ok_or_else(|| format!("widget `{}` has unknown action `{}`", w.name, e.action))?;
        for (key, value) in &e.args {
            let a = adef
                .args
                .iter()
                .find(|a| a.key == key)
                .ok_or_else(|| format!("widget `{}` action `{}` has unknown argument `{key}`", w.name, e.action))?;
            ops::coerce_prop(&a.kind, value)
                .map_err(|err| format!("widget `{}` action `{}` argument `{key}`: {err}", w.name, e.action))?;
        }
    }
    for c in w.children.iter_mut() {
        validate_widget(c, names)?;
    }
    Ok(())
}

fn plan_widget_names(project: &Project, root: &Widget, component_name: &str, extra: &mut HashSet<String>) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    extra.insert(component_name.to_string());
    map.insert(root.name.clone(), component_name.to_string());
    fn rec(project: &Project, w: &Widget, extra: &mut HashSet<String>, map: &mut BTreeMap<String, String>) {
        for c in &w.children {
            let new_name = ops::unique_name_ex(project, &c.name, extra);
            extra.insert(new_name.clone());
            map.insert(c.name.clone(), new_name);
            rec(project, c, extra, map);
        }
    }
    rec(project, root, extra, &mut map);
    map
}

struct RewriteCtx<'a> {
    project: &'a Project,
    widget_map: &'a BTreeMap<String, String>,
    style_map: &'a BTreeMap<String, String>,
    var_map: &'a BTreeMap<String, String>,
    anim_map: &'a BTreeMap<String, String>,
    asset_map: &'a BTreeMap<String, String>,
    warnings: Vec<String>,
    seen_warnings: HashSet<String>,
}

impl RewriteCtx<'_> {
    fn warn(&mut self, msg: String) {
        if self.seen_warnings.insert(msg.clone()) {
            self.warnings.push(msg);
        }
    }

    fn asset_known(&self, name: &str) -> bool {
        self.asset_map.contains_key(name)
            || self.asset_map.values().any(|v| v == name)
            || self.project.asset(name).is_some()
    }

    fn warn_missing_asset(&mut self, subject: &str, asset: &str) {
        if !asset.is_empty() && !self.asset_known(asset) {
            let msg = format!("{subject} references missing asset `{asset}`");
            self.warn(msg);
        }
    }

    fn check_style_asset_refs(&mut self, subject: &str, props: &Props) {
        for (key, v) in props {
            let Some(def) = registry::style_prop(key) else { continue };
            let Some(s) = v.as_str() else { continue };
            match def.kind {
                PropKind::Image => {
                    if !s.is_empty() && !s.chars().next().map(|c| c as u32 >= 0xE000).unwrap_or(false) {
                        self.warn_missing_asset(subject, s);
                    }
                }
                PropKind::Font => {
                    if let Some((asset, _)) = ops::split_ttf(s) {
                        self.warn_missing_asset(subject, asset);
                    }
                }
                _ => {}
            }
        }
    }

    fn check_widget_asset_refs(&mut self, subject: &str, w: &Widget) {
        let Some(def) = registry::widget_def(&w.kind) else { return };
        for p in &def.props {
            let Some(v) = w.props.get(p.key) else { continue };
            let Some(s) = v.as_str() else { continue };
            match p.kind {
                PropKind::Image => {
                    if !s.is_empty() && !s.chars().next().map(|c| c as u32 >= 0xE000).unwrap_or(false) {
                        self.warn_missing_asset(subject, s);
                    }
                }
                PropKind::Font => {
                    if let Some((asset, _)) = ops::split_ttf(s) {
                        self.warn_missing_asset(subject, asset);
                    }
                }
                _ => {}
            }
        }
    }

    fn rewrite(&mut self, w: &mut Widget, next_id: &mut Id) {
        let old_name = w.name.clone();
        let new_name = self.widget_map.get(&old_name).cloned().unwrap_or_else(|| old_name.clone());
        w.name = new_name.clone();
        w.id = alloc_id(next_id);

        let subject = format!("widget `{new_name}`");
        for props in w.styles.values_mut() {
            self.check_style_asset_refs(&subject, props);
            ops::rewrite_style_asset_refs(props, self.asset_map);
        }
        self.check_widget_asset_refs(&subject, w);
        ops::rewrite_widget_asset_refs(w, self.asset_map);
        if let Some(def) = registry::widget_def(&w.kind) {
            for p in &def.props {
                if matches!(p.kind, PropKind::Widget) {
                    if let Some(Value::String(s)) = w.props.get_mut(p.key) {
                        if !s.is_empty() {
                            if let Some(n) = self.widget_map.get(s) {
                                *s = n.clone();
                            } else if self.project.find_by_name(s).is_none() {
                                let msg = format!("widget `{new_name}` links to widget `{s}` which is not in the project");
                                self.warn(msg);
                            }
                        }
                    }
                }
            }
        }
        for r in w.style_refs.iter_mut() {
            if let Some(n) = self.style_map.get(&r.style) {
                r.style = n.clone();
            } else if self.project.style(&r.style).is_none() {
                let msg = format!("widget `{new_name}` uses style `{}` which is not in the project", r.style);
                self.warn(msg);
            }
        }
        if let Some(c) = &w.component {
            if self.project.component(c).is_none() {
                let msg = format!("widget `{new_name}` uses component `{c}` which is not in the project");
                self.warn(msg);
            }
        }
        for b in w.bindings.iter_mut() {
            if let Some(n) = self.var_map.get(&b.variable) {
                b.variable = n.clone();
            } else if self.project.variable(&b.variable).is_none() {
                let msg = format!("widget `{new_name}` binds to missing variable `{}`", b.variable);
                self.warn(msg);
            }
        }
        for e in w.events.iter_mut() {
            let Some(def) = registry::action_def(&e.action) else { continue };
            for a in &def.args {
                match &a.kind {
                    PropKind::Widget => {
                        if let Some(Value::String(s)) = e.args.get_mut(a.key) {
                            if !s.is_empty() {
                                if let Some(n) = self.widget_map.get(s) {
                                    *s = n.clone();
                                } else if self.project.find_by_name(s).is_none() {
                                    let msg = format!("widget `{new_name}` {} target `{s}` does not exist in the project", e.trigger);
                                    self.warn(msg);
                                }
                            }
                        }
                    }
                    PropKind::Variable => {
                        if let Some(Value::String(s)) = e.args.get_mut(a.key) {
                            if !s.is_empty() {
                                if let Some(n) = self.var_map.get(s) {
                                    *s = n.clone();
                                } else if self.project.variable(s).is_none() {
                                    let msg = format!("widget `{new_name}` uses variable `{s}` which is not in the project");
                                    self.warn(msg);
                                }
                            }
                        }
                    }
                    PropKind::Animation => {
                        if let Some(Value::String(s)) = e.args.get_mut(a.key) {
                            if !s.is_empty() {
                                if let Some(n) = self.anim_map.get(s) {
                                    *s = n.clone();
                                } else if !self.project.animations.iter().any(|x| x.name == *s) {
                                    let msg = format!("widget `{new_name}` plays animation `{s}` which is not in the project");
                                    self.warn(msg);
                                }
                            }
                        }
                    }
                    PropKind::Screen => {
                        if let Some(Value::String(s)) = e.args.get_mut(a.key) {
                            if !s.is_empty() && self.project.screen_by_name(s).is_none() {
                                let msg = format!("widget `{new_name}` changes to screen `{s}` which does not exist in the project");
                                self.warn(msg);
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        for c in w.children.iter_mut() {
            self.rewrite(c, next_id);
        }
    }
}

/// Add a component definition (and the shared styles, variables, animations and assets it uses)
/// to the project. Existing names win; colliding imported ones are renamed and references
/// rewritten. Nothing is instantiated: the component appears in the Components tab.
pub fn import_component(project: &mut Project, bundle: &ComponentBundle, base_dir: Option<&Path>) -> Result<ImportSummary, String> {
    check_envelope(bundle.format, &bundle.kind, "component")?;
    let mut root = prepare_root(&bundle.root)?;
    check_internal_animation_targets(&bundle.root, &bundle.animations)?;

    let mut next_id = project.next_id;
    let component_name = ops::unique_name_ex(project, &bundle.name, &HashSet::new());
    let mut extra = HashSet::new();
    let widget_map = plan_widget_names(project, &root, &component_name, &mut extra);
    let asset_plan = plan_assets(project, base_dir, &bundle.assets, &mut next_id)?;
    let style_plan = plan_styles(project, &bundle.styles, &asset_plan.map, &mut next_id)?;
    let var_plan = plan_variables(project, &bundle.variables, &mut next_id)?;
    let anim_plan = plan_animations(project, &bundle.animations, &widget_map, &mut next_id)?;

    let warnings = {
        let mut ctx = RewriteCtx {
            project,
            widget_map: &widget_map,
            style_map: &style_plan.map,
            var_map: &var_plan.map,
            anim_map: &anim_plan.map,
            asset_map: &asset_plan.map,
            warnings: vec![],
            seen_warnings: HashSet::new(),
        };
        for sd in &style_plan.new_styles {
            ctx.check_style_asset_refs(&format!("style `{}`", sd.name), &sd.props);
            for (sel, props) in &sd.blocks {
                ctx.check_style_asset_refs(&format!("style `{}` block `{sel}`", sd.name), props);
            }
        }
        for anim in &anim_plan.new_anims {
            for st in &anim.steps {
                let in_subtree = widget_map.values().any(|n| n == &st.target);
                if !in_subtree && ctx.project.find_by_name(&st.target).is_none() {
                    let msg = format!("animation `{}` targets widget `{}` which is not in the project", anim.name, st.target);
                    ctx.warn(msg);
                }
            }
            if !anim.on_screen_load.is_empty() && ctx.project.screen_by_name(&anim.on_screen_load).is_none() {
                let msg = format!("animation `{}` starts on screen `{}` which does not exist in the project", anim.name, anim.on_screen_load);
                ctx.warn(msg);
            }
        }
        ctx.rewrite(&mut root, &mut next_id);
        root.name = component_name.clone();
        root.component = None;
        ctx.warnings
    };
    let widgets = root.count();
    let component_id = alloc_id(&mut next_id);

    let written = if !asset_plan.added.is_empty() {
        let dir = base_dir.ok_or("Save the project first so imported assets have a folder")?;
        Some(write_new_assets(dir, &asset_plan.added)?)
    } else {
        None
    };

    let summary = ImportSummary {
        component_name: component_name.clone(),
        widgets,
        styles_added: style_plan.new_styles.len(),
        styles_reused: style_plan.reused,
        styles_renamed: style_plan.renamed,
        assets_added: asset_plan.added.len(),
        assets_reused: asset_plan.reused,
        assets_renamed: asset_plan.renamed,
        variables_added: var_plan.new_vars.len(),
        variables_reused: var_plan.reused,
        variables_renamed: var_plan.renamed,
        animations_added: anim_plan.new_anims.len(),
        animations_reused: anim_plan.reused,
        animations_renamed: anim_plan.renamed,
        warnings,
        ..Default::default()
    };
    project.next_id = next_id;
    for pa in asset_plan.added {
        project.assets.push(pa.into_asset());
    }
    project.styles.extend(style_plan.new_styles);
    project.variables.extend(var_plan.new_vars);
    project.animations.extend(anim_plan.new_anims);
    project.components.push(Component { id: component_id, name: component_name, root, export_function: bundle.export_function });
    if let Some(w) = written {
        w.commit();
    }
    Ok(summary)
}
