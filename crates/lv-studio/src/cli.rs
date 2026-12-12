//! Command line interface (everything except the GUI itself).

use std::path::PathBuf;
use std::sync::Arc;

use lvs_core::{codegen, templates, validate, Session};
use lvs_mcp::McpServer;
use lvs_sim::{SceneSpec, Sim};

const HELP: &str = "\
LV Studio — visual UI designer for LVGL

USAGE:
    lv-studio [PROJECT.lvstudio]            open the editor
    lv-studio mcp [PROJECT] [--http PORT]   run the MCP server for AI agents (stdio)
    lv-studio export PROJECT [-o DIR] [--language c|micropython|circuitpython|esphome] [--lvgl-version 9.x]
                                            generate LVGL C code, MicroPython (lv_micropython), CircuitPython or an ESPHome package
    lv-studio render PROJECT [--screen NAME] [--scale N] [-o FILE.png]
    lv-studio validate PROJECT              check a project for problems
    lv-studio new NAME [--size WxH] [--template blank|hello|thermostat|printer] [--board ID] [-o FILE]
    lv-studio starter PROJECT --framework espidf|arduino|micropython|circuitpython [--board ID | --hw FILE.json] [-o PARENT_DIR]
                                            create an ESP-IDF / Arduino project for a board, with the UI exported into it
    lv-studio boards [--hw ID]              list the display boards and parts (or print a board's / microcontroller's hardware description as JSON)

OPTIONS:
    -h, --help       show this help
    -V, --version    show the version
";

fn take_opt(args: &mut Vec<String>, names: &[&str]) -> Option<String> {
    let pos = args.iter().position(|a| names.contains(&a.as_str()))?;
    args.remove(pos);
    if pos < args.len() {
        Some(args.remove(pos))
    } else {
        None
    }
}

fn take_flag(args: &mut Vec<String>, name: &str) -> bool {
    if let Some(p) = args.iter().position(|a| a == name) {
        args.remove(p);
        true
    } else {
        false
    }
}

fn load(path: &str) -> Result<Session, String> {
    Session::open(&PathBuf::from(path))
}

pub fn run(mut args: Vec<String>) -> i32 {
    if take_flag(&mut args, "--help") || take_flag(&mut args, "-h") {
        print!("{HELP}");
        return 0;
    }
    if take_flag(&mut args, "--version") || take_flag(&mut args, "-V") {
        println!("lv-studio {}", env!("CARGO_PKG_VERSION"));
        return 0;
    }
    let cmd = args.first().cloned().unwrap_or_default();
    let result = match cmd.as_str() {
        "mcp" => {
            args.remove(0);
            cmd_mcp(args)
        }
        "export" => {
            args.remove(0);
            cmd_export(args)
        }
        "render" => {
            args.remove(0);
            cmd_render(args)
        }
        "validate" => {
            args.remove(0);
            cmd_validate(args)
        }
        "new" => {
            args.remove(0);
            cmd_new(args)
        }
        "starter" => {
            args.remove(0);
            cmd_starter(args)
        }
        "boards" => {
            args.remove(0);
            cmd_boards(args)
        }
        _ => {
            let path = args.first().map(PathBuf::from);
            return gui(path);
        }
    };
    match result {
        Ok(code) => code,
        Err(e) => {
            eprintln!("error: {e}");
            1
        }
    }
}

fn gui(path: Option<PathBuf>) -> i32 {
    crate::gui::run(path)
}

fn cmd_mcp(mut args: Vec<String>) -> Result<i32, String> {
    let http = take_opt(&mut args, &["--http"]).map(|p| p.parse::<u16>().map_err(|_| "bad port".to_string())).transpose()?;
    let no_autosave = take_flag(&mut args, "--no-autosave");
    let path = args.first().map(PathBuf::from);
    let session = lvs_mcp::session_for(path.as_deref())?;
    let mut server = McpServer::new(session, Sim::current_exe(), || {});
    server.autosave = !no_autosave && path.is_some();
    let server = Arc::new(server);
    if let Some(port) = http {
        let h = lvs_mcp::serve_http(server.clone(), port)?;
        eprintln!("LV Studio MCP server listening on http://127.0.0.1:{}/mcp", h.port);
    }
    eprintln!("LV Studio MCP server ready (stdio){}", path.as_ref().map(|p| format!(", project {}", p.display())).unwrap_or_default());
    lvs_mcp::serve_stdio(&server);
    Ok(0)
}

