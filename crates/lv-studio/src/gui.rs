use eframe::egui;

/// Procedural application icon: an amber tile with a dark "display" and a gauge arc.
fn icon() -> egui::IconData {
    let n = 128usize;
    let mut rgba = vec![0u8; n * n * 4];
    let amber = (0xE9u8, 0xA4u8, 0x3Cu8);
    let dark = (0x16u8, 0x17u8, 0x19u8);
    let rr = |x: f32, y: f32, half: f32, r: f32| -> f32 {
        // signed distance to a rounded square centred at the origin
        let (qx, qy) = (x.abs() - (half - r), y.abs() - (half - r));
        (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r
    };
    for py in 0..n {
        for px in 0..n {
            let (x, y) = (px as f32 - 63.5, py as f32 - 63.5);
            let cover = |d: f32| (0.5 - d).clamp(0.0, 1.0);
            let outer = cover(rr(x, y, 60.0, 22.0));
            let inner = cover(rr(x, y, 44.0, 10.0));
            // gauge arc inside the screen
            let (ax, ay) = (x, y + 2.0);
            let dist = (ax * ax + ay * ay).sqrt();
            let ang = ay.atan2(ax).to_degrees();
            let on_ring = cover((dist - 24.0).abs() - 5.0);
            let in_sweep = if (-210.0..=30.0).contains(&ang) || ang > 150.0 { 1.0 } else { 0.0 };
            let in_sweep = if ang > 30.0 && ang < 150.0 { 0.0 } else { in_sweep };
            let arc = on_ring * in_sweep * inner;
            let dot = cover(((x - 18.0).powi(2) + (y + 20.0).powi(2)).sqrt() - 6.5) * inner;
            let (mut r, mut g, mut b) = (amber.0 as f32, amber.1 as f32, amber.2 as f32);
            let mix = |a: f32, c: f32, t: f32| a + (c - a) * t;
            r = mix(r, dark.0 as f32, inner);
            g = mix(g, dark.1 as f32, inner);
            b = mix(b, dark.2 as f32, inner);
            let t = (arc + dot).min(1.0);
            r = mix(r, amber.0 as f32, t);
            g = mix(g, amber.1 as f32, t);
            b = mix(b, amber.2 as f32, t);
            let i = (py * n + px) * 4;
            rgba[i] = r as u8;
            rgba[i + 1] = g as u8;
            rgba[i + 2] = b as u8;
            rgba[i + 3] = (outer * 255.0) as u8;
        }
    }
    egui::IconData { rgba, width: n as u32, height: n as u32 }
}

pub fn run(path: Option<std::path::PathBuf>) -> i32 {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1560.0, 940.0])
            .with_min_inner_size([1000.0, 640.0])
            .with_title("LV Studio")
            .with_app_id("lv-studio")
            .with_icon(std::sync::Arc::new(icon())),
        ..Default::default()
    };
    crate::crash::start();
    let r = eframe::run_native("LV Studio", options, Box::new(move |cc| Ok(Box::new(crate::app::App::new(cc, path.clone())))));
    let code = match r {
        Ok(_) => 0,
        Err(e) => {
            eprintln!("error: {e}");
            crate::crash::report_error(&format!("the editor window could not run: {e}"));
            1
        }
    };
    crate::crash::finish();
    code
}
