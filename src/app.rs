//! 应用状态、瓦片纹理管理、下载调度、AI/矢量/影像检索（v4.1）
use crate::ai::{self, AiEvent, AiMsg};
use crate::adm::{self, AdmFeature};
use crate::download::{self, DlEvent, TileJob};
use crate::geo::LngLat;
use crate::i18n::Lang;
use crate::mapview::MapView;
use crate::sources::{self, CustomSource, SourceEntry, SourceKind};
use crate::stac::{self, Scene, SearchResult, SearchParams};
use crate::vecfmt::VFmt;
use crossbeam_channel::Receiver;
use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub enum BandEvent {
    Progress(usize, usize),
    Done(Result<Vec<PathBuf>, String>),
}

#[derive(Clone)]
pub struct DcItem {
    pub platform: &'static str,
    pub title: String,
    pub url: String,
    pub meta: String,
}

pub enum DcResult {
    Items(Vec<DcItem>),
    Err(String),
}

#[derive(Clone)]
pub struct VecLevel {
    pub label: String,
    pub name: String,
    pub kind: String,
    pub prov: String,
    pub city: String,
}

pub enum VecMsg {
    Located(String, Vec<VecLevel>),
    Saved(String, Vec<crate::adm::AdmFeature>),
    Err(String),
}

pub struct Progress {
    pub running: bool,
    pub total: usize,
    pub ok: usize,
    pub failed: usize,
    pub skipped: usize,
    pub log: Vec<String>,
}

impl Default for Progress {
    fn default() -> Self {
        Self { running: false, total: 0, ok: 0, failed: 0, skipped: 0, log: Vec::new() }
    }
}

#[derive(serde::Serialize, serde::Deserialize, Default, Clone)]
pub struct Config {
    #[serde(default)]
    pub lang_en: bool,
    #[serde(default)]
    pub ai_base: String,
    #[serde(default)]
    pub ai_key: String,
    #[serde(default)]
    pub ai_model: String,
}

/// v4.3 栅格导出格式
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RasterFmt {
    Zip,
    Png,
    Jpg,
    Tif,
}

pub struct App {
    pub sources: Vec<SourceEntry>,
    pub custom: Vec<CustomSource>,
    pub active_source: String,
    pub api_key: String,
    /// 时间序列源的影像日期，如 2024-06-01
    pub date: String,

    pub lang: Lang,
    /// 0 关闭 1 框选 2 多边形 3 点选
    pub tool: u8,
    pub select_mode: bool, // 兼容：tool==1
    pub sel_bounds: Option<(LngLat, LngLat)>,
    drag_start: Option<egui::Pos2>,
    pub poly_pts: Vec<LngLat>,

    pub min_zoom_dl: u8,
    pub max_zoom_dl: u8,

    pub view: MapView,
    pub cache_root: PathBuf,

    pub textures: BTreeMap<String, egui::TextureHandle>,
    fetching: HashSet<(u8, i32, i32)>,

    pub progress: Progress,
    pub events_rx: Option<Receiver<DlEvent>>,
    cancel: Option<Arc<AtomicBool>>,
    pub status: String,

    pub last_zip: Option<String>,

    // ---- v4.3: 下载格式选择 ----
    pub vfmt: VFmt,
    pub rfmt: RasterFmt,

    pub show_alipay: bool,
    pub alipay_texture: Option<egui::TextureHandle>,
    pub frames: u32,

    // ---- 行政矢量 ----
    pub adm_kw: String,
    pub adm_loading: bool,
    pub adm_polys: Vec<AdmFeature>,
    pub adm_cur: Option<usize>,
    adm_rx: Option<Receiver<Result<Vec<AdmFeature>, String>>>,

    // ---- STAC 影像 ----
    pub sc_collection: String,
    pub sc_date_from: String,
    pub sc_date_to: String,
    pub sc_cloud: i32,
    pub time_modal: bool,
    pub sc_loading: bool,
    pub scenes: Vec<Scene>,
    pub matched: u64,
    pub sc_page: u32,
    pub scenes_follow: bool, // 检索后定位到结果范围
    sc_rx: Option<Receiver<Result<SearchResult, String>>>,
    pub scene_sel_bands: Vec<Vec<String>>,
    pub band_dl_status: String,
    band_rx: Option<Receiver<BandEvent>>,

    // ---- AI ----
    pub ai_base: String,
    pub ai_key: String,
    pub ai_model: String,
    pub ai_input: String,
    pub ai_log: Vec<AiMsg>,
    ai_rx: Option<Receiver<AiEvent>>,
    pub ai_busy: bool,

    // ---- 自定义源 ----
    pub cs_open: bool,
    pub cs_name: String,
    pub cs_url: String,
    pub cs_max: u8,
    pub cs_key: String,

    // ---- v4.1: 模式 / 全部清除 / 数据中心 / GEE ----
    /// 0 影像模式（点矢量=设范围） 1 矢量模式（点矢量=选中下载）
    pub rg_mode: u8,
    pub dc_kw: String,
    pub dc_loading: bool,
    pub dc_items: Vec<DcItem>,
    pub dc_status: String,
    dc_rx: Option<Receiver<DcResult>>,
    pub gee_kw: String,

    // ---- v4.2: 矢量点选下载 / 使用说明 ----
    pub vec_open: bool,
    pub vec_busy: bool,
    pub vec_loc: String,
    pub vec_levels: Vec<VecLevel>,
    pub vec_status: String,
    vec_rx2: Option<Receiver<VecMsg>>,
    pub help_open: bool,
}

