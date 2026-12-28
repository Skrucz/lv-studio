use std::path::{Path, PathBuf};

use lvs_core::transfer::*;
use lvs_core::*;
use serde_json::json;

fn props(v: serde_json::Value) -> Props {
    serde_json::from_value(v).unwrap()
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lvs_transfer_{}_{}", std::process::id(), tag));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn write_asset(dir: &Path, file: &str, bytes: &[u8]) {
    let assets = dir.join("assets");
    std::fs::create_dir_all(&assets).unwrap();
    lvs_core::vfs::write(&assets.join(file), bytes).unwrap();
}

fn theme_source(dir: &Path) -> Project {
    let mut p = templates::blank("Source project", 480, 320);
    p.theme = ThemeCfg {
        kind: "default".into(),
        dark: true,
        primary: "#2196F3".into(),
        secondary: "#F44336".into(),
        font: "ttf:inter:18".into(),
        name: "Ocean".into(),
    };
    let inter = b"the font bytes";
    let logo = b"the image bytes";
    write_asset(dir, "Inter.ttf", inter);
    write_asset(dir, "logo.png", logo);
    let mut font = Asset::new(p.alloc_id(), "inter", "font", "assets/Inter.ttf", "auto");
    font.subset = true;
    font.keep_chars = "äöü".into();
    p.assets.push(font);
    let logo_id = p.alloc_id();
    p.assets.push(Asset::new(logo_id, "logo", "image", "assets/logo.png", "auto"));
    let card_id = p.alloc_id();
    p.styles.push(StyleDef {
        id: card_id,
        name: "card".into(),
        props: props(json!({
            "bg_color": "#20242B",
            "radius": 14,
            "text_font": "ttf:inter:20",
            "bg_image_src": "logo"
        })),
        ..Default::default()
    });
    let plain_id = p.alloc_id();
    p.styles.push(StyleDef {
        id: plain_id,
        name: "plain".into(),
        props: props(json!({ "text_color": "#FFFFFF" })),
        ..Default::default()
    });
    p.repair_ids();
    p
}

#[test]
fn theme_roundtrip_embeds_assets_and_imports_them() {
    let src_dir = temp_dir("theme_src");
    let dst_dir = temp_dir("theme_dst");
    let src = theme_source(&src_dir);

    let bundle = export_theme_in(&src, Some(&src_dir), true).unwrap();
    assert_eq!(bundle.format, TRANSFER_FORMAT);
    assert_eq!(bundle.kind, "theme");
    assert_eq!(bundle.name, "Ocean");
    assert_eq!(bundle.theme, src.theme);
    assert_eq!(bundle.styles.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["card", "plain"]);
    assert_eq!(bundle.assets.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["inter", "logo"]);
    let font = bundle.assets.iter().find(|a| a.name == "inter").unwrap();
    assert_eq!(font.kind, "font");
    assert_eq!(font.filename, "Inter.ttf");
    assert_eq!(font.keep_chars, "äöü");
    assert_eq!(font.subset, true);
    use base64::Engine as _;
    assert_eq!(base64::engine::general_purpose::STANDARD.decode(&font.data_base64).unwrap(), b"the font bytes");
    let image = bundle.assets.iter().find(|a| a.name == "logo").unwrap();
    assert_eq!(image.filename, "logo.png");
    assert_eq!(base64::engine::general_purpose::STANDARD.decode(&image.data_base64).unwrap(), b"the image bytes");

    // the bundle JSON is pretty printed and parses back to the same bundle
    let text = bundle.to_json().unwrap();
    assert!(text.starts_with("{\n  \"format\": 1,"));
    let parsed = parse_theme_bundle(&text).unwrap();
    assert_eq!(parsed, bundle);

    let mut dst = templates::blank("Target", 320, 240);
    let before_ids = dst.next_id;
    let summary = import_theme(&mut dst, &bundle, Some(&dst_dir)).unwrap();
    assert_eq!(summary.theme_name, "Ocean");
    assert_eq!(summary.styles_added, 2);
    assert_eq!(summary.styles_reused, 0);
    assert!(summary.styles_renamed.is_empty());
    assert_eq!(summary.assets_added, 2);
    assert_eq!(summary.assets_renamed, vec![]);
    assert!(summary.warnings.is_empty(), "{:?}", summary.warnings);
    assert_eq!(dst.theme, src.theme);
    assert!(dst.next_id >= before_ids + 4);
    assert_eq!(dst.styles.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["card", "plain"]);
    let card = dst.style("card").unwrap();
    assert_eq!(card.props["bg_image_src"], "logo");
    assert_eq!(card.props["text_font"], "ttf:inter:20");
    assert_eq!(dst.asset("inter").unwrap().path, "assets/Inter.ttf");
    assert_eq!(dst.asset("logo").unwrap().path, "assets/logo.png");
    assert_eq!(std::fs::read(dst_dir.join("assets/Inter.ttf")).unwrap(), b"the font bytes");
    assert_eq!(std::fs::read(dst_dir.join("assets/logo.png")).unwrap(), b"the image bytes");
    let issues = validate::validate(&dst);
    assert!(issues.iter().all(|i| i.level != validate::Level::Error), "{issues:?}");

    // without styles only the theme's own font asset goes along
    let only_theme = export_theme_in(&src, Some(&src_dir), false).unwrap();
    assert!(only_theme.styles.is_empty());
    assert_eq!(only_theme.assets.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["inter"]);

    let _ = std::fs::remove_dir_all(&src_dir);
    let _ = std::fs::remove_dir_all(&dst_dir);
}

