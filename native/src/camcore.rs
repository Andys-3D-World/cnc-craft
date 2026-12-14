//! KAMERA IM PROBESTÜCK – RECHNUNG OHNE FENSTER:
//! - Bild der IP-Kamera holen (camfetch.rs der App, wie der Befehl `camera_snapshot` in lib.rs: 4 s, nur JPEG/MJPEG)
//!   und entpacken – in einem eigenen Faden, live alle 900 ms wie die Überlagerung der App (overlay_tick in camtech.rs),
//! - Entzerren auf dem Prozessor: dieselbe Rechnung wie der Shader in src-ui/camwarp.rs (Linse k1, Bett über H, Drehen
//!   und Spiegeln beim Lesen, lineare Abtastung, außerhalb durchsichtig),
//! - der Ausrichte-Assistent ohne Fenster wie src-ui/camalign.rs (Treffer, nächster Punkt, Rückprobe, Ausgabegröße,
//!   gespeicherte Ausrichtung). Homographie, Kreuze und ihr G-Code kommen unverändert aus cameramath.rs der App.
//! USB-Kameras gibt es im Probestück nicht (kein Kamera-Baustein, der ohne Warnungen baut; ohne Kamera-Recht).
use crate::cameramath as cm;
use serde_json::{json, Value};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub type P = [f64; 2];

/// Zeit, bis die Kamera antworten muss (camera_snapshot in lib.rs)
pub const TIMEOUT: Duration = Duration::from_secs(4);
/// Abstand der Live-Bilder (overlay_tick in camtech.rs: IP-Kamera 900 ms)
pub const LIVE_MS: u64 = 900;

/// ein entpacktes Kamerabild (RGBA, Zeile 0 = oben) und die JPEG-Bytes dazu (für „Foto“)
pub struct Frame {
    pub w: usize,
    pub h: usize,
    pub rgba: Vec<u8>,
    pub jpeg: Vec<u8>,
}

/// Bild holen und entpacken; Fehler wie die App ("no-jpeg", "http-404", "bad-url" …)
pub fn grab(url: &str) -> Result<Frame, String> {
    let jpeg = crate::camfetch::fetch_frame(url, TIMEOUT)?;
    let img = image::load_from_memory_with_format(&jpeg, image::ImageFormat::Jpeg).map_err(|_| "no-jpeg".to_string())?.to_rgba8();
    let (w, h) = (img.width() as usize, img.height() as usize);
    if w == 0 || h == 0 {
        return Err("no-jpeg".into());
    }
    Ok(Frame { w, h, rgba: img.into_raw(), jpeg })
}

/// Bilder der IP-Kamera im eigenen Faden (immer nur eine Anfrage unterwegs)
#[derive(Default)]
pub struct Feed {
    rx: Option<Receiver<Result<Frame, String>>>,
    asked: Option<Instant>,
    pub frame: Option<Arc<Frame>>,
    /// zählt die Bilder (für die Textur)
    pub gen: u64,
    /// letzter Fehler (Schlüssel wie camfetch.rs), None = letztes Bild kam
    pub err: Option<String>,
}

impl Feed {
    pub fn busy(&self) -> bool {
        self.rx.is_some()
    }
    /// neues Bild anfragen (nichts, wenn schon eins unterwegs ist)
    pub fn request(&mut self, url: &str) {
        if self.busy() || url.trim().is_empty() {
            return;
        }
        let (tx, rx) = channel();
        let url = url.to_string();
        std::thread::spawn(move || {
            let _ = tx.send(grab(&url));
        });
        self.rx = Some(rx);
        self.asked = Some(Instant::now());
    }
    /// Antwort abholen; true = etwas hat sich geändert (Bild oder Fehler)
    pub fn poll(&mut self) -> bool {
        let Some(rx) = &self.rx else { return false };
        match rx.try_recv() {
            Ok(r) => {
                self.rx = None;
                match r {
                    Ok(f) => {
                        self.frame = Some(Arc::new(f));
                        self.gen += 1;
                        self.err = None;
                    }
                    Err(e) => self.err = Some(e),
                }
                true
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => false,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.rx = None;
                self.err = Some("no-answer".into());
                true
            }
        }
    }
    /// live: nächstes Bild, wenn das letzte da ist und 900 ms seit der letzten Anfrage vergangen sind
    pub fn tick(&mut self, url: &str, live: bool) {
        self.poll();
        let due = self.asked.is_none_or(|t| t.elapsed() >= Duration::from_millis(LIVE_MS));
        if (live || self.frame.is_none() && self.err.is_none()) && due {
            self.request(url);
        }
    }
    /// andere Adresse: altes Bild weg
    pub fn reset(&mut self) {
        *self = Feed::default();
    }
}