fn cmd_export(mut args: Vec<String>) -> Result<i32, String> {
    let out = take_opt(&mut args, &["-o", "--out"]);
    let language = take_opt(&mut args, &["--language", "-l"]);
    let lvgl_version = take_opt(&mut args, &["--lvgl-version"]);
    let path = args.first().ok_or("usage: lv-studio export PROJECT [-o DIR] [--language c|micropython|circuitpython|esphome] [--lvgl-version 9.x]")?;
    let mut s = load(path)?;
    if let Some(l) = language {
        if !lvs_core::LANGUAGES.iter().any(|(id, _)| *id == l) {
            return Err(format!("unknown language `{l}`, use one of: {}", lvs_core::LANGUAGES.iter().map(|(id, _)| *id).collect::<Vec<_>>().join(", ")));
        }
        s.project.export.set_language(&l);
    }
    if let Some(v) = lvgl_version {
        let t = lvs_core::compat::Target::parse(&v).ok_or_else(|| format!("unknown LVGL version `{v}`, use one of: {}", lvs_core::compat::SUPPORTED.join(", ")))?;
        s.project.export.lvgl_version = t.label();
    }
    let base = s.project_dir();
    let out_dir = match out {
        Some(o) => PathBuf::from(o),
        None => s.project.export.resolved_dir(Some(&base.clone().unwrap_or_default())).unwrap_or_default(),
    };
    let (files, warnings) = codegen::generate(&s.project, base.as_deref())?;
    let written = codegen::write_files(&files, &out_dir)?;
    for w in warnings {
        eprintln!("warning: {w}");
    }
    println!("wrote {} files to {}", written.len(), out_dir.display());
    Ok(0)
}

fn cmd_render(mut args: Vec<String>) -> Result<i32, String> {
    let out = take_opt(&mut args, &["-o", "--out"]);
    let screen = take_opt(&mut args, &["--screen"]);
    let scale: u32 = take_opt(&mut args, &["--scale"]).and_then(|s| s.parse().ok()).unwrap_or(1);
    let path = args.first().ok_or("usage: lv-studio render PROJECT [--screen NAME] [-o FILE]")?;
    let s = load(path)?;
    let p = &s.project;
    let screens: Vec<_> = match &screen {
        Some(n) => vec![p.screen_by_name(n).ok_or_else(|| format!("no screen named `{n}`"))?],
        None => p.screens.iter().collect(),
    };
    let sim = Sim::current_exe();
    for sc in screens {
        let spec = SceneSpec::from_project(p, s.project_dir().as_deref(), Some(sc.id), false);
        let frame = sim.render(spec)?;
        let name = match (&out, screen.is_some()) {
            (Some(o), true) => PathBuf::from(o),
            (Some(o), false) => PathBuf::from(o).join(format!("{}.png", sc.name)),
            (None, _) => PathBuf::from(format!("{}.png", sc.name)),
        };
        if let (Some(o), false) = (&out, screen.is_some()) {
            std::fs::create_dir_all(o).map_err(|e| e.to_string())?;
        }
        let mut f = frame;
        if scale > 1 {
            if let Some(img) = image::RgbaImage::from_raw(f.info.width, f.info.height, f.rgba.clone()) {
                let big = image::imageops::resize(&img, f.info.width * scale, f.info.height * scale, image::imageops::FilterType::Nearest);
                f.info.width *= scale;
                f.info.height *= scale;
                f.rgba = big.into_raw();
            }
        }
        std::fs::write(&name, f.to_png()).map_err(|e| format!("{}: {e}", name.display()))?;
        println!("rendered {} -> {}", sc.name, name.display());
    }
    Ok(0)
}

fn cmd_validate(args: Vec<String>) -> Result<i32, String> {
    let path = args.first().ok_or("usage: lv-studio validate PROJECT")?;
    let s = load(path)?;
    let issues = validate::validate(&s.project);
    for i in &issues {
        println!("{:?}: {}", i.level, i.message);
    }
    let errors = issues.iter().filter(|i| i.level == validate::Level::Error).count();
    println!("{} issue(s), {} error(s)", issues.len(), errors);
    Ok(if errors > 0 { 2 } else { 0 })
}

fn cmd_new(mut args: Vec<String>) -> Result<i32, String> {
    let out = take_opt(&mut args, &["-o", "--out"]);
    let size = take_opt(&mut args, &["--size"]);
    let template = take_opt(&mut args, &["--template"]).unwrap_or_else(|| "blank".into());
    let name = args.first().ok_or("usage: lv-studio new NAME")?.clone();
    let (w, h) = size
        .as_deref()
        .and_then(|s| s.split_once('x'))
        .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
        .unwrap_or((480, 320));
    let board = take_opt(&mut args, &["--board"]);
    let mut p = match template.as_str() {
        "thermostat" => {
            let mut p = templates::thermostat();
            p.name = name.clone();
            p
        }
        "printer" => {
            let mut p = templates::printer();
            p.name = name.clone();
            p
        }
        "hello" => templates::hello(&name, w, h),
        _ => templates::blank(&name, w, h),
    };
    if let Some(id) = board {
        let b = lvs_core::boards::board(&id).ok_or_else(|| format!("unknown board `{id}` (see `lv-studio boards`)"))?;
        lvs_core::boards::apply_board(&mut p, b, &lvs_core::boards::Choices::for_board(b));
    }
    let path = PathBuf::from(out.unwrap_or_else(|| format!("{}.lvstudio", name.to_lowercase().replace(' ', "_"))));
    std::fs::write(&path, p.to_json()).map_err(|e| e.to_string())?;
    println!("created {}", path.display());
    Ok(0)
}