#[test]
fn theme_import_handles_name_collisions_and_missing_folders() {
    let src_dir = temp_dir("theme_col_src");
    let dst_dir = temp_dir("theme_col_dst");
    let src = theme_source(&src_dir);
    let mut bundle = export_theme_in(&src, Some(&src_dir), true).unwrap();

    // an extra asset whose file name collides with an existing file in the target assets folder
    use base64::Engine as _;
    bundle.assets.push(TransferAsset {
        name: "extra".into(),
        kind: "image".into(),
        format: "auto".into(),
        subset: true,
        keep_chars: String::new(),
        glyphs: Vec::new(),
        filename: "logo.png".into(),
        data_base64: base64::engine::general_purpose::STANDARD.encode(b"extra bytes"),
    });

    let mut dst = templates::blank("Target", 480, 320);
    // identical style is skipped, conflicting style is renamed
    let plain_id = dst.alloc_id();
    dst.styles.push(StyleDef { id: plain_id, name: "plain".into(), props: props(json!({ "text_color": "#FFFFFF" })), ..Default::default() });
    let card_id = dst.alloc_id();
    dst.styles.push(StyleDef { id: card_id, name: "card".into(), props: props(json!({ "bg_color": "#000000" })), ..Default::default() });
    // existing conflicting font asset and identical image asset
    write_asset(&dst_dir, "old_font.ttf", b"different font");
    write_asset(&dst_dir, "logo.png", b"the image bytes");
    let inter_id = dst.alloc_id();
    dst.assets.push(Asset::new(inter_id, "inter", "font", "assets/old_font.ttf", "auto"));
    let logo_id = dst.alloc_id();
    dst.assets.push(Asset::new(logo_id, "logo", "image", "assets/logo.png", "auto"));
    dst.repair_ids();

    let summary = import_theme(&mut dst, &bundle, Some(&dst_dir)).unwrap();
    assert_eq!(summary.styles_added, 1);
    assert_eq!(summary.styles_reused, 1);
    assert_eq!(summary.styles_renamed, vec![OldNew { old: "card".into(), new: "card2".into() }]);
    assert_eq!(summary.assets_added, 2); // inter -> inter2 and extra
    assert_eq!(summary.assets_reused, 1); // logo
    assert_eq!(
        summary.assets_renamed,
        vec![OldNew { old: "inter".into(), new: "inter2".into() }]
    );
    assert!(summary.warnings.is_empty(), "{:?}", summary.warnings);

    // the theme font reference follows the renamed asset
    assert_eq!(dst.theme.font, "ttf:inter2:18");
    // the conflicting imported style was renamed and its references rewritten
    let card2 = dst.style("card2").unwrap();
    assert_eq!(card2.props["bg_image_src"], "logo");
    assert_eq!(card2.props["text_font"], "ttf:inter2:20");
    // existing style and asset untouched
    assert_eq!(dst.style("card").unwrap().props["bg_color"], "#000000");
    assert_eq!(dst.asset("inter").unwrap().path, "assets/old_font.ttf");
    assert_eq!(dst.asset("logo").unwrap().path, "assets/logo.png");
    // renamed asset written to a fresh file, extra asset's filename deduplicated
    assert_eq!(dst.asset("inter2").unwrap().path, "assets/Inter.ttf");
    assert_eq!(std::fs::read(dst_dir.join("assets/Inter.ttf")).unwrap(), b"the font bytes");
    assert_eq!(dst.asset("extra").unwrap().path, "assets/logo2.png");
    assert_eq!(std::fs::read(dst_dir.join("assets/logo2.png")).unwrap(), b"extra bytes");
    assert_eq!(std::fs::read(dst_dir.join("assets/old_font.ttf")).unwrap(), b"different font");
    assert_eq!(dst.asset("inter2").unwrap().keep_chars, "äöü");

    // importing a bundle that needs a new asset into an unsaved project fails without changing it
    let mut unsaved = templates::blank("Unsaved", 480, 320);
    let before = unsaved.clone();
    let err = import_theme(&mut unsaved, &bundle, None).unwrap_err();
    assert!(err.contains("Save the project first"), "{err}");
    assert_eq!(unsaved, before);

    // a theme with only a built-in font and no styles needs no folder
    let assetless = ThemeBundle {
        format: TRANSFER_FORMAT,
        kind: "theme".into(),
        name: "Plain".into(),
        theme: ThemeCfg { name: "Plain".into(), primary: "#112233".into(), ..ThemeCfg::default() },
        styles: vec![],
        assets: vec![],
    };
    let mut fresh = templates::blank("Fresh", 320, 240);
    let summary = import_theme(&mut fresh, &assetless, None).unwrap();
    assert_eq!(summary.theme_name, "Plain");
    assert_eq!(fresh.theme.primary, "#112233");

    let _ = std::fs::remove_dir_all(&src_dir);
    let _ = std::fs::remove_dir_all(&dst_dir);
}

fn event(trigger: &str, action: &str, args: serde_json::Value) -> EventHandler {
    EventHandler { trigger: trigger.into(), action: action.into(), args: props(args) }
}

fn component_source(dir: &Path) -> Project {
    let mut p = templates::blank("Source", 480, 320);
    let home = p.screens[0].id;
    // the screen "home" exists, for change_screen events, and status_label is a screen widget
    // the component's animation targets
    let status_id = ops::add_widget(&mut p, home, "label", None).unwrap();
    ops::rename_widget(&mut p, status_id, "status_label").unwrap();
    write_asset(dir, "Inter.ttf", b"inter bytes");
    write_asset(dir, "logo.png", b"logo bytes");
    let mut font = Asset::new(p.alloc_id(), "inter", "font", "assets/Inter.ttf", "auto");
    font.subset = true;
    font.keep_chars = "€".into();
    p.assets.push(font);
    let logo_id = p.alloc_id();
    p.assets.push(Asset::new(logo_id, "logo", "image", "assets/logo.png", "auto"));
    let card_id = p.alloc_id();
    p.styles.push(StyleDef {
        id: card_id,
        name: "card".into(),
        props: props(json!({
            "bg_color": "#20242B",
            "radius": 14,
            "bg_image_src": "logo",
            "text_font": "ttf:inter:16"
        })),
        ..Default::default()
    });
    // an unused style is not exported with the component
    let unused_id = p.alloc_id();
    p.styles.push(StyleDef { id: unused_id, name: "unused".into(), props: props(json!({ "text_color": "#123456" })), ..Default::default() });
    ops::add_variable(&mut p, "temp", "int", json!(21)).unwrap();
    let anim_id = ops::add_animation(&mut p, "pulse").unwrap();
    let anim = p.animations.iter_mut().find(|a| a.id == anim_id).unwrap();
    anim.steps.push(AnimStep {
        target: "status_label".into(),
        prop: "opacity".into(),
        from: 255,
        to: 0,
        duration: 800,
        delay: 0,
        easing: "ease_in_out".into(),
        repeat: 0,
        playback: 0,
    });
    anim.on_screen_load = "home".into();

    let mut root = Widget::new(p.alloc_id(), "card", "container");
    root.w = Dim::Px(240);
    root.h = Dim::Px(140);
    root.layout.kind = "flex".into();
    root.layout.flow = "column".into();

    let mut label = Widget::new(p.alloc_id(), "title_label", "label");
    label.props.insert("text".into(), json!("Hello"));
    label.style_refs.push(StyleRef { style: "card".into(), selector: "main".into() });
    label.styles.insert(
        "main".into(),
        props(json!({ "text_font": "ttf:inter:20", "bg_image_src": "logo" })),
    );
    label.bindings.push(Binding { prop: "text".into(), variable: "temp".into(), format: "%d".into(), value: 0 });

    let mut button = Widget::new(p.alloc_id(), "action_btn", "button");
    button.events.push(event("clicked", "set_text", json!({ "target": "title_label", "text": "Hi" })));
    button.events.push(event("clicked", "increment_variable", json!({ "variable": "temp", "delta": 1 })));
    button.events.push(event("clicked", "change_screen", json!({ "screen": "home", "anim": "fade_in", "time": 300 })));
    button.events.push(event("clicked", "play_animation", json!({ "animation": "pulse" })));
    button.events.push(event("clicked", "show", json!({ "target": "keys" })));

    let mut picture = Widget::new(p.alloc_id(), "picture", "image");
    picture.props.insert("src".into(), json!("logo"));

    let textarea = Widget::new(p.alloc_id(), "input", "textarea");
    let mut keyboard = Widget::new(p.alloc_id(), "keys", "keyboard");
    keyboard.props.insert("textarea".into(), json!("input"));

    root.children = vec![label, button, picture, textarea, keyboard];
    let comp_id = p.alloc_id();
    p.components.push(Component { id: comp_id, name: "card".into(), root, export_function: false });
    p.repair_ids();
    p
}