// ------------------------------------------------------------------ Entzerren (Shader in src-ui/camwarp.rs)

/// was umgerechnet wird (WarpOptions in camwarp.rs)
#[derive(Clone, Debug, PartialEq)]
pub struct Warp {
    pub bed: bool,
    pub k1: f64,
    pub rot180: bool,
    pub mirror: bool,
    /// Bett-mm → unverzerrt normiert, zeilenweise (nur „bed“)
    pub h: [f64; 9],
    pub bed_w: f64,
    pub bed_h: f64,
    pub out_w: usize,
    pub out_h: usize,
}

/// Stelle im Kamerabild (0…1, oben = 0) für einen Ausgabe-Punkt `f` (0…1, unten = 0 wie gl_FragCoord / outSize);
/// None = durchsichtig. `ar` = Breite/Höhe des Kamerabilds. Zeile für Zeile wie FS in camwarp.rs
pub fn warp_uv(fx: f64, fy: f64, o: &Warp, ar: f64) -> Option<P> {
    let n = if !o.bed {
        let uv = [fx, 1.0 - fy];
        [(uv[0] - 0.5) * 2.0 * ar, (uv[1] - 0.5) * 2.0]
    } else {
        let (x, y) = (fx * o.bed_w, fy * o.bed_h);
        let h = &o.h;
        let c = [h[0] * x + h[1] * y + h[2], h[3] * x + h[4] * y + h[5], h[6] * x + h[7] * y + h[8]];
        if c[2] <= 0.0 {
            return None;
        }
        [c[0] / c[2], c[1] / c[2]]
    };
    let d = cm::distort(n[0], n[1], o.k1);
    let mut uv = [d[0] / (2.0 * ar) + 0.5, d[1] / 2.0 + 0.5];
    if o.rot180 {
        uv = [1.0 - uv[0], 1.0 - uv[1]];
    }
    if o.mirror {
        uv[0] = 1.0 - uv[0];
    }
    if uv[0] < 0.0 || uv[1] < 0.0 || uv[0] > 1.0 || uv[1] > 1.0 || !uv[0].is_finite() || !uv[1].is_finite() {
        return None;
    }
    Some(uv)
}

/// lineare Abtastung wie LINEAR + CLAMP_TO_EDGE in WebGL (Mitte eines Bildpunkts bei (i + 0,5) / Breite)
fn sample(f: &Frame, uv: P) -> [u8; 4] {
    let x = (uv[0] * f.w as f64 - 0.5).clamp(0.0, (f.w - 1) as f64);
    let y = (uv[1] * f.h as f64 - 0.5).clamp(0.0, (f.h - 1) as f64);
    let (x0, y0) = (x.floor() as usize, y.floor() as usize);
    let (x1, y1) = ((x0 + 1).min(f.w - 1), (y0 + 1).min(f.h - 1));
    let (ax, ay) = (x - x0 as f64, y - y0 as f64);
    let px = |xx: usize, yy: usize, c: usize| f.rgba[(yy * f.w + xx) * 4 + c] as f64;
    let mut out = [0u8; 4];
    for (c, o) in out.iter_mut().enumerate() {
        let top = px(x0, y0, c) * (1.0 - ax) + px(x1, y0, c) * ax;
        let bot = px(x0, y1, c) * (1.0 - ax) + px(x1, y1, c) * ax;
        *o = (top * (1.0 - ay) + bot * ay).round().clamp(0.0, 255.0) as u8;
    }
    out
}

