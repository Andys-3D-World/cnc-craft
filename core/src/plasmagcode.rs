//! PLASMA-G-CODE – Zwilling von `generatePlasmaGcode` in `src/plasmaCam.ts`.
//!
//! Der Auftrag kommt aus dem Fenster (`src/plasmaJob.ts`): je Schnitt-Einstellung die fertig geplanten Konturen
//! (Schnittspalt, Richtung, Startpunkt, Anfahr-/Ausfahrbahn, Überlauf, Haltestege – planShape in plasmaCam.ts) und die
//! Punkte zum Ankörnen. Hier entsteht daraus der Rest, Zeile für Zeile wie im TypeScript: Reihenfolge (kurze Wege, cutorder.rs,
//! oder Wärme verteilen, heatSpread.ts), Ankörnen in der Reihenfolge des nächsten Punkts (plasmaSpot.ts), Umwege um
//! ausgeschnittene Teile (RapidPlanner aus lasergcode.rs), Abtasten der Blechhöhe, Einstechen, Höhenregelung (THC) samt
//! Anti-Dive, kleine Löcher langsamer, und der Text. Vergleich: `tests/fixtures/plasmagcode-cases.json.gz`.

use crate::cutorder;
use crate::gcodesim::{hypot2, mn, mx};
use crate::jsmath::{js_num, js_round};
use crate::lasergcode::{n, Bed, RapidPlanner, Warn};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

type P = [f64; 2];

/// Das Format, das diese Datei versteht (gleiche Zahl wie PLASMA_JOB_VERSION in plasmaJob.ts)
pub const JOB_VERSION: u32 = 1;

/// mm/min für Z-Bewegungen unter Last, und beim Abtasten
const Z_FEED: f64 = 600.0;
const PROBE_FEED: f64 = 300.0;
/// mm Abstand der Leerfahrt-Umwege zu ausgeschnittenen Teilen
const AVOID_MARGIN: f64 = 5.0;

/// Eine geplante Kontur (PlasmaPlan in plasmaCam.ts)
#[derive(Deserialize, Clone, Debug)]
pub struct Plan {
    /// Kontur in Schneid-Richtung, beginnt am Startpunkt (mm)
    pub pts: Vec<P>,
    pub closed: bool,
    /// Einstichpunkt der Anfahrbahn, None = direkt auf der Kontur
    #[serde(default)]
    pub lead: Option<P>,
    /// Überlauf-Punkte nach dem Schließen
    #[serde(default)]
    pub over: Vec<P>,
    /// Ende der Ausfahrbahn im Abfall, None = keine
    #[serde(default)]
    pub out: Option<P>,
    pub area: f64,
    /// Innenkontur (Loch)
    pub hole: bool,
    /// größte Ausdehnung in mm
    pub size: f64,
    /// mit Haltestegen: die Schneid-Stücke (dazwischen Brenner aus, neu einstechen)
    #[serde(default)]
    pub runs: Option<Vec<Vec<P>>>,
    /// Punkte zwischen Einstich und Kontur (Anfahrt im Bogen)
    #[serde(default)]
    pub way: Vec<P>,
    /// so viele mm vor dem Ende geht der Brenner aus
    #[serde(default)]
    pub off: f64,
    /// Start neben dem Blech: hier vorher die Blechhöhe messen
    #[serde(default)]
    pub edge: Option<P>,
}

/// Ein Hinweis aus dem Fenster: Schlüssel und Werte (schon als Text)
#[derive(Deserialize, Clone, Debug)]
pub struct WarnIn {
    pub key: String,
    pub p: Vec<(String, String)>,
}

/// Eine Schnitt-Einstellung mit ihren Konturen
#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Cut {
    /// Überschrift, fertiger Kommentar in Klammern
    pub head: String,
    pub speed: f64,
    pub pierce_height: f64,
    pub pierce_delay: f64,
    pub cut_height: f64,
    /// in Bewegung einstechen: so viele mm der Anfahrt während der Einstechzeit (0 = im Stand), und so lange vorher warten
    #[serde(default)]
    pub pierce_move: f64,
    #[serde(default)]
    pub pierce_wait: f64,
    /// vorher anhalten (M0), damit die fertigen Teile vom Blech können
    #[serde(default)]
    pub pause: bool,
    pub plans: Vec<Plan>,
    /// Lochmitten zum Ankörnen (mm)
    #[serde(default)]
    pub spots: Vec<P>,
    /// Hinweise der Formen (zu klein, kein Platz zum Anfahren …) in ihrer Reihenfolge
    #[serde(default)]
    pub warns: Vec<WarnIn>,
    /// so viele Formen sind auf „auslassen“ gestellt
    #[serde(default)]
    pub skipped: usize,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub safe_z: f64,
    pub use_z: bool,
    pub probe: bool,
    pub probe_offset: f64,
    pub probe_dist: f64,
    /// "none" | "external" | "grblhal"
    pub thc: String,
    /// Freigabe-Ausgang der externen Box: "M8" | "M7"
    pub thc_out: String,
    pub anti_dive: f64,
    pub small_hole: f64,
    pub hole_speed: f64,
    pub avoid_cut: bool,
    pub optimize_order: bool,
    pub spot_time: f64,
    pub probe_skip: f64,
    pub spread: bool,
    /// Tempo an scharfen Ecken in % (100 = wie sonst), so viele mm davor und danach
    #[serde(default = "full")]
    pub corner_pct: f64,
    #[serde(default)]
    pub corner_dist: f64,
    /// Sekunden zwischen Zünden am Blechrand und Losfahren
    #[serde(default)]
    pub edge_delay: f64,
}
fn full() -> f64 {
    100.0
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    pub version: u32,
    /// so viele Faltlinien wurden weggelassen
    #[serde(default)]
    pub folds: usize,
    pub settings: Settings,
    #[serde(default)]
    pub bed: Option<Bed>,
    pub cuts: Vec<Cut>,
    pub texts: HashMap<String, String>,
    #[serde(default)]
    pub warn_texts: HashMap<String, String>,
}

