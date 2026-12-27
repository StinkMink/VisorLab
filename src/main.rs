#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use eframe::egui;
mod hero_db;
mod recognition;
mod portrait_state;
use std::collections::BTreeMap;
use hero_db::HeroDatabase;
use std::sync::{mpsc, Arc, atomic::{AtomicBool, Ordering}};
use std::time::{Duration, Instant};
use windows_capture::{capture::{Context, GraphicsCaptureApiHandler}, frame::Frame,
    graphics_capture_api::InternalCaptureControl, settings::{Settings, ColorFormat,
    CursorCaptureSettings, DrawBorderSettings, SecondaryWindowSettings,
    MinimumUpdateIntervalSettings, DirtyRegionSettings}, window::Window};

type Error = Box<dyn std::error::Error + Send + Sync>;
#[derive(Clone)]
struct Preview { width: usize, height: usize, rgba: Vec<u8>, captured: Instant }
enum Event { Frame(Preview), Status(String), End(String) }
struct Flags { tx: mpsc::SyncSender<Event>, stop: Arc<AtomicBool>, interval: Duration }
struct Capture { flags: Flags, last: Option<Instant> }
impl GraphicsCaptureApiHandler for Capture {
    type Flags = Flags;
    type Error = Error;
    fn new(ctx: Context<Self::Flags>) -> Result<Self, Self::Error> {
        Ok(Self { flags: ctx.flags, last: None })
    }
    fn on_frame_arrived(&mut self, frame: &mut Frame, control: InternalCaptureControl) -> Result<(), Self::Error> {
        if self.flags.stop.load(Ordering::SeqCst) { control.stop(); return Ok(()); }
        let now = Instant::now();
        if self.last.map_or(false, |t| now.duration_since(t) < self.flags.interval) { return Ok(()); }
        self.last = Some(now);
        let width = frame.width() as usize;
        let height = frame.height() as usize;
        let buffer = frame.buffer()?;
        let mut scratch = Vec::new();
        let bytes = buffer.as_nopadding_buffer(&mut scratch);
        let len = width.checked_mul(height).and_then(|n| n.checked_mul(4)).ok_or("frame too large")?;
        if bytes.len() < len { return Err("short frame buffer".into()); }
        let mut rgba = bytes[..len].to_vec();
        for p in rgba.chunks_exact_mut(4) { p.swap(0, 2); p[3] = 255; }
        let _ = self.flags.tx.try_send(Event::Frame(Preview { width, height, rgba, captured: now }));
        Ok(())
    }
}