/// das ganze Ausgabebild (RGBA, Zeile 0 = oben) – Zeilen parallel
pub fn warp_image(f: &Frame, o: &Warp) -> Vec<u8> {
    use rayon::prelude::*;
    let ar = f.w as f64 / f.h as f64;
    let (w, h) = (o.out_w.max(1), o.out_h.max(1));
    let mut out = vec![0u8; w * h * 4];
    out.par_chunks_mut(w * 4).enumerate().for_each(|(row, line)| {
        // Ausgabe-Zeile 0 ist oben; im Shader ist y unten = 0
        let fy = 1.0 - (row as f64 + 0.5) / h as f64;
        for col in 0..w {
            let fx = (col as f64 + 0.5) / w as f64;
            if let Some(uv) = warp_uv(fx, fy, o, ar) {
                line[col * 4..col * 4 + 4].copy_from_slice(&sample(f, uv));
            }
        }
    });
    out
}

// ------------------------------------------------------------------ Assistent (Rechnung aus src-ui/camalign.rs)

/// Größe der Linsen-Ansicht (Schritt 1/2): höchstens 1600 breit, Höhe gerundet (draw in camalign.rs)
pub fn lens_out(w: usize, h: usize) -> (usize, usize) {
    let out_w = (w as f64).min(1600.0);
    (out_w as usize, crate::jsmath::js_round(out_w * h as f64 / w as f64) as usize)
}
/// Ausgabegröße der Bett-Ansicht (lange Seite 1400) – bed_out in camalign.rs
pub fn bed_out(bw: f64, bh: f64) -> (usize, usize) {
    let long = 1400.0;
    let r = crate::jsmath::js_round;
    if bw >= bh {
        (long as usize, r(long * bh / bw) as usize)
    } else {
        (r(long * bw / bh) as usize, long as usize)
    }
}
pub fn next_index(c: &[Option<P>; 4]) -> i32 {
    c.iter().position(|c| c.is_none()).map_or(-1, |i| i as i32)
}
pub fn all_clicks(c: &[Option<P>; 4]) -> Option<[P; 4]> {
    Some([c[0]?, c[1]?, c[2]?, c[3]?])
}
/// nächster Punkt unter dem Zeiger (u, v im Bild 0…1, Bild w×h px), höchstens 16 px weit; -1 = keiner (hit)
pub fn hit(clicks: &[Option<P>; 4], ar: f64, u: f64, v: f64, w: f64, h: f64) -> i32 {
    let mut best = -1;
    let mut bd = 16.0;
    for (i, c) in clicks.iter().enumerate() {
        let Some(c) = c else { continue };
        let [cu, cv] = cm::from_norm(c[0], c[1], ar);
        let d = ((cu - u) * w).hypot((cv - v) * h);
        if d < bd {
            bd = d;
            best = i as i32;
        }
    }
    best
}
/// größter Abstand der Rückprobe zu den Klicks (NaN, wenn eine Zahl fehlt)
pub fn back_error(back: &[P], dst: &[P; 4]) -> f64 {
    let mut m = f64::NEG_INFINITY;
    for (b, d) in back.iter().zip(dst) {
        let e = (b[0] - d[0]).hypot(b[1] - d[1]);
        if e.is_nan() {
            return f64::NAN;
        }
        m = m.max(e);
    }
    m
}
/// Abbildung Bett-mm → Klicks; None = noch nicht alle Punkte oder unbrauchbar (current_h)
pub fn current_h(pts: &[P; 4], clicks: &[Option<P>; 4]) -> Option<[f64; 9]> {
    let h = cm::homography(pts, &all_clicks(clicks)?)?;
    let mut m = [0.0; 9];
    m.copy_from_slice(h.get(..9)?);
    Some(m)
}
/// „Weiter“ in Schritt 2 erlaubt? (gutes Viereck auf beiden Seiten und eine Abbildung)
pub fn points_ok(pts: &[P; 4], clicks: &[Option<P>; 4]) -> bool {
    all_clicks(clicks).is_some_and(|c| cm::good_quad(&c) && cm::good_quad(pts) && current_h(pts, clicks).is_some())
}