#[derive(Serialize, Clone, Debug)]
pub struct Output {
    /// None = nichts zu tun (alles ausgelassen)
    pub gcode: Option<String>,
    pub warnings: Vec<Warn>,
}

fn dist(a: P, b: P) -> f64 {
    hypot2(b[0] - a[0], b[1] - a[1])
}

/// Ist das ein „kleines Loch“ (ohne THC, langsamer)?
fn is_small_hole(p: &Plan, s: &Settings) -> bool {
    p.closed && p.hole && s.small_hole > 0.0 && p.size <= s.small_hole + 1e-9
}

/// Kontur kurz vor dem Ende teilen: Ziel-Punkte und der Index, ab dem die letzten `rest` mm beginnen (None = zu kurz)
pub fn split_before_end(start: P, targets: &[P], rest: f64) -> (Vec<P>, Option<usize>) {
    let mut total = 0.0;
    let mut prev = start;
    for &q in targets {
        total += dist(prev, q);
        prev = q;
    }
    if !(rest > 0.0) || total <= rest + 1e-6 {
        return (targets.to_vec(), None);
    }
    let cut = total - rest;
    let mut run = 0.0;
    prev = start;
    for (i, &q) in targets.iter().enumerate() {
        let d = dist(prev, q);
        if run + d >= cut - 1e-9 {
            let f = if d > 0.0 { (cut - run) / d } else { 1.0 };
            if f >= 1.0 - 1e-6 {
                return (targets.to_vec(), Some(i + 1)); // genau auf einem Punkt
            }
            let m = [prev[0] + (q[0] - prev[0]) * f, prev[1] + (q[1] - prev[1]) * f];
            let mut pts = targets[..i].to_vec();
            pts.push(m);
            pts.extend_from_slice(&targets[i..]);
            return (pts, Some(i + 1));
        }
        run += d;
        prev = q;
    }
    (targets.to_vec(), None)
}

/// Punkt nach `s` mm auf dem Linienzug und das Stück, auf dem er liegt
fn at_length(line: &[P], s: f64) -> (P, usize) {
    let mut run = 0.0;
    for i in 1..line.len() {
        let d = dist(line[i - 1], line[i]);
        if d > 0.0 && run + d >= s - 1e-9 {
            let f = mn(1.0, mx(0.0, (s - run) / d));
            return ([line[i - 1][0] + (line[i][0] - line[i - 1][0]) * f, line[i - 1][1] + (line[i][1] - line[i - 1][1]) * f], i);
        }
        run += d;
    }
    (line[line.len() - 1], line.len() - 1)
}
fn length(line: &[P]) -> f64 {
    line.windows(2).map(|w| dist(w[0], w[1])).sum()
}
/// Linienzug `s` mm vor dem Ende abschneiden (kleine Löcher: Brenner früher aus). Zu kurz = unverändert
fn cut_short(start: P, targets: Vec<P>, s: f64) -> Vec<P> {
    let line: Vec<P> = std::iter::once(start).chain(targets.iter().copied()).collect();
    let l = length(&line);
    if !(s > 0.0) || l <= s + 0.5 {
        return targets;
    }
    let (p, i) = at_length(&line, l - s);
    let mut out = line[1..i].to_vec();
    out.push(p);
    out
}
/// Stellen, an denen der Weg innerhalb von 2 mm um mindestens 45° abknickt, als Bereiche ± `reach` mm (zusammengelegt).
/// Gerechnet wird erst ab `from` mm (die Anfahrt zählt nicht)
fn corner_zones(line: &[P], from: f64, reach: f64) -> Vec<[f64; 2]> {
    let total = length(line);
    let mut out: Vec<[f64; 2]> = vec![];
    let mut s = 0.0;
    for i in 1..line.len().saturating_sub(1) {
        s += dist(line[i - 1], line[i]);
        if s <= from + 0.01 || s >= total - 0.01 {
            continue;
        }
        let (a, b) = (at_length(line, mx(from, s - 1.0)).0, at_length(line, mn(total, s + 1.0)).0);
        let (ux, uy, vx, vy) = (line[i][0] - a[0], line[i][1] - a[1], b[0] - line[i][0], b[1] - line[i][1]);
        let (lu, lv) = (hypot2(ux, uy), hypot2(vx, vy));
        if lu < 0.05 || lv < 0.05 || (ux * vx + uy * vy) / (lu * lv) > std::f64::consts::FRAC_1_SQRT_2 + 1e-9 {
            continue;
        }
        let z = [mx(from, s - reach), mn(total, s + reach)];
        match out.last_mut() {
            Some(l) if z[0] <= l[1] + 1.0 => l[1] = z[1],
            _ => out.push(z),
        }
    }
    out
}