impl App {
    pub fn new(cache_root: PathBuf) -> Self {
        let sources = sources::catalog();
        let active = sources
            .iter()
            .find(|s| !s.requires_key && s.kind != SourceKind::Portal)
            .map(|s| s.id.to_string())
            .unwrap_or_default();
        let cfg: Config = std::fs::read(cache_root.join("config.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let lang = if cfg.lang_en { Lang::En } else { Lang::Zh };
        let custom: Vec<CustomSource> = std::fs::read(cache_root.join("custom.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Self {
            sources,
            active_source: active,
            api_key: String::new(),
            date: "2024-06-01".to_string(),
            lang,
            tool: 0,
            select_mode: false,
            sel_bounds: None,
            drag_start: None,
            poly_pts: Vec::new(),
            min_zoom_dl: 10,
            max_zoom_dl: 12,
            view: MapView { center: LngLat::new(116.4, 39.9), zoom: 6 },
            cache_root: cache_root.clone(),
            textures: BTreeMap::new(),
            fetching: HashSet::new(),
            progress: Progress::default(),
            events_rx: None,
            cancel: None,
            status: "就绪。选择工具（框选/多边形/点选）划定区域，或用行政矢量 / AI 帮你选。".to_string(),
            last_zip: None,
            vfmt: VFmt::GeoJson,
            rfmt: RasterFmt::Zip,
            show_alipay: false,
            alipay_texture: None,
            frames: 0,
            adm_kw: String::new(),
            adm_loading: false,
            adm_polys: Vec::new(),
            adm_cur: None,
            adm_rx: None,
            sc_collection: "sentinel-2-l2a".to_string(),
            sc_date_from: "2024-06-01".to_string(),
            sc_date_to: "2024-06-30".to_string(),
            sc_cloud: 20,
            time_modal: false,
            sc_loading: false,
            scenes: Vec::new(),
            matched: 0,
            sc_page: 1,
            scenes_follow: false,
            sc_rx: None,
            scene_sel_bands: Vec::new(),
            band_dl_status: String::new(),
            band_rx: None,
            ai_base: if cfg.ai_base.is_empty() { "https://api.openai.com/v1".into() } else { cfg.ai_base },
            ai_key: cfg.ai_key,
            ai_model: if cfg.ai_model.is_empty() { "gpt-4o-mini".into() } else { cfg.ai_model },
            ai_input: String::new(),
            ai_log: vec![AiMsg { role: "sys".into(), text: "填入兼容 OpenAI 的 Base URL / Key / 模型，Key 仅保存在本机。".into() }],
            ai_rx: None,
            ai_busy: false,
            cs_open: false,
            cs_name: String::new(),
            cs_url: String::new(),
            cs_max: 18,
            cs_key: String::new(),
            custom,
            rg_mode: 0,
            dc_kw: String::new(),
            dc_loading: false,
            dc_items: Vec::new(),
            dc_status: String::new(),
            dc_rx: None,
            gee_kw: String::new(),
            vec_open: false,
            vec_busy: false,
            vec_loc: String::new(),
            vec_levels: Vec::new(),
            vec_status: String::new(),
            vec_rx2: None,
            help_open: false,
        }
    }

    pub fn tr(&self, zh: &str, en: &str) -> String {
        crate::i18n::t(&self.lang, zh, en).to_string()
    }

    pub fn save_config(&self) {
        let cfg = Config {
            lang_en: matches!(self.lang, Lang::En),
            ai_base: self.ai_base.clone(),
            ai_key: self.ai_key.clone(),
            ai_model: self.ai_model.clone(),
        };
        let _ = std::fs::write(self.cache_root.join("config.json"), serde_json::to_vec_pretty(&cfg).unwrap_or_default());
        let _ = std::fs::write(self.cache_root.join("custom.json"), serde_json::to_vec_pretty(&self.custom).unwrap_or_default());
    }

    // ---------- 活动源（静态目录或自定义） ----------
    pub fn active(&self) -> Option<&SourceEntry> {
        self.sources.iter().find(|s| s.id == self.active_source)
    }
    pub fn active_custom(&self) -> Option<&CustomSource> {
        self.custom.iter().find(|s| s.id == self.active_source)
    }
    pub fn active_name(&self) -> String {
        if let Some(c) = self.active_custom() {
            return c.name.clone();
        }
        self.active().map(|s| s.name.to_string()).unwrap_or_else(|| "(未选择)".into())
    }
    pub fn active_max_zoom(&self) -> u8 {
        if let Some(c) = self.active_custom() {
            return c.max_zoom;
        }
        self.active().map(|s| s.max_zoom).unwrap_or(19)
    }
    pub fn active_needs_key(&self) -> bool {
        if let Some(c) = self.active_custom() {
            return c.requires_key;
        }
        self.active().map(|s| s.requires_key).unwrap_or(false)
    }
    pub fn active_kind(&self) -> SourceKind {
        if self.active_custom().is_some() {
            return SourceKind::Xyz;
        }
        self.active().map(|s| s.kind).unwrap_or(SourceKind::Xyz)
    }
    pub fn tile_url_for(&self, z: u8, x: i32, y: i32) -> String {
        let key = self.api_key.trim().to_string();
        let date = self.date.trim().to_string();
        if let Some(c) = self.active_custom() {
            return c.tile_url(z, x, y, &key);
        }
        if let Some(s) = self.active() {
            return s.tile_url(z, x, y, &key, &date);
        }
        String::new()
    }

    pub fn estimate(&self) -> usize {
        let Some((min, max)) = self.sel_bounds else { return 0 };
        let max_z = self.effective_max_zoom();
        let mut total = 0usize;
        for z in self.min_zoom_dl..=max_z {
            let (x0, y0, x1, y1) = download::tiles_in_rect(min.lng, min.lat, max.lng, max.lat, z);
            let cols = (x1 - x0 + 1).max(0) as usize;
            let rows = (y1 - y0 + 1).max(0) as usize;
            total = total.saturating_add(cols.saturating_mul(rows));
        }
        total
    }
    fn effective_max_zoom(&self) -> u8 {
        self.max_zoom_dl.min(self.active_max_zoom().max(1))
    }

    pub fn build_jobs(&self) -> Vec<TileJob> {
        let Some((min, max)) = self.sel_bounds else { return vec![] };
        let max_z = self.effective_max_zoom();
        let mut jobs = Vec::new();
        for z in self.min_zoom_dl..=max_z {
            let (x0, y0, x1, y1) = download::tiles_in_rect(min.lng, min.lat, max.lng, max.lat, z);
            for y in y0..=y1 {
                for x in x0..=x1 {
                    jobs.push(TileJob { z, x, y, url: self.tile_url_for(z, x, y) });
                }
            }
        }
        jobs
    }

    pub fn start_download(&mut self, ctx: &egui::Context) {
        if self.progress.running {
            return;
        }
        if self.active().is_none() && self.active_custom().is_none() {
            self.status = self.tr("未选择数据源", "No source selected");
            return;
        }
        if self.active_kind() == SourceKind::Portal {
            self.status = self.tr("「数据门户」请在左侧打开主页注册，无法直接下载瓦片", "Portal source: open its homepage to register");
            return;
        }
        if self.active_needs_key() && self.api_key.trim().is_empty() {
            self.status = self.tr("该数据源需要密钥，请在左侧填入 tk / API Key", "This source needs a key; fill it in the left panel");
            return;
        }
        if self.sel_bounds.is_none() {
            self.status = self.tr("请先用框选/多边形/点选或行政矢量划定区域", "Select a region first (box/polygon/point/admin vector)");
            return;
        }
        let jobs = self.build_jobs();
        let total = jobs.len();
        if jobs.is_empty() {
            self.status = self.tr("没有可下载的瓦片（检查选区与缩放范围）", "No tiles to download (check region/zoom)");
            return;
        }
        let (tx, rx) = crossbeam_channel::unbounded();
        self.events_rx = Some(rx);
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel = Some(cancel.clone());
        let root = self.cache_root.clone();
        let layer = self.active_source.clone();
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            download::run_batch(jobs, root, layer, download::DEFAULT_CONCURRENCY, download::DEFAULT_TIMEOUT_SECS, download::DEFAULT_RETRIES, true, cancel, tx);
            ctx2.request_repaint();
        });
        self.progress = Progress { running: true, total, ..Progress::default() };
        self.status = format!("{}：{} {}", self.tr("开始下载", "Downloading"), total, self.tr("块瓦片", "tiles"));
    }

    pub fn cancel_download(&mut self) {
        if let Some(c) = self.cancel.take() {
            c.store(true, Ordering::Relaxed);
            self.status = self.tr("已请求取消", "Cancel requested");
        }
    }

    // ---------- 事件泵 ----------
    pub fn tick_events(&mut self) {
        let Some(rx) = self.events_rx.take() else { return };
        let mut keep = true;
        while let Ok(ev) = rx.try_recv() {
            match ev {
                DlEvent::Started { total, skipped } => {
                    self.progress.total = total;
                    self.progress.skipped = skipped;
                    self.push_log(format!("{} {} {}", self.tr("开始", "start"), total, self.tr("块", "tiles")));
                }
                DlEvent::Done { z, x, y, .. } => {
                    self.progress.ok += 1;
                    self.push_log(format!("OK z{}/{}/{}", z, x, y));
                }
                DlEvent::Failed { z, x, y, reason } => {
                    self.progress.failed += 1;
                    self.push_log(format!("FAIL z{}/{}/{}: {}", z, x, y, reason));
                }
                DlEvent::Finished { ok, failed, skipped } => {
                    self.progress.running = false;
                    self.progress.ok = ok;
                    self.progress.failed = failed;
                    self.progress.skipped = skipped;
                    self.status = format!("{}：{} {} {} {} {}", self.tr("下载完成", "Done"),
                        self.tr("成功", "ok"), ok, self.tr("失败", "failed"), failed, self.tr("跳过", "skipped"));
                    keep = false;
                    self.cancel = None;
                    self.push_log("—— 结束 ——".into());
                }
            }
        }
        if keep {
            self.events_rx = Some(rx);
        }
        self.tick_adm();
        self.tick_stac();
self.tick_dc();
        self.tick_vec();
        self.tick_band();
        self.tick_ai();
    }

    fn push_log(&mut self, s: String) {
        if self.progress.log.len() < 300 {
            self.progress.log.push(s);
        }
    }

    /// v4.3 按所选栅格格式导出：ZIP 瓦片包 / 合并 PNG / JPEG / GeoTIFF（带地理参考）
    pub fn export_out(&self) -> Result<PathBuf, String> {
        let dir = PathBuf::from("exports");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        match self.rfmt {
            RasterFmt::Zip => {
                let fname = format!("HDMap_{}_z{}-{}.zip", self.active_source, self.min_zoom_dl, self.effective_max_zoom());
                let out = dir.join(fname);
                let _n = crate::export::zip_tiles(&self.cache_root, &self.active_source, &out)?;
                Ok(out)
            }
            RasterFmt::Png | RasterFmt::Jpg | RasterFmt::Tif => {
                let (z, x0, y0, x1, y1) = self.merged_range()?;
                let img = crate::export::merge_tiles(&self.cache_root, &self.active_source, z, x0, y0, x1, y1)?;
                let (w, h) = img.dimensions();
                let ext = match self.rfmt {
                    RasterFmt::Png => "png",
                    RasterFmt::Jpg => "jpg",
                    _ => "tif",
                };
                let path = dir.join(format!("HDMap_{}_z{}.{}", self.active_source, z, ext));
                match self.rfmt {
                    RasterFmt::Tif => {
                        let n2 = 2f64.powi(z as i32);
                        let west = x0 as f64 / n2 * 360.0 - 180.0;
                        let north = 180.0
                            - (360.0 * (std::f64::consts::PI * (1.0 - 2.0 * y0 as f64 / n2)).exp().atan())
                            / std::f64::consts::PI;
                        let dx = 360.0 / (n2 * 256.0);
                        let bytes = crate::export::encode_geotiff(img.as_raw(), w, h, west, north, dx)?;
                        std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
                    }
                    _ => {
                        img.save(&path).map_err(|e| e.to_string())?;
                    }
                }
                Ok(path)
            }
        }
    }

    /// 合并导出所用的缩放级别与瓦片范围（上限 576 块 / 6144px 边）
    fn merged_range(&self) -> Result<(u8, i32, i32, i32, i32), String> {
        let Some((min, max)) = self.sel_bounds else {
            return Err(self.tr("请先划定下载区域", "Select a region first").into());
        };
        let w = min.lng.min(max.lng);
        let s = min.lat.min(max.lat);
        let e = min.lng.max(max.lng);
        let n = min.lat.max(max.lat);
        let maxz = self.effective_max_zoom();
        let minz = self.min_zoom_dl.min(maxz);
        let mut z = maxz;
        while z > minz {
            let (x0, y0, x1, y1) = download::tiles_in_rect(w, s, e, n, z);
            let cols = (x1 - x0 + 1).max(1);
            let rows = (y1 - y0 + 1).max(1);
            if (cols * rows) as i64 <= 576 && cols * 256 <= 6144 && rows * 256 <= 6144 {
                break;
            }
            z -= 1;
        }
        let (x0, y0, x1, y1) = download::tiles_in_rect(w, s, e, n, z);
        Ok((z, x0, y0, x1, y1))
    }

    /// 从磁盘缓存取某块瓦片的纹理（没有就返回 None，由后台抓取补上）
    pub fn get_tile_texture(&mut self, ctx: &egui::Context, z: u8, x: i32, y: i32) -> Option<egui::TextureHandle> {
        let key = format!("{}_{}_{}_{}", self.active_source, z, x, y);
        if let Some(t) = self.textures.get(&key) {
            return Some(t.clone());
        }
        let path = download::tile_path(&self.cache_root, &self.active_source, z, x, y);
        let Ok(bytes) = std::fs::read(&path) else { return None };
        let Ok(img) = image::load_from_memory(&bytes) else { return None };
        let rgba = img.to_rgba8();
        let (w, h) = rgba.dimensions();
        let ci = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], rgba.as_raw());
        let tex = ctx.load_texture(key.clone(), ci, egui::TextureOptions::LINEAR);
        self.textures.insert(key, tex.clone());
        Some(tex)
    }

    /// 为可见但尚未下载的瓦片启动后台抓取（每帧最多 8 个）
    pub fn fetch_visible(&mut self, ctx: &egui::Context, rect: &egui::Rect) {
        if self.active().is_none() && self.active_custom().is_none() {
            return;
        }
        if self.active_kind() == SourceKind::Portal {
            return;
        }
        if self.active_needs_key() && self.api_key.trim().is_empty() {
            return;
        }
        let (x0, y0, x1, y1) = crate::mapview::visible_tiles(&self.view, rect);
        let z = self.view.zoom;
        let mut spawned = 0;
        for y in y0..=y1 {
            for x in x0..=x1 {
                if self.fetching.contains(&(z, x, y)) { continue; }
                let path = download::tile_path(&self.cache_root, &self.active_source, z, x, y);
                if path.exists() { continue; }
                self.fetching.insert((z, x, y));
                let url = self.tile_url_for(z, x, y);
                let layer = self.active_source.clone();
                let root = self.cache_root.clone();
                let ctx2 = ctx.clone();
                std::thread::spawn(move || {
                    if let Ok(bytes) = download::fetch_tile(&url, 30, 2) {
                        let _ = download::save_cached(&root, &layer, z, x, y, &bytes);
                    }
                    ctx2.request_repaint();
                });
                spawned += 1;
                if spawned >= 8 {
                    return;
                }
            }
        }
    }

    pub fn clear_fetching(&mut self) {
        self.fetching.clear();
    }

    pub fn on_source_changed(&mut self) {
        self.clear_fetching();
        self.textures.clear();
    }

    pub fn drag_start(&self) -> Option<egui::Pos2> {
        self.drag_start
    }
    pub fn set_drag_start(&mut self, p: Option<egui::Pos2>) {
        self.drag_start = p;
    }

    // ---------- 选区工具 ----------
    pub fn set_tool(&mut self, t: u8) {
        if self.tool == t {
            self.tool = 0;
        } else {
            self.tool = t;
            if t != 2 {
                self.poly_pts.clear();
            }
        }
        self.select_mode = self.tool == 1;
    }

    pub fn sel_bbox(&self) -> Option<(f64, f64, f64, f64)> {
        let (min, max) = self.sel_bounds?;
        Some((min.lng.min(max.lng), min.lat.min(max.lat), min.lng.max(max.lng), min.lat.max(max.lat)))
    }

    pub fn clear_sel(&mut self) {
        self.sel_bounds = None;
        self.poly_pts.clear();
        self.adm_cur = None;
        self.status = self.tr("选区已清除", "Selection cleared");
    }

    pub fn set_sel_bbox(&mut self, b: (f64, f64, f64, f64)) {
        self.sel_bounds = Some((LngLat::new(b.0, b.1), LngLat::new(b.2, b.3)));
    }

    // ---------- 行政矢量 ----------
    pub fn adm_find(&mut self) {
        let kw = self.adm_kw.trim().to_string();
        if kw.is_empty() || self.adm_loading {
            return;
        }
        self.adm_loading = true;
        self.status = self.tr("检索行政区矢量中 ...", "Searching admin vectors ...");
        let (tx, rx) = crossbeam_channel::unbounded();
        self.adm_rx = Some(rx);
        std::thread::spawn(move || {
            let r = adm::find_region(&kw);
            let _ = tx.send(r);
        });
    }

    fn tick_adm(&mut self) {
        let Some(rx) = self.adm_rx.take() else { return };
        if let Ok(r) = rx.try_recv() {
            self.adm_loading = false;
            match r {
                Ok(feats) => {
                    if let Some(f) = feats.first() {
                        let (w, s, e, n) = f.bbox;
                        self.view.center = LngLat::new((w + e) / 2.0, (s + n) / 2.0);
                        self.view.zoom = zoom_for_bbox((w, s, e, n));
                    }
                    self.adm_polys = feats;
                    self.adm_cur = None;
                    self.status = format!("{} ({})", self.tr("矢量已载入，点击地图要素可设为选区", "Vectors loaded; click a feature to select"), self.adm_kw);
                }
                Err(e) => {
                    self.status = format!("{}: {}", self.tr("行政区检索失败", "Admin search failed"), e);
                }
            }
        } else {
            self.adm_rx = Some(rx);
        }
    }

    /// 地图点击：选中命中的行政区（工具关闭时）
    pub fn adm_hit_select(&mut self, ll: &LngLat) -> bool {
        let pt = (ll.lng, ll.lat);
        let mut best: Option<(usize, f64)> = None;
        for (i, f) in self.adm_polys.iter().enumerate() {
            if !adm::hit(pt, &f.outer_rings) {
                continue;
            }
            let (w, s, e, n) = f.bbox;
            let area = (e - w) * (n - s);
            if best.map(|(_, a)| area < a).unwrap_or(true) {
                best = Some((i, area));
            }
        }
        if let Some((i, _)) = best {
            let f = self.adm_polys[i].clone();
            self.set_sel_bbox(f.bbox);
            self.adm_cur = Some(i);
            self.status = if self.rg_mode == 1 {
                format!("{}：{}（点「下载当前矢量」保存 GeoJSON）", self.tr("已选矢量", "Vector selected"), f.name)
            } else {
                format!("{}：{}（已设为影像范围；矢量模式可直接下载矢量）", self.tr("已选行政区", "Admin region selected"), f.name)
            };
            true
        } else {
            false
        }
    }

    /// v4.3 按所选矢量格式保存当前行政区（GeoJSON / Shapefile / KML / CSV）
    pub fn adm_save(&self) -> Result<PathBuf, String> {
        let Some(i) = self.adm_cur else { return Err(self.tr("请先点击选中一个行政区", "Click an admin feature first").into()) };
        let f = &self.adm_polys[i];
        let dir = PathBuf::from("exports");
        let gj = adm_feature_json(f);
        crate::vecfmt::save_vector(&f.name, &f.code, &gj, self.vfmt, &dir)
    }

    // ---------- STAC 检索 ----------
    pub fn stac_search(&mut self, page: u32) {
        let Some(b) = self.sel_bbox() else {
            self.status = self.tr("请先划定区域再检索影像", "Select a region before searching imagery");
            return;
        };
        if self.sc_loading {
            return;
        }
        self.time_modal = false;
        self.sc_loading = true;
        self.sc_page = page;
        self.status = self.tr("检索影像场景中 ...", "Searching scenes ...");
        let p = SearchParams {
            collection: self.sc_collection.clone(),
            bbox: b,
            date_from: self.sc_date_from.clone(),
            date_to: self.sc_date_to.clone(),
            cloud_max: Some(self.sc_cloud),
            page,
        };
        let (tx, rx) = crossbeam_channel::unbounded();
        self.sc_rx = Some(rx);
        std::thread::spawn(move || {
            let r = stac::search(&p);
            let _ = tx.send(r);
        });
    }

    fn tick_stac(&mut self) {
        let Some(rx) = self.sc_rx.take() else { return };
        if let Ok(r) = rx.try_recv() {
            self.sc_loading = false;
            match r {
                Ok(res) => {
                    self.status = format!("{}：{}/{} (p{})", self.tr("检索完成", "Search done"), self.scenes.len() + res.scenes.len(), res.matched, self.sc_page);
                    self.scenes_follow = self.sc_page == 1 && !res.scenes.is_empty();
                    if self.scenes_follow {
                        let b = res.scenes[0].bbox;
                        self.view.center = LngLat::new((b.0 + b.2) / 2.0, (b.1 + b.3) / 2.0);
                        if (b.2 - b.0).abs() > 0.001 {
                            self.view.zoom = zoom_for_bbox(b).max(4).min(14);
                        }
                    }
                    if self.sc_page == 1 {
                        self.scenes = res.scenes;
                    } else {
                        self.scenes.extend(res.scenes);
                    }
                    self.matched = res.matched;
                    self.scene_sel_bands = vec![Vec::new(); self.scenes.len()];
                }
                Err(e) => {
                    self.status = format!("{}: {}", self.tr("检索失败", "Search failed"), e);
                }
            }
        } else {
            self.sc_rx = Some(rx);
        }
    }

    pub fn scene_download(&mut self, idx: usize) {
        if self.band_rx.is_some() {
            return;
        }
        let Some(sc) = self.scenes.get(idx) else { return };
        let names = self.scene_sel_bands.get(idx).cloned().unwrap_or_default();
        if names.is_empty() {
            self.band_dl_status = self.tr("请先勾选要下载的波段", "Check at least one band first");
            return;
        }
        let dir = PathBuf::from("exports");
        let scene = sc.clone();
        let (tx, rx) = crossbeam_channel::unbounded();
        self.band_rx = Some(rx);
        self.band_dl_status = self.tr("波段下载中 ...", "Downloading bands ...");
        std::thread::spawn(move || {
            let total = names.len();
            let names2 = names.clone();
            let _ = tx.send(BandEvent::Progress(0, total));
            let r = stac::download_bands(&scene, &names2, &dir);
            let _ = tx.send(BandEvent::Done(r));
        });
    }

    fn tick_band(&mut self) {
        let Some(rx) = self.band_rx.take() else { return };
        if let Ok(ev) = rx.try_recv() {
            match ev {
                BandEvent::Progress(d, t) => {
                    self.band_dl_status = format!("{} {}/{}", self.tr("波段下载中", "Downloading bands"), d, t);
                    self.band_rx = Some(rx);
                }
                BandEvent::Done(r) => match r {
                    Ok(paths) => {
                        self.band_dl_status = format!("{}：{} {}", self.tr("波段已保存到 exports 目录", "Bands saved to exports"), paths.len(), self.tr("个文件", "files"));
                    }
                    Err(e) => {
                        self.band_dl_status = format!("{}: {}", self.tr("波段下载失败", "Band download failed"), e);
                    }
                },
            }
        } else {
            self.band_rx = Some(rx);
        }
    }

    // ---------- AI ----------
    pub fn ai_save_cfg(&mut self) {
        self.save_config();
        self.ai_log.push(AiMsg { role: "sys".into(), text: self.tr("AI 设置已保存（本机）", "AI settings saved locally").clone() });
    }

    pub fn ai_send(&mut self) {
        let q = self.ai_input.trim().to_string();
        if q.is_empty() || self.ai_busy {
            return;
        }
        if self.ai_key.trim().is_empty() {
            self.ai_log.push(AiMsg { role: "sys".into(), text: self.tr("请先填写并保存 API Key", "Save your API key first") });
            return;
        }
        self.ai_log.push(AiMsg { role: "user".into(), text: q.clone() });
        self.ai_input.clear();
        self.ai_log.push(AiMsg { role: "sys".into(), text: self.tr("已发给 AI，等待返回 ...", "Sent to AI, waiting ...") });
        self.ai_busy = true;
        let (tx, rx) = crossbeam_channel::unbounded();
        self.ai_rx = Some(rx);
        let snap = ai::PlanSnap {
            bbox: self.sel_bbox(),
            date_from: self.sc_date_from.clone(),
            date_to: self.sc_date_to.clone(),
            cloud: self.sc_cloud,
            collection: self.sc_collection.clone(),
            export_dir: PathBuf::from("exports"),
        };
        let base = self.ai_base.clone();
        let key = self.ai_key.clone();
        let model = self.ai_model.clone();
        std::thread::spawn(move || {
            ai::run_plan(base, key, model, q, snap, tx);
        });
    }

    fn tick_ai(&mut self) {
        let Some(rx) = self.ai_rx.take() else { return };
        let mut more = true;
        while let Ok(ev) = rx.try_recv() {
            match ev {
                AiEvent::Log(m) => self.ai_log.push(m),
                AiEvent::SetTime(a, b) => {
                    self.sc_date_from = a;
                    self.sc_date_to = b;
                }
                AiEvent::SetCloud(c) => self.sc_cloud = c.clamp(0, 100),
                AiEvent::SetCollection(c) => self.sc_collection = c,
                AiEvent::SetBounds(b, name) => {
                    self.set_sel_bbox(b);
                    self.status = format!("{}：{}", self.tr("AI 已选区", "AI selected region"), name);
                }
                AiEvent::Scenes(r) => {
                    self.scenes = r.scenes;
                    self.matched = r.matched;
                    self.scene_sel_bands = vec![Vec::new(); self.scenes.len()];
                    self.status = format!("{}：{}", self.tr("AI 检索得到场景", "AI found scenes"), self.scenes.len());
                }
                AiEvent::BandDone(paths) => {
                    self.status = format!("{}：{} {}", self.tr("AI 波段已保存", "AI saved bands"), paths.len(), self.tr("个文件", "files"));
                }
                AiEvent::Err(e) => self.ai_log.push(AiMsg { role: "sys".into(), text: e }),
                AiEvent::Finished => {
                    self.ai_busy = false;
                    more = false;
                }
            }
        }
        if more {
            self.ai_rx = Some(rx);
        }
    }

    // ---------- 自定义源 ----------
    pub fn cs_add(&mut self) {
        let name = self.cs_name.trim().to_string();
        let url = self.cs_url.trim().to_string();
        if name.is_empty() || !url.contains("{z}") || !url.contains("{x}") || !url.contains("{y}") {
            self.status = self.tr("需要名称和含 {z}/{x}/{y} 的 URL 模板", "Need a name and URL with {z}/{x}/{y}");
            return;
        }
        let id = format!("custom_{}", self.custom.len() + 1);
        let s = CustomSource {
            id: id.clone(),
            name,
            group: "自定义".into(),
            url_template: url,
            max_zoom: self.cs_max.min(22),
            requires_key: !self.cs_key.trim().is_empty(),
            note: "用户接入（登录后）· 用户负责遵守该源条款".into(),
        };
        self.custom.push(s);
        if !self.cs_key.trim().is_empty() {
            self.api_key = self.cs_key.trim().to_string();
        }
        self.save_config();
        self.active_source = id;
        self.cs_open = false;
        self.cs_name.clear();
        self.cs_url.clear();
        self.cs_key.clear();
        self.on_source_changed();
        self.status = self.tr("自定义源已接入并启用", "Custom source connected");
    }

    // ---------- v4.1：全部清除 ----------
    pub fn clear_all(&mut self) {
        self.tool = 0;
        self.select_mode = false;
        self.sel_bounds = None;
        self.poly_pts.clear();
        self.adm_polys.clear();
        self.adm_cur = None;
        self.scenes.clear();
        self.scene_sel_bands.clear();
        self.matched = 0;
        self.band_dl_status.clear();
        self.set_drag_start(None);
        self.status = self.tr("已全部清除：选区/矢量/足迹/场景", "All cleared: selection/vector/footprints/scenes");
    }

    // ---------- v4.1：数据中心检索 ----------
    pub fn dc_search(&mut self) {
        let q = self.dc_kw.trim().to_string();
        if q.is_empty() || self.dc_loading {
            return;
        }
        self.dc_loading = true;
        self.dc_items.clear();
        self.dc_status = self.tr("检索中 …", "Searching ...");
        let (tx, rx) = crossbeam_channel::unbounded();
        self.dc_rx = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(dc_fetch(&q));
        });
    }

    fn tick_dc(&mut self) {
        let Some(rx) = self.dc_rx.take() else { return };
        if let Ok(r) = rx.try_recv() {
            self.dc_loading = false;
            match r {
                DcResult::Items(items) => {
                    self.dc_status = format!("{}：{} {}", self.tr("检索完成", "Done"), items.len(), self.tr("条结果", "results"));
                    self.dc_items = items;
                }
                DcResult::Err(e) => {
                    self.dc_status = format!("{}: {}", self.tr("检索失败", "Search failed"), e);
                }
            }
        } else {
            self.dc_rx = Some(rx);
        }
    }

    // ---------- v4.2：矢量点选下载 ----------
    pub fn vec_pick(&mut self, lat: f64, lng: f64) {
        if self.vec_busy { return; }
        self.vec_open = true;
        self.vec_busy = true;
        self.vec_loc = self.tr("正在定位…", "Locating...");
        self.vec_status.clear();
        self.vec_levels.clear();
        let (tx, rx) = crossbeam_channel::unbounded();
        self.vec_rx2 = Some(rx);
        std::thread::spawn(move || {
            let url = format!(
                "https://api.bigdatacloud.net/data/reverse-geocode-client?latitude={:.4}&longitude={:.4}&localityLanguage=zh",
                lat, lng
            );
            let r = (|| -> Result<serde_json::Value, String> {
                let resp = ureq::get(&url)
                    .timeout(std::time::Duration::from_secs(20))
                    .call()
                    .map_err(|e| e.to_string())?;
                resp.into_json::<serde_json::Value>().map_err(|e| e.to_string())
            })();
            match r {
                Ok(v) => {
                    let gs = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
                    let country = gs("countryName");
                    let prov = gs("principalSubdivision");
                    let city = gs("city");
                    let county = gs("locality");
                    let cc = gs("countryCode");
                    let parts: Vec<&str> = [&county, &city, &prov, &country].iter().filter(|x| !x.is_empty()).map(|x| x.as_str()).collect();
                    let loc = parts.join(" / ");
                    let mut levels = Vec::new();
                    let mk = |label: &str, name: String, kind: &str, prov: String, city: String| VecLevel {
                        label: label.to_string(), name, kind: kind.to_string(), prov, city,
                    };
                    if cc == "CN" && !country.is_empty() { levels.push(mk("国家", country, "country", prov.clone(), city.clone())); }
                    if !prov.is_empty() { levels.push(mk("省", prov.clone(), "prov", prov.clone(), city.clone())); }
                    if !city.is_empty() { levels.push(mk("市", city.clone(), "city", prov.clone(), city.clone())); }
                    if !county.is_empty() { levels.push(mk("县/区", county, "county", prov.clone(), city.clone())); }
                    let _ = tx.send(VecMsg::Located(loc, levels));
                }
                Err(e) => { let _ = tx.send(VecMsg::Err(e)); }
            }
        });
    }

    fn tick_vec(&mut self) {
        let Some(rx) = self.vec_rx2.take() else { return };
        if let Ok(m) = rx.try_recv() {
            self.vec_busy = false;
            match m {
                VecMsg::Located(loc, levels) => { self.vec_loc = loc; self.vec_levels = levels; }
                VecMsg::Saved(status, feats) => {
                    self.vec_status = status;
                    if !feats.is_empty() {
                        self.adm_polys = feats;
                        self.adm_cur = None;
                        if let Some(f) = self.adm_polys.first() {
                            let (w, s2, e, n) = f.bbox;
                            self.view.center = LngLat::new((w + e) / 2.0, (s2 + n) / 2.0);
                            self.view.zoom = zoom_for_bbox(f.bbox).max(4).min(14);
                        }
                    }
                }
                VecMsg::Err(e) => { self.vec_status = format!("{}: {}", self.tr("失败", "Failed"), e); }
            }
        } else {
            self.vec_rx2 = Some(rx);
        }
    }

    pub fn vec_choose(&mut self, idx: usize) {
        let Some(lvl) = self.vec_levels.get(idx).cloned() else { return };
        if self.vec_busy { return; }
        self.vec_busy = true;
        self.vec_status = self.tr("加载边界中…", "Loading boundary...");
        let (tx, rx) = crossbeam_channel::unbounded();
        self.vec_rx2 = Some(rx);
        let lang_en = matches!(self.lang, crate::i18n::Lang::En);
        let vfmt = self.vfmt;
        std::thread::spawn(move || {
            let r = (|| -> Result<(String, Vec<crate::adm::AdmFeature>), String> {
                let code = match lvl.kind.as_str() {
                    "country" => "100000".to_string(),
                    "prov" => {
                        let provs = crate::adm::prov_table();
                        let (_, code) = provs.iter().find(|(_, n)| *n == lvl.prov || n.starts_with(&lvl.prov) || lvl.prov.starts_with(n)).ok_or("未找到省")?;
                        code.to_string()
                    }
                    "city" => {
                        let provs = crate::adm::prov_table();
                        let (_, pcode) = provs.iter().find(|(_, n)| *n == lvl.prov || n.starts_with(&lvl.prov) || lvl.prov.starts_with(n)).ok_or("未找到省")?;
                        if lvl.name == lvl.prov { pcode.to_string() } else {
                            let cities = crate::adm::load_code(pcode)?;
                            let f = crate::adm::find_by_name(&cities, &lvl.name).ok_or("未找到市")?;
                            f.code.clone()
                        }
                    }
                    _ => {
                        let provs = crate::adm::prov_table();
                        let (_, pcode) = provs.iter().find(|(_, n)| *n == lvl.prov || n.starts_with(&lvl.prov) || lvl.prov.starts_with(n)).ok_or("未找到省")?;
                        let counties = if lvl.city == lvl.prov || lvl.city.is_empty() {
                            crate::adm::load_code(pcode)?
                        } else {
                            let cities = crate::adm::load_code(pcode)?;
                            let ct = crate::adm::find_by_name(&cities, &lvl.city).ok_or("未找到市")?;
                            crate::adm::load_code(&ct.code)?
                        };
                        let f = crate::adm::find_by_name(&counties, &lvl.name).ok_or("未找到县/区")?;
                        f.code.clone()
                    }
                };
                let f = crate::adm::load_bare(&code)?;
                let dir = std::path::PathBuf::from("exports");
                let gj = adm_feature_json(&f);
                let path = crate::vecfmt::save_vector(&f.name, &f.code, &gj, vfmt, &dir)?;
                let status = if lang_en { format!("Saved {} ({}, {}) -> {}", f.name, f.code, vfmt.name(), path.display()) } else { format!("已保存 {}（{}，{}）-> {}", f.name, f.code, vfmt.name(), path.display()) };
                Ok((status, vec![f]))
            })();
            match r {
                Ok((status, feats)) => { let _ = tx.send(VecMsg::Saved(status, feats)); }
                Err(e) => { let _ = tx.send(VecMsg::Err(e)); }
            }
        });
    }
}

