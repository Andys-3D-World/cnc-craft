//! HÖHENKARTE IM PROBESTÜCK (Oberfläche abtasten, Fräse mit GRBL) – wie die App:
//! - Abtasten: Ablauf aus src-ui/probeh.rs (map_seq) mit den Grundbausteinen von probeio.rs (wie pseq.rs): Raster ab der
//!   aktuellen Position, Schlangenlinie, nach jedem Punkt um „Abstand“ hoch, vor der Rückfahrt über den höchsten Punkt.
//!   Zeile für Zeile dasselbe wie die App. Läuft im eigenen Faden (probetab.rs startet ihn erst nach Frage, `$$` und der
//!   Prüfung gegen die Maschinengrenzen).
//! - Speichern: dieselben Schlüssel wie src/heightMap.ts (`cnc_craft_heightmap`, `cnc_craft_heightmap_on`), gelesen über
//!   settings.rs, geschrieben nur in trial-settings.json (natstore.rs). „Löschen“ schreibt dort `null` (wie removeItem:
//!   ohne Karte), die App-Datei bleibt unberührt.
//! - Beim Start eines Jobs (run.rs): Z an die gemessene Oberfläche anpassen – heightmap.rs der App unverändert
//!   (compensate), nur Fräse mit GRBL; was nicht sicher umzurechnen ist, verweigert den Start (wie jobrun.rs).
//!
//! SICHERHEIT (.claude/skills/machine-safety) – NICHT an einer echten Maschine ausprobiert:
//!  - Z fährt nur beim Antasten selbst nach unten (Suchweg: erster Punkt wie eingestellt, danach Abstand + 5 mm);
//!    zwischen den Punkten nur hoch, dann X/Y.
//!  - Ein gestoppter Ablauf bleibt gestoppt (Stopp-Zähler in Pio::step), „Abtasten stoppen“ endet vor dem nächsten Punkt
//!    und fährt nur noch nach oben.
//!  - Vor dem Fahren: Raster und Suchweg gegen die Maschinengrenzen (probetab.rs, limits_for).
use crate::jsmath::{js_num, to_fixed};
use crate::probeio::{Pio, ProbeSet};
use crate::texts::Texts;
use serde_json::{json, Value};

pub const KEY: &str = "cnc_craft_heightmap";
pub const KEY_ON: &str = "cnc_craft_heightmap_on";
/// höchstens so viele Punkte je Richtung (MAP_MAX in src/ui/probePanel.ts)
pub const MAP_MAX: f64 = 20.0;
/// Fahrt zwischen den Punkten (mm/min, MAP_FEED in probeh.rs)
const MAP_FEED: f64 = 1000.0;

/// Eine gemessene Karte (HeightMap in heightMap.ts): Höhen relativ zum ersten Punkt, Zeile für Zeile (z[j * nx + i])
#[derive(Clone, Debug, PartialEq)]
pub struct Map {
    pub x0: f64,
    pub y0: f64,
    pub dx: f64,
    pub dy: f64,
    pub nx: usize,
    pub ny: usize,
    pub z: Vec<f64>,
    pub date: String,
}

impl Map {
    /// valid() in heightMap.ts
    pub fn from_json(m: &Value) -> Option<Map> {
        let f = |k: &str| m.get(k).and_then(Value::as_f64).filter(|v| v.is_finite());
        let int = |k: &str| m.get(k).and_then(Value::as_f64).filter(|v| v.fract() == 0.0 && (2.0..=50.0).contains(v)).map(|v| v as usize);
        let (x0, y0, dx, dy) = (f("x0")?, f("y0")?, f("dx")?, f("dy")?);
        let (nx, ny) = (int("nx")?, int("ny")?);
        let z: Vec<f64> = m.get("z")?.as_array()?.iter().map(Value::as_f64).collect::<Option<_>>()?;
        if !(dx > 0.0 && dy > 0.0) || z.len() != nx * ny || !z.iter().all(|v| v.is_finite()) {
            return None;
        }
        let date = m.get("date").and_then(Value::as_str).unwrap_or("").to_string();
        Some(Map { x0, y0, dx, dy, nx, ny, z, date })
    }
    pub fn to_json(&self) -> Value {
        json!({ "x0": self.x0, "y0": self.y0, "dx": self.dx, "dy": self.dy, "nx": self.nx, "ny": self.ny, "z": self.z, "date": self.date })
    }
    /// heightRange: kleinste/größte Höhe
    pub fn range(&self) -> (f64, f64) {
        self.z.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &v| (a.min(v), b.max(v)))
    }
    fn for_rust(&self) -> crate::heightmap::HeightMap {
        crate::heightmap::HeightMap { x0: self.x0, y0: self.y0, dx: self.dx, dy: self.dy, nx: self.nx as f64, ny: self.ny as f64, z: self.z.clone() }
    }
}