/// Wärme verteilen (heatSpread.ts): immer der Schnitt, der am weitesten von den letzten Schnitten weg ist; Löcher
/// weiter vor ihrem Teil. Antwort: die Nummern in der neuen Reihenfolge
pub fn spread_order(items: &[cutorder::Item], from: P) -> Vec<usize> {
    const WEIGHTS: [f64; 4] = [1.0, 1.5, 2.0, 3.0];
    let n = items.len();
    let preds = cutorder::precedence(items);
    let mid: Vec<P> = items
        .iter()
        .map(|it| {
            let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
            for p in &it.pts {
                x0 = mn(x0, p[0]);
                x1 = mx(x1, p[0]);
                y0 = mn(y0, p[1]);
                y1 = mx(y1, p[1]);
            }
            [(x0 + x1) / 2.0, (y0 + y1) / 2.0]
        })
        .collect();
    let mut left: Vec<usize> = preds.iter().map(|p| p.len()).collect();
    let mut done = vec![false; n];
    let mut succ: Vec<Vec<usize>> = vec![vec![]; n];
    for (b, p) in preds.iter().enumerate() {
        for &a in p {
            succ[a].push(b);
        }
    }
    let mut out: Vec<usize> = Vec::with_capacity(n);
    for _ in 0..n {
        let (mut best, mut best_score): (Option<usize>, f64) = (None, f64::NEG_INFINITY);
        for i in 0..n {
            if done[i] || left[i] > 0 {
                continue;
            }
            let score = if out.is_empty() {
                -dist(items[i].entry, from)
            } else {
                let mut s = f64::INFINITY;
                for (w, weight) in WEIGHTS.iter().enumerate().take(out.len()) {
                    let q = mid[out[out.len() - 1 - w]];
                    s = mn(s, dist(mid[i], q) * weight);
                }
                s
            };
            if score > best_score + 1e-9 {
                best_score = score;
                best = Some(i);
            }
        }
        let Some(best) = best else { return (0..n).collect() }; // kommt nicht vor: die Regel hat keine Kreise
        done[best] = true;
        out.push(best);
        for &b in &succ[best] {
            left[b] -= 1;
        }
    }
    out
}

/// Punkte in der Reihenfolge des jeweils nächsten (nearestOrder in plasmaSpot.ts)
pub fn nearest_order(points: &[P], from: P) -> Vec<P> {
    let mut left = points.to_vec();
    let mut out = Vec::with_capacity(points.len());
    let mut at = from;
    while !left.is_empty() {
        let (mut best, mut bd) = (0usize, f64::INFINITY);
        for (i, &p) in left.iter().enumerate() {
            let d = dist(p, at);
            if d < bd {
                bd = d;
                best = i;
            }
        }
        at = left.remove(best);
        out.push(at);
    }
    out
}

struct Gen<'a> {
    job: &'a Job,
    g: String,
    warns: Vec<Warn>,
    avoid: Option<RapidPlanner>,
    pos: Option<P>,
    probed_at: Option<P>,
    probes_saved: usize,
    thc_on: String,
    /// Stücke, bei denen die Anfahrt zu kurz ist, um in Bewegung einzustechen
    no_room: usize,
}

impl Gen<'_> {
    fn c(&self, key: &str, params: &[(&str, String)]) -> String {
        let mut s = self.job.texts.get(key).cloned().unwrap_or_else(|| key.to_string());
        for (k, v) in params {
            s = s.replace(&format!("{{{k}}}"), v);
        }
        format!("({s})")
    }
    fn w(&mut self, key: &str, params: Vec<(String, String)>) {
        let mut text = self.job.warn_texts.get(key).cloned().unwrap_or_else(|| key.to_string());
        for (k, v) in &params {
            text = text.replace(&format!("{{{k}}}"), v);
        }
        self.warns.push(Warn { key: key.to_string(), p: params, text });
    }
    fn line(&mut self, s: &str) {
        self.g.push_str(s);
        self.g.push('\n');
    }
    /// Leerfahrt – um schon ausgeschnittene Teile herum, wenn das eingeschaltet ist
    fn rapid(&mut self, to: P, note: &str) {
        if let (Some(avoid), Some(pos)) = (&self.avoid, self.pos) {
            let c = self.c("gc.avoid", &[]);
            for v in avoid.route(pos, to) {
                self.g.push_str(&format!("G0 X{} Y{} {c}\n", n(v[0]), n(v[1])));
            }
        }
        self.g.push_str(&format!("G0 X{} Y{}{note}\n", n(to[0]), n(to[1])));
        self.pos = Some(to);
    }
    /// Blechhöhe abtasten – außer der letzte Messpunkt ist nah genug (und seitdem lief keine Höhenregelung)
    fn probe(&mut self, at: P) {
        let s = &self.job.settings;
        if s.probe_skip > 0.0 {
            if let Some(p) = self.probed_at {
                if dist(at, p) <= s.probe_skip + 1e-9 {
                    self.probes_saved += 1;
                    let l = self.c("pgc.probeSkip", &[]);
                    self.line(&l);
                    return;
                }
            }
        }
        // relativ ab der aktuellen Höhe – ein fester Zielwert reicht nicht, wenn Z0 weit über dem Blech liegt
        let l = format!("G91 G38.2 Z{} F{} {}\nG90\nG92 Z{} {}", n(-s.probe_dist), js_num(PROBE_FEED), self.c("pgc.probe", &[]), n(s.probe_offset), self.c("pgc.probeSet", &[]));
        self.line(&l);
        self.probed_at = Some(at);
    }
}

