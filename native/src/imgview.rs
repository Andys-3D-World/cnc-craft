//! BILDER AUF DER ZEICHENFLÄCHE – wie displayed()/drawImageShape in src/raster/imageShape.ts:
//! - Quellbild (Graustufen) je `src` einmal lesen, gerastert wird je Form im Hintergrund (eigener Thread, rayon in
//!   imgraster.rs auf allen Kernen); bis das Ergebnis da ist, bleibt das bisherige Bild stehen (beim Skalieren gestreckt)
//! - ändert sich nur die Größe (Ziehen mit der Maus), wird erst gerechnet, wenn sie 250 ms still steht (SETTLE)
//! - je Form höchstens eine Rechnung zugleich; was sich währenddessen ändert, kommt danach dran (immer der neueste Stand)
//! - gezeigt wird das gerasterte Ergebnis (gebrannt = dunkelbraun, frei = helles Holz) als Textur mit Stufen
//!   (je halbe Größe), damit ein großes Foto auch weit herausgezoomt ruhig aussieht; vergrößert scharfe Punkte
use crate::picture::{self, Burn, Fail, Source};
use eframe::egui;
use serde_json::Value;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::{mpsc, Arc};

/// so lange muss die Größe still stehen, bevor neu gerechnet wird (Sekunden)
const SETTLE: f64 = 0.25;
/// kleinste Stufe der Textur (längste Seite)
const MIN_LEVEL: usize = 128;

/// ein Bild für die Ansicht: Ecken (Welt-Pixel, unten links, unten rechts, oben rechts, oben links) und die Textur-Stufen
pub struct Draw {
    pub corners: [[f32; 2]; 4],
    /// (Textur, Breite) je Stufe, größte zuerst; leer = lädt noch (helle Fläche)
    pub levels: Vec<(egui::TextureId, usize)>,
    /// Deckkraft 0–1 (laserview.rs, drawlayers.rs)
    pub alpha: f32,
}

/// Kennung des Quellbilds: Länge und Stücke vom Ende und aus der Mitte (wie der Schlüssel der App: Länge + Ende)
pub fn src_key(src: &str) -> u64 {
    let b = src.as_bytes();
    let mut h = std::collections::hash_map::DefaultHasher::new();
    b.len().hash(&mut h);
    b[b.len().saturating_sub(256)..].hash(&mut h);
    let m = b.len() / 2;
    b[m.saturating_sub(64)..(m + 64).min(b.len())].hash(&mut h);
    h.finish()
}

/// Schlüssel eines Ergebnisses: alle Einstellungen außer dem Bild, Rastergröße, Quellbild (resultKey)
pub fn result_key(img: &Value, gw: usize, gh: usize, src: u64) -> String {
    let mut s = String::new();
    if let Some(o) = img.as_object() {
        for (k, v) in o.iter().filter(|(k, _)| k.as_str() != "src") {
            s.push_str(k);
            s.push('=');
            s.push_str(&v.to_string());
            s.push(';');
        }
    }
    format!("{s}|{gw}x{gh}|{src:x}")
}

/// Textur-Stufen aus den Vorschau-Punkten: Stufe 0 höchstens `max_side`, dann je halbe Größe (Mittelwert aus 2 × 2)
pub fn levels(px: Vec<u8>, w: usize, h: usize, max_side: usize) -> Vec<(usize, usize, Vec<u8>)> {
    let (mut px, mut w, mut h) = (px, w, h);
    while w > max_side || h > max_side {
        (px, w, h) = half(&px, w, h);
    }
    let mut out = vec![];
    loop {
        let stop = w.max(h) <= MIN_LEVEL || w < 2 || h < 2;
        let next = (!stop).then(|| half(&px, w, h));
        out.push((w, h, px));
        match next {
            Some(n) => (px, w, h) = n,
            None => break,
        }
    }
    out
}