#[test]
fn component_roundtrip_and_collision_renames() {
    let src_dir = temp_dir("comp_src");
    let dst_dir = temp_dir("comp_dst");
    let col_dir = temp_dir("comp_col");
    let src = component_source(&src_dir);

    let bundle = export_component_in(&src, Some(&src_dir), "card").unwrap();
    assert_eq!(bundle.format, TRANSFER_FORMAT);
    assert_eq!(bundle.kind, "component");
    assert_eq!(bundle.name, "card");
    assert_eq!(bundle.root.name, "card");
    assert_eq!(bundle.styles.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["card"]);
    assert_eq!(bundle.variables.len(), 1);
    assert_eq!(bundle.variables[0].name, "temp");
    assert_eq!(bundle.variables[0].kind, "int");
    assert_eq!(bundle.variables[0].value, json!(21));
    assert_eq!(bundle.animations.len(), 1);
    assert_eq!(bundle.animations[0].name, "pulse");
    assert_eq!(bundle.animations[0].on_screen_load, "home");
    assert_eq!(bundle.assets.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["inter", "logo"]);
    let parsed = parse_component_bundle(&bundle.to_json().unwrap()).unwrap();
    assert_eq!(parsed, bundle);

    // clean roundtrip
    let mut dst = templates::blank("Target", 480, 320);
    let dst_home = dst.screens[0].id;
    let dst_status = ops::add_widget(&mut dst, dst_home, "label", None).unwrap();
    ops::rename_widget(&mut dst, dst_status, "status_label").unwrap();
    let summary = import_component(&mut dst, &bundle, Some(&dst_dir)).unwrap();
    assert_eq!(summary.component_name, "card");
    assert_eq!(summary.widgets, 6);
    assert_eq!(summary.styles_added, 1);
    assert_eq!(summary.assets_added, 2);
    assert_eq!(summary.variables_added, 1);
    assert_eq!(summary.animations_added, 1);
    assert!(summary.warnings.is_empty(), "{:?}", summary.warnings);
    let comp = dst.component("card").unwrap().clone();
    assert_eq!(comp.root.name, "card");
    assert!(comp.root.component.is_none());
    assert_eq!(comp.root.children.len(), 5);
    assert_eq!(comp.root.children[0].name, "title_label");
    assert_eq!(comp.root.children[0].style_refs[0].style, "card");
    assert_eq!(comp.root.children[0].styles["main"]["text_font"], "ttf:inter:20");
    assert_eq!(comp.root.children[0].bindings[0].variable, "temp");
    assert_eq!(comp.root.children[1].events[0].args["target"], "title_label");
    assert_eq!(comp.root.children[1].events[1].args["variable"], "temp");
    assert_eq!(comp.root.children[1].events[2].args["screen"], "home");
    assert_eq!(comp.root.children[1].events[3].args["animation"], "pulse");
    assert_eq!(comp.root.children[2].props["src"], "logo");
    assert_eq!(comp.root.children[4].props["textarea"], "input");
    assert_eq!(dst.animations[0].steps[0].target, "status_label");
    assert_eq!(dst.asset("inter").unwrap().path, "assets/Inter.ttf");
    assert_eq!(dst.asset("inter").unwrap().keep_chars, "€");
    assert_eq!(std::fs::read(dst_dir.join("assets/Inter.ttf")).unwrap(), b"inter bytes");
    assert_eq!(std::fs::read(dst_dir.join("assets/logo.png")).unwrap(), b"logo bytes");
    let issues = validate::validate(&dst);
    assert!(issues.iter().all(|i| i.level != validate::Level::Error), "{issues:?}");
    let prog = emit::build_program(&dst);
    assert!(prog.warnings.is_empty(), "{:?}", prog.warnings);
    // inserting an instance turns the component into widgets in the generated program
    let screen = dst.screens[0].id;
    ops::instantiate_component(&mut dst, screen, "card", None).unwrap();
    let prog = emit::build_program(&dst);
    assert!(prog.warnings.is_empty(), "{:?}", prog.warnings);
    assert!(prog.screens[0].widgets.iter().any(|w| w.name == "card_inst_title_label"));
    assert!(prog.screens[0].widgets.iter().any(|w| w.name == "card_inst_action_btn"));
    // links inside the expanded instance point at the prefixed text area / keyboard names
    let (files, _) = codegen::generate(&dst, None).unwrap();
    let c: String = files.iter().filter(|f| f.path.ends_with(".c")).map(|f| f.as_str()).collect::<Vec<_>>().join("\n");
    assert!(c.contains("lv_keyboard_set_textarea(ui_card_inst_keys, ui_card_inst_input)"), "{c}");
    assert!(c.contains("lv_obj_add_state(ui_card_inst_input, LV_STATE_FOCUSED)"), "{c}");

    // collisions against existing component, widget, style, asset, variable and animation names
    let mut col = templates::blank("Collisions", 480, 320);
    let home = col.screens[0].id;
    let lbl = ops::add_widget(&mut col, home, "label", None).unwrap();
    ops::rename_widget(&mut col, lbl, "title_label").unwrap();
    let status = ops::add_widget(&mut col, home, "label", None).unwrap();
    ops::rename_widget(&mut col, status, "status_label").unwrap();
    let ta = ops::add_widget(&mut col, home, "textarea", None).unwrap();
    ops::rename_widget(&mut col, ta, "input").unwrap();
    ops::add_style(&mut col, "card").unwrap();
    col.styles.iter_mut().find(|s| s.name == "card").unwrap().props = props(json!({ "bg_color": "#000000" }));
    write_asset(&col_dir, "Inter.ttf", b"old inter");
    write_asset(&col_dir, "logo.png", b"old logo");
    let col_inter = col.alloc_id();
    col.assets.push(Asset::new(col_inter, "inter", "font", "assets/Inter.ttf", "auto"));
    let col_logo = col.alloc_id();
    col.assets.push(Asset::new(col_logo, "logo", "image", "assets/logo.png", "auto"));
    ops::add_variable(&mut col, "temp", "string", json!("text")).unwrap();
    let old_anim = ops::add_animation(&mut col, "pulse").unwrap();
    col.animations.iter_mut().find(|a| a.id == old_anim).unwrap().on_screen_load = "none".into();
    let old_root = Widget::new(col.alloc_id(), "card", "container");
    let old_comp_id = col.alloc_id();
    col.components.push(Component { id: old_comp_id, name: "card".into(), root: old_root, export_function: false });
    col.repair_ids();
    let before = col.clone();

    let summary = import_component(&mut col, &bundle, Some(&col_dir)).unwrap();
    assert_ne!(summary.component_name, "card");
    assert_eq!(summary.component_name, "card1");
    assert_eq!(summary.widgets, 6);
    assert_eq!(summary.styles_added, 1);
    assert_eq!(summary.styles_renamed, vec![OldNew { old: "card".into(), new: "card2".into() }]);
    assert_eq!(summary.assets_added, 2);
    assert_eq!(
        summary.assets_renamed,
        vec![OldNew { old: "inter".into(), new: "inter2".into() }, OldNew { old: "logo".into(), new: "logo2".into() }]
    );
    assert_eq!(summary.variables_added, 1);
    assert_eq!(summary.variables_renamed, vec![OldNew { old: "temp".into(), new: "temp2".into() }]);
    assert_eq!(summary.animations_added, 1);
    assert_eq!(summary.animations_renamed, vec![OldNew { old: "pulse".into(), new: "pulse2".into() }]);
    assert!(summary.warnings.is_empty(), "{:?}", summary.warnings);

    // existing project data is untouched
    assert_eq!(col.component("card").unwrap().id, before.component("card").unwrap().id);
    assert_eq!(col.style("card").unwrap().props["bg_color"], "#000000");
    assert_eq!(col.variable("temp").unwrap().kind, "string");
    assert_eq!(col.animations.iter().find(|a| a.name == "pulse").unwrap().on_screen_load, "none");

    let comp = col.component("card1").unwrap().clone();
    assert_eq!(comp.root.name, "card1");
    assert!(comp.root.component.is_none());
    let title = comp.root.children[0].clone();
    assert_eq!(title.name, "title_label1");
    assert_eq!(title.style_refs[0].style, "card2");
    assert_eq!(title.styles["main"]["text_font"], "ttf:inter2:20");
    assert_eq!(title.styles["main"]["bg_image_src"], "logo2");
    assert_eq!(title.bindings[0].variable, "temp2");
    let button = &comp.root.children[1];
    assert_eq!(button.name, "action_btn");
    assert_eq!(button.events[0].args["target"], "title_label1");
    assert_eq!(button.events[1].args["variable"], "temp2");
    assert_eq!(button.events[2].args["screen"], "home");
    assert_eq!(button.events[3].args["animation"], "pulse2");
    assert_eq!(comp.root.children[2].props["src"], "logo2");
    assert_eq!(comp.root.children[3].name, "input1");
    assert_eq!(comp.root.children[4].props["textarea"], "input1");
    let new_style = col.style("card2").unwrap();
    assert_eq!(new_style.props["bg_image_src"], "logo2");
    assert_eq!(new_style.props["text_font"], "ttf:inter2:16");
    let new_anim = col.animations.iter().find(|a| a.name == "pulse2").unwrap();
    assert_eq!(new_anim.steps[0].target, "status_label");
    assert_eq!(new_anim.on_screen_load, "home");
    assert_eq!(col.asset("inter2").unwrap().path, "assets/Inter2.ttf");
    assert_eq!(col.asset("logo2").unwrap().path, "assets/logo2.png");
    assert_eq!(std::fs::read(col_dir.join("assets/Inter2.ttf")).unwrap(), b"inter bytes");
    assert_eq!(std::fs::read(col_dir.join("assets/logo2.png")).unwrap(), b"logo bytes");
    assert_eq!(std::fs::read(col_dir.join("assets/Inter.ttf")).unwrap(), b"old inter");
    assert_eq!(std::fs::read(col_dir.join("assets/logo.png")).unwrap(), b"old logo");

    // every id is unique and next_id is past all of them
    let mut ids = std::collections::HashSet::new();
    let mut max = 0;
    let mut check = |id: Id| {
        assert!(ids.insert(id), "duplicate id {id}");
        max = max.max(id);
    };
    for s in &col.screens {
        s.walk(&mut |w, _| check(w.id));
    }
    for c in &col.components {
        check(c.id);
        c.root.walk(&mut |w, _| check(w.id));
    }
    for s in &col.styles {
        check(s.id);
    }
    for a in &col.assets {
        check(a.id);
    }
    for v in &col.variables {
        check(v.id);
    }
    for a in &col.animations {
        check(a.id);
    }
    let names: Vec<String> = {
        let mut v = vec![];
        col.screens.iter().for_each(|s| s.walk(&mut |w, _| v.push(w.name.clone())));
        col.components.iter().for_each(|c| c.root.walk(&mut |w, _| v.push(w.name.clone())));
        v
    };
    let mut unique = std::collections::HashSet::new();
    for n in &names {
        assert!(unique.insert(n.clone()), "duplicate widget name {n}");
    }
    let issues = validate::validate(&col);
    assert!(issues.iter().all(|i| i.level != validate::Level::Error), "{issues:?}");
    let prog = emit::build_program(&col);
    assert!(prog.warnings.is_empty(), "{:?}", prog.warnings);

    let _ = std::fs::remove_dir_all(&src_dir);
    let _ = std::fs::remove_dir_all(&dst_dir);
    let _ = std::fs::remove_dir_all(&col_dir);
}