/// Ausrichtung zum Speichern (Objekt `calib` wie next() in camalign.rs, gleiche Reihenfolge der Felder);
/// None = Punkte unbrauchbar (Meldung camw.badPoints bzw. camw.noRust)
pub fn calib(pts: &[P; 4], clicks: &[Option<P>; 4], k1: f64, src_w: usize, src_h: usize, date: &str) -> Result<Value, &'static str> {
    let Some(dst) = all_clicks(clicks) else { return Err("camw.badPoints") };
    let finite = |a: &[P; 4]| a.iter().all(|p| p[0].is_finite() && p[1].is_finite());
    if !finite(pts) || !finite(&dst) {
        return Err("camw.noRust");
    }
    let Some(h) = cm::homography(pts, &dst) else { return Err("camw.badPoints") };
    let back: Vec<P> = pts.iter().map(|&[x, y]| cm::apply_h(&h, x, y)).collect();
    if !(back_error(&back, &dst) < 1e-3) {
        return Err("camw.badPoints");
    }
    let list: Vec<Value> = (0..4).map(|i| json!({ "nx": dst[i][0], "ny": dst[i][1], "x": pts[i][0], "y": pts[i][1] })).collect();
    Ok(json!({ "k1": k1, "H": h, "srcW": src_w, "srcH": src_h, "date": date, "pts": list }))
}

/// Anfangszustand beim Öffnen (open in camalign.rs): k1 aus der Ausrichtung (sonst cam.k1), Kreuze 15 % vom Rand,
/// eigene Punkte = Bett-Ecken; vorhandene Ausrichtung: Klicks übernehmen, fremde Punkte → eigene Punkte
pub struct Start {
    pub k1: f64,
    pub laser: bool,
    pub laser_pts: [P; 4],
    pub manual_pts: [P; 4],
    pub clicks: [Option<P>; 4],
    pub mark: [String; 3],
}

fn jnum(v: Option<&Value>) -> f64 {
    crate::cameraoffset::parse_offset_value(v).unwrap_or(match v {
        None | Some(Value::Null) => f64::NAN,
        _ => 0.0,
    })
}

pub fn start(cam: &Value, bed: (f64, f64), laser_mode: bool, marks: Option<&Value>) -> Start {
    let calib = cam.get("calib").filter(|c| c.is_object());
    let k1v = calib.and_then(|c| c.get("k1")).filter(|v| !v.is_null()).or(cam.get("k1"));
    let k1 = match k1v {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0),
        Some(Value::String(s)) => s.trim().parse::<f64>().unwrap_or(f64::NAN),
        Some(Value::Bool(b)) => f64::from(u8::from(*b)),
        // Number(undefined) = NaN; im Assistenten wird daraus beim ersten Ziehen eine Zahl
        _ => 0.0,
    };
    let k1 = if k1.is_finite() { k1 } else { 0.0 };
    let lp = cm::mark_positions(bed.0, bed.1, 0.15);
    let laser_pts = [lp[0], lp[1], lp[2], lp[3]];
    let mut manual_pts = [[0.0, 0.0], [bed.0, 0.0], [bed.0, bed.1], [0.0, bed.1]];
    let mut laser = laser_mode;
    let mut mark = ["8".to_string(), "1500".into(), "10".into()];
    if let Some(o) = marks.filter(|o| o.is_object()) {
        for (i, k) in ["power", "speed", "size"].iter().enumerate() {
            if let Some(v) = o.get(*k) {
                mark[i] = crate::jobtext::js_string(v);
            }
        }
    }
    let mut clicks = [None; 4];
    if let Some(p) = calib.and_then(|c| c.get("pts")).and_then(Value::as_array).filter(|a| a.len() == 4) {
        let same = p.iter().enumerate().all(|(i, o)| o.get("x").and_then(Value::as_f64) == Some(laser_pts[i][0]) && o.get("y").and_then(Value::as_f64) == Some(laser_pts[i][1]));
        if !same {
            laser = false;
            for (i, o) in p.iter().enumerate() {
                manual_pts[i] = [jnum(o.get("x")), jnum(o.get("y"))];
            }
        }
        for (i, o) in p.iter().enumerate() {
            clicks[i] = Some([jnum(o.get("nx")), jnum(o.get("ny"))]);
        }
    }
    Start { k1, laser, laser_pts, manual_pts, clicks, mark }
}