/// 由 AdmFeature 构造 GeoJSON FeatureCollection（与网页版一致）
fn adm_feature_json(f: &AdmFeature) -> serde_json::Value {
    let rings: Vec<Vec<Vec<f64>>> = f.outer_rings.iter().map(|r| r.iter().map(|(a, b)| vec![*a, *b]).collect()).collect();
    serde_json::json!({
        "type": "FeatureCollection",
        "features": [{
            "type": "Feature",
            "properties": {"adcode": f.code, "name": f.name, "level": f.level},
            "geometry": {"type": "MultiPolygon", "coordinates": [rings.iter().map(|r| vec![r.clone()]).collect::<Vec<_>>()]}
        }]
    })
}
fn zoom_for_bbox((w, s, e, n): (f64, f64, f64, f64)) -> u8 {
    let dx = (e - w).abs().max(0.0001);
    let dy = (n - s).abs().max(0.0001);
    let d = dx.max(dy);
    if d > 60.0 { 2 } else if d > 20.0 { 4 } else if d > 8.0 { 5 } else if d > 3.0 { 7 } else if d > 1.0 { 9 } else if d > 0.3 { 11 } else if d > 0.08 { 13 } else if d > 0.02 { 15 } else { 17 }
}

// ---------- v4.1：GEE 数据集目录 ----------
pub const GEE_DS: [(&str, &str, &str); 18] = [
    ("LANDSAT/LC09/C02/T1_L2", "Landsat 9 Collection 2 L2 (30m, SR+热)", "2022-01-01 至今"),
    ("LANDSAT/LC08/C02/T1_L2", "Landsat 8 Collection 2 L2 (30m, SR+热)", "2013-04-01 至今"),
    ("LANDSAT/LE07/C02/T1_L2", "Landsat 7 Collection 2 L2 (30m, SR)", "1999-01-01 至今"),
    ("LANDSAT/LT05/C02/T1_L2", "Landsat 5 Collection 2 L2 (30m, SR)", "1984-01-01 至今"),
    ("COPERNICUS/S2_SR_HARMONIZED", "Sentinel-2 表面反射率 (10m)", "2017-03-28 至今"),
    ("COPERNICUS/S1_GRD", "Sentinel-1 雷达 GRD (10m)", "2014-10-01 至今"),
    ("COPERNICUS/S3_OLCI_L2_EFR", "Sentinel-3 OLCI 水色 (300m)", "2016-05-01 至今"),
    ("COPERNICUS/S5P/NRTI/L3_NO2", "Sentinel-5P NO2 (7km)", "2018-06-01 至今"),
    ("MODIS/061/MOD13A2", "MODIS EVI 16日 (1km)", "2000-02-01 至今"),
    ("MODIS/061/MCD43A4", "MODIS BRDF 反射率 每日 (500m)", "2000-02-01 至今"),
    ("NASA/NASADEM_HGT/001", "NASADEM 高程 (30m)", "2000-02-01 发布"),
    ("USGS/SRTMGL1_003", "SRTM 30m 高程", "2000-02-01 发布"),
    ("JAXA/ALOS/AW3D30/V3_2", "ALOS AW3D30 高程 (30m)", "2006-2011 采集"),
    ("ECMWF/ERA5_LAND/HOURLY", "ERA5-Land 气象再分析", "1950-01-01 至今"),
    ("IDAHO_EPSCOR/TERRACLIMATE", "TerraClimate 气候 (4km 月度)", "1958-01-01 至今"),
    ("COPERNICUS/CORINE/V20/100m", "CORINE 土地覆盖 (100m)", "1985-2018"),
    ("WRI/GFW/FORMA_ALERTS", "Global Forest Watch 毁林警报", "2015-01-01 至今"),
    ("HYDROSHEDS/Hydro_GDB", "HydroSHEDS 水文流域", "-"),
];

