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
//! - Neuer als die App: Messpunkte, die nicht zu ihren Nachbarn passen (heightmap.rs `doubts`), misst map_seq am Ende noch
//!   einmal (Haken „mcheck“, ab 3 × 3 Punkten); `again_seq` misst nur sie neu, ohne die ganze Karte; runde Fläche (`smooth`).
//!
//! SICHERHEIT (.claude/skills/machine-safety) – NICHT an einer echten Maschine ausprobiert:
//!  - Z fährt nur beim Antasten selbst nach unten (Suchweg: erster Punkt wie eingestellt, danach Abstand + 5 mm);
//!    zwischen den Punkten nur hoch, dann X/Y. Beim zweiten Messen geht es vorher über den höchsten gemessenen Punkt +
//!    Abstand, und nie tiefer als 5 mm unter den tiefsten gemessenen Punkt.
//!  - `again_seq` startet nur über dem ersten Punkt der Karte, misst ihn zuerst als Bezug und ändert den Nullpunkt nicht.
//!  - Ein gestoppter Ablauf bleibt gestoppt (Stopp-Zähler in Pio::step), „Abtasten stoppen“ endet vor dem nächsten Punkt
//!    und fährt nur noch nach oben.
//!  - Vor dem Fahren: Raster und Suchweg gegen die Maschinengrenzen (probetab.rs, limits_for).
use crate::heightmap::{doubts, Doubt};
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
    /// runde Fläche durch die Punkte (alte Karten: nein, sie rechnen wie immer)
    pub smooth: bool,
    /// zweimal gemessen und trotzdem auffällig
    pub again: Vec<usize>,
    /// mit dem Brenner auf dem Blech gemessen: gilt nur für Plasma, jede andere nur fürs Fräsen
    pub plasma: bool,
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
        let smooth = m.get("smooth").and_then(Value::as_bool).unwrap_or(false);
        let again = m.get("again").and_then(Value::as_array).map_or(vec![], |a| a.iter().filter_map(Value::as_u64).map(|v| v as usize).filter(|&v| v < nx * ny).collect());
        let plasma = m.get("plasma").and_then(Value::as_bool).unwrap_or(false);
        Some(Map { x0, y0, dx, dy, nx, ny, z, date, smooth, again, plasma })
    }
    pub fn to_json(&self) -> Value {
        json!({ "x0": self.x0, "y0": self.y0, "dx": self.dx, "dy": self.dy, "nx": self.nx, "ny": self.ny, "z": self.z, "date": self.date, "smooth": self.smooth, "again": self.again, "plasma": self.plasma })
    }
    /// heightRange: kleinste/größte Höhe
    pub fn range(&self) -> (f64, f64) {
        self.z.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &v| (a.min(v), b.max(v)))
    }
    pub fn for_rust(&self) -> crate::heightmap::HeightMap {
        crate::heightmap::HeightMap { x0: self.x0, y0: self.y0, dx: self.dx, dy: self.dy, nx: self.nx as f64, ny: self.ny as f64, z: self.z.clone(), smooth: self.smooth }
    }
    /// Messpunkte, die nicht zu ihren Nachbarn passen (der schlimmste zuerst)
    pub fn doubts(&self) -> Vec<Doubt> {
        doubts(self.nx, self.ny, &self.z)
    }
    /// X/Y eines Punkts in Werkstück-Koordinaten
    pub fn place(&self, at: usize) -> (f64, f64) {
        (self.x0 + (at % self.nx) as f64 * self.dx, self.y0 + (at / self.nx) as f64 * self.dy)
    }
    /// auffällige Punkte durch die Höhe ersetzt, die ihre Nachbarn erwarten lassen
    pub fn filled(&self) -> Map {
        let mut m = self.clone();
        for d in self.doubts() {
            m.z[d.at] = round4(d.expected);
            m.again.retain(|&a| a != d.at);
        }
        m
    }
}

/// Nummer eines Punkts in der Reihenfolge des Messens (Schlangenlinie), wie in der Konsole
pub fn number(nx: usize, at: usize) -> usize {
    let (i, j) = (at % nx, at / nx);
    j * nx + if j % 2 == 1 { nx - 1 - i } else { i } + 1
}

fn round4(v: f64) -> f64 {
    to_fixed(v, 4).parse::<f64>().unwrap_or(f64::NAN)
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
    /// false = nur eine Meldung, die Zeilen sind unverändert
    pub applied: bool,
}