#[test]
fn bundles_reject_bad_format_kind_and_malformed_content() {
    // malformed JSON and wrong envelopes
    assert!(parse_theme_bundle("{").unwrap_err().contains("not a valid theme bundle"));
    assert!(parse_theme_bundle("{}").unwrap_err().contains("format 0"));
    assert!(parse_component_bundle("[]").unwrap_err().contains("not a valid component bundle"));
    let theme = ThemeBundle {
        format: TRANSFER_FORMAT,
        kind: "theme".into(),
        name: "T".into(),
        theme: ThemeCfg::default(),
        styles: vec![],
        assets: vec![],
    };
    let theme_json = theme.to_json().unwrap();
    assert!(parse_component_bundle(&theme_json).unwrap_err().contains("theme bundle, not a component"));
    let mut newer = theme.clone();
    newer.format = TRANSFER_FORMAT + 1;
    let err = parse_theme_bundle(&newer.to_json().unwrap()).unwrap_err();
    assert!(err.contains("newer") && err.contains("format"), "{err}");
    let mut old = theme.clone();
    old.format = 0;
    assert!(parse_theme_bundle(&old.to_json().unwrap()).unwrap_err().contains("format 0"));
    let mut wrong_kind = theme.clone();
    wrong_kind.kind = "widget".into();
    assert!(parse_theme_bundle(&wrong_kind.to_json().unwrap()).unwrap_err().contains("expected a theme bundle"));
    // negative and fractional formats get a clear envelope error
    let mut neg = serde_json::to_value(&theme).unwrap();
    neg["format"] = json!(-1);
    let err = parse_theme_bundle(&neg.to_string()).unwrap_err();
    assert!(err.contains("non-negative integer"), "{err}");
    let mut frac = serde_json::to_value(&theme).unwrap();
    frac["format"] = json!(1.5);
    let err = parse_theme_bundle(&frac.to_string()).unwrap_err();
    assert!(err.contains("integer"), "{err}");

    let comp = ComponentBundle {
        format: TRANSFER_FORMAT,
        kind: "component".into(),
        name: "card".into(),
        root: Widget::new(1, "card", "container"),
        export_function: false,
        styles: vec![],
        variables: vec![],
        animations: vec![],
        assets: vec![],
    };
    assert!(parse_theme_bundle(&comp.to_json().unwrap()).unwrap_err().contains("component bundle, not a theme"));

    // theme validation: unknown kind and bad colours
    let mut p = templates::blank("P", 320, 240);
    let before = p.clone();
    let mut bad = theme.clone();
    bad.theme.kind = "neon".into();
    let err = import_theme(&mut p, &bad, None).unwrap_err();
    assert!(err.contains("unknown theme kind"), "{err}");
    bad.theme.kind = "default".into();
    bad.theme.primary = "blue".into();
    let err = import_theme(&mut p, &bad, None).unwrap_err();
    assert!(err.contains("primary colour"), "{err}");
    assert_eq!(p, before);

    // bad selector / unknown style property / wrong kind in component bundles leave the project untouched
    let mut bad_sel = comp.clone();
    bad_sel.root.styles.insert("nope:checked".into(), props(json!({ "bg_color": "#ffffff" })));
    let err = import_component(&mut p, &bad_sel, None).unwrap_err();
    assert!(err.contains("unknown part"), "{err}");
    assert_eq!(p, before);
    let mut bad_prop = comp.clone();
    bad_prop.styles.push(TransferStyle { name: "x".into(), props: props(json!({ "bogus": 1 })), ..Default::default() });
    let err = import_component(&mut p, &bad_prop, None).unwrap_err();
    assert!(err.contains("unknown style property"), "{err}");
    let mut bad_var = comp.clone();
    bad_var.variables.push(TransferVariable { name: "v".into(), kind: "double".into(), value: json!(1), home_assistant: None });
    let err = import_component(&mut p, &bad_var, None).unwrap_err();
    assert!(err.contains("unknown kind"), "{err}");
    let mut bad_asset = comp.clone();
    bad_asset.assets.push(TransferAsset {
        name: "img".into(),
        kind: "image".into(),
        format: "auto".into(),
        subset: true,
        keep_chars: String::new(),
        glyphs: Vec::new(),
        filename: "x.png".into(),
        data_base64: "!!!not base64!!!".into(),
    });
    let err = import_component(&mut p, &bad_asset, Some(Path::new("/tmp"))).unwrap_err();
    assert!(err.contains("invalid base64"), "{err}");
    assert_eq!(p, before);
    let mut empty_asset = comp.clone();
    empty_asset.assets.push(TransferAsset {
        name: "img".into(),
        kind: "image".into(),
        format: "auto".into(),
        subset: true,
        keep_chars: String::new(),
        glyphs: Vec::new(),
        filename: "x.png".into(),
        data_base64: "  ".into(),
    });
    let err = import_component(&mut p, &empty_asset, Some(Path::new("/tmp"))).unwrap_err();
    assert!(err.contains("empty data_base64"), "{err}");
    assert_eq!(p, before);

    // invalid widget props, events, layouts and bindings are rejected before mutation
    let mut bad_prop_key = comp.clone();
    bad_prop_key.root.props.insert("bogus_prop".into(), json!(1));
    let err = import_component(&mut p, &bad_prop_key, None).unwrap_err();
    assert!(err.contains("unknown property `bogus_prop`"), "{err}");
    assert_eq!(p, before);
    let mut bad_trigger = comp.clone();
    let mut bad_trigger_w = Widget::new(2, "btn", "button");
    bad_trigger_w.events.push(event("bogus_trigger", "hide", json!({ "target": "card" })));
    bad_trigger.root.children.push(bad_trigger_w);
    let err = import_component(&mut p, &bad_trigger, None).unwrap_err();
    assert!(err.contains("unknown event trigger `bogus_trigger`"), "{err}");
    assert_eq!(p, before);
    let mut bad_action = comp.clone();
    let mut bad_action_w = Widget::new(3, "btn2", "button");
    bad_action_w.events.push(event("clicked", "bogus_action", json!({})));
    bad_action.root.children.push(bad_action_w);
    let err = import_component(&mut p, &bad_action, None).unwrap_err();
    assert!(err.contains("unknown action `bogus_action`"), "{err}");
    assert_eq!(p, before);
    let mut bad_layout = comp.clone();
    bad_layout.root.layout.kind = "weird".into();
    let err = import_component(&mut p, &bad_layout, None).unwrap_err();
    assert!(err.contains("invalid layout kind `weird`"), "{err}");
    assert_eq!(p, before);
    let mut bad_binding = comp.clone();
    let mut bad_binding_w = Widget::new(4, "lbl", "label");
    bad_binding_w.bindings.push(Binding { prop: "bogus".into(), variable: "v".into(), format: String::new(), value: 0 });
    bad_binding.root.children.push(bad_binding_w);
    let err = import_component(&mut p, &bad_binding, None).unwrap_err();
    assert!(err.contains("unknown binding property `bogus`"), "{err}");
    assert_eq!(p, before);

    // nested component instances cannot be exported
    let nested_dir = temp_dir("comp_nested_src");
    let mut nested = component_source(&nested_dir);
    let mut inner = Widget::new(nested.alloc_id(), "inner_inst", "container");
    inner.component = Some("inner".into());
    nested.components[0].root.children.push(inner);
    let err = export_component(&nested, "card").unwrap_err();
    assert!(err.contains("uses another component ('inner')") && err.contains("detach"), "{err}");
    assert!(export_component(&nested, "missing").unwrap_err().contains("no component named"));
    let _ = std::fs::remove_dir_all(&nested_dir);
}