/// initHeightMap: Karte und ob sie beim Senden gilt (nur mit Karte)
pub fn load(st: &crate::settings::Settings) -> (Option<Map>, bool) {
    let map = st.json(KEY).and_then(|v| Map::from_json(&v));
    let on = st.get(KEY_ON).as_deref() == Some("1") && map.is_some();
    (map, on)
}

/// setHeightMap / setHeightMapEnabled – nur in trial-settings.json
pub fn store(map: Option<&Map>, on: bool) -> Result<(), String> {
    let mut own = crate::natstore::Store::load();
    own.set(KEY, map.map_or_else(|| "null".to_string(), |m| m.to_json().to_string()));
    own.set(KEY_ON, if on && map.is_some() { "1" } else { "0" }.into());
    own.save()
}

/// Umgerechnet für den Start: Zeilen, je Zeile die Nummer in den Eingangszeilen, Meldungen
pub struct ForStart {
    pub lines: Vec<String>,
    pub origin: Vec<usize>,
    pub said: Vec<String>,
}

/// Mit der Höhenkarte umrechnen (jobrun.rs der App: eingeschaltet, Karte da, Fräse, GRBL). Ok(None) = gilt nicht,
/// Err(Text) = Start verweigern (hm.refused)
pub fn for_start(send: &[String], map: Option<&Map>, on: bool, mode: &str, grbl: bool, tx: &Texts) -> Result<Option<ForStart>, String> {
    let Some(m) = map.filter(|_| on && mode == "mill" && grbl) else { return Ok(None) };
    match crate::heightmap::compensate(send, &m.for_rust()) {
        Ok(c) => {
            let (min, max) = m.range();
            let mut said = vec![tx.tv("hm.applied", &[("min", to_fixed(min, 2)), ("max", to_fixed(max, 2)), ("n", c.lines.len().to_string())])];
            if c.outside > 0 {
                said.push(tx.tv("hm.outside", &[("n", c.outside.to_string())]));
            }
            Ok(Some(ForStart { lines: c.lines, origin: c.origin, said }))
        }
        Err((key, line)) => Err(tx.tv("hm.refused", &[("e", tx.tv(key, &[("n", (line + 1).to_string())]))])),
    }
}

/// for_start mit der gespeicherten Karte (Einstellungen frisch gelesen)
pub fn for_start_now(send: &[String], mode: &str, grbl: bool, tx: &Texts) -> Result<Option<ForStart>, String> {
    let (m, on) = load(&crate::settings::Settings::load());
    for_start(send, m.as_ref(), on, mode, grbl, tx)
}

/// Eingaben prüfen (Klick auf „Oberfläche abtasten“ in probew.rs): (nx, ny, dx, dy, hop) oder None
pub fn grid(s: &ProbeSet) -> Option<(f64, f64, f64, f64, f64)> {
    let nx = crate::jsmath::js_round(s.get("mnx"));
    let ny = crate::jsmath::js_round(s.get("mny"));
    let hop = crate::probeio::LIFT_MAX.min(1f64.max(s.get("hop")));
    let (mx, my) = (s.get("mx"), s.get("my"));
    let ok = nx >= 2.0 && ny >= 2.0 && nx <= MAP_MAX && ny <= MAP_MAX && mx > 0.0 && my > 0.0 && mx <= 2000.0 && my <= 2000.0;
    ok.then(|| (nx, ny, mx / (nx - 1.0), my / (ny - 1.0), hop))
}