/// halbe Größe (aufgerundet), jeder neue Punkt = Mittel der Punkte darunter
fn half(px: &[u8], w: usize, h: usize) -> (Vec<u8>, usize, usize) {
    let (nw, nh) = (w.div_ceil(2).max(1), h.div_ceil(2).max(1));
    let mut out = vec![0u8; nw * nh * 4];
    for y in 0..nh {
        for x in 0..nw {
            let mut sum = [0u32; 4];
            let mut n = 0;
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let (sx, sy) = (2 * x + dx, 2 * y + dy);
                if sx < w && sy < h {
                    let i = (sy * w + sx) * 4;
                    for c in 0..4 {
                        sum[c] += px[i + c] as u32;
                    }
                    n += 1;
                }
            }
            let o = (y * nw + x) * 4;
            for c in 0..4 {
                out[o + c] = ((sum[c] + n / 2) / n) as u8;
            }
        }
    }
    (out, nw, nh)
}

/// welche Stufe für so viele Bildschirm-Punkte in der Breite (die kleinste, die noch mindestens so breit ist)
pub fn pick_level(widths: &[usize], screen_w: f32) -> usize {
    let mut best = 0;
    for (i, &w) in widths.iter().enumerate() {
        if w as f32 >= screen_w {
            best = i;
        }
    }
    best
}

enum Src {
    Loading,
    Ready(Arc<Source>),
    Failed(Fail),
}

struct Shown {
    key: String,
    gw: usize,
    gh: usize,
    tex: Vec<egui::TextureHandle>,
    burn: Arc<Burn>,
}

enum Msg {
    Source(u64, Result<Arc<Source>, Fail>),
    Done { id: String, key: String, burn: Arc<Burn>, levels: Vec<(usize, usize, Vec<u8>)> },
    Failed { id: String },
}

pub struct ImgCache {
    sources: HashMap<u64, Src>,
    shown: HashMap<String, Shown>,
    /// je Form: Schlüssel der Rechnung, die gerade läuft
    running: HashMap<String, String>,
    /// je Form: zuletzt gesehene neue Rastergröße und seit wann
    size_change: HashMap<String, ((usize, usize), f64)>,
    tx: mpsc::Sender<Msg>,
    rx: mpsc::Receiver<Msg>,
    t0: std::time::Instant,
    /// Materialansicht (matview.rs): gebrannte Punkte in dieser Farbe, sonst durchsichtig (tintCanvas in imageShape.ts)
    pub tint: Option<[f64; 3]>,
    /// je Form: gefärbte Stufen (Schlüssel der Rechnung, Farbe, Texturen)
    tinted: HashMap<String, (String, [u8; 3], Vec<egui::TextureHandle>)>,
}

impl Default for ImgCache {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        ImgCache { sources: HashMap::new(), shown: HashMap::new(), running: HashMap::new(), size_change: HashMap::new(), tx, rx, t0: std::time::Instant::now(), tint: None, tinted: HashMap::new() }
    }
}

impl ImgCache {
    /// Quellbild schon bekannt (gerade eingefügt: die App rechnet in dieser Sitzung mit den Punkten vor dem Speichern)
    pub fn prime(&mut self, src: &str, s: Source) {
        self.sources.insert(src_key(src), Src::Ready(Arc::new(s)));
    }

    /// Quellbild einer Bild-Form; beim ersten Mal wird im Hintergrund gelesen (dann None)
    pub fn source(&mut self, ctx: &egui::Context, src: &str) -> Option<Arc<Source>> {
        let k = src_key(src);
        match self.sources.get(&k) {
            Some(Src::Ready(s)) => return Some(s.clone()),
            Some(_) => return None,
            None => {}
        }
        self.sources.insert(k, Src::Loading);
        let (tx, src, ctx) = (self.tx.clone(), src.to_string(), ctx.clone());
        std::thread::spawn(move || {
            let r = picture::source_of_src(&src).map(Arc::new);
            let _ = tx.send(Msg::Source(k, r));
            ctx.request_repaint();
        });
        None
    }