#[test]
fn import_is_one_undo_step_and_failures_leave_the_session_unchanged() {
    let src_dir = temp_dir("undo_src");
    let dst_dir = temp_dir("undo_dst");
    let mut src = component_source(&src_dir);
    src.theme.name = "Ocean".into();
    let theme = export_theme_in(&src, Some(&src_dir), true).unwrap();
    let comp = export_component_in(&src, Some(&src_dir), "card").unwrap();

    let mut s = Session::new(templates::blank("Session", 480, 320));
    let before = s.project.clone();
    // a failed import records no undo step and changes nothing
    let mut bad = theme.clone();
    bad.theme.kind = "neon".into();
    let res = s.edit("Import theme", |p| import_theme(p, &bad, Some(&dst_dir)));
    assert!(res.is_err());
    assert_eq!(s.project, before);
    assert!(s.undo_label().is_none());

    // a successful theme import is one undo step that fully reverts
    let res = s.edit("Import theme", |p| import_theme(p, &theme, Some(&dst_dir)));
    let summary = res.unwrap();
    assert_eq!(summary.theme_name, "Ocean");
    assert_ne!(s.project, before);
    assert_eq!(s.undo_label(), Some("Import theme"));
    assert_eq!(s.undo().as_deref(), Some("Import theme"));
    assert_eq!(s.project, before);
    assert!(s.undo().is_none());
    // redo puts it back
    assert_eq!(s.redo().as_deref(), Some("Import theme"));
    assert_eq!(s.project.theme.name, "Ocean");

    // reset to a clean session and check component import undo
    let mut s2 = Session::new(templates::blank("Session", 480, 320));
    let before2 = s2.project.clone();
    let summary = s2.edit("Import component", |p| import_component(p, &comp, Some(&dst_dir))).unwrap();
    assert_eq!(summary.component_name, "card");
    assert_ne!(s2.project, before2);
    assert_eq!(s2.undo_label(), Some("Import component"));
    assert_eq!(s2.undo().as_deref(), Some("Import component"));
    assert_eq!(s2.project, before2);
    assert!(s2.undo().is_none());

    let _ = std::fs::remove_dir_all(&src_dir);
    let _ = std::fs::remove_dir_all(&dst_dir);
}