/// Äußerste Punkte (Maschinen-Koordinaten) ab der Lage `m`: das Raster in X/Y und der Suchweg am ersten Punkt
pub fn envelope(s: &ProbeSet, g: (f64, f64, f64, f64, f64), m: [f64; 3]) -> Vec<[Option<f64>; 3]> {
    let (nx, ny, dx, dy, _) = g;
    let (w, h) = ((nx - 1.0) * dx, (ny - 1.0) * dy);
    let travel = s.get("travel").max(1.0);
    vec![[Some(m[0]), Some(m[1]), Some(m[2] - travel)], [Some(m[0] + w), Some(m[1]), None], [Some(m[0]), Some(m[1] + h), None], [Some(m[0] + w), Some(m[1] + h), None]]
}

// ------------------------------------------------------------------ Ablauf (map_seq in probeh.rs)

/// Z relativ hochfahren (away = Taster darf dabei noch geschlossen sein)
fn up(io: &Pio, mm: f64, away: bool) -> bool {
    if !(mm > 0.01) {
        return true;
    }
    io.w.with_guard(|g| g.away = away);
    let ok = io.step(&format!("$J=G91 G21 Z{} F1000", to_fixed(mm, 3)), 10000.0) && io.settled(60000.0);
    io.w.with_guard(|g| g.away = false);
    ok
}

fn move_xy(io: &Pio, dx: f64, dy: f64) -> bool {
    if dx.abs() < 1e-4 && dy.abs() < 1e-4 {
        return true;
    }
    let line = format!("$J=G91 G21 X{} Y{} F{}", to_fixed(dx, 3), to_fixed(dy, 3), js_num(MAP_FEED));
    io.step(&line, 60000.0) && io.settled(60000.0)
}

/// Math.max (NaN gewinnt)
fn jmax(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.max(b)
    }
}

/// Oberfläche abtasten; `cancelled` wird vor jedem Punkt gefragt. Some(Karte) = fertig (noch nicht gespeichert)
#[allow(clippy::too_many_arguments)]
pub fn map_seq(io: &Pio, s: &ProbeSet, nx: f64, ny: f64, dx: f64, dy: f64, hop: f64, cancelled: &dyn Fn() -> bool) -> Option<Map> {
    let tx = &io.tx;
    // Lage des ersten Punkts in Werkstück-Koordinaten (zwei frische Berichte, damit der Versatz sicher stimmt)
    io.fresh_status();
    io.fresh_status();
    let wpos = io.snap().wpos;
    let (ox, oy) = (wpos[0], wpos[1]);
    let n = nx * ny;
    io.log(tx.tv("hm.start", &[("n", js_num(n)), ("x", to_fixed(ox, 2)), ("y", to_fixed(oy, 2))]));
    let mut z = vec![f64::NAN; n as usize];
    let (mut ci, mut cj, mut k, mut top) = (0.0f64, 0.0f64, 0.0f64, f64::NEG_INFINITY);
    let (nxi, nyi) = (nx as i64, ny as i64);
    let zm = |io: &Pio| io.snap().mpos[2];
    for j in 0..nyi {
        // Schlangenlinie
        let cols: Vec<i64> = (0..nxi).map(|i| if j % 2 != 0 { nxi - 1 - i } else { i }).collect();
        for i in cols {
            if cancelled() {
                io.log(tx.t("hm.cancelled"));
                up(io, jmax(0.0, top + hop - zm(io)), false);
                return None;
            }
            let (fi, fj) = (i as f64, j as f64);
            if !move_xy(io, (fi - ci) * dx, (fj - cj) * dy) {
                return None;
            }
            ci = fi;
            cj = fj;
            k += 1.0;
            // erster Punkt: normaler Suchweg; danach höchstens Abstand + 5 mm (die Oberfläche liegt ja ungefähr gleich hoch)
            let travel = if k == 1.0 { jmax(1.0, s.get("travel")) } else { hop + 5.0 };
            let Some(zc) = io.touch_at(s, travel, true) else {
                io.log(tx.tv("hm.failedAt", &[("k", js_num(k)), ("x", to_fixed(ox + fi * dx, 1)), ("y", to_fixed(oy + fj * dy, 1))]));
                up(io, hop, true);
                return None;
            };
            if k == 1.0 && s.get("mzero") != 0.0 && !io.step("G10 L20 P0 Z0", 10000.0) {
                return None;
            }
            let idx = (fj * nx + fi) as usize;
            if idx < z.len() {
                z[idx] = zc;
            }
            top = jmax(top, zc);
            let d = zc - z[0];
            io.log(tx.tv("hm.point", &[("k", js_num(k)), ("n", js_num(n)), ("z", to_fixed(d, 3))]));
            if !up(io, hop, true) {
                return None;
            }
        }
    }
    // zurück zum ersten Punkt – vorher über den höchsten gemessenen Punkt
    if !up(io, jmax(0.0, top + hop - zm(io)), false) {
        return None;
    }
    if !move_xy(io, -ci * dx, -cj * dy) {
        return None;
    }
    let z0 = z[0];
    let zs: Vec<f64> = z.iter().map(|v| to_fixed(v - z0, 4).parse::<f64>().unwrap_or(f64::NAN)).collect();
    let m = Map { x0: ox, y0: oy, dx, dy, nx: nx as usize, ny: ny as usize, z: zs, date: crate::project::now_iso() };
    let (min, max) = m.range();
    io.log(tx.tv("hm.done", &[("n", js_num(n)), ("min", to_fixed(min, 3)), ("max", to_fixed(max, 3))]));
    let spread = max - min;
    if spread > hop * 0.8 {
        io.log(tx.tv("hm.bigSpread", &[("d", to_fixed(spread, 2))]));
    }
    if s.get("mzero") == 0.0 {
        io.log(tx.t("hm.zeroHint"));
    }
    Some(m)
}