/// Mit der Höhenkarte umrechnen (jobrun.rs der App: eingeschaltet, Karte da, Fräse, GRBL). Ok(None) = gilt nicht,
/// Err(Text) = Start verweigern (hm.refused)
pub fn for_start(send: &[String], map: Option<&Map>, on: bool, mode: &str, grbl: bool, tx: &Texts) -> Result<Option<ForStart>, String> {
    let Some(m) = map.filter(|m| on && mode == if m.plasma { "plasma" } else { "mill" } && grbl) else { return Ok(None) };
    if m.plasma {
        // Misst oder regelt der Auftrag die Höhe selbst, kämen sich beide in die Quere
        if let Some(k) = plasma_own_height(send) {
            return Ok(Some(ForStart { lines: send.to_vec(), origin: (0..send.len()).collect(), said: vec![tx.t(k)], applied: false }));
        }
    }
    match crate::heightmap::compensate(send, &m.for_rust()) {
        Ok(c) => {
            let (min, max) = m.range();
            let mut said = vec![tx.tv("hm.applied", &[("min", to_fixed(min, 2)), ("max", to_fixed(max, 2)), ("n", c.lines.len().to_string())])];
            if c.outside > 0 {
                said.push(tx.tv("hm.outside", &[("n", c.outside.to_string())]));
            }
            let odd = m.doubts().len();
            if odd > 0 {
                said.push(tx.tv("hm.doubtLeft", &[("n", odd.to_string())]));
            }
            Ok(Some(ForStart { lines: c.lines, origin: c.origin, said, applied: true }))
        }
        Err((key, line)) => Err(tx.tv("hm.refused", &[("e", tx.tv(key, &[("n", (line + 1).to_string())]))])),
    }
}

