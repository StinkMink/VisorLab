//! Offline portrait templates and conservative per-region recognition.
use std::{collections::BTreeMap, fs, io::Read, path::Path};
use crate::hero_db::HeroDatabase;
const SIDE: usize = 48;
const CHANNELS: usize = 3;
#[derive(Clone)]
pub struct Template { pub hero: String, pixels: Vec<u8> }
#[derive(Clone, Debug, Default)]
pub struct ResultRow { pub best: Option<(String, f32)>, pub second: Option<(String, f32)>, pub accepted: bool, pub reason: String, pub stable: Option<String>, pending: Option<String>, streak: u32, misses: u32 }

/// Input is tightly packed RGBA, rect is normalized to the full frame.
pub fn crop(rgba: &[u8], w: usize, h: usize, r: [f32; 4]) -> Option<Vec<u8>> {
    if w == 0 || h == 0 || rgba.len() != w.checked_mul(h)?.checked_mul(4)? ||
        !r.iter().all(|v| v.is_finite() && *v >= 0.0 && *v <= 1.0) || r[2] <= r[0] || r[3] <= r[1] { return None; }
    // Bilinear sampling keeps small captured portraits and larger references
    // on the same grid without nearest-neighbor aliasing. Preserve RGB.
    let mut out = Vec::with_capacity(SIDE * SIDE * CHANNELS);
    for y in 0..SIDE { for x in 0..SIDE {
        let sx = ((r[0] as f64 + (r[2]-r[0]) as f64 * (x as f64+0.5)/SIDE as f64)*w as f64 - 0.5).clamp(0., (w-1) as f64);
        let sy = ((r[1] as f64 + (r[3]-r[1]) as f64 * (y as f64+0.5)/SIDE as f64)*h as f64 - 0.5).clamp(0., (h-1) as f64);
        let x0=sx.floor() as usize; let y0=sy.floor() as usize;
        let x1=(x0+1).min(w-1); let y1=(y0+1).min(h-1);
        let fx=sx-x0 as f64; let fy=sy-y0 as f64;
        for c in 0..CHANNELS {
            let at=|xx:usize, yy:usize| rgba[(yy*w+xx)*4+c] as f64;
            let top=at(x0,y0)*(1.-fx)+at(x1,y0)*fx;
            let bot=at(x0,y1)*(1.-fx)+at(x1,y1)*fx;
            out.push((top*(1.-fy)+bot*fy).round() as u8);
        }
    }} Some(out)
}
/// Each immediate subdirectory must exactly match a metadata key. PNG files
/// are cropped portraits, not full scoreboard screenshots. Alpha is ignored.
pub fn load(dir: &Path, db: &HeroDatabase) -> Result<(Vec<Template>, Vec<String>), String> {
    if dir.is_file() { return load_archive(dir, db); }
    let mut templates = Vec::new(); let mut warnings = Vec::new();
    let mut dirs: Vec<_> = fs::read_dir(dir).map_err(|e| format!("{}: {e}",dir.display()))?.collect::<Result<_,_>>().map_err(|e| e.to_string())?;
    dirs.sort_by_key(|e| e.file_name());
    for entry in dirs {
        let path=entry.path(); if !path.is_dir() { continue; }
        let name=entry.file_name().to_string_lossy().into_owned();
        if !db.heroes.contains_key(&name) { warnings.push(format!("Unknown hero folder: {name}")); continue; }
        let mut files: Vec<_> = fs::read_dir(&path).map_err(|e| e.to_string())?.collect::<Result<_,_>>().map_err(|e| e.to_string())?;
        files.sort_by_key(|e| e.file_name());
        for file in files {
            let p=file.path(); if !p.extension().and_then(|s| s.to_str()).map_or(false, |s| s.eq_ignore_ascii_case("png")) { continue; }
            let image = match image::open(&p) { Ok(i) => i.to_rgba8(), Err(e) => { warnings.push(format!("{}: {e}",p.display())); continue; } };
            if let Some(pixels)=crop(image.as_raw(),image.width() as usize,image.height() as usize,[0.,0.,1.,1.]) { templates.push(Template {hero:name.clone(),pixels}); }
        }
    }
    Ok((templates,warnings))
}
// Compare RGB and local luminance gradients. A small translation search
// tolerates minor crop alignment differences; a penalty favors exact alignment.
fn distance(a: &[u8], b: &[u8], dx:i32, dy:i32) -> f32 {
    let mut color=0u64; let mut edge=0u64; let mut n=0u64;
    let lum=|p:&[u8], i:usize| -> i32 {
        (77*p[i] as i32+150*p[i+1] as i32+29*p[i+2] as i32)/256
    };
    // Keep a one-pixel gradient border even at the maximum +/-2 offset.
    for y in 3..SIDE-3 { for x in 3..SIDE-3 {
        let i=(y*SIDE+x)*CHANNELS;
        let j=(((y as i32+dy) as usize)*SIDE+(x as i32+dx) as usize)*CHANNELS;
        for c in 0..CHANNELS { color+=u64::from(a[i+c].abs_diff(b[j+c])); }
        let ax=lum(a,i+CHANNELS)-lum(a,i-CHANNELS);
        let bx=lum(b,j+CHANNELS)-lum(b,j-CHANNELS);
        let ay=lum(a,i+SIDE*CHANNELS)-lum(a,i-SIDE*CHANNELS);
        let by=lum(b,j+SIDE*CHANNELS)-lum(b,j-SIDE*CHANNELS);
        edge+=(ax-bx).unsigned_abs() as u64+(ay-by).unsigned_abs() as u64;
        n+=1;
    }}
    let rgb=color as f32/(n as f32*3.*255.);
    let gradient=edge as f32/(n as f32*4.*255.);
    0.75*rgb+0.25*gradient+0.001*(dx.abs()+dy.abs()) as f32
}
fn rank(pixels: &[u8], templates: &[Template]) -> Vec<(String,f32)> {
    if pixels.len()!=SIDE*SIDE*CHANNELS { return Vec::new(); }
    // Screen every template at zero offset; refine only the best distinct heroes.
    // This avoids 25 full comparisons per template on every captured frame.
    let mut candidates=BTreeMap::<String,(usize,f32)>::new();
    for (idx,t) in templates.iter().enumerate() {
        if t.pixels.len()!=pixels.len() { continue; }
        let d=distance(pixels,&t.pixels,0,0);
        candidates.entry(t.hero.clone()).and_modify(|v| {if d<v.1 {*v=(idx,d)}}).or_insert((idx,d));
    }
    let mut ranked:Vec<_>=candidates.into_iter().collect();
    ranked.sort_by(|a,b| a.1.1.total_cmp(&b.1.1).then_with(|| a.0.cmp(&b.0)));
    for (_, (idx,score)) in ranked.iter_mut().take(4) {
        for dy in -2..=2 { for dx in -2..=2 {
            if dx==0 && dy==0 { continue; }
            *score=score.min(distance(pixels,&templates[*idx].pixels,dx,dy));
        }}
    }
    let mut out:Vec<_>=ranked.into_iter().map(|(hero,(_,score))|(hero,score)).collect();
    out.sort_by(|a,b| a.1.total_cmp(&b.1).then_with(|| a.0.cmp(&b.0))); out
}
impl ResultRow {
    pub fn hold_respawning(&mut self) {
        self.pending=None; self.streak=0; self.misses=0; self.accepted=false;
        self.best=None; self.second=None; self.reason="respawning (identity retained)".into();
    }
    pub fn observe(&mut self, pixels: &[u8], templates: &[Template], max: f32, margin: f32, required: u32) {
        let ranked=rank(pixels,templates);
        self.best=ranked.first().cloned(); self.second=ranked.get(1).cloned();
        self.accepted=match (&self.best,&self.second) {
            (Some((_,a)),Some((_,b))) => max.is_finite() && margin.is_finite() && max>=0. && max<=1. && margin>=0. && *a<=max && *b>*a && b-a>=margin,
            _ => false,
        };
        self.reason = match (&self.best, &self.second) {
            (None, _) => "no templates".into(),
            (_, None) => "need two distinct heroes".into(),
            (Some((_, a)), Some((_, b))) if !max.is_finite() || !margin.is_finite() || max < 0. || max > 1. || margin < 0. => "invalid thresholds".into(),
            (Some((_, a)), Some((_, _))) if *a > max => format!("distance {:.3} > {:.3}", a, max),
            (Some((_, a)), Some((_, b))) if b <= a || b-a < margin => format!("margin {:.3} below required {:.3}", b-a, margin),
            _ => "accepted".into(),
        };
        if self.accepted {
            let hero=self.best.as_ref().unwrap().0.clone(); self.misses=0;
            if self.pending.as_ref()==Some(&hero) { self.streak=self.streak.saturating_add(1); }
            else { self.pending=Some(hero); self.streak=1; }
            if self.streak>=required.max(1) { self.stable=self.pending.clone(); }
        } else {
            self.pending=None; self.streak=0; self.misses=self.misses.saturating_add(1);
            // Do not leave stale labels visible indefinitely.
            if self.misses>=required.max(1) { self.stable=None; }
        }
    }
}
#[cfg(test)] mod tests {
    use super::*;
    #[test] fn crop_validates_and_samples() {
        assert!(crop(&[],0,0,[0.,0.,1.,1.]).is_none());
        assert!(crop(&[0;4],1,1,[0.,0.,f32::NAN,1.]).is_none());
        let p=crop(&[255,0,0,255],1,1,[0.,0.,1.,1.]).unwrap(); assert!(p.chunks_exact(3).all(|x| x==[255,0,0]));
    }
    #[test] fn all_alignment_offsets_are_in_bounds() {
        let a=vec![0;SIDE*SIDE*CHANNELS];
        let b=vec![255;SIDE*SIDE*CHANNELS];
        for dy in -2..=2 { for dx in -2..=2 {
            assert!(distance(&a,&b,dx,dy).is_finite());
        }}
    }
    #[test] fn color_distinguishes_equal_luminance() {
        let red=crop(&[255,0,0,255],1,1,[0.,0.,1.,1.]).unwrap();
        let green=crop(&[0,131,0,255],1,1,[0.,0.,1.,1.]).unwrap();
        let templates=vec![Template{hero:"Red".into(),pixels:red.clone()},
                           Template{hero:"Green".into(),pixels:green}];
        let ranked=rank(&red,&templates);
        assert_eq!(ranked[0].0,"Red");
        assert_eq!(ranked[0].1,0.);
        assert!(ranked[1].1>0.);
    }
    #[test] fn invalid_feature_length_is_rejected() {
        assert!(rank(&[0;4],&[]).is_empty());
    }
    #[test] fn decisions_require_margin_and_stability() {
        let mut t=vec![Template{hero:"Ana".into(),pixels:vec![0;SIDE*SIDE*CHANNELS]},Template{hero:"Ashe".into(),pixels:vec![255;SIDE*SIDE*CHANNELS]}];
        let mut r=ResultRow::default(); r.observe(&vec![0;SIDE*SIDE*CHANNELS],&t,0.1,0.1,2); assert!(r.stable.is_none());
        r.observe(&vec![0;SIDE*SIDE*CHANNELS],&t,0.1,0.1,2); assert_eq!(r.stable.as_deref(),Some("Ana"));
        t[1].pixels=vec![0;SIDE*SIDE*CHANNELS]; r.observe(&vec![0;SIDE*SIDE*CHANNELS],&t,0.1,0.,2); assert!(!r.accepted);
        r.observe(&vec![0;SIDE*SIDE*CHANNELS],&t,0.1,0.,2); assert!(r.stable.is_none());
    }
}