// Match the owning executable, not the foreground window or monitor.
fn find_game() -> Result<Window, String> {
    let windows = Window::enumerate().map_err(|e| e.to_string())?;
    let mut matches: Vec<_> = windows.into_iter().filter(|w| {
        w.process_name().map(|s| s.eq_ignore_ascii_case("Overwatch.exe")).unwrap_or(false)
    }).collect();
    matches.sort_by_key(|w| {
        let title = w.title().unwrap_or_default();
        let area = w.rect().map(|r| (r.right-r.left).max(0) as i64 * (r.bottom-r.top).max(0) as i64).unwrap_or(0);
        (title.eq_ignore_ascii_case("Overwatch"), area)
    });
    matches.pop().ok_or_else(|| "Overwatch.exe window not found. Start the game, then retry.".into())
}
// Windows requires package identity and the graphicsCaptureWithoutBorder capability.
// Request on the worker thread; never assume setting the border flag grants access.
fn request_borderless() -> Result<(), String> {
    use windows::Graphics::Capture::{GraphicsCaptureAccess, GraphicsCaptureAccessKind};
    use windows::Foundation::Metadata::ApiInformation;
    use windows::Security::Authorization::AppCapabilityAccess::AppCapabilityAccessStatus;
    if !ApiInformation::IsTypePresent(&windows::core::HSTRING::from("Windows.Graphics.Capture.GraphicsCaptureAccess"))
        .map_err(|e| e.to_string())? { return Err("Borderless API unavailable on this Windows build".into()); }
    let result = GraphicsCaptureAccess::RequestAccessAsync(GraphicsCaptureAccessKind::Borderless)
        .map_err(|e| format!("Permission request failed (package identity/capability may be missing): {e}"))?
        .get().map_err(|e| format!("Permission request failed: {e}"))?;
    if result == AppCapabilityAccessStatus::Allowed { Ok(()) }
    else { Err(format!("Borderless permission not granted: {result:?}")) }
}
#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct Region { name: String, kind: String, rect: [f32; 4] }
#[derive(serde::Serialize, serde::Deserialize)]
struct Profile { regions: Vec<Region> }
const KINDS: [&str; 9] = ["Friendly portrait", "Enemy portrait", "Friendly ultimate", "Enemy ultimate", "Scoreboard stat", "Kill feed", "Health", "Objective", "Other"];
// Reuse ultimate-read crops; never treat a full statistics row as a portrait.
fn portrait_source(r: &Region) -> bool {
    match r.kind.as_str() {
        "Friendly portrait" | "Enemy portrait" => true,
        _ => false,
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Handle { Move, Left, Right, Top, Bottom, TopLeft, TopRight, BottomLeft, BottomRight }
#[derive(Clone, Copy)]
struct EditDrag { index: usize, handle: Handle, original: [f32; 4], start: egui::Pos2 }
struct App {
    hero_db: Option<HeroDatabase>, db_path: String, db_status: String, selected_hero: Option<String>,
    stop: Option<Arc<AtomicBool>>, rx: Option<mpsc::Receiver<Event>>,
    texture: Option<egui::TextureHandle>, status: String, interval_ms: u64, borderless: bool, border_notice: String,
    regions: Vec<Region>, selected: Option<usize>, region_name: String, kind: String,
    frozen: bool, freeze_at: Option<Instant>, freeze_delay: u64,
    edit_drag: Option<EditDrag>, copies: usize, axis: usize, step_x: f32, step_y: f32, prefix: String, start_number: usize,
    respawning: BTreeMap<usize, bool>,
    recognition_enabled: bool, portrait_path: String, templates: Vec<recognition::Template>,
    recognition_status: String, recognition_rows: BTreeMap<usize, recognition::ResultRow>,
    last_recognition: Option<Instant>, recognition_signature: String, max_distance: f32, min_margin: f32, stable_samples: u32,
    last_frame: Option<Preview>, diagnostic_status: String,
    drawing: bool, drag_start: Option<egui::Pos2>, profile_path: String, editor_status: String,
}
impl Default for App {
    fn default() -> Self { let mut app = Self { hero_db: HeroDatabase::load("data/hero-metadata.json").ok(), db_path: "data/hero-metadata.json".into(), db_status: match HeroDatabase::load("data/hero-metadata.json") { Ok(_) => "Database loaded".into(), Err(e) => e }, selected_hero: None, stop: None, rx: None, texture: None,
        status: "Waiting for Overwatch.exe".into(), interval_ms: 500, borderless: false, border_notice: String::new(), regions: Vec::new(), selected: None,
        region_name: "New region".into(), kind: KINDS[0].into(), frozen: false, freeze_at: None, freeze_delay: 5, drawing: false, drag_start: None,
        edit_drag: None, copies: 4, axis: 0, step_x: 0.05, step_y: 0.0, prefix: "".into(), start_number: 1,
        profile_path: "data/visor-profile.json".into(), editor_status: String::new(),
        last_frame: None, diagnostic_status: String::new(),
        respawning: BTreeMap::new(), recognition_enabled: false, portrait_path: "Dataset/CharacterDatabase-filtered.zip".into(), templates: Vec::new(),
        recognition_status: "Load the bundled dataset ZIP to begin".into(), recognition_rows: BTreeMap::new(),
        last_recognition: None, recognition_signature: String::new(), max_distance: 0.18, min_margin: 0.04, stable_samples: 3 };
        app.reload_portraits();
        app
    }
}
impl App {
    fn export_diagnostics(&self) -> Result<String, String> {
        use std::io::{Cursor, Write};
        let f = self.last_frame.as_ref().ok_or("No captured frame")?;
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|e| e.to_string())?.as_millis();
        let path = format!("visor-diagnostics-{stamp}.zip");
        let file = std::fs::File::create(&path).map_err(|e| e.to_string())?;
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::FileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        zip.start_file("report.txt", options).map_err(|e| e.to_string())?;
        zip.write_all(self.diagnostic_report().as_bytes()).map_err(|e| e.to_string())?;
        for (i,r) in self.regions.iter().enumerate().filter(|(_,r)| portrait_source(r)) {
            let x = ((r.rect[0]*f.width as f32).floor() as usize).min(f.width-1);
            let y = ((r.rect[1]*f.height as f32).floor() as usize).min(f.height-1);
            let right = ((r.rect[2]*f.width as f32).ceil() as usize).min(f.width).max(x+1);
            let bottom = ((r.rect[3]*f.height as f32).ceil() as usize).min(f.height).max(y+1);
            let mut rgba = Vec::new();
            for yy in y..bottom { rgba.extend_from_slice(&f.rgba[(yy*f.width+x)*4..(yy*f.width+right)*4]); }
            let mut png = Cursor::new(Vec::new());
            image::write_buffer_with_format(&mut png, &rgba, (right-x) as u32, (bottom-y) as u32, image::ColorType::Rgba8, image::ImageFormat::Png).map_err(|e| e.to_string())?;
            zip.start_file(format!("portraits/region-{i}.png"), options).map_err(|e| e.to_string())?;
            zip.write_all(png.get_ref()).map_err(|e| e.to_string())?;
        }
        zip.finish().map_err(|e| e.to_string())?;
        Ok(path)
    }
    fn diagnostic_report(&self) -> String {
        let mut out = format!("Visor Lab 0.8.6 recognition diagnostics\nProfile: {}\nDataset: {}\n{}\nMax distance: {:.3} | Min margin: {:.3} | Stable samples: {}\nLive recognition: {}\n", self.profile_path, self.portrait_path, self.recognition_status, self.max_distance, self.min_margin, self.stable_samples, self.recognition_enabled);
        for (i, r) in self.regions.iter().enumerate().filter(|(_,r)| portrait_source(r)) {
            out.push_str(&format!("\n{} [{}] rect {:?}\n", r.name.trim(), r.kind, r.rect));
            if let Some(row) = self.recognition_rows.get(&i) {
                out.push_str(&format!("Respawn overlay: {}\n", self.respawning.get(&i).copied().unwrap_or(false)));
                out.push_str(&format!("Stable: {} | {}\n", row.stable.as_deref().unwrap_or("Unknown"), row.reason));
                if let Some((n,d)) = &row.best { out.push_str(&format!("Best: {n} {d:.4}\n")); }
                if let Some((n,d)) = &row.second { out.push_str(&format!("Next: {n} {d:.4}\n")); }
                if let (Some((_,a)),Some((_,b))) = (&row.best,&row.second) { out.push_str(&format!("Observed margin: {:.4}\n", b-a)); }
            } else { out.push_str("No observation\n"); }
        }
        out
    }
    fn reload_portraits(&mut self) {
        if let Some(db) = &self.hero_db {
            match recognition::load(std::path::Path::new(&self.portrait_path), db) {
                Ok((templates, warnings)) => {
                    let count = templates.len();
                    let heroes = templates.iter().map(|t| t.hero.as_str()).collect::<std::collections::BTreeSet<_>>().len();
                    self.templates = templates;
                    self.recognition_rows.clear(); self.respawning.clear(); self.recognition_signature.clear();
                    self.recognition_status = format!("{count} templates loaded · {heroes} heroes");
                    if count == 0 { self.recognition_status.push_str(" · Recognition needs at least two distinct heroes"); }
                    if !warnings.is_empty() { self.recognition_status.push_str(&format!(" · {} warnings: {}", warnings.len(), warnings.join("; "))); }
                }
                Err(e) => { self.recognition_status = format!("Load failed (previous templates retained): {e}"); }
            }
        } else { self.recognition_status = "Load hero database first".into(); }
    }
    fn stop(&mut self) {
        if let Some(s) = self.stop.take() { s.store(true, Ordering::SeqCst); }
        self.rx = None;
        self.freeze_at = None;
        self.recognition_rows.clear(); self.respawning.clear(); self.recognition_signature.clear();
    }
    fn start(&mut self) {
        self.stop();
        self.texture = None; self.last_frame = None; self.frozen = false; self.drag_start = None; self.edit_drag = None;
        self.border_notice.clear();
        let window = match find_game() { Ok(w) => w, Err(e) => { self.status = e; return; } };
        let title = window.title().unwrap_or_else(|_| "Overwatch".into());
        let (tx, rx) = mpsc::sync_channel(2);
        let stop = Arc::new(AtomicBool::new(false));
        self.stop = Some(stop.clone()); self.rx = Some(rx);
        self.status = format!("Starting capture: {title}");
        let interval = Duration::from_millis(self.interval_ms);
        let borderless = self.borderless;
        // Resolve again on the worker; Windows capture objects remain on that thread.
        std::thread::spawn(move || {
            let result = (|| -> Result<(), String> {
                let target = find_game()?;
                let border = if borderless {
                    match request_borderless() {
                        Ok(()) => { let _ = tx.try_send(Event::Status("Borderless permission granted".into())); DrawBorderSettings::WithoutBorder },
                        Err(e) => { let _ = tx.try_send(Event::Status(format!("{e}; using standard border"))); DrawBorderSettings::Default }
                    }
                } else { DrawBorderSettings::Default };
                let settings = Settings::new(target, CursorCaptureSettings::Default,
                    border, SecondaryWindowSettings::Default,
                    MinimumUpdateIntervalSettings::Default, DirtyRegionSettings::Default,
                    ColorFormat::Bgra8, Flags { tx: tx.clone(), stop: stop.clone(), interval });
                let control = Capture::start_free_threaded(settings).map_err(|e| format!("Capture start failed: {e}"))?;
                while !stop.load(Ordering::SeqCst) && !control.is_finished() {
                    std::thread::sleep(Duration::from_millis(50));
                }
                if control.is_finished() { control.wait().map_err(|e| format!("Capture ended: {e}"))?; }
                else { control.stop().map_err(|e| format!("Capture stop failed: {e}"))?; }
                Ok(())
            })();
            let message = result.err().unwrap_or_else(|| "Game capture ended".into());
            let _ = tx.send(Event::End(message));
        });
    }
}
impl Drop for App { fn drop(&mut self) { self.stop(); } }
impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        let mut end = None;
        let mut notice = None;
        if let Some(rx) = &self.rx {
            // Drain pending frames so the preview uses the most recent one.
            let mut latest = None;
            loop {
                match rx.try_recv() {
                    Ok(Event::Frame(f)) => latest = Some(f),
                    Ok(Event::Status(s)) => { notice = Some(s); },
                    Ok(Event::End(e)) => { end = Some(e); break; },
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => { end = Some("Capture worker disconnected".into()); break; },
                }
            }
            if let Some(f) = latest {
                let due = self.freeze_at.map_or(false, |deadline| f.captured >= deadline);
                if !self.frozen {
                    if self.recognition_enabled && self.last_recognition.map_or(true, |t| t.elapsed() >= std::time::Duration::from_millis(500)) {
                        self.last_recognition = Some(Instant::now());
                        // Region edits, profile changes and threshold changes invalidate history.
                        let signature = format!("{}|{}|{}|{}", serde_json::to_string(&self.regions).unwrap_or_default(), self.max_distance, self.min_margin, self.stable_samples);
                        if signature != self.recognition_signature { self.recognition_rows.clear(); self.respawning.clear(); self.recognition_signature = signature; }
                        for (i, r) in self.regions.iter().enumerate() {
                            if !portrait_source(r) { continue; }
                            if let Some(pixels) = recognition::crop(&f.rgba, f.width, f.height, r.rect) {
                                let dead = portrait_state::respawning(&pixels);
                                self.respawning.insert(i, dead);
                                let row = self.recognition_rows.entry(i).or_default();
                                if dead { row.hold_respawning(); }
                                else { row.observe(&pixels, &self.templates, self.max_distance, self.min_margin, self.stable_samples); }
                            } else { self.recognition_rows.remove(&i); self.respawning.remove(&i); }
                        }
                    }
                    self.last_frame = Some(f.clone());
                    let image = egui::ColorImage::from_rgba_unmultiplied([f.width, f.height], &f.rgba);
                    if let Some(t) = &mut self.texture { t.set(image, egui::TextureOptions::LINEAR); }
                    else { self.texture = Some(ctx.load_texture("game", image, egui::TextureOptions::LINEAR)); }
                    if due {
                        self.frozen = true;
                        self.freeze_at = None;
                        self.drag_start = None;
                        self.status = "Scoreboard frame frozen".into();
                    } else {
                        self.status = format!("Capturing Overwatch.exe — {} × {}", f.width, f.height);
                    }
                }
            }
        }
        if let Some(s) = notice { self.border_notice = s; }
        if let Some(e) = end { self.stop(); self.status = e; }
        egui::TopBottomPanel::top("header").show(ctx, |ui| {
            ui.heading("VISOR LAB / Capture Studio"); ui.label("0.8.6 · experimental respawn detection");
        });
        egui::SidePanel::left("controls").default_width(240.0).show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
            ui.heading("Hero database");
            ui.label("JSON database path"); ui.text_edit_singleline(&mut self.db_path);
            if ui.button("Load / reload database").clicked() {
                match HeroDatabase::load(&self.db_path) {
                    Ok(db) => { self.hero_db = Some(db); self.selected_hero = None; self.templates.clear(); self.recognition_rows.clear(); self.recognition_status = "Reload portrait templates for this database".into(); self.db_status = "Database loaded".into(); },
                    Err(e) => { self.db_status = format!("Load failed (previous database retained): {e}"); }
                }
            }
            ui.label(&self.db_status);
            if let Some(db) = &self.hero_db {
                ui.label(format!("Version: {} · {} entries", db.database_version, db.heroes.len()));
                egui::ComboBox::from_label("Hero")
                    .selected_text(self.selected_hero.as_deref().unwrap_or("Select hero"))
                    .show_ui(ui, |ui| {
                        for name in db.heroes.keys() {
                            ui.selectable_value(&mut self.selected_hero, Some(name.clone()), name);
                        }
                    });
                if let Some(hero) = self.selected_hero.as_ref().and_then(|n| db.heroes.get(n)) {
                    ui.label(format!("{} · {} points", hero.ultimate_name, hero.ultimate_cost));
                    ui.label(format!("Passive: {} points/s", hero.passive_charge_per_second));
                    for ult in &hero.ultimates { ui.label(format!("{} — {} points", ult.name, ult.cost)); }
                    if let Some(notes) = &hero.notes { ui.label(notes); }
                }
            }
            ui.separator();
            ui.heading("Portrait recognition");
            ui.label("Dataset ZIP or legacy portrait folder");
            ui.text_edit_singleline(&mut self.portrait_path);
            if ui.button("Load / reload portraits").clicked() { self.reload_portraits(); }
            ui.label(&self.recognition_status);
            if ui.checkbox(&mut self.recognition_enabled, "Enable live recognition").changed() {
                self.recognition_rows.clear(); self.respawning.clear(); self.recognition_signature.clear(); self.last_recognition = None;
            }
            ui.add(egui::Slider::new(&mut self.max_distance, 0.0..=1.0).text("Max distance"));
            ui.add(egui::Slider::new(&mut self.min_margin, 0.0..=1.0).text("Min margin"));
            ui.add(egui::Slider::new(&mut self.stable_samples, 1..=10).text("Stable samples"));
            ui.label("Lower distance is better. Margin compares distinct heroes.");
            if ui.button("Copy recognition diagnostics").clicked() {
                ctx.copy_text(self.diagnostic_report());
            }
            if ui.add_enabled(self.last_frame.is_some(), egui::Button::new("Export portrait crops + report")).clicked() {
                self.diagnostic_status = match self.export_diagnostics() {
                    Ok(path) => format!("Saved {path}"), Err(e) => format!("Export failed: {e}"),
                };
            }
            if !self.diagnostic_status.is_empty() { ui.label(&self.diagnostic_status); }
            if self.recognition_enabled {
                let sources = self.regions.iter().filter(|r| portrait_source(r)).count();
                ui.label(format!("Portrait sources: {sources}"));
                if sources == 0 { ui.colored_label(egui::Color32::YELLOW, "No portrait sources mapped"); }
                if self.templates.is_empty() { ui.colored_label(egui::Color32::YELLOW, "No portrait templates loaded"); }
                egui::CollapsingHeader::new("Live hero detection").default_open(true).show(ui, |ui| {
                    for (i, region) in self.regions.iter().enumerate().filter(|(_, r)| portrait_source(r)) {
                        if let Some(row) = self.recognition_rows.get(&i) {
                            let best = row.best.as_ref().map(|(n,d)| format!("{n} {d:.3}")).unwrap_or_else(|| "none".into());
                            let second = row.second.as_ref().map(|(n,d)| format!("{n} {d:.3}")).unwrap_or_else(|| "none".into());
                            ui.label(format!("{}: {} | best {} | next {} | {}", region.name.trim(), if self.respawning.get(&i)==Some(&true) { "Respawning" } else { row.stable.as_deref().unwrap_or("Unknown") }, best, second, row.reason));
                        } else { ui.label(format!("{}: waiting for frame", region.name.trim())); }
                    }
                });
            }
            ui.separator();
            ui.heading("Capture controls");
            let active = self.stop.is_some();
            ui.label("Target: Overwatch.exe");
            ui.add_enabled_ui(!active, |ui| { ui.add(egui::Slider::new(&mut self.interval_ms, 100..=2000).text("Interval (ms)")); });
            ui.add_enabled_ui(!active, |ui| { ui.checkbox(&mut self.borderless, "Request borderless capture"); });
            if ui.add_enabled(!active, egui::Button::new("Start game preview")).clicked() { self.start(); }
            if ui.add_enabled(active, egui::Button::new("Stop preview")).clicked() { self.stop(); self.status = "Capture stopped".into(); }
            ui.separator(); ui.label(&self.status);
            if !self.border_notice.is_empty() { ui.label(&self.border_notice); }
            ui.separator();
            ui.heading("Freeze frame");
            ui.add_enabled_ui(active && !self.frozen, |ui| {
                ui.add(egui::Slider::new(&mut self.freeze_delay, 1..=30).text("Delay (seconds)"));
                if ui.button("Capture scoreboard after delay").clicked() {
                    self.freeze_at = Some(Instant::now() + Duration::from_secs(self.freeze_delay));
                }
                if ui.button("Freeze current frame").clicked() && self.texture.is_some() {
                    self.frozen = true; self.freeze_at = None;
                    self.status = "Frame frozen".into();
                }
            });
            if let Some(deadline) = self.freeze_at {
                let remaining = deadline.saturating_duration_since(Instant::now());
                ui.label(format!("Waiting for frame: {:.1}s — show scoreboard", remaining.as_secs_f32()));
                if ui.button("Cancel capture timer").clicked() { self.freeze_at = None; }
            }
            if self.frozen {
                ui.label("Frozen image — draw regions now");
                if ui.add_enabled(active, egui::Button::new("Resume live preview")).clicked() {
                    self.frozen = false; self.drag_start = None; self.status = "Resuming preview".into();
                }
            }
            ui.separator();
            ui.heading("Recognition regions");
            ui.checkbox(&mut self.drawing, "Draw new region");
            ui.label("Name for next region"); ui.text_edit_singleline(&mut self.region_name);
            egui::ComboBox::from_label("Type").selected_text(&self.kind).show_ui(ui, |ui| {
                for k in KINDS { ui.selectable_value(&mut self.kind, k.to_string(), k); }
            });
            egui::ScrollArea::vertical().max_height(150.0).show(ui, |ui| {
                for (i, r) in self.regions.iter().enumerate() {
                    if ui.selectable_label(self.selected == Some(i), &r.name).clicked() { self.selected = Some(i); }
                }
            });
            if let Some(i) = self.selected {
                if let Some(r) = self.regions.get_mut(i) {
                    ui.label("Selected region name"); ui.text_edit_singleline(&mut r.name);
                    egui::ComboBox::from_label("Selected type").selected_text(&r.kind).show_ui(ui, |ui| {
                        for k in KINDS { ui.selectable_value(&mut r.kind, k.to_string(), k); }
                    });
                    ui.label("Bounds (normalized 0–1)");
                    let mut bounds = r.rect;
                    for (j, label) in ["Left", "Top", "Right", "Bottom"].iter().enumerate() {
                        ui.horizontal(|ui| { ui.label(*label); ui.add(egui::DragValue::new(&mut bounds[j]).speed(0.001).range(0.0..=1.0)); });
                    }
                    if valid_rect(bounds) { r.rect = bounds; }
                    if ui.button("Delete selected").clicked() { self.regions.remove(i); self.selected = None; self.edit_drag = None; }
                }
            }
            ui.separator();
            ui.heading("Duplicate & distribute");
            ui.label("Select a template region above. Copies retain its size and type.");
            ui.add_enabled_ui(self.selected.is_some() && !self.drawing, |ui| {
                ui.add(egui::DragValue::new(&mut self.copies).range(1..=30).prefix("Copies: "));
                ui.label("Spacing is the offset per copy, in image fractions.");
                ui.horizontal(|ui| { ui.selectable_value(&mut self.axis, 0, "Horizontal"); ui.selectable_value(&mut self.axis, 1, "Vertical"); });
                if self.axis == 0 {
                    ui.add(egui::DragValue::new(&mut self.step_x).speed(0.001).range(-1.0..=1.0).prefix("X step: "));
                } else {
                    ui.add(egui::DragValue::new(&mut self.step_y).speed(0.001).range(-1.0..=1.0).prefix("Y step: "));
                }
                ui.label("Name prefix (blank uses selected name)"); ui.text_edit_singleline(&mut self.prefix);
                ui.add(egui::DragValue::new(&mut self.start_number).range(1..=999).prefix("First number: "));
                if ui.button("Create distributed copies").clicked() {
                    if let Some(i) = self.selected {
                        if let Some(template) = self.regions.get(i).cloned() {
                            let (dx, dy) = if self.axis == 0 { (self.step_x, 0.0) } else { (0.0, self.step_y) };
                            let prefix = if self.prefix.trim().is_empty() { template.name.clone() } else { self.prefix.trim().to_string() };
                            let mut new = Vec::new();
                            for n in 1..=self.copies {
                                let x = dx * n as f32; let y = dy * n as f32;
                                let r = [template.rect[0]+x, template.rect[1]+y, template.rect[2]+x, template.rect[3]+y];
                                if !valid_rect(r) { break; }
                                new.push(Region { name: format!("{} {}", prefix, self.start_number+n-1), kind: template.kind.clone(), rect: r });
                            }
                            if new.len() == self.copies {
                                self.regions.extend(new); self.editor_status = format!("Created {} copies", self.copies);
                            } else { self.editor_status = "No copies created: distribution extends outside image. Reduce spacing or count.".into(); }
                        }
                    }
                }
            });
            ui.separator(); ui.label("Profile file path"); ui.text_edit_singleline(&mut self.profile_path);
            ui.horizontal(|ui| {
                if ui.button("Save").clicked() {
                    self.editor_status = match serde_json::to_string_pretty(&Profile { regions: self.regions.clone() }) {
                        Ok(s) => match std::fs::write(&self.profile_path, s) { Ok(()) => "Profile saved".into(), Err(e) => e.to_string() },
                        Err(e) => e.to_string(),
                    };
                }
                if ui.button("Load").clicked() {
                    let result = std::fs::read_to_string(&self.profile_path).map_err(|e| e.to_string())
                        .and_then(|s| serde_json::from_str::<Profile>(&s).map_err(|e| e.to_string()));
                    match result {
                        Ok(p) if p.regions.iter().all(|r| valid_rect(r.rect)) => { self.regions = p.regions; self.selected = None; self.edit_drag = None; self.editor_status = "Profile loaded".into(); },
                        Ok(_) => self.editor_status = "Invalid region coordinates".into(),
                        Err(e) => self.editor_status = e,
                    }
                }
            });
            ui.label(&self.editor_status);
            ui.separator(); ui.label("Window capture only. Minimized or exclusive-fullscreen games may stop updating.");
            });
        });
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading(if self.frozen { "Frozen frame" } else { "Overwatch preview" });
            if let Some(t) = &self.texture {
                let size = t.size_vec2(); let available = ui.available_size();
                let scale = (available.x / size.x).min(available.y * 0.72 / size.y).min(1.0).max(0.01);
                let (rect, response) = ui.allocate_exact_size(size * scale, egui::Sense::click_and_drag());
                let painter = ui.painter();
                painter.image(t.id(), rect, egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
                let to_screen = |r: [f32; 4]| egui::Rect::from_min_max(
                    rect.min + egui::vec2(r[0]*rect.width(), r[1]*rect.height()),
                    rect.min + egui::vec2(r[2]*rect.width(), r[3]*rect.height()));
                for (i, r) in self.regions.iter().enumerate() {
                    let rr = to_screen(r.rect);
                    let color = if self.selected == Some(i) { egui::Color32::YELLOW } else { egui::Color32::LIGHT_GREEN };
                    painter.rect_stroke(rr, 0.0, egui::Stroke::new(2.0, color));
                    painter.text(rr.left_top(), egui::Align2::LEFT_BOTTOM, &r.name, egui::FontId::proportional(13.0), color);
                    if self.recognition_enabled && portrait_source(r) {
                        if let Some(row) = self.recognition_rows.get(&i) {
                            let label = if self.respawning.get(&i)==Some(&true) { "Respawning" } else { row.stable.as_deref().unwrap_or("Unknown") };
                            painter.text(rr.left_bottom(), egui::Align2::LEFT_TOP, label, egui::FontId::proportional(14.0), egui::Color32::WHITE);
                        }
                    }
                }
                if self.drawing {
                    self.edit_drag = None;
                    if response.drag_started() { self.drag_start = ctx.input(|i| i.pointer.press_origin()).map(|p| clamp_point(p, rect)); }
                    if let (Some(start), Some(p)) = (self.drag_start, response.interact_pointer_pos()) {
                        let rr = egui::Rect::from_two_pos(start, clamp_point(p, rect));
                        painter.rect_stroke(rr, 0.0, egui::Stroke::new(2.0, egui::Color32::YELLOW));
                        if response.drag_stopped() {
                            let r = [(rr.min.x-rect.min.x)/rect.width(), (rr.min.y-rect.min.y)/rect.height(),
                                     (rr.max.x-rect.min.x)/rect.width(), (rr.max.y-rect.min.y)/rect.height()];
                            if valid_rect(r) && rr.width() >= 3.0 && rr.height() >= 3.0 {
                                self.regions.push(Region { name: self.region_name.clone(), kind: self.kind.clone(), rect: r });
                                self.selected = Some(self.regions.len()-1); self.drawing = false;
                            }
                            self.drag_start = None;
                        }
                    }
                } else {
                    self.drag_start = None;
                    // Selected region takes priority at overlaps; otherwise use topmost hit.
                    if response.drag_started() {
                        if let Some(p) = ctx.input(|i| i.pointer.press_origin()) {
                            if let Some((i,h)) = hit_region(&self.regions, self.selected, rect, p) {
                                self.selected = Some(i);
                                self.edit_drag = Some(EditDrag { index: i, handle: h, original: self.regions[i].rect, start: p });
                            }
                        }
                    }
                    if let Some(d) = self.edit_drag {
                        if let Some(p) = response.interact_pointer_pos() {
                            if let Some(r) = self.regions.get_mut(d.index) {
                                let delta = p - d.start;
                                r.rect = edit_bounds(d.original, d.handle, delta.x / rect.width(), delta.y / rect.height());
                            }
                        }
                        if response.drag_stopped() || !ctx.input(|i| i.pointer.primary_down()) { self.edit_drag = None; }
                    }
                    if response.clicked() {
                        self.selected = response.interact_pointer_pos().and_then(|p| hit_region(&self.regions, self.selected, rect, p)).map(|(i,_)| i);
                    }
                    if let Some(r) = self.selected.and_then(|i| self.regions.get(i)) {
                        let rr = to_screen(r.rect);
                        for p in handle_points(rr) {
                            painter.rect_filled(egui::Rect::from_center_size(p, egui::vec2(7.0,7.0)), 1.0, egui::Color32::YELLOW);
                        }
                    }
                }
                if let Some(r) = self.selected.and_then(|i| self.regions.get(i)) {
                    ui.separator(); ui.label(format!("Crop preview: {} ({})", r.name, r.kind));
                    let uv = egui::Rect::from_min_max(egui::pos2(r.rect[0],r.rect[1]), egui::pos2(r.rect[2],r.rect[3]));
                    let crop = egui::vec2(size.x*uv.width(), size.y*uv.height());
                    let factor = (ui.available_width()/crop.x).min(160.0/crop.y).min(1.0);
                    ui.add(egui::Image::new((t.id(), crop*factor)).uv(uv));
                    if self.recognition_enabled {
                        if let Some(row) = self.selected.and_then(|i| self.recognition_rows.get(&i)) {
                            ui.label(format!("Confirmed: {} · {}", row.stable.as_deref().unwrap_or("Unknown"), row.reason));
                            if let Some((name, distance)) = &row.best { ui.label(format!("Best: {name} · distance {distance:.3}")); }
                            if let Some((name, distance)) = &row.second { ui.label(format!("Runner-up: {name} · distance {distance:.3}")); }
                        }
                    }
                }
            } else { ui.label("Start Overwatch, then start the game preview."); }
        });
        if self.stop.is_some() { ctx.request_repaint_after(Duration::from_millis(100)); }
    }
}
fn hit_region(regions: &[Region], selected: Option<usize>, image: egui::Rect, p: egui::Pos2) -> Option<(usize, Handle)> {
    let screen = |r: [f32;4]| egui::Rect::from_min_max(
        image.min + egui::vec2(r[0]*image.width(), r[1]*image.height()),
        image.min + egui::vec2(r[2]*image.width(), r[3]*image.height()));
    if let Some(i) = selected {
        if let Some(r) = regions.get(i) {
            if let Some(h) = hit_handle(screen(r.rect), p) { return Some((i,h)); }
        }
    }
    regions.iter().enumerate().rev().find_map(|(i,r)| hit_handle(screen(r.rect),p).map(|h| (i,h)))
}
fn clamp_point(p: egui::Pos2, r: egui::Rect) -> egui::Pos2 {
    egui::pos2(p.x.clamp(r.min.x,r.max.x), p.y.clamp(r.min.y,r.max.y))
}
fn handle_points(r: egui::Rect) -> [egui::Pos2; 8] {
    [r.left_top(), r.right_top(), r.left_bottom(), r.right_bottom(),
     r.left_center(), r.right_center(), r.center_top(), r.center_bottom()]
}
fn hit_handle(r: egui::Rect, p: egui::Pos2) -> Option<Handle> {
    let handles = [Handle::TopLeft, Handle::TopRight, Handle::BottomLeft, Handle::BottomRight,
                   Handle::Left, Handle::Right, Handle::Top, Handle::Bottom];
    for (point,h) in handle_points(r).iter().zip(handles.iter()) {
        if point.distance(p) <= 7.0 { return Some(*h); }
    }
    // Edges can be grabbed anywhere along their length, not only at the midpoint.
    let tol = 5.0;
    if p.y >= r.top() && p.y <= r.bottom() {
        if (p.x-r.left()).abs() <= tol { return Some(Handle::Left); }
        if (p.x-r.right()).abs() <= tol { return Some(Handle::Right); }
    }
    if p.x >= r.left() && p.x <= r.right() {
        if (p.y-r.top()).abs() <= tol { return Some(Handle::Top); }
        if (p.y-r.bottom()).abs() <= tol { return Some(Handle::Bottom); }
    }
    if r.contains(p) { Some(Handle::Move) } else { None }
}
fn edit_bounds(mut r: [f32; 4], h: Handle, dx: f32, dy: f32) -> [f32; 4] {
    use Handle::*;
    if h == Move {
        let x = dx.clamp(-r[0], 1.0-r[2]); let y = dy.clamp(-r[1], 1.0-r[3]);
        r[0]+=x; r[2]+=x; r[1]+=y; r[3]+=y; return r;
    }
    let min = 0.001_f32;
    if matches!(h, Left|TopLeft|BottomLeft) { r[0]=(r[0]+dx).clamp(0.0,(r[2]-min).max(0.0)); }
    if matches!(h, Right|TopRight|BottomRight) { r[2]=(r[2]+dx).clamp((r[0]+min).min(1.0),1.0); }
    if matches!(h, Top|TopLeft|TopRight) { r[1]=(r[1]+dy).clamp(0.0,(r[3]-min).max(0.0)); }
    if matches!(h, Bottom|BottomLeft|BottomRight) { r[3]=(r[3]+dy).clamp((r[1]+min).min(1.0),1.0); }
    r
}
fn valid_rect(r: [f32; 4]) -> bool {
    r.iter().all(|v| v.is_finite() && *v >= 0.0 && *v <= 1.0) && r[2] > r[0] && r[3] > r[1]
}
fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions { viewport: egui::ViewportBuilder::default().with_inner_size([1100.0, 720.0]), ..Default::default() };
    eframe::run_native("Visor Lab", options, Box::new(|_| Ok(Box::new(App::default()))))
}