fn urlenc(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => { out.push('%'); out.push_str(&format!("{:02X}", b)); }
        }
    }
    out
}

/// 数据中心：Zenodo / Copernicus / NASA Earthdata 元数据检索（单平台失败不影响其它）
fn dc_fetch(q: &str) -> DcResult {
    let mut out: Vec<DcItem> = Vec::new();
    let agent = ureq::AgentBuilder::new()
        .timeout(std::time::Duration::from_secs(12))
        .build();
    let qe = urlenc(q);

    // Zenodo
    if let Ok(resp) = agent
        .get("https://zenodo.org/api/records")
        .set("Accept", "application/json")
        .query("q", q)
        .query("size", "15")
        .call()
    {
        if let Ok(v) = resp.into_json::<serde_json::Value>() {
            if let Some(hits) = v.get("hits").and_then(|h| h.get("hits")).and_then(|h| h.as_array()) {
                for h in hits {
                    let md = h.get("metadata");
                    let title = md.and_then(|m| m.get("title")).and_then(|t| t.as_str()).unwrap_or("record");
                    let id = h.get("id").and_then(|i| i.as_i64()).unwrap_or(0);
                    let date = md.and_then(|m| m.get("publication_date")).and_then(|d| d.as_str()).unwrap_or("");
                    let kind = md.and_then(|m| m.get("resource_type")).and_then(|r| r.get("title")).and_then(|t| t.as_str()).unwrap_or("record");
                    out.push(DcItem { platform: "Zenodo", title: title.to_string(), url: format!("https://zenodo.org/records/{id}"), meta: format!("{date} · {kind}") });
                }
            }
        }
    }

    // Copernicus OData
    let cop_url = format!("https://catalogue.dataspace.copernicus.eu/odata/v1/Products?$filter=contains(Name,'{qe}')&$top=20");
    if let Ok(resp) = agent.get(&cop_url).set("Accept", "application/json").call() {
        if let Ok(v) = resp.into_json::<serde_json::Value>() {
            if let Some(arr) = v.get("value").and_then(|x| x.as_array()) {
                for it in arr {
                    let name = it.get("Name").and_then(|n| n.as_str()).unwrap_or("product");
                    let id = it.get("Id").and_then(|i| i.as_str()).unwrap_or("");
                    let date = it.get("ContentDate").and_then(|c| c.get("Start")).and_then(|s2| s2.as_str()).unwrap_or("").chars().take(10).collect::<String>();
                    let ct = it.get("ContentType").and_then(|c| c.as_str()).unwrap_or("product");
                    out.push(DcItem { platform: "Copernicus", title: name.to_string(), url: format!("https://browser.dataspace.copernicus.eu/?productsId={}", urlenc(id)), meta: format!("{date} · {ct}") });
                }
            }
        }
    }

    // NASA CMR (Earthdata)
    if let Ok(resp) = agent
        .get("https://cmr.earthdata.nasa.gov/search/collections")
        .set("Accept", "application/json")
        .query("keyword", q)
        .query("page_size", "15")
        .call()
    {
        if let Ok(v) = resp.into_json::<serde_json::Value>() {
            if let Some(arr) = v.get("feed").and_then(|f| f.get("entry")).and_then(|e| e.as_array()) {
                for e in arr {
                    let title = e.get("title").and_then(|t| t.as_str()).unwrap_or("collection");
                    let date = e.get("time_start").and_then(|t| t.as_str()).unwrap_or("").chars().take(10).collect::<String>();
                    let short = e.get("short_name").and_then(|x| x.as_str()).unwrap_or("");
                    out.push(DcItem { platform: "Earthdata", title: title.to_string(), url: format!("https://search.earthdata.nasa.gov/search?q={}", urlenc(title)), meta: format!("{date} · {short}") });
                }
            }
        }
    }

    if out.is_empty() {
        DcResult::Err("no results / network blocked".to_string())
    } else {
        DcResult::Items(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn app_creation() {
        let app = App::new(PathBuf::from("test_cache"));
        assert!(!app.sources.is_empty());
        assert!(!app.active_source.is_empty());
        assert!(app.estimate() == 0); // 还没框选
        assert!(app.ai_base.contains("openai"));
    }
    #[test]
    fn merged_geotiff_export() {
        let tmp = std::env::temp_dir().join("hdmap_merge_test");
        let _ = std::fs::remove_dir_all(&tmp);
        let cache = tmp.join("cache");
        let tile = image::RgbImage::from_pixel(256, 256, image::Rgb([10, 200, 30]));
        for x in 10..=11 {
            for y in 20..=21 {
                let p = crate::download::tile_path(&cache, "testsrc", 5, x, y);
                std::fs::create_dir_all(p.parent().unwrap()).unwrap();
                tile.save(p).unwrap();
            }
        }
        let merged = crate::export::merge_tiles(&cache, "testsrc", 5, 10, 20, 11, 21).unwrap();
        assert_eq!(merged.dimensions(), (512, 512));
        let buf = crate::export::encode_geotiff(merged.as_raw(), 512, 512, 100.0, 40.0, 0.01).unwrap();
        assert_eq!(&buf[0..2], b"II");
        assert!(buf.len() > 512 * 512 * 3);
        assert_eq!(u32::from_le_bytes(buf[78..82].try_into().unwrap()), 272); // StripOffsets
        let _ = std::fs::remove_dir_all(&tmp);
    }
    #[test]
    fn custom_tile_url() {
        let c = CustomSource {
            id: "custom_1".into(), name: "t".into(), group: "g".into(),
            url_template: "https://x.com/{z}/{x}/{y}.png?key={key}".into(),
            max_zoom: 18, requires_key: false, note: "".into(),
        };
        let u = c.tile_url(3, 2, 1, "abc");
        assert!(u.contains("/3/2/1.png"));
        assert!(u.ends_with("key=abc"));
    }
    #[test]
    fn gee_catalog_nonempty() {
        assert_eq!(GEE_DS.len(), 18);
        assert!(GEE_DS.iter().all(|(id, _, _)| id.contains('/')));
    }
    #[test]
    fn urlenc_basic() {
        assert_eq!(urlenc("sen tinel/2"), "sen%20tinel%2F2");
        assert_eq!(urlenc("abc-_.~"), "abc-_.~");
    }
}