// Dataset Studio export: manifest labels, not filenames or OCR, are authoritative.
#[derive(serde::Deserialize)]
struct DatasetManifest {
    format_version: u32,
    samples: Vec<DatasetSample>,
}
#[derive(serde::Deserialize)]
struct DatasetSample { label: String, image: String }

/// Read a Dataset Studio ZIP directly, without extracting or modifying it.
/// Unknown labels and damaged images are reported and skipped.
pub fn load_archive(path: &Path, db: &HeroDatabase) -> Result<(Vec<Template>, Vec<String>), String> {
    let file = fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| format!("Invalid dataset ZIP: {e}"))?;
    let manifest: DatasetManifest = {
        let entry = zip.by_name("manifest.json").map_err(|e| format!("Missing manifest.json: {e}"))?;
        if entry.size() > 8 * 1024 * 1024 { return Err("Dataset manifest too large".into()); }
        serde_json::from_reader(entry).map_err(|e| format!("Invalid dataset manifest: {e}"))?
    };
    if manifest.format_version != 1 { return Err(format!("Unsupported dataset format {}", manifest.format_version)); }
    let mut templates = Vec::new();
    let mut warnings = Vec::new();
    for sample in manifest.samples {
        if !db.heroes.contains_key(&sample.label) {
            warnings.push(format!("Unknown hero label: {}", sample.label)); continue;
        }
        // Only accept simple relative PNG paths under portraits/.
        let name = &sample.image;
        if !name.starts_with("portraits/") || !name.ends_with(".png") || name.contains('\\')
            || name.split('/').any(|part| part.is_empty() || part == "." || part == "..") {
            warnings.push(format!("Invalid image path: {name}")); continue;
        }
        let image = (|| -> Result<Vec<u8>, String> {
            let mut entry = zip.by_name(name).map_err(|e| e.to_string())?;
            if entry.size() > 16 * 1024 * 1024 { return Err("image too large".into()); }
            let mut bytes = Vec::new();
            entry.by_ref().take(16 * 1024 * 1024 + 1).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
            if bytes.len() > 16 * 1024 * 1024 { return Err("image too large".into()); }
            let mut reader = image::ImageReader::with_format(std::io::Cursor::new(bytes), image::ImageFormat::Png);
            let mut limits = image::Limits::default();
            limits.max_image_width = Some(4096); limits.max_image_height = Some(4096);
            reader.limits(limits);
            let img = reader.decode().map_err(|e| e.to_string())?.to_rgba8();
            crop(img.as_raw(), img.width() as usize, img.height() as usize, [0.,0.,1.,1.]).ok_or_else(|| "invalid image dimensions".into())
        })();
        match image {
            Ok(pixels) => templates.push(Template { hero: sample.label, pixels }),
            Err(e) => warnings.push(format!("{name}: {e}")),
        }
    }
    Ok((templates, warnings))
}