    /// Fehler beim Lesen des Quellbilds (für einen Hinweis im Objekt-Reiter); `k` = src_key
    pub fn failed_key(&self, k: u64) -> Option<&Fail> {
        match self.sources.get(&k) {
            Some(Src::Failed(f)) => Some(f),
            _ => None,
        }
    }

    /// fertig gelesenes Quellbild zu `k` = src_key (sonst None, auch während es noch lädt)
    pub fn ready(&self, k: u64) -> Option<Arc<Source>> {
        match self.sources.get(&k) {
            Some(Src::Ready(s)) => Some(s.clone()),
            _ => None,
        }
    }

    /// zuletzt gezeigtes Ergebnis einer Form (für die Zeit-Schätzung)
    pub fn shown_burn(&self, id: &str) -> Option<Arc<Burn>> {
        self.shown.get(id).map(|s| s.burn.clone())
    }

    /// Ergebnisse aus dem Hintergrund übernehmen (Texturen hochladen)
    fn receive(&mut self, ctx: &egui::Context) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Source(k, r) => {
                    self.sources.insert(
                        k,
                        match r {
                            Ok(s) => Src::Ready(s),
                            Err(f) => Src::Failed(f),
                        },
                    );
                }
                Msg::Done { id, key, burn, levels } => {
                    if self.running.get(&id) == Some(&key) {
                        self.running.remove(&id);
                    }
                    let opt = egui::TextureOptions { magnification: egui::TextureFilter::Nearest, minification: egui::TextureFilter::Linear, ..Default::default() };
                    let tex = levels
                        .into_iter()
                        .enumerate()
                        .map(|(i, (w, h, px))| ctx.load_texture(format!("img-{id}-{i}"), egui::ColorImage::from_rgba_unmultiplied([w, h], &px), opt))
                        .collect();
                    let (gw, gh) = (burn.gw, burn.gh);
                    self.shown.insert(id, Shown { key, gw, gh, tex, burn });
                }
                Msg::Failed { id } => {
                    self.running.remove(&id);
                }
            }
        }
    }

    /// gezeigte Stufen einer Form: ohne Materialansicht das gerasterte Bild, sonst einmal je Ergebnis und Farbe gefärbt
    fn shown_levels(&mut self, ctx: &egui::Context, id: &str, max_side: usize) -> Vec<(egui::TextureId, usize)> {
        let Some(sh) = self.shown.get(id) else { return Vec::new() };
        let Some(t) = self.tint else { return sh.tex.iter().map(|t| (t.id(), t.resolution()[0])).collect() };
        let c = t.map(|v| v.round().clamp(0.0, 255.0) as u8);
        if !self.tinted.get(id).is_some_and(|(k, tc, _)| *k == sh.key && *tc == c) {
            let opt = egui::TextureOptions { magnification: egui::TextureFilter::Nearest, minification: egui::TextureFilter::Linear, ..Default::default() };
            let px = crate::imgextra::pixels(&sh.burn.burn, Some(t));
            let tex = levels(px, sh.burn.gw, sh.burn.gh, max_side)
                .into_iter()
                .enumerate()
                .map(|(i, (w, h, px))| ctx.load_texture(format!("imgt-{id}-{i}"), egui::ColorImage::from_rgba_unmultiplied([w, h], &px), opt))
                .collect();
            self.tinted.insert(id.to_string(), (sh.key.clone(), c, tex));
        }
        self.tinted[id].2.iter().map(|t| (t.id(), t.resolution()[0])).collect()
    }

    /// Bilder der gezeigten Formen für dieses Bild; startet Rechnungen, wo nötig
    /// `layers` = Laser-Ebenen des Projekts: Ein Bild kann ihren Linienabstand nehmen. Gezeigt wird immer das gerade Raster,
    /// Winkel und „über Kreuz“ sieht man in der Simulation
    pub fn frame<'a>(&mut self, ctx: &egui::Context, shapes: impl IntoIterator<Item = &'a Value>, layers: &[Value], active: Option<&str>) -> Vec<Draw> {
        self.receive(ctx);
        let now = self.t0.elapsed().as_secs_f64();
        let max_side = ctx.input(|i| i.max_texture_side).clamp(256, 8192);
        let mut out = Vec::new();
        let mut seen: Vec<&str> = Vec::new();
        let mut srcs: Vec<u64> = Vec::new();
        for s in shapes {
            if !picture::is_image(s) {
                continue;
            }
            srcs.push(s["img"].get("src").and_then(Value::as_str).map(src_key).unwrap_or(0));
            if crate::laserview::unseen(s) {
                continue;
            }
            // im Material-Aussehen gilt die Farbe des Brands, dort ist nichts blass
            let alpha = if self.tint.is_some() { 1.0 } else { crate::laserview::alpha(s) };
            let Some(corners) = corners(s) else { continue };
            let id = s.get("id").and_then(Value::as_str).unwrap_or("");
            seen.push(id);
            let img = &s["img"];
            let src = img.get("src").and_then(Value::as_str).unwrap_or("");
            let old = |me: &mut Self| me.shown_levels(ctx, id, max_side);
            let Some(source) = self.source(ctx, src) else {
                out.push(Draw { corners, levels: old(self), alpha });
                continue;
            };
            let layer = if crate::imgscan::wants(img) { picture::layer_of(layers, active, s) } else { None };
            let interval = picture::interval_of(s, img, layer.as_ref());
            let Some((gw, gh, _)) = picture::grid_at(s, interval) else { continue };
            let key = result_key(img, gw, gh, src_key(src));
            let have = self.shown.get(id).map(|sh| (sh.key == key, (sh.gw, sh.gh)));
            let mut start = !matches!(have, Some((true, _)));
            // nur die Größe ändert sich: erst rechnen, wenn sie still steht
            if let Some((false, size)) = have {
                if size != (gw, gh) {
                    let e = self.size_change.entry(id.to_string()).or_insert(((gw, gh), now));
                    if e.0 != (gw, gh) {
                        *e = ((gw, gh), now);
                    }
                    if now - e.1 < SETTLE {
                        start = false;
                        ctx.request_repaint_after(std::time::Duration::from_secs_f64(SETTLE - (now - e.1) + 0.02));
                    }
                }
            }
            if matches!(have, Some((true, _))) {
                self.size_change.remove(id);
            }
            if start && !self.running.contains_key(id) {
                self.size_change.remove(id);
                self.running.insert(id.to_string(), key.clone());
                let (tx, ctx2, mut shape, id2) = (self.tx.clone(), ctx.clone(), s.clone(), id.to_string());
                if layer.is_some() {
                    shape["img"]["interval"] = picture::jn(interval);
                }
                std::thread::spawn(move || {
                    let msg = match picture::burn_with(&source, &shape) {
                        Ok(b) => {
                            let lv = levels(picture::preview_pixels(&b), b.gw, b.gh, max_side);
                            Msg::Done { id: id2, key, burn: Arc::new(b), levels: lv }
                        }
                        Err(_) => Msg::Failed { id: id2 },
                    };
                    let _ = tx.send(msg);
                    ctx2.request_repaint();
                });
            }
            out.push(Draw { corners, levels: old(self), alpha });
        }
        // Formen, die es nicht mehr gibt: Texturen und Quellbilder freigeben (kommt ein Bild zurück, wird es neu gelesen)
        self.shown.retain(|k, _| seen.contains(&k.as_str()));
        self.tinted.retain(|k, _| seen.contains(&k.as_str()) && self.tint.is_some());
        self.sources.retain(|k, _| srcs.contains(k));
        out
    }
}