#[test]
fn component_animations_targeting_internal_widgets_are_rejected() {
    let src_dir = temp_dir("anim_src");
    let dst_dir = temp_dir("anim_dst");
    let mut src = component_source(&src_dir);
    let anim = src.animations.iter_mut().find(|a| a.name == "pulse").unwrap();
    anim.steps[0].target = "title_label".into();
    let err = export_component(&src, "card").unwrap_err();
    assert!(err.contains("Animation 'pulse'"), "{err}");
    assert!(err.contains("title_label"), "{err}");
    assert!(err.contains("inside the component") && err.contains("aren't supported yet"), "{err}");

    // exported good bundle mutated on disk is rejected on import before touching the session
    let mut src = component_source(&src_dir);
    src.animations.iter_mut().find(|a| a.name == "pulse").unwrap().steps[0].target = "status_label".into();
    let good = export_component_in(&src, Some(&src_dir), "card").unwrap();
    let mut bad = good.clone();
    bad.animations[0].steps[0].target = "title_label".into();
    let mut s = Session::new(templates::blank("Session", 480, 320));
    let before = s.project.clone();
    let err = s
        .edit("Import component", |p| import_component(p, &bad, Some(&dst_dir)))
        .unwrap_err();
    assert!(err.contains("Animation 'pulse'") && err.contains("title_label"), "{err}");
    assert!(err.contains("inside the component") && err.contains("aren't supported yet"), "{err}");
    assert_eq!(s.project, before);
    assert!(s.undo_label().is_none());

    // the external-target animation still exports and imports
    let mut dst = templates::blank("Target", 480, 320);
    let home = dst.screens[0].id;
    let status = ops::add_widget(&mut dst, home, "label", None).unwrap();
    ops::rename_widget(&mut dst, status, "status_label").unwrap();
    let summary = import_component(&mut dst, &good, Some(&dst_dir)).unwrap();
    assert_eq!(summary.animations_added, 1);

    let _ = std::fs::remove_dir_all(&src_dir);
    let _ = std::fs::remove_dir_all(&dst_dir);
}

#[test]
fn variable_reuse_requires_matching_value_and_metadata() {
    let src_dir = temp_dir("var_src");
    let dst_dir = temp_dir("var_dst");
    let src = component_source(&src_dir);
    let bundle = export_component_in(&src, Some(&src_dir), "card").unwrap();

    // same name and kind, different value -> imported variable is renamed
    let mut diff = templates::blank("Diff", 480, 320);
    let home = diff.screens[0].id;
    let status = ops::add_widget(&mut diff, home, "label", None).unwrap();
    ops::rename_widget(&mut diff, status, "status_label").unwrap();
    let id = diff.alloc_id();
    diff.variables.push(Variable { id, name: "temp".into(), kind: "int".into(), value: json!(5), home_assistant: None });
    let summary = import_component(&mut diff, &bundle, Some(&dst_dir)).unwrap();
    assert_eq!(summary.variables_added, 1);
    assert_eq!(summary.variables_reused, 0);
    assert_eq!(summary.variables_renamed, vec![OldNew { old: "temp".into(), new: "temp2".into() }]);
    assert_eq!(diff.variable("temp").unwrap().value, json!(5));
    assert_eq!(diff.variable("temp2").unwrap().value, json!(21));
    let comp = diff.component("card").unwrap();
    assert_eq!(comp.root.children[0].bindings[0].variable, "temp2");
    assert_eq!(comp.root.children[1].events[1].args["variable"], "temp2");

    // identical name/kind/value/home_assistant -> reused
    let mut same = templates::blank("Same", 480, 320);
    let home = same.screens[0].id;
    let status = ops::add_widget(&mut same, home, "label", None).unwrap();
    ops::rename_widget(&mut same, status, "status_label").unwrap();
    let id = same.alloc_id();
    same.variables.push(Variable { id, name: "temp".into(), kind: "int".into(), value: json!(21), home_assistant: None });
    let summary = import_component(&mut same, &bundle, Some(&dst_dir)).unwrap();
    assert_eq!(summary.variables_added, 0);
    assert_eq!(summary.variables_reused, 1);
    assert!(summary.variables_renamed.is_empty());
    assert_eq!(same.component("card").unwrap().root.children[0].bindings[0].variable, "temp");

    let _ = std::fs::remove_dir_all(&src_dir);
    let _ = std::fs::remove_dir_all(&dst_dir);
}

