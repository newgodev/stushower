#![windows_subsystem = "windows"]

mod model;
mod telemetry;
mod ui;
mod win_util;

use crate::model::{merge_data, MergedData};
use crate::telemetry::TelemetryEngine;
use crate::ui::{StatsApp, WIN_W};
use crate::win_util::{acquire_single_instance, load_pos};
use std::env;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn make_app_icon() -> egui::IconData {
    let size = 64usize;
    let mut rgba = vec![0u8; size * size * 4];
    let set_px = |buf: &mut [u8], x: usize, y: usize, col: [u8; 4]| {
        if x < size && y < size {
            let idx = (y * size + x) * 4;
            buf[idx..idx + 4].copy_from_slice(&col);
        }
    };
    let bg = [0x26, 0x26, 0x24, 0xff];
    let accent = [0xd9, 0x77, 0x57, 0xff];
    for y in 0..size {
        for x in 0..size {
            let border = x < 3 || x >= size - 3 || y < 3 || y >= size - 3;
            set_px(&mut rgba, x, y, if border { accent } else { bg });
        }
    }
    let bars = [18usize, 30, 24, 42, 35];
    for (i, &h) in bars.iter().enumerate() {
        let x0 = 11 + i * 9;
        for x in x0..(x0 + 6) {
            for y in (53 - h)..53 {
                set_px(&mut rgba, x, y, accent);
            }
        }
    }
    egui::IconData {
        rgba,
        width: size as u32,
        height: size as u32,
    }
}

fn main() {
    let _guard = match acquire_single_instance("STUSHOWER_BOARD") {
        Some(g) => g,
        None => return,
    };

    let args: Vec<String> = env::args().collect();
    let mut parent_pid: Option<u32> = None;
    let mut dir_override: Option<PathBuf> = None;
    let mut i = 1;
    while i + 1 < args.len() {
        match args[i].as_str() {
            "--parent-pid" => parent_pid = args[i + 1].parse::<u32>().ok(),
            "--dir" => dir_override = Some(PathBuf::from(&args[i + 1])),
            _ => {}
        }
        i += 2;
    }

    let base_dir = dir_override.unwrap_or_else(|| {
        env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            .unwrap_or_else(|| PathBuf::from("."))
    });

    // Fast initial load before first paint (<5ms!)
    let mut engine = TelemetryEngine::new(base_dir.clone());
    let init_base = engine.load_base_data();
    let init_local = engine.collect_local(false);
    let init_merged = merge_data(init_base.as_ref(), Some(&init_local));
    let shared: Arc<Mutex<MergedData>> = Arc::new(Mutex::new(init_merged));

    // Background 1:1 telemetry + data.js watcher thread
    let shared_bg = Arc::clone(&shared);
    std::thread::spawn(move || loop {
        let b = engine.load_base_data();
        let l = engine.collect_local(true);
        let merged = merge_data(b.as_ref(), Some(&l));
        if let Ok(mut g) = shared_bg.lock() {
            *g = merged;
        }
        std::thread::sleep(Duration::from_secs(1));
    });

    let (px, py) = load_pos(&base_dir, WIN_W);
    let viewport = egui::ViewportBuilder::default()
        .with_title("stushower")
        .with_inner_size([WIN_W, 600.0])
        .with_min_inner_size([WIN_W, 32.0])
        .with_position([px, py])
        .with_decorations(false)
        .with_transparent(true)
        .with_resizable(false)
        .with_icon(Arc::new(make_app_icon()));

    let options = eframe::NativeOptions {
        viewport,
        vsync: true,
        multisampling: 4,
        ..Default::default()
    };

    let dir_clone = base_dir.clone();
    let _ = eframe::run_native(
        "stushower",
        options,
        Box::new(move |cc| Ok(Box::new(StatsApp::new(cc, dir_clone, shared, parent_pid)))),
    );
}