fn cmd_boards(mut args: Vec<String>) -> Result<i32, String> {
    // `boards --hw ID` prints a board's hardware description as JSON: the starting point for a custom `--hw FILE`
    if let Some(id) = take_opt(&mut args, &["--hw"]) {
        // a catalog board's description, or the default description of a microcontroller
        let hw = match lvs_core::boards::board(&id) {
            Some(b) => (b.hardware.ok_or_else(|| format!("{} has no hardware description", b.name))?)(),
            None => lvs_core::hw::default_hw(&id).ok_or_else(|| format!("unknown board or microcontroller `{id}`"))?,
        };
        println!("{}", serde_json::to_string_pretty(&hw).map_err(|e| e.to_string())?);
        return Ok(0);
    }
    for v in lvs_core::boards::VENDORS {
        for b in lvs_core::boards::boards_of(v.id) {
            let fws: Vec<&str> = b.hardware.map(|h| lvs_core::board_project::available(&h())).unwrap_or_default().iter().map(|f| f.label()).collect();
            let size = if b.custom_size { "any size".to_string() } else { format!("{}x{}", b.width, b.height) };
            println!("{:<30} {:<10} {:<10} {}  [{}]", b.id, v.name, size, b.name, if fws.is_empty() { "no starter project".to_string() } else { fws.join(", ") });
        }
    }
    println!("\nmicrocontrollers: {}", lvs_core::hw::MCUS.iter().map(|m| m.id).collect::<Vec<_>>().join(", "));
    println!("display drivers:  {}", lvs_core::hw::DISPLAY_DRIVERS.iter().map(|d| d.id).collect::<Vec<_>>().join(", "));
    println!("touch drivers:    {}", lvs_core::hw::TOUCH_DRIVERS.iter().map(|d| d.id).collect::<Vec<_>>().join(", "));
    Ok(0)
}

fn cmd_starter(mut args: Vec<String>) -> Result<i32, String> {
    use lvs_core::hw::Framework;
    let usage = "usage: lv-studio starter PROJECT --framework espidf|arduino|micropython|circuitpython [--board ID | --hw FILE.json] [-o PARENT_DIR]";
    let fw = take_opt(&mut args, &["--framework", "-f"]).and_then(|f| Framework::from_id(&f)).ok_or(usage)?;
    let parent = PathBuf::from(take_opt(&mut args, &["-o", "--out"]).unwrap_or_else(|| ".".into()));
    let board_id = take_opt(&mut args, &["--board"]).unwrap_or_default();
    let hw_file = take_opt(&mut args, &["--hw"]);
    let path = args.first().ok_or(usage)?;
    let mut s = load(path)?;
    let target = if let Some(f) = hw_file {
        let hw: lvs_core::hw::Hw = serde_json::from_str(&std::fs::read_to_string(&f).map_err(|e| format!("{f}: {e}"))?).map_err(|e| format!("{f}: {e}"))?;
        lvs_core::board_project::sync_size(&mut s.project, &hw);
        s.project.display.hw = Some(hw.clone());
        lvs_core::board_project::Target { hw, board_id: String::new(), name: if s.project.display.device.is_empty() { "Custom hardware".into() } else { s.project.display.device.clone() }, notes: String::new() }
    } else {
        let id = if board_id.is_empty() && s.project.display.board.is_empty() { lvs_core::boards::with_templates().next().map(|b| b.id.to_string()).unwrap_or_default() } else { board_id };
        lvs_core::board_project::target(&id, &s.project.display).ok_or_else(|| format!("no hardware description: pass --board ID (see `lv-studio boards`) or --hw FILE.json"))?
    };
    lvs_core::board_project::supported(&target.hw, fw).map_err(|e| format!("no {} starter project for {}: {e}", fw.label(), target.name))?;
    let c = lvs_core::board_project::create_on_disk(&mut s, &target, fw, &parent)?;
    println!("created {} project in {} ({} files + {} UI files in {})", fw.label(), c.dir.display(), c.template_files, c.ui_files, c.ui_dir.display());
    for w in &c.warnings {
        eprintln!("warning: {w}");
    }
    Ok(0)
}