#[test]
fn asset_reuse_requires_matching_format_subset_and_keep_chars() {
    let src_dir = temp_dir("asset_src");
    let dst_dir = temp_dir("asset_dst");
    let same_dir = temp_dir("asset_same");
    let src = theme_source(&src_dir);
    let bundle = export_theme_in(&src, Some(&src_dir), false).unwrap();

    // identical bytes but different keep_chars -> new asset name and file
    write_asset(&dst_dir, "old.ttf", b"the font bytes");
    let mut diff = templates::blank("Diff", 480, 320);
    let id = diff.alloc_id();
    let mut existing = Asset::new(id, "inter", "font", "assets/old.ttf", "auto");
    existing.subset = true;
    existing.keep_chars = "abc".into();
    diff.assets.push(existing);
    let summary = import_theme(&mut diff, &bundle, Some(&dst_dir)).unwrap();
    assert_eq!(summary.assets_added, 1);
    assert_eq!(summary.assets_reused, 0);
    assert_eq!(summary.assets_renamed, vec![OldNew { old: "inter".into(), new: "inter2".into() }]);
    assert_eq!(diff.theme.font, "ttf:inter2:18");
    assert_eq!(diff.asset("inter").unwrap().keep_chars, "abc");
    assert_eq!(diff.asset("inter2").unwrap().keep_chars, "äöü");
    assert_eq!(diff.asset("inter2").unwrap().path, "assets/Inter.ttf");

    // identical bytes and metadata -> reused
    write_asset(&same_dir, "old.ttf", b"the font bytes");
    let mut same = templates::blank("Same", 480, 320);
    let id = same.alloc_id();
    let mut existing = Asset::new(id, "inter", "font", "assets/old.ttf", "auto");
    existing.subset = true;
    existing.keep_chars = "äöü".into();
    same.assets.push(existing);
    let summary = import_theme(&mut same, &bundle, Some(&same_dir)).unwrap();
    assert_eq!(summary.assets_added, 0);
    assert_eq!(summary.assets_reused, 1);
    assert!(summary.assets_renamed.is_empty());
    assert_eq!(same.theme.font, "ttf:inter:18");
    assert_eq!(same.asset("inter").unwrap().path, "assets/old.ttf");

    let _ = std::fs::remove_dir_all(&src_dir);
    let _ = std::fs::remove_dir_all(&dst_dir);
    let _ = std::fs::remove_dir_all(&same_dir);
}

#[test]
fn failed_asset_write_rolls_back_previously_written_files() {
    let src_dir = temp_dir("rollback_src");
    let dst_dir = temp_dir("rollback_dst");
    let src = component_source(&src_dir);
    let bundle = export_component_in(&src, Some(&src_dir), "card").unwrap();
    // a directory with the second asset's file name makes the write fail
    std::fs::create_dir_all(dst_dir.join("assets/logo.png")).unwrap();
    let mut dst = templates::blank("Target", 480, 320);
    let before = dst.clone();
    let err = import_component(&mut dst, &bundle, Some(&dst_dir)).unwrap_err();
    assert!(err.contains("logo.png"), "{err}");
    assert_eq!(dst, before);
    assert!(!dst_dir.join("assets/Inter.ttf").exists(), "first written asset should be rolled back");
    assert!(dst_dir.join("assets/logo.png").is_dir(), "the pre-existing directory is untouched");

    let _ = std::fs::remove_dir_all(&src_dir);
    let _ = std::fs::remove_dir_all(&dst_dir);
}

#[test]
fn component_import_warns_about_dangling_asset_references() {
    let src_dir = temp_dir("warn_src");
    let dst_dir = temp_dir("warn_dst");
    let src = component_source(&src_dir);
    let mut bundle = export_component_in(&src, Some(&src_dir), "card").unwrap();
    let title = bundle.root.children.iter_mut().find(|w| w.name == "title_label").unwrap();
    let props = title.styles.get_mut("main").unwrap();
    props.insert("bg_image_src".into(), json!("missing_image"));
    props.insert("text_font".into(), json!("ttf:missing_font:18"));
    let picture = bundle.root.children.iter_mut().find(|w| w.name == "picture").unwrap();
    picture.props.insert("src".into(), json!("missing_pic"));

    let mut dst = templates::blank("Target", 480, 320);
    let home = dst.screens[0].id;
    let status = ops::add_widget(&mut dst, home, "label", None).unwrap();
    ops::rename_widget(&mut dst, status, "status_label").unwrap();
    let summary = import_component(&mut dst, &bundle, Some(&dst_dir)).unwrap();
    let joined = summary.warnings.join("\n");
    assert!(
        summary.warnings.iter().any(|w| w.contains("widget `title_label` references missing asset `missing_image`")),
        "{joined}"
    );
    assert!(
        summary.warnings.iter().any(|w| w.contains("widget `title_label` references missing asset `missing_font`")),
        "{joined}"
    );
    assert!(
        summary.warnings.iter().any(|w| w.contains("widget `picture` references missing asset `missing_pic`")),
        "{joined}"
    );

    let _ = std::fs::remove_dir_all(&src_dir);
    let _ = std::fs::remove_dir_all(&dst_dir);
}