/// parseFloat(s) || d (Werte der Kreuze)
pub fn num_or(s: &str, d: f64) -> f64 {
    let n = crate::rpanel::parse_float(s);
    if n != 0.0 && !n.is_nan() {
        n
    } else {
        d
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    fn jpeg(w: u32, h: u32) -> Vec<u8> {
        let img = image::RgbImage::from_fn(w, h, |x, y| image::Rgb([(x * 255 / w.max(1)) as u8, (y * 255 / h.max(1)) as u8, 90]));
        let mut out = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(img).write_to(&mut out, image::ImageFormat::Jpeg).unwrap();
        out.into_inner()
    }
    fn png(w: u32, h: u32) -> Vec<u8> {
        let img = image::RgbImage::from_pixel(w, h, image::Rgb([10, 20, 30]));
        let mut out = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(img).write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    /// kleiner Schein-Server auf 127.0.0.1: beantwortet `n` Anfragen mit Kopf + Daten
    fn serve(answers: Vec<(String, Vec<u8>)>) -> String {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for (head, body) in answers {
                let Ok((mut s, _)) = l.accept() else { return };
                let mut buf = [0u8; 2048];
                let _ = s.read(&mut buf);
                let _ = s.write_all(head.as_bytes());
                let _ = s.write_all(&body);
            }
        });
        format!("http://127.0.0.1:{port}/snapshot.jpg")
    }
    fn ok_head(ct: &str, len: usize) -> String {
        format!("HTTP/1.1 200 OK\r\nContent-Type: {ct}\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n")
    }

    #[test]
    fn snapshot_from_fake_camera() {
        let j = jpeg(64, 48);
        let url = serve(vec![(ok_head("image/jpeg", j.len()), j.clone())]);
        let f = grab(&url).unwrap();
        assert_eq!((f.w, f.h, f.rgba.len()), (64, 48, 64 * 48 * 4));
        assert_eq!(f.jpeg, j);
    }

    #[test]
    fn mjpeg_stream_takes_first_picture() {
        let (a, b) = (jpeg(32, 16), jpeg(8, 8));
        let mut body = b"--frame\r\nContent-Type: image/jpeg\r\n\r\n".to_vec();
        body.extend_from_slice(&a);
        body.extend_from_slice(b"\r\n--frame\r\nContent-Type: image/jpeg\r\n\r\n");
        body.extend_from_slice(&b);
        let head = "HTTP/1.1 200 OK\r\nContent-Type: multipart/x-mixed-replace; boundary=frame\r\n\r\n".to_string();
        let url = serve(vec![(head, body)]);
        let f = grab(&url).unwrap();
        assert_eq!((f.w, f.h), (32, 16));
    }

    #[test]
    fn png_and_errors_like_the_app() {
        // die App nimmt nur JPEG/MJPEG (camfetch.rs): PNG → no-jpeg
        let p = png(16, 16);
        let url = serve(vec![(ok_head("image/png", p.len()), p), ("HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n".into(), vec![]), ("HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\n\r\n".into(), vec![])]);
        assert_eq!(grab(&url).err().as_deref(), Some("no-jpeg"));
        assert_eq!(grab(&url).err().as_deref(), Some("http-404"));
        assert_eq!(grab(&url).err().as_deref(), Some("auth-not-supported"));
        assert_eq!(grab("https://127.0.0.1/x").err().as_deref(), Some("https-not-supported"));
    }

    #[test]
    fn feed_gets_pictures_in_the_background() {
        let j = jpeg(20, 10);
        let url = serve(vec![(ok_head("image/jpeg", j.len()), j)]);
        let mut f = Feed::default();
        f.tick(&url, false);
        assert!(f.busy());
        let t0 = Instant::now();
        while f.busy() && t0.elapsed() < Duration::from_secs(5) {
            f.poll();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(f.frame.as_ref().map(|f| (f.w, f.h)), Some((20, 10)));
        assert_eq!((f.gen, f.err.clone()), (1, None));
        // ohne „live“ kein weiteres Bild
        f.tick(&url, false);
        assert!(!f.busy());
    }

    fn frame(w: usize, h: usize) -> Frame {
        let mut rgba = vec![0u8; w * h * 4];
        for y in 0..h {
            for x in 0..w {
                let k = (y * w + x) * 4;
                rgba[k..k + 4].copy_from_slice(&[(x * 7 % 256) as u8, (y * 11 % 256) as u8, ((x + y) % 256) as u8, 255]);
            }
        }
        Frame { w, h, rgba, jpeg: vec![] }
    }
    fn lens(k1: f64, rot180: bool, mirror: bool, w: usize, h: usize) -> Warp {
        Warp { bed: false, k1, rot180, mirror, h: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0], bed_w: 0.0, bed_h: 0.0, out_w: w, out_h: h }
    }

    #[test]
    fn lens_without_correction_is_the_picture() {
        let f = frame(40, 30);
        assert_eq!(warp_image(&f, &lens(0.0, false, false, 40, 30)), f.rgba);
        // 180° gedreht: erster Punkt = letzter Punkt
        let r = warp_image(&f, &lens(0.0, true, false, 40, 30));
        assert_eq!(r[..4], f.rgba[f.rgba.len() - 4..]);
        // gespiegelt: erster Punkt = letzter der ersten Zeile
        let m = warp_image(&f, &lens(0.0, false, true, 40, 30));
        assert_eq!(m[..4], f.rgba[39 * 4..40 * 4]);
    }

    #[test]
    fn warp_matches_the_shader_math() {
        // Linse: Ausgabe-Punkt → normiert → distort → Bild, wie FS in camwarp.rs
        let o = lens(-0.2, false, false, 100, 75);
        let ar = 4.0 / 3.0;
        let (fx, fy) = (0.8, 0.3);
        let n = cm::to_norm(fx, 1.0 - fy, ar);
        let d = cm::distort(n[0], n[1], -0.2);
        let want = cm::from_norm(d[0], d[1], ar);
        let got = warp_uv(fx, fy, &o, ar).unwrap();
        assert!((got[0] - want[0]).abs() < 1e-12 && (got[1] - want[1]).abs() < 1e-12);
        // Bett: ein Sollpunkt landet genau auf seinem Klick (über H und distort)
        let pts: [P; 4] = [[45.0, 30.0], [255.0, 30.0], [255.0, 170.0], [45.0, 170.0]];
        let clicks = [Some([-0.9, 0.7]), Some([0.95, 0.75]), Some([0.85, -0.6]), Some([-0.8, -0.7])];
        let h = current_h(&pts, &clicks).unwrap();
        let b = Warp { bed: true, k1: 0.1, rot180: false, mirror: false, h, bed_w: 300.0, bed_h: 200.0, out_w: 10, out_h: 10 };
        let uv = warp_uv(255.0 / 300.0, 170.0 / 200.0, &b, ar).unwrap();
        let d = cm::distort(0.85, -0.6, 0.1);
        let want = cm::from_norm(d[0], d[1], ar);
        assert!((uv[0] - want[0]).abs() < 1e-9 && (uv[1] - want[1]).abs() < 1e-9, "{uv:?} {want:?}");
        // hinter der Kamera: durchsichtig
        let back = Warp { h: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, -1.0], ..b };
        assert_eq!(warp_uv(0.5, 0.5, &back, ar), None);
    }

    #[test]
    fn wizard_numbers_like_camalign() {
        assert_eq!(bed_out(400.0, 300.0), (1400, 1050));
        assert_eq!(bed_out(300.0, 400.0), (1050, 1400));
        assert_eq!(lens_out(1920, 1080), (1600, 900));
        assert_eq!(lens_out(640, 480), (640, 480));
        let mut c = [None; 4];
        assert_eq!(next_index(&c), 0);
        c[0] = Some([0.0, 0.0]);
        c[2] = Some([0.5, 0.5]);
        assert_eq!(next_index(&c), 1);
        // Treffer: Bildmitte, 16 px Radius
        assert_eq!(hit(&c, 1.0, 0.5 + 10.0 / 400.0, 0.5, 400.0, 300.0), 0);
        assert_eq!(hit(&c, 1.0, 0.5 + 20.0 / 400.0, 0.5, 400.0, 300.0), -1);
        assert!(back_error(&[[0.0, f64::NAN]], &[[0.0, 0.0]; 4]).is_nan());
    }

    #[test]
    fn saved_alignment_has_the_app_fields_and_comes_back() {
        let pts: [P; 4] = [[45.0, 30.0], [255.0, 30.0], [255.0, 170.0], [45.0, 170.0]];
        let clicks = [Some([-0.9, 0.7]), Some([0.95, 0.75]), Some([0.85, -0.6]), Some([-0.8, -0.7])];
        assert!(points_ok(&pts, &clicks));
        let c = calib(&pts, &clicks, -0.1, 640, 480, "2026-12-14T10:00:00.000Z").unwrap();
        let keys: Vec<&String> = c.as_object().unwrap().keys().collect();
        assert_eq!(keys, ["k1", "H", "srcW", "srcH", "date", "pts"]);
        assert_eq!(c["H"].as_array().unwrap().len(), 9);
        assert_eq!(c["pts"][1], json!({ "nx": 0.95, "ny": 0.75, "x": 255.0, "y": 30.0 }));
        // wieder öffnen: Laser-Kreuze eines 300×200-Betts sind genau diese Punkte → Methode Laser bleibt
        let cam = json!({ "calib": c, "k1": 0.3 });
        let s = start(&cam, (300.0, 200.0), true, None);
        assert_eq!(s.laser_pts, pts);
        assert!(s.laser);
        assert_eq!(s.k1, -0.1);
        assert_eq!(s.clicks[3], Some([-0.8, -0.7]));
        // anderes Bett: eigene Punkte aus der Ausrichtung
        let s = start(&cam, (400.0, 300.0), true, Some(&json!({ "power": 12, "speed": "900" })));
        assert!(!s.laser);
        assert_eq!(s.manual_pts[2], [255.0, 170.0]);
        assert_eq!(s.mark, ["12".to_string(), "900".into(), "10".into()]);
        // schlechtes Viereck (alle auf einer Linie)
        let line = [Some([0.0, 0.0]), Some([0.1, 0.0]), Some([0.2, 0.0]), Some([0.3, 0.0])];
        assert!(!points_ok(&pts, &line));
        assert!(calib(&pts, &line, 0.0, 1, 1, "").is_err());
        // ohne Ausrichtung: k1 aus cam.k1, Ecken als eigene Punkte
        let s = start(&json!({ "k1": -0.15 }), (300.0, 200.0), false, None);
        assert_eq!((s.k1, s.laser, s.manual_pts[2], s.clicks), (-0.15, false, [300.0, 200.0], [None; 4]));
    }
}