/// Ecken einer Bild-Form (vier Punkte)
pub fn corners(s: &Value) -> Option<[[f32; 2]; 4]> {
    let p = s.get("points")?.as_array()?;
    let mut c = [[0f32; 2]; 4];
    for (k, o) in c.iter_mut().enumerate() {
        let q = p.get(k)?;
        *o = [q.get("x")?.as_f64()? as f32, q.get("y")?.as_f64()? as f32];
    }
    c.iter().flatten().all(|v| v.is_finite()).then_some(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_halve_down_and_respect_the_texture_limit() {
        let px = vec![200u8; 1000 * 300 * 4];
        let l = levels(px, 1000, 300, 512);
        let sizes: Vec<(usize, usize)> = l.iter().map(|(w, h, _)| (*w, *h)).collect();
        assert_eq!(sizes, [(500, 150), (250, 75), (125, 38)]);
        assert!(l.iter().all(|(w, h, p)| p.len() == w * h * 4 && p.iter().all(|&v| v == 200)));
        // 2 × 2 Mittel, ungerade Ränder zählen nur die vorhandenen Punkte
        let (h, w2, h2) = half(&[0, 0, 0, 255, 255, 255, 255, 255, 10, 10, 10, 255], 3, 1);
        assert_eq!((w2, h2), (2, 1));
        assert_eq!(h, vec![128, 128, 128, 255, 10, 10, 10, 255]);
        assert_eq!(pick_level(&[2000, 1000, 500, 250], 600.0), 1);
        assert_eq!(pick_level(&[2000, 1000, 500, 250], 4000.0), 0);
        assert_eq!(pick_level(&[2000, 1000, 500, 250], 10.0), 3);
    }

    /// ganzer Weg ohne Fenster: Bild-Form → Quellbild aus `src` → Raster im Hintergrund → Textur-Stufen; danach eine
    /// Größenänderung: das alte Bild bleibt stehen, bis die neue Rechnung fertig ist
    #[test]
    fn a_new_picture_is_rastered_in_the_background() {
        let mut px = Vec::new();
        for y in 0..30u32 {
            for x in 0..60u32 {
                px.extend_from_slice(&[(x * 4) as u8, (y * 8) as u8, 128, 255]);
            }
        }
        let l = picture::Loaded { img: picture::Rgba { w: 60, h: 30, px } };
        let mut seed = 3;
        let (mut s, _) = picture::create_shape("a.png", &l, 30.0, 0.0, 0.0, &mut seed).unwrap();
        let ctx = egui::Context::default();
        let mut c = ImgCache::default();
        let wait = |c: &mut ImgCache, s: &Value, want: usize| {
            for _ in 0..2000 {
                let d = c.frame(&ctx, std::slice::from_ref(s), &[], None);
                assert_eq!(d.len(), 1);
                if d[0].levels.first().is_some_and(|l| l.1 == want) {
                    return d;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            panic!("no picture");
        };
        // 30 mm bei 0,1 mm = 300 Punkte breit
        let d = wait(&mut c, &s, 300);
        assert_eq!(d[0].corners, [[0.0, 0.0], [60.0, 0.0], [60.0, 30.0], [0.0, 30.0]]);
        assert_eq!(c.shown_burn(s["id"].as_str().unwrap()).map(|b| (b.gw, b.gh)), Some((300, 150)));
        // breiter gezogen: erst steht das alte Bild (gestreckt), dann kommt das neue
        crate::shapes::scale_shape(&mut s, 0.0, 0.0, 2.0, 1.0);
        assert_eq!(c.frame(&ctx, std::slice::from_ref(&s), &[], None)[0].levels[0].1, 300);
        wait(&mut c, &s, 600);
        // Form weg: Texturen frei
        assert!(c.frame(&ctx, &[], &[], None).is_empty());
        assert!(c.shown.is_empty());
    }

    #[test]
    fn keys_ignore_the_picture_but_not_the_settings() {
        let a = serde_json::json!({ "src": "data:x", "interval": 0.1, "raster": { "method": "jarvis" } });
        let b = serde_json::json!({ "src": "data:y", "interval": 0.1, "raster": { "method": "jarvis" } });
        assert_eq!(result_key(&a, 10, 5, 1), result_key(&b, 10, 5, 1));
        assert_ne!(result_key(&a, 10, 5, 1), result_key(&a, 10, 6, 1));
        assert_ne!(src_key("data:image/png;base64,AAAA"), src_key("data:image/png;base64,AAAB"));
    }
}
