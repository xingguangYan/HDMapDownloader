//! HD 高清地图下载器 v4.3 —— 桌面端入口
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod adm;
mod ai;
mod app;
mod donate;
mod download;
mod export;
mod geo;
mod i18n;
mod mapview;
mod sources;
mod stac;
mod ui;
mod vecfmt;

use eframe::egui;

// 内嵌中文字体（Noto Sans SC, SIL OFL）：不依赖系统是否安装字体，任何机器都不乱码
pub const CJK_FONT: &[u8] = include_bytes!("../assets/cjk.otf");

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();

    // 1) 内嵌 OFL 中文字体置顶（SIL OFL，任何系统都不乱码）
    fonts.font_data.insert(
        "cjk".into(),
        egui::FontData::from_owned(CJK_FONT.to_vec()).into(),
    );
    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        fonts.families.entry(family).or_default().insert(0, "cjk".into());
    }

    // 2) 系统字体作为额外回退（雅黑/黑体/ macOS PingFang / Linux Noto CJK）
    let candidates = [
        "C:/Windows/Fonts/msyh.ttc",
        "C:/Windows/Fonts/simhei.ttf",
        "C:/Windows/Fonts/NotoSansSC-Regular.ttf",
        "C:/Windows/Fonts/NotoSansSC-VF.ttf",
        "/System/Library/Fonts/PingFang.ttc",
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    ];
    for path in candidates {
        let p = std::path::Path::new(path);
        if !p.exists() {
            continue;
        }
        if let Ok(data) = std::fs::read(p) {
            if data.is_empty() {
                continue;
            }
            fonts.font_data.insert("cjk_sys".into(), egui::FontData::from_owned(data).into());
            for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
                fonts.families.entry(family).or_default().push("cjk_sys".into());
            }
            break;
        }
    }

    ctx.set_fonts(fonts);
}

struct MapDl {
    app: app::App,
}

impl eframe::App for MapDl {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.app.tick_events();
        self.app.frames += 1;
        ui::ui(&mut self.app, ctx);
    }
}

fn main() -> eframe::Result<()> {
    let cache = std::path::PathBuf::from("hdmap_cache");
    let _ = std::fs::create_dir_all(&cache);

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 820.0])
            .with_min_inner_size([960.0, 640.0]),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };

    eframe::run_native(
        "HD 高清地图下载器 v4.1",
        options,
        Box::new(move |cc| {
            install_fonts(&cc.egui_ctx);
            Ok(Box::new(MapDl { app: app::App::new(cache) }))
        }),
    )
}