/// Warum die Karte bei diesem Plasma-Auftrag nicht gilt (None = sie gilt)
fn plasma_own_height(send: &[String]) -> Option<&'static str> {
    let codes: Vec<Vec<(char, f64)>> = send.iter().map(|l| crate::heightmap::words(&crate::heightmap::strip_semicolon(&crate::heightmap::parens_to_space(l)).to_uppercase())).collect();
    let any = |f: &dyn Fn(&(char, f64)) -> bool| codes.iter().flatten().any(f);
    if any(&|w| w.0 == 'G' && (38.0..39.0).contains(&w.1)) {
        Some("hm.pl.probes")
    } else if any(&|w| w.0 == 'M' && [7.0, 8.0, 62.0, 63.0].contains(&w.1)) {
        Some("hm.pl.thc")
    } else if !any(&|w| w.0 == 'Z') {
        Some("hm.pl.noZ")
    } else {
        None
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

/// Wo der Fräser steht (Spalte, Zeile) und die höchste gemessene Stelle (Maschinen-Z)
struct Walk {
    ci: f64,
    cj: f64,
    top: f64,
}

/// (nx, ny, dx, dy, hop) wie in `grid`
type Grid = (f64, f64, f64, f64, f64);

fn zm(io: &Pio) -> f64 {
    io.snap().mpos[2]
}

/// Auffällige Punkte ein zweites Mal messen: `z` sind Maschinen-Höhen, der nähere Wert an dem der Nachbarn gilt. Vor jeder
/// Fahrt in X/Y steht Z über dem höchsten gemessenen Punkt + Abstand. Klappt ein Punkt nicht, bleibt sein erster Wert, und
/// es wird nicht weiter gemessen. `rezero` = am ersten Punkt Z = 0 neu setzen, wenn dort der neue Wert gilt.
/// Some(gemessene Punkte), None = abgebrochen oder angehalten
fn recheck(io: &Pio, s: &ProbeSet, g: Grid, z: &mut [f64], w: &mut Walk, rezero: bool, cancelled: &dyn Fn() -> bool) -> Option<Vec<usize>> {
    let tx = &io.tx;
    let (nx, ny, dx, dy, hop) = g;
    let mut todo = doubts(nx as usize, ny as usize, z);
    todo.sort_by_key(|d| number(nx as usize, d.at));
    let mut done = vec![];
    if todo.is_empty() {
        return Some(done);
    }
    io.log(tx.tv("hm.recheck", &[("n", todo.len().to_string())]));
    let low = z.iter().copied().fold(f64::INFINITY, f64::min);
    let z0 = z[0];
    for d in todo {
        if cancelled() {
            io.log(tx.t("hm.cancelled"));
            up(io, jmax(0.0, w.top + hop - zm(io)), false);
            return None;
        }
        if !up(io, jmax(0.0, w.top + hop - zm(io)), true) {
            return None;
        }
        let (fi, fj) = ((d.at % nx as usize) as f64, (d.at / nx as usize) as f64);
        if !move_xy(io, (fi - w.ci) * dx, (fj - w.cj) * dy) {
            return None;
        }
        (w.ci, w.cj) = (fi, fj);
        let first = z[d.at];
        let bottom = d.expected.min(first).max(low) - 5.0;
        let k = number(nx as usize, d.at).to_string();
        let Some(second) = io.touch_at(s, jmax(1.0, zm(io) - bottom), true) else {
            // Stopp, Alarm, getrennt: Schluss. Sonst (kein oder wackeliger Kontakt) hoch und mit den ersten Werten weiter
            if io.stopped() || !io.connected() || io.state() == "Alarm" || !up(io, hop, true) {
                return None;
            }
            io.log(tx.tv("hm.recheckFail", &[("k", k)]));
            break;
        };
        let take = (second - d.expected).abs() < (first - d.expected).abs();
        if take {
            if d.at == 0 && rezero && !io.step(&s.zero_line(), 10000.0) {
                return None;
            }
            z[d.at] = second;
        }
        w.top = jmax(w.top, second);
        done.push(d.at);
        io.log(tx.tv("hm.recheckPoint", &[("k", k), ("a", to_fixed(first - z0, 3)), ("b", to_fixed(second - z0, 3)), ("z", to_fixed(z[d.at] - z0, 3))]));
        if !up(io, hop, true) {
            return None;
        }
    }
    Some(done)
}

/// zurück zum ersten Punkt – vorher über den höchsten gemessenen Punkt
fn go_back(io: &Pio, g: Grid, w: &Walk) -> bool {
    up(io, jmax(0.0, w.top + g.4 - zm(io)), false) && move_xy(io, -w.ci * g.2, -w.cj * g.3)
}

/// Karte aus Maschinen-Höhen; `zero` = Maschinen-Z, das in der Karte 0 ist; `twice` = zweimal gemessene Punkte
fn finish(io: &Pio, m: Map, z: &[f64], zero: f64, twice: &[usize]) -> Map {
    let mut m = Map { z: z.iter().map(|v| round4(v - zero)).collect(), date: crate::project::now_iso(), ..m };
    let odd = m.doubts();
    m.again = odd.iter().map(|d| d.at).filter(|a| twice.contains(a)).collect();
    if !odd.is_empty() {
        io.log(io.tx.tv("hm.doubtLeft", &[("n", odd.len().to_string())]));
    }
    m
}

/// Steht der Fräser über dem ersten Punkt der Karte (auf 1 mm)?
pub fn at_first(m: &Map, wpos: [f64; 3]) -> bool {
    (wpos[0] - m.x0).abs() <= 1.0 && (wpos[1] - m.y0).abs() <= 1.0
}

/// Raster einer vorhandenen Karte, `hop` wie eingestellt
pub fn grid_of(m: &Map, s: &ProbeSet) -> Grid {
    (m.nx as f64, m.ny as f64, m.dx, m.dy, crate::probeio::LIFT_MAX.min(1f64.max(s.get("hop"))))
}

/// Nur die auffälligen Punkte einer Karte neu messen. Der Fräser steht über dem ersten Punkt, ein paar mm hoch. Der erste
/// Punkt gibt den Bezug (ist er selbst auffällig, der nächste gute); der Nullpunkt bleibt, wie er ist
pub fn again_seq(io: &Pio, s: &ProbeSet, m: &Map, cancelled: &dyn Fn() -> bool) -> Option<Map> {
    let tx = &io.tx;
    io.fresh_status();
    io.fresh_status();
    if !at_first(m, io.snap().wpos) {
        io.log(tx.tv("hm.againWhere", &[("x", to_fixed(m.x0, 1)), ("y", to_fixed(m.y0, 1))]));
        return None;
    }
    let g = grid_of(m, s);
    let hop = g.4;
    let odd: Vec<usize> = m.doubts().iter().map(|d| d.at).collect();
    if odd.is_empty() {
        return None;
    }
    let (min, max) = m.range();
    let spread = max - min;
    let failed = |at: usize| {
        let (x, y) = m.place(at);
        io.log(tx.tv("hm.failedAt", &[("k", number(m.nx, at).to_string()), ("x", to_fixed(x, 1)), ("y", to_fixed(y, 1))]));
        up(io, hop, true);
    };
    io.log(tx.t("hm.againStart"));
    let Some(z0) = io.touch_at(s, jmax(1.0, s.get("travel")), true) else {
        failed(0);
        return None;
    };
    // so hoch, dass auch der höchste gemessene Punkt sicher darunter liegt
    if !up(io, hop + spread, true) {
        return None;
    }
    let mut w = Walk { ci: 0.0, cj: 0.0, top: z0 };
    let base = if odd.contains(&0) {
        let far = |at: usize| (at % m.nx).pow(2) + (at / m.nx).pow(2);
        let near = (0..m.z.len()).filter(|a| !odd.contains(a)).min_by_key(|&a| far(a))?;
        if cancelled() {
            io.log(tx.t("hm.cancelled"));
            return None;
        }
        (w.ci, w.cj) = ((near % m.nx) as f64, (near / m.nx) as f64);
        if !move_xy(io, w.ci * m.dx, w.cj * m.dy) {
            return None;
        }
        let Some(zr) = io.touch_at(s, hop + 2.0 * spread + 5.0, true) else {
            failed(near);
            return None;
        };
        w.top = jmax(w.top, zr);
        if !up(io, hop + spread, true) {
            return None;
        }
        zr - m.z[near]
    } else {
        z0 - m.z[0]
    };
    let mut z: Vec<f64> = m.z.iter().map(|v| v + base).collect();
    w.top = jmax(w.top, max + base);
    let twice = recheck(io, s, g, &mut z, &mut w, false, cancelled)?;
    if !go_back(io, g, &w) {
        return None;
    }
    let new = finish(io, m.clone(), &z, base, &twice);
    let (min, max) = new.range();
    io.log(tx.tv("hm.againDone", &[("n", twice.len().to_string()), ("min", to_fixed(min, 3)), ("max", to_fixed(max, 3))]));
    Some(new)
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
            if k == 1.0 && s.get("mzero") != 0.0 && !io.step(&s.zero_line(), 10000.0) {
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
    let g = (nx, ny, dx, dy, hop);
    let mut w = Walk { ci, cj, top };
    let twice = if s.get("mcheck") != 0.0 { recheck(io, s, g, &mut z, &mut w, s.get("mzero") != 0.0, cancelled)? } else { vec![] };
    if !go_back(io, g, &w) {
        return None;
    }
    let empty = Map { x0: ox, y0: oy, dx, dy, nx: nx as usize, ny: ny as usize, z: vec![], date: String::new(), smooth: s.get("msmooth") != 0.0, again: vec![], plasma: s.plasma };
    let m = finish(io, empty, &z, z[0], &twice);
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
            ("date", crate::rpstock::short_date(&m.date).chars().take(10).collect()),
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
    /// wie `setup`, aber fünfmal so schnell: mit dem festen Körper bleiben die Höhen genau
    fn quick(pos: [f64; 3], wco: [f64; 3], contact: crate::fakegrbl::Contact) -> (Link, Board) {
        let (link, b) = setup(pos, wco, contact);
        b.sim.lock().unwrap().speed *= 5.0;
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

    /// Oberfläche flach auf −20, an EINER Stelle (Maschinen-X/Y) liegt ein Span: 1,5 mm höher, solange `there` gilt
    fn chip(x: f64, y: f64, there: Arc<AtomicBool>) -> crate::fakegrbl::Contact {
        Box::new(move |p: [f64; 3]| {
            let on = (p[0] - x).abs() < 0.5 && (p[1] - y).abs() < 0.5 && there.load(Ordering::SeqCst);
            p[2] <= if on { -18.5 } else { -20.0 }
        })
    }
    /// 3 × 3 Punkte auf 20 × 20 mm ab (−100, −100)
    fn nine() -> ProbeSet {
        let mut s = ProbeSet::load(None);
        for (k, v) in [("mx", 20.0), ("my", 20.0), ("mnx", 3.0), ("mny", 3.0), ("hop", 2.0), ("travel", 10.0), ("slow", 30.0)] {
            s.set(k, v);
        }
        s
    }
    fn close(a: &[f64], b: &[f64]) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.02)
    }

    /// Ein Span an der Mitte ist beim zweiten Messen weg: der zweite Wert gilt. Vor der Fahrt dorthin steht Z über dem
    /// höchsten Punkt + Abstand, gesucht wird höchstens bis 5 mm unter die Oberfläche, der Nullpunkt bleibt
    #[test]
    fn a_doubtful_point_is_measured_again_and_the_better_value_counts() {
        let there = Arc::new(AtomicBool::new(true));
        let (link, b) = quick([-100.0, -100.0, -15.0], [-110.0, -105.0, -40.0], chip(-90.0, -90.0, there.clone()));
        let (mut io, out) = pio(&link);
        let s = nine();
        let g = grid(&s).unwrap();
        let n = std::cell::Cell::new(0);
        // vor dem 10. Messen (= dem zweiten Mal in der Mitte) ist der Span weg
        let m = guarded(&mut io, |io| {
            map_seq(io, &s, g.0, g.1, g.2, g.3, g.4, &|| {
                n.set(n.get() + 1);
                if n.get() == 10 {
                    there.store(false, Ordering::SeqCst);
                }
                false
            })
        })
        .expect("map");
        assert_eq!(n.get(), 10);
        assert!(close(&m.z, &[0.0; 9]), "{:?}", m.z);
        assert!(m.doubts().is_empty() && m.again.is_empty() && m.smooth);
        let lines = b.lines();
        assert_eq!(lines.iter().filter(|l| l.starts_with("G10")).count(), 1, "{lines:?}");
        // nach dem letzten Punkt (rechts hinten): hoch über den Span + 2, dann zur Mitte, dort suchen
        let at = lines.iter().rposition(|l| l == "$J=G91 G21 X-10.000 Y-10.000 F1000").unwrap();
        let back = lines.iter().position(|l| l == "$J=G91 G21 X-10.000 Y-10.000 F1000").unwrap();
        assert!(back < at, "to the middle and home from there: {lines:?}");
        assert!(lines[back - 1].starts_with("$J=G91 G21 Z1.5"), "{lines:?}");
        // Suchweg: von −16,5 bis −25
        let down: f64 = lines[back + 1].strip_prefix("$J=G91 G21 Z-").and_then(|l| l.strip_suffix(" F150")).unwrap().parse().unwrap();
        assert!((down - 8.5).abs() < 0.05, "{down}");
        let log = out.lock().unwrap().clone();
        assert!(log.contains(&en().tv("hm.recheck", &[("n", "1".into())])), "{log:?}");
        assert!(!log.iter().any(|l| l.contains('⚠')), "{log:?}");
        let p = b.pos();
        assert!((p[0] + 100.0).abs() < 1e-6 && (p[1] + 100.0).abs() < 1e-6 && p[2] > -19.0, "{p:?}");
    }

    /// Liegt der Span noch da, bleibt der Wert stehen und auffällig. „Neu messen“ geht danach nur über dem ersten Punkt,
    /// misst nur dort und an der auffälligen Stelle und ändert den Nullpunkt nicht
    #[test]
    fn only_the_doubtful_points_can_be_measured_again_later() {
        let there = Arc::new(AtomicBool::new(true));
        let (link, b) = quick([-100.0, -100.0, -15.0], [-110.0, -105.0, -40.0], chip(-90.0, -90.0, there.clone()));
        let (mut io, out) = pio(&link);
        let s = nine();
        let g = grid(&s).unwrap();
        let m = guarded(&mut io, |io| map_seq(io, &s, g.0, g.1, g.2, g.3, g.4, &|| false)).expect("map");
        assert!((m.z[4] - 1.5).abs() < 0.02, "{:?}", m.z);
        assert_eq!((m.doubts().len(), m.doubts()[0].at, m.again.clone()), (1, 4, vec![4]));
        assert_eq!(number(3, 4), 5);
        assert!(out.lock().unwrap().contains(&en().tv("hm.doubtLeft", &[("n", "1".into())])));
        assert_eq!(Map::from_json(&m.to_json()), Some(m.clone()));
        // aus den Nachbarn berechnen
        let f = m.filled();
        assert!(close(&f.z, &[0.0; 9]) && f.again.is_empty() && f.doubts().is_empty());
        // Span weggenommen: neu messen
        there.store(false, Ordering::SeqCst);
        let from = b.lines().len();
        let r = guarded(&mut io, |io| again_seq(io, &s, &m, &|| false)).expect("again");
        assert!(close(&r.z, &[0.0; 9]), "{:?}", r.z);
        assert!(r.doubts().is_empty() && r.again.is_empty() && r.smooth);
        assert_eq!((r.x0, r.y0, r.dx, r.nx), (m.x0, m.y0, m.dx, m.nx));
        let lines = b.lines()[from..].to_vec();
        assert!(lines.iter().all(|l| !l.starts_with("G10")), "{lines:?}");
        let xy: Vec<&String> = lines.iter().filter(|l| l.contains(" X")).collect();
        assert_eq!(xy, ["$J=G91 G21 X10.000 Y10.000 F1000", "$J=G91 G21 X-10.000 Y-10.000 F1000"]);
        assert_eq!(lines.iter().filter(|l| l.ends_with("F150")).count(), 2, "{lines:?}");
        // daneben stehend: keine Fahrt
        let far = Map { x0: m.x0 + 5.0, ..m.clone() };
        let from = b.lines().len();
        assert!(guarded(&mut io, |io| again_seq(io, &s, &far, &|| false)).is_none());
        assert!(b.lines()[from..].iter().all(|l| l == "G90"), "{:?}", &b.lines()[from..]);
        assert!(out.lock().unwrap().contains(&en().tv("hm.againWhere", &[("x", to_fixed(far.x0, 1)), ("y", to_fixed(far.y0, 1))])));
    }

    /// Der ERSTE Punkt war falsch: beim zweiten Messen wird Z = 0 dort neu gesetzt, die ganze Karte stimmt
    #[test]
    fn a_wrong_first_point_sets_z_zero_again() {
        let there = Arc::new(AtomicBool::new(true));
        let (link, b) = quick([-100.0, -100.0, -15.0], [-110.0, -105.0, -40.0], chip(-100.0, -100.0, there.clone()));
        let (mut io, _) = pio(&link);
        let s = nine();
        let g = grid(&s).unwrap();
        let t = there.clone();
        let first_done = std::cell::Cell::new(0);
        let m = guarded(&mut io, |io| {
            map_seq(io, &s, g.0, g.1, g.2, g.3, g.4, &|| {
                first_done.set(first_done.get() + 1);
                if first_done.get() == 2 {
                    t.store(false, Ordering::SeqCst);
                }
                false
            })
        })
        .expect("map");
        assert!(close(&m.z, &[0.0; 9]), "{:?}", m.z);
        assert_eq!(b.lines().iter().filter(|l| *l == "G10 L20 P0 Z0").count(), 2);
        // Z = 0 liegt jetzt auf der Oberfläche
        assert!((b.wco()[2] + 20.0).abs() < 0.02, "{:?}", b.wco());
        // dieselbe falsche Stelle, später neu gemessen: Bezug ist der nächste gute Punkt, der Nullpunkt bleibt
        let mut wrong = m.clone();
        wrong.z = m.z.iter().enumerate().map(|(k, v)| if k == 0 { 0.0 } else { v - 1.5 }).collect();
        assert_eq!(wrong.doubts()[0].at, 0);
        let from = b.lines().len();
        let r = guarded(&mut io, |io| again_seq(io, &s, &wrong, &|| false)).expect("again");
        assert!(close(&r.z, &[-1.5; 9]), "{:?}", r.z);
        assert!(b.lines()[from..].iter().all(|l| !l.starts_with("G10")));
    }

    /// Kein Kontakt beim zweiten Messen (Kabel ab): nach oben, zurück, die ersten Werte bleiben. Abbrechen: keine Karte
    fn second_time_fails(cancel: bool) {
        let there = Arc::new(AtomicBool::new(true));
        let dead = Arc::new(AtomicBool::new(false));
        let (chip, d) = (chip(-90.0, -90.0, there), dead.clone());
        let (link, b) = quick([-100.0, -100.0, -15.0], [-110.0, -105.0, -40.0], Box::new(move |p: [f64; 3]| !d.load(Ordering::SeqCst) && chip(p)));
        let (mut io, out) = pio(&link);
        let s = nine();
        let g = grid(&s).unwrap();
        let n = std::cell::Cell::new(0);
        let m = guarded(&mut io, |io| {
            map_seq(io, &s, g.0, g.1, g.2, g.3, g.4, &|| {
                n.set(n.get() + 1);
                dead.store(n.get() == 10, Ordering::SeqCst);
                cancel && n.get() == 10
            })
        });
        let log = out.lock().unwrap().clone();
        let p = b.pos();
        assert!(p[2] > -18.0, "Z is up again: {p:?}");
        if cancel {
            assert!(m.is_none() && log.contains(&en().t("hm.cancelled")), "{log:?}");
            return;
        }
        let m = m.expect("map");
        assert!((m.z[4] - 1.5).abs() < 0.02 && m.again.is_empty() && m.doubts().len() == 1, "{m:?}");
        assert!(log.contains(&en().tv("hm.recheckFail", &[("k", "5".into())])), "{log:?}");
        assert!((p[0] + 100.0).abs() < 1e-6 && (p[1] + 100.0).abs() < 1e-6, "{p:?}");
    }
    #[test]
    fn a_failed_second_measurement_keeps_the_first_values() {
        second_time_fails(false);
    }
    #[test]
    fn cancel_during_the_second_measurement_saves_no_map() {
        second_time_fails(true);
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
                    let mut got = json!({ "lines": r.lines, "origin": r.origin });
                    crate::heightmap::tests::without_own_settings(&mut got);
                    assert_eq!(got["lines"], want["lines"], "{name}: lines");
                    assert_eq!(got["origin"], want["origin"], "{name}: origin");
                    let out = want["outside"].as_u64().unwrap();
                    assert_eq!(r.said.len(), 1 + usize::from(out > 0) + usize::from(!m.doubts().is_empty()), "{name}");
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
        // Plasma: nur eine Karte, die mit dem Brenner gemessen wurde, und die nie beim Fräsen
        assert!(for_start(&l, Some(&m), true, "plasma", true, &tx).unwrap().is_none());
        let p = Map { plasma: true, ..m };
        assert!(for_start(&l, Some(&p), true, "mill", true, &tx).unwrap().is_none());
        let lines = |t: &str| t.lines().map(String::from).collect::<Vec<_>>();
        let g = lines("G21\nG90\nG0 Z20\nG0 X10 Y10\nG0 Z3.8\nM3 S1000\nG4 P0.5\nG1 Z1.5 F600\nG1 F2500\nG1 X60 Y10\nM5\nG0 Z20");
        let r = for_start(&g, Some(&p), true, "plasma", true, &tx).unwrap().unwrap();
        assert!(r.applied && r.lines != g && r.lines.iter().any(|l| l == "M3 S1000"));
        // misst oder regelt der Auftrag selbst: unverändert, mit Grund
        for (extra, key) in [("G91 G38.2 Z-40 F300", "hm.pl.probes"), ("M8", "hm.pl.thc"), ("M63 P2", "hm.pl.thc")] {
            let mut l = g.clone();
            l.insert(4, extra.into());
            let r = for_start(&l, Some(&p), true, "plasma", true, &tx).unwrap().unwrap();
            assert_eq!((r.applied, &r.lines, r.origin.len(), r.said), (false, &l, l.len(), vec![tx.t(key)]));
        }
        assert_eq!(for_start(&lines("G0 X1\nM3 S1000\nG1 X9 F500\nM5"), Some(&p), true, "plasma", true, &tx).unwrap().unwrap().said, [tx.t("hm.pl.noZ")]);
        assert!(Map::from_json(&p.to_json()).unwrap().plasma && !Map::from_json(&m0(&p)).unwrap().plasma);
    }

    /// Karte aus einer älteren Fassung: ohne das Feld „plasma“
    fn m0(m: &Map) -> Value {
        let mut v = m.to_json();
        v.as_object_mut().unwrap().remove("plasma");
        v
    }

    #[test]
    fn map_storage_like_the_app() {
        let ok = json!({"x0": 1.5, "y0": 2, "dx": 10, "dy": 5, "nx": 2, "ny": 2, "z": [0, 0.1, -0.2, 0.05], "date": "2026-12-14T10:00:00.000Z"});
        let m = Map::from_json(&ok).unwrap();
        assert_eq!(Map::from_json(&m.to_json()), Some(m.clone()));
        // alte Karten: gerade Stücke wie bisher
        assert!(!m.smooth && m.again.is_empty() && !m.for_rust().smooth);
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