impl Gen<'_> {
    /// Brenner aus, Höhenregelung sperren, hoch
    fn end_cut(&mut self, targets: &[P], start: P, thc: bool, thc_off: &str) {
        let s = &self.job.settings;
        let (z, use_z) = (s.safe_z, s.use_z);
        let l = format!("M5 {}", self.c("pgc.torchOff", &[]));
        self.line(&l);
        if thc {
            self.line(thc_off);
        }
        if use_z {
            self.line(&format!("G0 Z{}", n(z)));
        }
        self.pos = Some(targets.last().copied().unwrap_or(start));
    }

    /// Kontur nach einem Start am Blechrand oder in Bewegung: die Höhenregelung kommt dazu, wenn der Brenner auf
    /// Schneidhöhe über dem Blech ist – am Rand erst an der Kontur (nur grblHAL kann das, ohne anzuhalten)
    #[allow(clippy::too_many_arguments)]
    fn contour(&mut self, cut: &Cut, start: P, targets: Vec<P>, lead: usize, small: bool, thc: bool, edge: bool, thc_off: &str) {
        let s = &self.job.settings;
        let hal = s.thc == "grblhal";
        let feed = if small { cut.speed * s.hole_speed / 100.0 } else { cut.speed };
        let late = thc && hal && edge && lead > 0 && lead < targets.len();
        let on = self.thc_on.clone();
        if thc && !late {
            self.line(&on);
        }
        if thc {
            self.probed_at = None;
        }
        self.line(&format!("G1 F{}", n(feed)));
        let (mut from, mut rest) = (start, &targets[..]);
        if late {
            for q in &targets[..lead] {
                self.line(&format!("G1 X{} Y{}", n(q[0]), n(q[1])));
            }
            self.line(&on);
            from = targets[lead - 1];
            rest = &targets[lead..];
        }
        let anti = self.job.settings.anti_dive;
        if small || !self.with_corners(from, rest, if late { 0 } else { lead }, feed, thc) {
            let (pts, at) = if thc && hal { split_before_end(from, rest, anti) } else { (rest.to_vec(), None) };
            for (i, q) in pts.iter().enumerate() {
                if Some(i) == at {
                    let l = format!("M62 P2 {}", self.c("pgc.antiDive", &[]));
                    self.line(&l);
                }
                self.line(&format!("G1 X{} Y{}", n(q[0]), n(q[1])));
            }
        }
        self.end_cut(&targets, start, thc, thc_off);
    }

    /// Die Kontur mit langsamen Ecken: vor und nach jeder scharfen Ecke `corner_pct` % Tempo; mit grblHAL steht dort auch
    /// die Höhenregelung still (langsamer = mehr Spannung = sie würde den Brenner absenken). `from` = Punkte der Anfahrt.
    /// false = keine Ecke, dann schreibt der Aufrufer die Kontur wie immer
    fn with_corners(&mut self, start: P, targets: &[P], from: usize, feed: f64, thc: bool) -> bool {
        let s = &self.job.settings;
        if !(s.corner_pct < 100.0) || targets.is_empty() {
            return false;
        }
        let line: Vec<P> = std::iter::once(start).chain(targets.iter().copied()).collect();
        let zones = corner_zones(&line, length(&line[..from.min(targets.len()) + 1]), mx(0.5, s.corner_dist));
        if zones.is_empty() {
            return false;
        }
        let total = length(&line);
        let hal = thc && s.thc == "grblhal";
        let dive = if hal && s.anti_dive > 0.0 && total > s.anti_dive { total - s.anti_dive } else { f64::INFINITY };
        let slow = feed * mx(10.0, s.corner_pct) / 100.0;
        let mut marks: Vec<f64> = zones.iter().flatten().copied().chain(std::iter::once(dive)).filter(|v| *v > 1e-6 && *v < total - 1e-6).collect();
        marks.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let (mut is_slow, mut locked) = (false, false);
        let mut run = 0.0;
        let mut m = 0;
        for i in 1..line.len() {
            let d = dist(line[i - 1], line[i]);
            let end = run + d;
            // Stücke bis zur nächsten Marke, dann bis zum Punkt
            let mut stops: Vec<f64> = vec![];
            while m < marks.len() && marks[m] < end - 1e-6 {
                if marks[m] > run + 1e-6 && stops.last().is_none_or(|l| marks[m] > l + 1e-6) {
                    stops.push(marks[m]);
                }
                m += 1;
            }
            stops.push(end);
            let mut at = run;
            for (k, &e) in stops.iter().enumerate() {
                let mid = (at + e) / 2.0;
                let now = zones.iter().any(|z| mid > z[0] && mid < z[1]);
                let lock = hal && (now || mid > dive);
                if lock != locked {
                    let l = if lock { format!("M62 P2 {}", self.c(if mid > dive { "pgc.antiDive" } else { "pgc.corner" }, &[])) } else { format!("M63 P2 {}", self.c("pgc.thcOn", &[])) };
                    self.line(&l);
                    locked = lock;
                }
                let p = if k + 1 == stops.len() { line[i] } else { at_length(&line, e).0 };
                let f = if now != is_slow { format!(" F{}", n(if now { slow } else { feed })) } else { String::new() };
                is_slow = now;
                self.line(&format!("G1 X{} Y{}{f}", n(p[0]), n(p[1])));
                at = e;
            }
            run = end;
        }
        // THC steht am Ende gesperrt oder frei: der Aufrufer sperrt nach M5 in jedem Fall
        true
    }

    /// In Bewegung einstechen (dickes Blech): der Brenner fährt die ersten `pierce_move` mm der Anfahrt auf Einstechhöhe,
    /// das Metall spritzt zur Seite statt in die Düse; danach senkt er sich im Fahren auf Schneidhöhe. Antwort: der Rest
    /// des Wegs ab dort
    fn moving_pierce(&mut self, cut: &Cut, start: P, targets: &[P], lead: usize) -> (P, Vec<P>, usize) {
        let use_z = self.job.settings.use_z;
        let line: Vec<P> = std::iter::once(start).chain(targets.iter().copied()).collect();
        let l = length(&line[..lead + 1]);
        let a = cut.pierce_move;
        // sinken auf den nächsten 60 % der Anfahrt: der Rest gehört der Höhenregelung zum Einpendeln
        let b = a + (l - a) * 0.6;
        let wait = mn(cut.pierce_wait, cut.pierce_delay);
        if wait > 0.0 {
            let t = format!("G4 P{} {}", n(wait), self.c("pgc.pierceWait", &[]));
            self.line(&t);
        }
        let time = cut.pierce_delay - wait;
        let f = if time > 0.0 { mn(cut.speed, a / time * 60.0) } else { cut.speed };
        let t = format!("G1 F{} {}", n(f), self.c("pgc.pierceMove", &[]));
        self.line(&t);
        let (pa, ia) = at_length(&line, a);
        for q in line[1..ia].iter().chain(std::iter::once(&pa)) {
            self.line(&format!("G1 X{} Y{}", n(q[0]), n(q[1])));
        }
        if !use_z {
            let mut rest = line[ia..].to_vec();
            if dist(rest[0], pa) < 1e-6 {
                rest.remove(0);
            }
            return (pa, rest, lead + 1 - ia);
        }
        let (pb, ib) = at_length(&line, b);
        let way: Vec<P> = std::iter::once(pa).chain(line[ia..ib].iter().copied()).chain(std::iter::once(pb)).collect();
        let (len, dz) = (b - a, cut.pierce_height - cut.cut_height);
        // Z höchstens mit Z_FEED
        let f = if dz.abs() > 1e-9 { mn(cut.speed, Z_FEED * hypot2(len, dz) / dz.abs()) } else { cut.speed };
        let mut run = 0.0;
        for w in way.windows(2) {
            let d = dist(w[0], w[1]);
            if d < 1e-6 {
                continue;
            }
            let note = if run == 0.0 { format!(" F{} {}", n(f), self.c("pgc.cutHeight", &[])) } else { String::new() };
            run += d;
            self.line(&format!("G1 X{} Y{} Z{}{note}", n(w[1][0]), n(w[1][1]), n(cut.pierce_height - dz * mn(1.0, run / len))));
        }
        (pb, line[ib..].to_vec(), lead + 1 - ib)
    }
}