#[test]
fn shared_style_blocks_transfer_roundtrip_and_validation() {
    let src_dir = temp_dir("blocks_theme_src");
    let dst_dir = temp_dir("blocks_theme_dst");
    let mut src = theme_source(&src_dir);
    let card_id = src.style("card").unwrap().id;
    let pressed = props(json!({ "bg_color": "#111111" }));
    let checked = props(json!({ "bg_color": "#111111", "text_color": "#F6FF00" }));
    ops::update_style_block(&mut src, card_id, "main:pressed", pressed.clone()).unwrap();
    ops::update_style_block(&mut src, card_id, "main:checked", checked.clone()).unwrap();

    let bundle = export_theme_in(&src, Some(&src_dir), true).unwrap();
    let card = bundle.styles.iter().find(|s| s.name == "card").unwrap();
    assert_eq!(card.blocks["main:pressed"]["bg_color"], "#111111");
    assert_eq!(card.blocks["main:checked"]["text_color"], "#F6FF00");
    let parsed = parse_theme_bundle(&bundle.to_json().unwrap()).unwrap();
    assert_eq!(parsed, bundle);

    let mut dst = templates::blank("dst", 320, 240);
    let summary = import_theme(&mut dst, &bundle, Some(&dst_dir)).unwrap();
    assert_eq!(summary.styles_added, 2);
    assert_eq!(dst.style("card").unwrap().blocks, card.blocks);
    let summary = import_theme(&mut dst, &bundle, Some(&dst_dir)).unwrap();
    assert_eq!((summary.styles_added, summary.styles_reused), (0, 2));

    // same same name and props but different blocks is a conflict, not a reuse
    let mut col = templates::blank("col", 320, 240);
    let cid = ops::add_style(&mut col, "card").unwrap();
    ops::update_style_block(&mut col, cid, "main", card.props.clone()).unwrap();
    ops::update_style_block(&mut col, cid, "main:pressed", props(json!({ "bg_color": "#000000" }))).unwrap();
    let summary = import_theme(&mut col, &bundle, Some(&dst_dir)).unwrap();
    assert!(summary.styles_renamed.iter().any(|r| r.old == "card" && r.new == "card2"), "{:?}", summary.styles_renamed);
    assert_eq!(col.style("card").unwrap().blocks["main:pressed"]["bg_color"], "#000000");
    assert_eq!(col.style("card2").unwrap().blocks["main:checked"]["text_color"], "#F6FF00");

    // invalid selector inside blocks is rejected before changing the project
    let mut bad = bundle.clone();
    bad.styles.iter_mut().find(|s| s.name == "card").unwrap().blocks.insert("nope:checked".into(), pressed.clone());
    let before = col.clone();
    let err = import_theme(&mut col, &bad, Some(&dst_dir)).unwrap_err();
    assert!(err.contains("invalid selector") && err.contains("unknown part"), "{err}");
    assert_eq!(col, before);

    // an alias of `main` inside blocks is rejected before changing the project
    let mut bad_main = bundle.clone();
    bad_main.styles.iter_mut().find(|s| s.name == "card").unwrap().blocks.insert("main:default".into(), pressed.clone());
    let before = col.clone();
    let err = import_theme(&mut col, &bad_main, Some(&dst_dir)).unwrap_err();
    assert!(err.contains("main:default") && err.contains("canonicalises to `main`") && err.contains("blocks"), "{err}");
    assert_eq!(col, before);

    // bundles from older projects without `blocks` still import
    let old_dir = temp_dir("blocks_old_src");
    let old = export_theme_in(&theme_source(&old_dir), Some(&old_dir), true).unwrap();
    assert!(!old.to_json().unwrap().contains("\"blocks\""));
    let mut old_dst = templates::blank("old_dst", 320, 240);
    let summary = import_theme(&mut old_dst, &old, Some(&dst_dir)).unwrap();
    assert_eq!(summary.styles_added, 2);
    assert!(old_dst.style("card").unwrap().blocks.is_empty());

    // component bundles preserve blocks too
    let cdir = temp_dir("blocks_comp_src");
    let cdst_dir = temp_dir("blocks_comp_dst");
    let mut csrc = component_source(&cdir);
    let csid = csrc.style("card").unwrap().id;
    ops::update_style_block(&mut csrc, csid, "main:pressed", pressed.clone()).unwrap();
    let comp = export_component_in(&csrc, Some(&cdir), "card").unwrap();
    assert_eq!(comp.styles[0].blocks["main:pressed"]["bg_color"], "#111111");
    let parsed = parse_component_bundle(&comp.to_json().unwrap()).unwrap();
    assert_eq!(parsed, comp);
    let mut cdst = templates::blank("comp_dst", 480, 320);
    let summary = import_component(&mut cdst, &comp, Some(&cdst_dir)).unwrap();
    assert_eq!(summary.styles_added, 1);
    assert_eq!(cdst.style("card").unwrap().blocks["main:pressed"]["bg_color"], "#111111");

    let mut bad_comp = comp.clone();
    bad_comp.styles[0].blocks.insert("nope:checked".into(), pressed.clone());
    let before = cdst.clone();
    let err = import_component(&mut cdst, &bad_comp, Some(&cdst_dir)).unwrap_err();
    assert!(err.contains("invalid selector") && err.contains("unknown part"), "{err}");
    assert_eq!(cdst, before);

    let mut bad_comp_main = comp.clone();
    bad_comp_main.styles[0].blocks.insert("main:default".into(), pressed);
    let before = cdst.clone();
    let err = import_component(&mut cdst, &bad_comp_main, Some(&cdst_dir)).unwrap_err();
    assert!(err.contains("main:default") && err.contains("canonicalises to `main`"), "{err}");
    assert_eq!(cdst, before);

    let _ = std::fs::remove_dir_all(&src_dir);
    let _ = std::fs::remove_dir_all(&dst_dir);
    let _ = std::fs::remove_dir_all(&old_dir);
    let _ = std::fs::remove_dir_all(&cdir);
    let _ = std::fs::remove_dir_all(&cdst_dir);
}

#[test]
fn shared_style_block_asset_references_rewrite_on_import_conflict() {
    let src_dir = temp_dir("blocks_assets_src");
    let dst_dir = temp_dir("blocks_assets_dst");
    let mut src = theme_source(&src_dir);
    let card_id = src.style("card").unwrap().id;
    let block: Props = serde_json::from_value(json!({ "bg_image_src": "logo", "text_font": "ttf:inter:22" })).unwrap();
    ops::update_style_block(&mut src, card_id, "main:pressed", block).unwrap();
    let bundle = export_theme_in(&src, Some(&src_dir), true).unwrap();

    // the destination already has conflicting `inter` and `logo` assets, so both are renamed
    let mut dst = templates::blank("dst", 320, 240);
    write_asset(&dst_dir, "Inter.ttf", b"old font");
    write_asset(&dst_dir, "logo.png", b"old image");
    let inter_id = dst.alloc_id();
    dst.assets.push(Asset::new(inter_id, "inter", "font", "assets/Inter.ttf", "auto"));
    let logo_id = dst.alloc_id();
    dst.assets.push(Asset::new(logo_id, "logo", "image", "assets/logo.png", "auto"));
    let summary = import_theme(&mut dst, &bundle, Some(&dst_dir)).unwrap();
    assert_eq!(
        summary.assets_renamed,
        vec![OldNew { old: "inter".into(), new: "inter2".into() }, OldNew { old: "logo".into(), new: "logo2".into() }]
    );
    let imported = dst.style("card").unwrap();
    assert_eq!(imported.props["bg_image_src"], "logo2");
    assert_eq!(imported.props["text_font"], "ttf:inter2:20");
    assert_eq!(imported.blocks["main:pressed"]["bg_image_src"], "logo2");
    assert_eq!(imported.blocks["main:pressed"]["text_font"], "ttf:inter2:22");

    let _ = std::fs::remove_dir_all(&src_dir);
    let _ = std::fs::remove_dir_all(&dst_dir);
}

#[test]
fn component_bundle_keeps_the_function_flag() {
    let src_dir = temp_dir("fn_src");
    let dst_dir = temp_dir("fn_dst");
    let mut src = component_source(&src_dir);

    // off: the bundle does not mention it
    let plain = export_component_in(&src, Some(&src_dir), "card").unwrap().to_json().unwrap();
    assert!(!plain.contains("export_function"), "{plain}");

    ops::set_component_function(&mut src, "card", true).unwrap();
    let json = export_component_in(&src, Some(&src_dir), "card").unwrap().to_json().unwrap();
    let bundle = parse_component_bundle(&json).unwrap();
    let mut dst = templates::blank("Target", 480, 320);
    let summary = import_component(&mut dst, &bundle, Some(&dst_dir)).unwrap();
    assert!(dst.component(&summary.component_name).unwrap().export_function);
}