/// Text „hm.info“ (show_map in probew.rs); das Datum als Jahr-Monat-Tag statt toLocaleDateString
pub fn info(m: &Map, tx: &Texts) -> String {
    let (min, max) = m.range();
    tx.tv(
        "hm.info",
        &[
            ("nx", m.nx.to_string()),
            ("ny", m.ny.to_string()),
            ("w", to_fixed((m.nx as f64 - 1.0) * m.dx, 0)),
            ("h", to_fixed((m.ny as f64 - 1.0) * m.dy, 0)),
            ("x", to_fixed(m.x0, 1)),
            ("y", to_fixed(m.y0, 1)),
            ("min", to_fixed(min, 3)),
            ("max", to_fixed(max, 3)),
            ("date", m.date.chars().take(10).collect()),
        ],
    )
}

/// Farbe eines Punkts (hsl(240 − 240·v, 70 %, 45 %): blau = tief, rot = hoch)
pub fn colour(v: f64) -> [u8; 3] {
    let h = crate::jsmath::js_round(240.0 - 240.0 * v) / 60.0;
    let (s, l) = (0.7, 0.45);
    let c = (1.0 - (2.0 * l - 1.0f64).abs()) * s;
    let x = c * (1.0 - (h.rem_euclid(2.0) - 1.0).abs());
    let (r, g, b) = match h as i64 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    let q = |v: f64| ((v + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    [q(r), q(g), q(b)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakegrbl::Board;
    use crate::mach::Link;
    use crate::machine::RT_STATUS;
    use crate::probeio::guarded;
    use flate2::read::GzDecoder;
    use std::io::Read;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    fn en() -> Texts {
        Texts::new("en")
    }

    fn setup(pos: [f64; 3], wco: [f64; 3], contact: crate::fakegrbl::Contact) -> (Link, Board) {
        let (b, rd, wr) = Board::start(pos, wco, contact);
        // Kontakt als fester Körper: die gemessene Höhe hängt nicht an der Rechnerlast
        b.sim.lock().unwrap().solid = true;
        let mut link = Link::default();
        link.attach(rd, wr);
        let t0 = Instant::now();
        let h = link.handle().unwrap();
        while link.watch.snap().reports == 0 {
            let _ = h.realtime(RT_STATUS);
            assert!(t0.elapsed() < Duration::from_secs(60), "no status");
            std::thread::sleep(Duration::from_millis(10));
        }
        (link, b)
    }

    fn pio(link: &Link) -> (Pio, Arc<Mutex<Vec<String>>>) {
        let out = Arc::new(Mutex::new(vec![]));
        let o = out.clone();
        let io = Pio::new(link.handle().unwrap(), link.watch.clone(), link.stop_counter(), en(), Box::new(move |s| o.lock().unwrap().push(s)));
        (io, out)
    }

    /// Oberfläche schräg: Maschinen-Z der Oberfläche = −20 + 0,01·(X + 100) (X in Maschinen-Koordinaten)
    fn tilted() -> crate::fakegrbl::Contact {
        Box::new(|p: [f64; 3]| p[2] <= -20.0 + 0.01 * (p[0] + 100.0))
    }

    /// was map_seq der App für einen Punkt schickt (touchAt still: schnell suchen, Abbruch, 2 mm hoch, langsam, G90)
    fn point(travel: &str) -> Vec<String> {
        [&format!("$J=G91 G21 Z-{travel} F150"), "<0x85>", "$J=G91 G21 Z2 F300", "$J=G91 G21 Z-3.000 F25", "<0x85>", "G90"].iter().map(|s| s.to_string()).collect()
    }

    /// 2 × 2 Punkte auf 20 × 10 mm, Abstand 3: dieselben Zeilen in derselben Reihenfolge wie die App, Z nur beim Antasten
    /// nach unten, die Karte relativ zum ersten Punkt
    #[test]
    fn map_sends_what_the_app_sends_and_z_goes_down_only_when_probing() {
        let (link, b) = setup([-100.0, -100.0, -15.0], [-110.0, -105.0, -40.0], tilted());
        let (mut io, out) = pio(&link);
        let mut s = ProbeSet::load(None);
        s.set("mx", 20.0);
        s.set("my", 10.0);
        s.set("mnx", 2.0);
        s.set("mny", 2.0);
        s.set("hop", 3.0);
        s.set("travel", 10.0);
        let g = grid(&s).unwrap();
        assert_eq!(g, (2.0, 2.0, 20.0, 10.0, 3.0));
        let m = guarded(&mut io, |io| map_seq(io, &s, g.0, g.1, g.2, g.3, g.4, &|| false)).expect("map");
        let lines = b.lines();
        let mut want: Vec<String> = point("10.000");
        want.extend(["G10 L20 P0 Z0", "$J=G91 G21 Z3.000 F1000", "$J=G91 G21 X20.000 Y0.000 F1000"].map(String::from));
        want.extend(point("8.000"));
        want.extend(["$J=G91 G21 Z3.000 F1000", "$J=G91 G21 X0.000 Y10.000 F1000"].map(String::from));
        want.extend(point("8.000"));
        want.extend(["$J=G91 G21 Z3.000 F1000", "$J=G91 G21 X-20.000 Y0.000 F1000"].map(String::from));
        want.extend(point("8.000"));
        want.push("$J=G91 G21 Z3.000 F1000".into());
        // zurück: über den höchsten Punkt (rechts, +0,2) + 3 mm, dann zum ersten Punkt; am Ende G90 (still)
        let n = want.len();
        assert_eq!(lines[..n], want[..], "{:?}", out.lock().unwrap());
        assert_eq!(lines[n..].last().map(String::as_str), Some("G90"));
        assert!(lines[n..lines.len() - 1].iter().all(|l| l.starts_with("$J=G91 G21 Z") || l.starts_with("$J=G91 G21 X0.000 Y-10.000")), "{lines:?}");
        // Z fährt nur beim Antasten nach unten (Zeilen mit „Z-“ sind nur die Suchfahrten)
        assert!(lines.iter().filter(|l| l.contains(" Z-")).all(|l| l.ends_with("F150") || l.ends_with("F25")));
        // Karte: Werkstück-Lage des ersten Punkts, Höhen relativ (rechts 0,2 mm höher). Die gemessene Höhe hängt am Takt
        // des Schein-Boards und wackelt bei voller Rechnerlast (einmal -0,084 gesehen) – daher 0,5 mm wie beim Platten-Test
        // in probeio.rs; die gesendeten Zeilen oben bleiben exakt
        assert_eq!((m.x0, m.y0, m.dx, m.dy, m.nx, m.ny), (10.0, 5.0, 20.0, 10.0, 2, 2));
        let want_z = [0.0, 0.2, 0.0, 0.2];
        assert!(m.z.iter().zip(want_z).all(|(a, b)| (a - b).abs() < 0.5), "{:?}", m.z);
        let log = out.lock().unwrap().clone();
        assert!(log.contains(&en().tv("hm.start", &[("n", "4".into()), ("x", "10.00".into()), ("y", "5.00".into())])), "{log:?}");
        assert!(log.iter().any(|l| l.starts_with("[Height map] Done: 4 points")), "{log:?}");
        // wieder am ersten Punkt
        let p = b.pos();
        assert!((p[0] + 100.0).abs() < 1e-6 && (p[1] + 100.0).abs() < 1e-6, "{p:?}");
    }

    /// Stopp mitten im Abtasten: Halt, Jog-Abbruch, Reset – danach keine Zeile mehr, keine Karte
    #[test]
    fn stop_while_mapping_stays_stopped() {
        let (mut link, b) = setup([0.0, 0.0, -5.0], [0.0; 3], Box::new(|p: [f64; 3]| p[2] <= -80.0));
        let (mut io, _) = pio(&link);
        link.probing.store(true, Ordering::SeqCst);
        let s = ProbeSet::load(None);
        let run = std::thread::spawn(move || guarded(&mut io, |io| map_seq(io, &s, 3.0, 3.0, 10.0, 10.0, 3.0, &|| false)));
        let t0 = Instant::now();
        while !(b.lines().len() == 1 && link.watch.snap().state == "Jog") {
            assert!(t0.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(5));
        }
        let _ = link.poll(&en());
        link.stop().unwrap();
        assert!(run.join().unwrap().is_none());
        std::thread::sleep(Duration::from_millis(600));
        assert_eq!(b.lines(), vec!["$J=G91 G21 Z-50.000 F150", "<!>", "<0x85>", "<0x18>"]);
        link.probing.store(false, Ordering::SeqCst);
        link.close_blocking();
    }

    /// „Abtasten stoppen“: vor dem nächsten Punkt Schluss, nur noch hoch (über den höchsten Punkt), keine Karte
    #[test]
    fn cancel_ends_before_the_next_point_and_only_lifts() {
        let (link, b) = setup([-100.0, -100.0, -15.0], [-110.0, -105.0, -40.0], tilted());
        let (mut io, out) = pio(&link);
        let mut s = ProbeSet::load(None);
        s.set("travel", 10.0);
        let asked = Arc::new(AtomicBool::new(false));
        let a = asked.clone();
        // nach dem ersten Punkt abbrechen
        let first_done = move || {
            let was = a.swap(true, Ordering::SeqCst);
            was
        };
        let r = guarded(&mut io, |io| map_seq(io, &s, 3.0, 2.0, 10.0, 10.0, 3.0, &first_done));
        assert!(r.is_none());
        let lines = b.lines();
        let mut want = point("10.000");
        want.extend(["G10 L20 P0 Z0", "$J=G91 G21 Z3.000 F1000"].map(String::from));
        assert_eq!(lines[..want.len()], want[..]);
        // danach nur noch hoch (hier schon hoch genug: nichts) und G90 – keine X/Y-Fahrt, kein Antasten
        assert!(lines[want.len()..].iter().all(|l| l == "G90" || l.starts_with("$J=G91 G21 Z") && !l.contains("Z-")), "{lines:?}");
        assert!(out.lock().unwrap().contains(&en().t("hm.cancelled")));
    }

    /// ZWILLING der Umrechnung beim Start: dieselben Fälle wie heightmap.rs (tests/fixtures/heightmap-cases.json.gz, aus der
    /// TypeScript-Fassung), hier durch for_start – Zeilen, Ursprung, „außerhalb“ und die Meldung bei Ablehnung
    #[test]
    fn compensation_for_start_like_the_app() {
        let f = std::fs::File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/fixtures/heightmap-cases.json.gz")).unwrap();
        let mut text = String::new();
        GzDecoder::new(f).read_to_string(&mut text).unwrap();
        let cases: Vec<Value> = serde_json::from_str(&text).unwrap();
        assert!(cases.len() >= 100);
        let tx = en();
        for c in &cases {
            let name = c["name"].as_str().unwrap();
            let lines: Vec<String> = c["job"]["lines"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
            let mut mj = c["job"]["map"].clone();
            mj["date"] = json!("2026-12-14T10:00:00.000Z");
            let Some(m) = Map::from_json(&mj) else { panic!("{name}: map") };
            let want = &c["want"];
            match for_start(&lines, Some(&m), true, "mill", true, &tx) {
                Ok(Some(r)) => {
                    assert_eq!(json!(r.lines), want["lines"], "{name}: lines");
                    assert_eq!(json!(r.origin), want["origin"], "{name}: origin");
                    let out = want["outside"].as_u64().unwrap();
                    assert_eq!(r.said.len(), 1 + usize::from(out > 0), "{name}");
                    if out > 0 {
                        assert_eq!(r.said[1], tx.tv("hm.outside", &[("n", out.to_string())]), "{name}");
                    }
                }
                Ok(None) => panic!("{name}: not applied"),
                Err(e) => {
                    let key = want["error"].as_str().unwrap_or_else(|| panic!("{name}: refused {e}"));
                    let n = want["line"].as_u64().unwrap() + 1;
                    assert_eq!(e, tx.tv("hm.refused", &[("e", tx.tv(key, &[("n", n.to_string())]))]), "{name}");
                }
            }
        }
        // nur Fräse mit GRBL, nur eingeschaltet
        let m = Map::from_json(&cases[0]["job"]["map"]).unwrap();
        let l = vec!["G1 X1 Z-1".to_string()];
        assert!(for_start(&l, Some(&m), false, "mill", true, &tx).unwrap().is_none());
        assert!(for_start(&l, Some(&m), true, "laser", true, &tx).unwrap().is_none());
        assert!(for_start(&l, Some(&m), true, "mill", false, &tx).unwrap().is_none());
        assert!(for_start(&l, None, true, "mill", true, &tx).unwrap().is_none());
    }

    #[test]
    fn map_storage_like_the_app() {
        let ok = json!({"x0": 1.5, "y0": 2, "dx": 10, "dy": 5, "nx": 2, "ny": 2, "z": [0, 0.1, -0.2, 0.05], "date": "2026-12-14T10:00:00.000Z"});
        let m = Map::from_json(&ok).unwrap();
        assert_eq!(Map::from_json(&m.to_json()), Some(m.clone()));
        assert_eq!(m.range(), (-0.2, 0.1));
        for bad in [json!({"nx": 1}), json!(null), { let mut b = ok.clone(); b["nx"] = json!(2.5); b }, { let mut b = ok.clone(); b["z"] = json!([0, 1]); b },
            { let mut b = ok.clone(); b["dx"] = json!(0); b }, { let mut b = ok.clone(); b["nx"] = json!(51); b["z"] = json!(vec![0; 102]); b }] {
            assert!(Map::from_json(&bad).is_none(), "{bad}");
        }
        assert_eq!(info(&m, &en()), "2 × 2 points · 10 × 5 mm from X 1.5 Y 2.0 · height -0.200 … 0.100 mm · 2026-12-14");
        // Raster: 2–20 Punkte, 0 < Größe ≤ 2000, Abstand 1 … 30
        let mut s = ProbeSet::load(None);
        assert_eq!(grid(&s), Some((5.0, 5.0, 25.0, 25.0, 3.0)));
        s.set("mnx", 21.0);
        assert_eq!(grid(&s), None);
        s.set("mnx", 4.0);
        s.set("hop", 99.0);
        assert_eq!(grid(&s).unwrap().4, 30.0);
        // Farben wie hsl(): tief blau, hoch rot
        assert_eq!(colour(0.0), [34, 34, 195]);
        assert_eq!(colour(1.0), [195, 34, 34]);
    }
}