/// G-Code und Hinweise für den Auftrag. Err = der Auftrag passt nicht zu dieser Datei
pub fn generate(job: &Job) -> Result<Output, String> {
    if job.version != JOB_VERSION {
        return Err(format!("job version {} (this build understands {})", job.version, JOB_VERSION));
    }
    for cut in &job.cuts {
        for p in &cut.plans {
            if p.pts.is_empty() || p.runs.as_ref().is_some_and(|r| r.is_empty() || r.iter().any(|run| run.is_empty())) {
                return Err("a plan without points".into());
            }
        }
    }
    let s = &job.settings;
    let mut x = Gen { job, g: String::new(), warns: vec![], avoid: None, pos: None, probed_at: None, probes_saved: 0, thc_on: String::new(), no_room: 0 };
    if job.folds > 0 {
        x.w("fold.plasmaSkipped", vec![("n".into(), job.folds.to_string())]);
    }
    let thc_on = match s.thc.as_str() {
        "external" => format!("{} {}", s.thc_out, x.c("pgc.thcOn", &[])),
        "grblhal" => format!("M63 P2 {}", x.c("pgc.thcOn", &[])),
        _ => String::new(),
    };
    x.thc_on = thc_on.clone();
    let thc_off = match s.thc.as_str() {
        "external" => format!("M9 {}", x.c("pgc.thcOff", &[])),
        "grblhal" => format!("M62 P2 {}", x.c("pgc.thcOff", &[])),
        _ => String::new(),
    };
    if s.thc == "external" && s.use_z && !s.probe {
        x.w("pgw.thcProbe", vec![]);
    }
    if s.probe_skip > 0.0 && s.probe && s.use_z && s.thc != "none" {
        x.w("pgw.probeSkipThc", vec![]);
    }
    let head = format!("G21 {}\nG90 {}\nM5 {}", x.c("gc.unitMm", &[]), x.c("gc.absolute", &[]), x.c("pgc.torchOffStart", &[]));
    x.line(&head);
    if s.thc == "external" {
        let l = format!("M9 {}", x.c("pgc.thcOff", &[]));
        x.line(&l);
    }
    if s.thc == "grblhal" {
        let l = format!("{}\nM64 P2 {}", x.c("pgc.thcHal", &[]), x.c("pgc.thcOff", &[]));
        x.line(&l);
    }
    let l = x.c("pgc.header", &[("n", job.cuts.len().to_string())]);
    x.line(&l);
    if s.use_z {
        let l = format!("G0 Z{} {}", n(s.safe_z), x.c("gc.safeZ", &[]));
        x.line(&l);
    }
    let (mut pierces, mut small_holes, mut spotted, mut skipped) = (0usize, 0usize, 0usize, 0usize);
    if s.avoid_cut {
        x.avoid = Some(RapidPlanner::new(AVOID_MARGIN, job.bed));
    }

    for cut in &job.cuts {
        x.g.push('\n');
        if cut.pause {
            let l = format!("M0 {}", x.c("pgc.scrapPause", &[]));
            x.line(&l);
        }
        x.line(&cut.head);
        skipped += cut.skipped;
        for w in &cut.warns {
            x.w(&w.key, w.p.clone());
        }
        // offene Linien zuerst, dann geschlossene von klein nach groß (stabil wie Array.sort)
        let mut plans: Vec<&Plan> = cut.plans.iter().collect();
        plans.sort_by(|a, b| {
            let d = (a.closed as i32 - b.closed as i32) as f64;
            let d = if d != 0.0 { d } else { a.area - b.area };
            d.partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal)
        });
        // kürzeste Leerfahrten oder Wärme verteilen: Einstichpunkte bleiben, Löcher weiter vor ihrem Teil
        if (s.optimize_order || s.spread) && plans.len() > 1 {
            let last = |v: &Vec<P>| v[v.len() - 1];
            let items: Vec<cutorder::Item> = plans
                .iter()
                .map(|p| {
                    let entry = match &p.runs {
                        Some(runs) => p.lead.unwrap_or(runs[0][0]),
                        None => p.lead.unwrap_or(p.pts[0]),
                    };
                    let exit = match (&p.runs, p.out) {
                        (Some(runs), _) => last(&runs[runs.len() - 1]),
                        (None, Some(o)) => o,
                        _ if !p.over.is_empty() => last(&p.over),
                        _ if p.closed => p.pts[0],
                        _ => last(&p.pts),
                    };
                    cutorder::Item { entry, exit, pts: p.pts.clone(), closed: p.closed, free_start: false, reversible: false }
                })
                .collect();
            let from = x.pos.unwrap_or([0.0, 0.0]);
            let steps: Vec<cutorder::Step> = if s.spread {
                spread_order(&items, from).into_iter().map(|index| cutorder::Step { index, reversed: false, start: 0 }).collect()
            } else {
                cutorder::optimize(&items, from, 150.0)
            };
            let plain: Vec<cutorder::Step> = (0..items.len()).map(|i| cutorder::Step { index: i, reversed: false, start: 0 }).collect();
            let before = cutorder::travel_length(&items, &plain, from);
            let after = cutorder::travel_length(&items, &steps, from);
            let l = x.c(if s.spread { "pgc.spread" } else { "gc.orderOpt" }, &[("a", js_num(js_round(before))), ("b", js_num(js_round(after)))]);
            x.line(&l);
            plans = steps.iter().map(|st| plans[st.index]).collect();
        }

        // Ankörnen zuerst (solange noch nichts ausgeschnitten ist): Brenner kurz an, ohne Bewegung, ohne Höhenregelung
        for at in nearest_order(&cut.spots, x.pos.unwrap_or([0.0, 0.0])) {
            spotted += 1;
            let l = x.c("pgc.spot", &[("n", spotted.to_string())]);
            x.line(&l);
            x.rapid(at, "");
            if s.use_z {
                if s.probe {
                    x.probe(at);
                }
                let l = format!("G0 Z{} {}", n(cut.pierce_height), x.c("pgc.pierceHeight", &[]));
                x.line(&l);
            }
            let l = format!("M3 S1000 {}\nG4 P{} {}\nM5 {}", x.c("pgc.torchOn", &[]), n(s.spot_time / 1000.0), x.c("pgc.spotTime", &[]), x.c("pgc.torchOff", &[]));
            x.line(&l);
            if s.use_z {
                let l = format!("G0 Z{}", n(s.safe_z));
                x.line(&l);
            }
        }

        for p in plans {
            let small = is_small_hole(p, s);
            if small {
                small_holes += 1;
            }
            let thc = !thc_on.is_empty() && !small;
            // Stücke zum Schneiden: normal eins; mit Haltestegen eins pro Abschnitt zwischen den Stegen
            let mut pieces: Vec<(P, Vec<P>)> = Vec::new();
            match &p.runs {
                Some(runs) => {
                    for (ri, run) in runs.iter().enumerate() {
                        match p.lead.filter(|_| ri == 0) {
                            Some(lead) => pieces.push((lead, p.way.iter().chain(run).copied().collect())),
                            None => pieces.push((run[0], run[1..].to_vec())),
                        }
                    }
                }
                None => {
                    let mut targets: Vec<P> = Vec::with_capacity(p.pts.len() + p.over.len() + 2);
                    if p.lead.is_some() {
                        targets.extend_from_slice(&p.way);
                        targets.push(p.pts[0]);
                    }
                    targets.extend_from_slice(&p.pts[1..]);
                    if p.closed {
                        targets.push(p.pts[0]);
                        targets.extend_from_slice(&p.over);
                        if let Some(o) = p.out {
                            targets.push(o);
                        }
                    }
                    let start = p.lead.unwrap_or(p.pts[0]);
                    pieces.push((start, cut_short(start, targets, p.off)));
                }
            }
            for (k, (start, targets)) in pieces.into_iter().enumerate() {
                let lead = if k == 0 && p.lead.is_some() { p.way.len() + 1 } else { 0 };
                let edge = p.edge.filter(|_| k == 0);
                let moving = cut.pierce_move > 0.0 && edge.is_none() && {
                    let line: Vec<P> = std::iter::once(start).chain(targets.iter().take(lead).copied()).collect();
                    let room = lead > 0 && length(&line) >= cut.pierce_move + 1.0;
                    if !room {
                        x.no_room += 1;
                    }
                    room
                };
                pierces += 1;
                let mut l = x.c("pgc.pierce", &[("n", pierces.to_string())]);
                if small {
                    l.push(' ');
                    l.push_str(&x.c("pgc.smallHole", &[("d", n(p.size)), ("p", js_num(s.hole_speed))]));
                }
                if k > 0 {
                    l.push(' ');
                    l.push_str(&x.c("gc.tab", &[]));
                }
                x.line(&l);
                // Start am Blechrand: vorher auf dem Blech messen, dann wieder hoch und hinaus
                if let Some(at) = edge.filter(|_| s.use_z && s.probe) {
                    x.rapid(at, "");
                    x.probe(at);
                    let l = format!("G0 Z{}", n(s.safe_z));
                    x.line(&l);
                }
                x.rapid(start, "");
                if s.use_z {
                    if s.probe && edge.is_none() {
                        x.probe(start);
                    }
                    let l = if edge.is_some() {
                        format!("G0 Z{} {}", n(cut.cut_height), x.c("pgc.edge", &[]))
                    } else {
                        format!("G0 Z{} {}", n(cut.pierce_height), x.c("pgc.pierceHeight", &[]))
                    };
                    x.line(&l);
                }
                let l = format!("M3 S1000 {}", x.c("pgc.torchOn", &[]));
                x.line(&l);
                if edge.is_some() || moving {
                    let (start, targets, lead) = if moving {
                        x.moving_pierce(cut, start, &targets, lead)
                    } else {
                        if s.edge_delay > 0.0 {
                            let l = format!("G4 P{} {}", n(s.edge_delay), x.c("pgc.edgeDelay", &[]));
                            x.line(&l);
                        }
                        (start, targets, lead)
                    };
                    x.contour(cut, start, targets, lead, small, thc, edge.is_some(), &thc_off);
                    continue;
                }
                if cut.pierce_delay > 0.0 {
                    let l = format!("G4 P{} {}", n(cut.pierce_delay), x.c("pgc.pierceDelay", &[]));
                    x.line(&l);
                }
                if s.use_z {
                    let l = format!("G1 Z{} F{} {}", n(cut.cut_height), js_num(Z_FEED), x.c("pgc.cutHeight", &[]));
                    x.line(&l);
                }
                // THC erst freigeben, wenn die Maschine auf Schneidhöhe steht (vor der ersten Bewegung)
                if thc {
                    x.line(&thc_on);
                    x.probed_at = None;
                }
                let feed = if small { cut.speed * s.hole_speed / 100.0 } else { cut.speed };
                x.line(&format!("G1 F{}", n(feed)));
                if !small && x.with_corners(start, &targets, lead, feed, thc) {
                    x.end_cut(&targets, start, thc, &thc_off);
                    continue;
                }
                // Anti-Dive: nur grblHAL kann mitten in der Bewegung ohne Anhalten sperren
                let (pts, at) = if thc && s.thc == "grblhal" { split_before_end(start, &targets, s.anti_dive) } else { (targets, None) };
                for (i, q) in pts.iter().enumerate() {
                    if Some(i) == at {
                        let l = format!("M62 P2 {}", x.c("pgc.antiDive", &[]));
                        x.line(&l);
                    }
                    x.line(&format!("G1 X{} Y{}", n(q[0]), n(q[1])));
                }
                let l = format!("M5 {}", x.c("pgc.torchOff", &[]));
                x.line(&l);
                if thc && at.is_none() {
                    x.line(&thc_off);
                }
                if s.use_z {
                    x.line(&format!("G0 Z{}", n(s.safe_z)));
                }
                x.pos = Some(pts.last().copied().unwrap_or(start));
            }
            // ganz ausgeschnitten (ohne Haltestege) -> kann kippen, ab jetzt umfahren
            if p.closed && p.runs.is_none() {
                if let Some(avoid) = &mut x.avoid {
                    avoid.add_cut(&p.pts);
                }
            }
        }
    }

    if x.no_room > 0 {
        x.w("pgw.moveShort", vec![("n".into(), x.no_room.to_string())]);
    }
    if small_holes > 0 {
        let l = x.c("pgc.smallHoles", &[("n", small_holes.to_string())]);
        x.line(&l);
    }
    if spotted > 0 {
        let l = x.c("pgc.spots", &[("n", spotted.to_string())]);
        x.line(&l);
    }
    if x.probes_saved > 0 {
        let l = x.c("pgc.probesSaved", &[("n", x.probes_saved.to_string())]);
        x.line(&l);
    }
    if skipped > 0 {
        let l = x.c("pgc.skipped", &[("n", skipped.to_string())]);
        x.line(&l);
        x.w("pgw.skipped", vec![("n".into(), skipped.to_string())]);
    }
    // nichts zu tun (alles ausgelassen): kein Programm
    if skipped > 0 && pierces == 0 && spotted == 0 {
        return Ok(Output { gcode: None, warnings: x.warns });
    }
    x.g.push_str("\nM5\n");
    if !thc_off.is_empty() {
        x.line(if s.thc == "grblhal" { "M64 P2" } else { "M9" });
    }
    if s.use_z {
        x.line(&format!("G0 Z{}", n(s.safe_z)));
    }
    // Verschiebung durchs Abtasten (G92) wieder aufheben – sonst stimmt Z beim nächsten Job nicht
    if s.use_z && s.probe {
        let l = format!("G92.1 {}", x.c("pgc.probeClear", &[]));
        x.line(&l);
    }
    let note = format!(" {}", x.c("gc.park", &[]));
    x.rapid([0.0, 0.0], &note);
    let l = format!("M30 {}", x.c("gc.end", &[]));
    x.line(&l);
    Ok(Output { gcode: Some(x.g), warnings: x.warns })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    /// von Hand: Strecke 0→10→20 auf der X-Achse, die letzten 5 mm abtrennen → Teilungspunkt bei 15 vor dem letzten Ziel
    #[test]
    fn split_before_the_end_of_a_contour() {
        assert_eq!(split_before_end([0.0, 0.0], &[[10.0, 0.0], [20.0, 0.0]], 5.0), (vec![[10.0, 0.0], [15.0, 0.0], [20.0, 0.0]], Some(2)));
        assert_eq!(split_before_end([0.0, 0.0], &[[10.0, 0.0], [20.0, 0.0]], 10.0), (vec![[10.0, 0.0], [20.0, 0.0]], Some(1)), "exactly on a point");
        assert_eq!(split_before_end([0.0, 0.0], &[[3.0, 0.0]], 5.0).1, None, "too short");
        assert_eq!(split_before_end([0.0, 0.0], &[[30.0, 0.0]], 0.0).1, None, "no anti-dive");
    }

    /// von Hand: drei Löcher in einer Reihe bei 0, 10, 100: von (0,0) aus erst das nächste, dann immer das weiteste
    #[test]
    fn heat_spread_jumps_far_away() {
        let sq = |x: f64| cutorder::Item { entry: [x, 0.0], exit: [x, 0.0], pts: vec![[x - 1.0, -1.0], [x + 1.0, -1.0], [x + 1.0, 1.0], [x - 1.0, 1.0]], closed: true, free_start: false, reversible: false };
        assert_eq!(spread_order(&[sq(10.0), sq(0.0), sq(100.0)], [0.0, 0.0]), vec![1, 2, 0]);
        assert_eq!(nearest_order(&[[5.0, 0.0], [1.0, 0.0], [3.0, 0.0]], [0.0, 0.0]), vec![[1.0, 0.0], [3.0, 0.0], [5.0, 0.0]]);
    }

    /// Vergleich mit plasmaCam.ts: Fälle aus der Vorschau (tests/fixtures/README.md) – G-Code Zeile für Zeile, Hinweise
    #[test]
    fn same_gcode_as_plasma_cam_ts() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures/plasmagcode-cases.json.gz");
        let file = std::fs::File::open(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let cases: Value = serde_json::from_reader(flate2::read::GzDecoder::new(file)).unwrap();
        let cases = cases.as_array().unwrap();
        assert!(cases.len() >= 30, "only {} cases", cases.len());
        let (mut lines, mut warnings) = (0usize, 0usize);
        for c in cases {
            let name = c["name"].as_str().unwrap();
            let job: Job = serde_json::from_value(c["job"].clone()).unwrap_or_else(|e| panic!("{name}: {e}"));
            let out = generate(&job).unwrap_or_else(|e| panic!("{name}: {e}"));
            match (c["gcode"].as_str(), &out.gcode) {
                (None, None) => {}
                (Some(want), Some(got)) => {
                    let (want, got): (Vec<&str>, Vec<&str>) = (want.split('\n').collect(), got.split('\n').collect());
                    for (k, (a, b)) in got.iter().zip(&want).enumerate() {
                        assert!(a == b, "{name}: line {}\n  Rust:         {a}\n  plasmaCam.ts: {b}", k + 1);
                    }
                    assert_eq!(got.len(), want.len(), "{name}: number of lines");
                    lines += want.len();
                }
                (w, g) => panic!("{name}: plasmaCam.ts gives a program: {}, Rust: {}", w.is_some(), g.is_some()),
            }
            let texts: Vec<&str> = out.warnings.iter().map(|w| w.text.as_str()).collect();
            let want_w: Vec<&str> = c["warnings"].as_array().unwrap().iter().map(|w| w.as_str().unwrap()).collect();
            assert_eq!(texts, want_w, "{name}: warnings");
            warnings += want_w.len();
        }
        println!("{} cases, {lines} G-code lines and {warnings} warnings the same as plasmaCam.ts", cases.len());
    }
}
