//! PLASMA MITTEN IN DER KONTUR FORTSETZEN.
//!
//! Bricht ein Auftrag ab, während der Brenner schneidet, reicht es nicht, ab einer Zeile weiterzusenden: Die Maschine muss
//! neu messen, neu einstechen und erst dann auf die Bahn. Hier wird das Programm bis zu der Stelle nur gelesen
//! (Einstechhöhe, Einstechzeit, Schneidhöhe, Höhenregelung, Abtasten, Tempo) und daraus der Vorspann gebaut:
//! hoch, neben die Bahn, abtasten, einstechen, senken, auf die Bahn. Eingestochen wird auf der Abfallseite – in
//! Fahrtrichtung links, denn CNC Craft schneidet so, dass das Teil rechts liegt.
//!
//! Auch ohne brennenden Brenner braucht ein Programm mit Abtasten den Vorspann von hier: Nach dem Abbruch ist die gemessene
//! Blechhöhe (G92) vergessen, also wird vor dem nächsten Einstich in jedem Fall neu gemessen.
use crate::gcodelint::js_trim;
use crate::heightmap::{parens_to_space, strip_semicolon, words};

type P = [f64; 2];

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Side {
    #[default]
    Left,
    Right,
    /// auf der Bahn selbst
    On,
}
pub const SIDES: [Side; 3] = [Side::Left, Side::Right, Side::On];

/// Was im Fenster gewählt ist (mm)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ask {
    /// so weit hinter dem Anfang der gewählten Zeile geht es weiter
    pub along: f64,
    pub side: Side,
    /// Abstand des Einstichs zur Bahn
    pub gap: f64,
}
impl Default for Ask {
    fn default() -> Self {
        Ask { along: 0.0, side: Side::Left, gap: GAP }
    }
}
pub const GAP: f64 = 4.0;
/// so viel früher als am Abbruch geht es weiter, damit kein Steg stehen bleibt
pub const BACK: f64 = 1.0;
const Z_FEED: f64 = 600.0;

/// Ein Stück Bahn mit brennendem Brenner
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seg {
    /// Zeile des Programms
    pub line: usize,
    pub a: P,
    pub b: P,
    /// Nummer des Einstichs, zu dem es gehört
    pub run: usize,
}

#[derive(Clone, Debug)]
pub struct Plan {
    pub pre: Vec<String>,
    pub rest: Vec<String>,
    /// Zeile des Programms, mit der `rest` anfängt
    pub from: usize,
    /// Mitten in der Kontur: Stelle auf der Bahn und Einstich (Programm-Koordinaten, mm)
    pub cut: Option<(P, P)>,
    /// so nah liegt der Einstich an einer anderen Bahn (nur wenn zu nah)
    pub close: Option<f64>,
    /// das ganze Programm zündet nur am Blechrand: Höhe und Zeit für den Einstich mitten im Blech kennt es nicht
    pub no_pierce: bool,
}

#[derive(Clone, Default)]
struct State {
    abs: bool,
    scale: f64,
    plane: f64,
    wcs: Option<f64>,
    motion: f64,
    x: Option<f64>,
    y: Option<f64>,
    z: Option<f64>,
    f: Option<f64>,
    s: Option<f64>,
    on: Option<f64>,
    cool: [bool; 2],
    /// Ausgänge M62–M65: Nummer, an
    out: Vec<(f64, bool)>,
}

/// alles zum letzten Einstich vor der Stelle
#[derive(Clone, Default)]
struct Pierce {
    z: Option<f64>,
    delay: f64,
    state: State,
    /// Stelle, an der vorher gemessen wurde
    probe: Option<P>,
}

struct Read {
    st: State,
    pierce: Option<Pierce>,
    /// die Zeilen des letzten Messens (G38.2 und G92 Z), wie sie im Programm stehen
    probe: Vec<String>,
    probe_at: Option<P>,
    segs: Vec<Seg>,
    runs: usize,
    /// höchste Einstechhöhe und längste Einstechzeit bisher: Am Blechrand zündet der Brenner niedrig und wartet kaum
    high: Option<f64>,
    long: f64,
    /// seit dem Einstich auf Einstechhöhe gefahren: Weg und Zeit (Minuten); None = schon abgesenkt
    roll: Option<(f64, f64)>,
    /// irgendwo wurde nach dem Zünden auf Schneidhöhe abgesenkt, also richtig eingestochen
    pierces: bool,
}

/// so weit fährt ein Einstich in Bewegung höchstens auf Einstechhöhe (mm)
const ROLL_MOST: f64 = 50.0;

fn code(l: &str) -> String {
    strip_semicolon(&parens_to_space(l)).to_uppercase()
}
fn num(v: f64) -> String {
    let t = format!("{v:.3}");
    let t = t.trim_end_matches('0').trim_end_matches('.');
    if t == "-0" { "0".into() } else { t.into() }
}

type Bad = (&'static str, Option<f64>);

/// Programm bis vor Zeile `upto` lesen
fn read(lines: &[String], upto: usize) -> Result<Read, Bad> {
    let mut r = Read { st: State { abs: true, scale: 1.0, plane: 17.0, ..State::default() }, pierce: None, probe: vec![], probe_at: None, segs: vec![], runs: 0, high: None, long: 0.0, roll: None, pierces: false };
    let mut measured = false;
    for (i, raw) in lines.iter().enumerate().take(upto) {
        let w = words(&code(raw));
        let get = |l: char| w.iter().find(|q| q.0 == l).map(|q| q.1);
        let g = |v: f64| w.iter().any(|q| q.0 == 'G' && q.1 == v);
        let st = &mut r.st;
        let (gx, gy, gz) = (get('X'), get('Y'), get('Z'));
        let probing = w.iter().any(|q| q.0 == 'G' && (38.0..39.0).contains(&q.1));
        for q in &w {
            match *q {
                ('G', v) if v <= 3.0 && v.fract() == 0.0 => st.motion = v,
                ('G', v) if (17.0..=19.0).contains(&v) => st.plane = v,
                ('G', 20.0) => st.scale = 25.4,
                ('G', 21.0) => st.scale = 1.0,
                ('G', 90.0) => st.abs = true,
                ('G', 91.0) => st.abs = false,
                ('G', v) if (54.0..=59.0).contains(&v) && v.fract() == 0.0 => st.wcs = Some(v),
                ('M', v) if v == 3.0 || v == 4.0 => {
                    st.on = Some(v);
                    r.runs += 1;
                }
                ('M', 5.0) => st.on = None,
                ('M', 7.0) => st.cool[0] = true,
                ('M', 8.0) => st.cool[1] = true,
                ('M', 9.0) => st.cool = [false; 2],
                ('M', v) if (62.0..=65.0).contains(&v) => {
                    let (p, on) = (get('P').unwrap_or(0.0), v == 62.0 || v == 64.0);
                    st.out.retain(|o| o.0 != p);
                    st.out.push((p, on));
                }
                _ => {}
            }
        }
        if get('F').is_some() && !probing {
            st.f = get('F');
        }
        st.s = get('S').or(st.s);
        if probing {
            r.probe = vec![js_trim(raw).to_string()];
            r.probe_at = st.x.zip(st.y).map(|(x, y)| [x, y]);
            measured = true;
            continue;
        }
        if g(92.0) || g(10.0) {
            // nur die gemessene Höhe; alles andere lässt sich nicht nachbilden
            if !g(92.0) || gx.is_some() || gy.is_some() || !measured {
                return Err(("res.errOffset", Some(i as f64 + 1.0)));
            }
            r.probe.push(js_trim(raw).to_string());
            st.z = gz;
            continue;
        }
        if g(53.0) || g(28.0) || g(30.0) {
            (st.x, st.y, st.z) = (None, None, None);
            continue;
        }
        if g(4.0) {
            if let (Some(p), Some(q), true) = (get('P'), r.pierce.as_mut(), st.on.is_some()) {
                if !r.segs.last().is_some_and(|s| s.run == r.runs) {
                    q.delay += p;
                    r.long = r.long.max(q.delay);
                }
            }
            continue;
        }
        let from = st.x.zip(st.y);
        let to = |v: Option<f64>, old: Option<f64>| if st.abs { v.or(old) } else { v.map_or(old, |d| old.map(|o| o + d)) };
        let (nx, ny, nz) = (to(gx, st.x), to(gy, st.y), to(gz, st.z));
        // eingeschaltet in dieser Zeile: hier wird eingestochen
        if w.iter().any(|q| q.0 == 'M' && (q.1 == 3.0 || q.1 == 4.0)) {
            r.high = st.z.map(|z| r.high.map_or(z, |h: f64| h.max(z))).or(r.high);
            r.roll = Some((0.0, 0.0));
            r.pierce = Some(Pierce { z: st.z, delay: 0.0, state: st.clone(), probe: r.probe_at.take().filter(|_| measured) });
        }
        if let (Some(a), Some(b), true) = (from, nx.zip(ny), st.on.is_some() && st.motion >= 1.0) {
            let (a, b) = ([a.0, a.1], [b.0, b.1]);
            if a != b {
                let k = st.scale;
                r.segs.push(Seg { line: i, a: a.map(|v| v * k), b: b.map(|v| v * k), run: r.runs });
            }
        }
        // In Bewegung einstechen: Der Brenner fährt auf Einstechhöhe los und senkt sich erst danach. Beim Fortsetzen steht er
        // stattdessen so lange still
        if let (Some((way, min)), Some(q), Some(z), true) = (r.roll, r.pierce.as_ref(), nz, st.on.is_some()) {
            let top = q.z.unwrap_or(z);
            if z < top - 0.05 / st.scale {
                if z < top - 0.4 / st.scale {
                    r.roll = None;
                    if way * st.scale <= ROLL_MOST {
                        r.pierces = true;
                        r.long = r.long.max(q.delay + min * 60.0);
                    }
                }
            } else if let (Some(a), Some(b), Some(f)) = (from, nx.zip(ny), st.f.filter(|f| *f > 0.0)) {
                let d = (b.0 - a.0).hypot(b.1 - a.1);
                r.roll = Some((way + d, min + d / f));
            }
        }
        (st.x, st.y, st.z) = (nx, ny, nz);
    }
    Ok(r)
}

/// alle Schnitte des Programms (Bögen als Sehnen)
pub fn cuts(lines: &[String]) -> Vec<Seg> {
    read(lines, lines.len()).map(|r| r.segs).unwrap_or_default()
}

fn dist(a: P, b: P) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
/// Abstand zu einem Stück und die Stelle darauf (0 … 1)
fn to_seg(p: P, s: &Seg) -> (f64, f64) {
    let d = [s.b[0] - s.a[0], s.b[1] - s.a[1]];
    let l = d[0] * d[0] + d[1] * d[1];
    let t = if l > 0.0 { (((p[0] - s.a[0]) * d[0] + (p[1] - s.a[1]) * d[1]) / l).clamp(0.0, 1.0) } else { 0.0 };
    (dist(p, [s.a[0] + d[0] * t, s.a[1] + d[1] * t]), t)
}

/// Stelle, an der der Brenner stehen blieb: `at` = Lage beim Abbruch (mm), `acked` = so viele Zeilen hat die Maschine
/// angenommen. Antwort: Zeile und mm hinter ihrem Anfang, schon um `BACK` zurück. None = dort wurde nicht geschnitten
pub fn stopped_at(lines: &[String], acked: usize, at: P) -> Option<(usize, f64)> {
    let segs = cuts(lines);
    let mine: Vec<(usize, f64, f64)> = segs.iter().enumerate().filter(|(_, s)| s.line < acked.max(1)).map(|(i, s)| (i, to_seg(at, s))).map(|(i, (d, t))| (i, d, t)).collect();
    let least = mine.iter().map(|m| m.1).fold(f64::INFINITY, f64::min);
    if !(least <= 2.0) {
        return None;
    }
    // Kommt die Bahn mehrmals vorbei, zählt das späteste Stück
    let &(mut i, _, t) = mine.iter().rev().find(|m| m.1 <= least + 0.3)?;
    let mut s = dist(segs[i].a, segs[i].b) * t - BACK;
    while s < 0.0 && i > 0 && segs[i - 1].run == segs[i].run {
        i -= 1;
        s += dist(segs[i].a, segs[i].b);
    }
    Some((segs[i].line, (s.max(0.0) * 100.0).round() / 100.0))
}

/// Brennt der Brenner am Anfang dieser Zeile und wird danach geschnitten?
pub fn burning(lines: &[String], from: usize) -> bool {
    let all = cuts(lines);
    all.iter().find(|s| s.line >= from).is_some_and(|s| all.iter().any(|p| p.line < from && p.run == s.run) || started(lines, from, s.line))
}
/// zwischen dem Einschalten und dem ersten Stück
fn started(lines: &[String], from: usize, first: usize) -> bool {
    !lines[from.min(first)..first].iter().any(|l| words(&code(l)).iter().any(|w| w.0 == 'M' && (w.1 == 3.0 || w.1 == 4.0)))
}

fn outputs(st: &State, now: bool) -> Vec<String> {
    let (a, b) = if now { (64, 65) } else { (62, 63) };
    st.out.iter().map(|(p, on)| format!("M{} P{}", if *on { a } else { b }, num(*p))).collect()
}
fn coolant(st: &State) -> Option<String> {
    let l: Vec<&str> = [(st.cool[0], "M7"), (st.cool[1], "M8")].iter().filter(|c| c.0).map(|c| c.1).collect();
    (!l.is_empty()).then(|| l.join(" "))
}

/// Vorspann und Rest ab Zeile `from` (0-basiert). Ok(None) = ein gewöhnlicher Fall für jobresume.rs
pub fn build(lines: &[String], from: usize, wcs: &str, ask: &Ask) -> Result<Option<Plan>, Bad> {
    if from >= lines.len() {
        return Err(("res.errRange", Some(lines.len() as f64)));
    }
    let all = cuts(lines);
    let inside = burning(lines, from);
    let probes = lines[..from].iter().any(|l| code(l).contains("G38"));
    if !inside && !probes {
        return Ok(None);
    }
    let safe = lines.iter().take_while(|l| !code(l).contains("G38")).filter_map(|l| words(&code(l)).iter().find(|w| w.0 == 'Z').map(|w| w.1)).fold(f64::MIN, f64::max);
    let head = |st: &State| {
        let sys = st.wcs.map_or(wcs.to_string(), |g| format!("G{}", num(g)));
        format!("{} G90 G{}{}{} G94", if st.scale == 1.0 { "G21" } else { "G20" }, num(st.plane), if sys.is_empty() { "" } else { " " }, sys)
    };
    let mut pre: Vec<String> = vec![];
    // bis zum Einstich gleich: aus, hoch, hin, messen, auf Einstechhöhe, einschalten
    let to_pierce = |pre: &mut Vec<String>, r: &Read, p: &Pierce, at: P, probe_at: P| {
        let st = &p.state;
        pre.extend([head(st), "M5".into(), "M9".into()]);
        pre.extend(outputs(st, true));
        if safe > f64::MIN {
            pre.push(format!("G0 Z{}", num(safe)));
        }
        let go = |q: P| format!("G0 X{} Y{}", num(q[0]), num(q[1]));
        if !r.probe.is_empty() {
            pre.push(go(probe_at));
            pre.extend(r.probe.iter().cloned());
            // G38.2 steht relativ (G91) im Programm
            pre.insert(pre.len() - (r.probe.len() - 1), "G90".into());
            if dist(probe_at, at) > 1e-6 {
                if safe > f64::MIN {
                    pre.push(format!("G0 Z{}", num(safe)));
                }
                pre.push(go(at));
            }
        } else {
            pre.push(go(at));
        }
    };
    if !inside {
        // vor dem nächsten Einstich neu messen, auch wenn das Programm es dort nicht tut
        let Some(m) = (from..lines.len()).find(|&i| words(&code(&lines[i])).iter().any(|w| w.0 == 'M' && (w.1 == 3.0 || w.1 == 4.0))) else { return Err(("res.pl.nothing", None)) };
        let r = read(lines, m + 1)?;
        let Some(p) = r.pierce.clone() else { return Err(("res.pl.nothing", None)) };
        let (Some(x), Some(y)) = (p.state.x, p.state.y) else { return Err(("res.pl.noPos", None)) };
        if !r.st.abs {
            return Err(("res.errRelative", None));
        }
        to_pierce(&mut pre, &r, &p, [x, y], p.probe.unwrap_or([x, y]));
        if let Some(z) = p.z {
            pre.push(format!("G0 Z{}", num(z)));
        }
        return Ok(Some(Plan { pre, rest: lines[m..].to_vec(), from: m, cut: None, close: None, no_pierce: false }));
    }
    // Stelle auf der Bahn
    let first = all.iter().position(|s| s.line >= from).ok_or(("res.pl.nothing", None))?;
    let run = all[first].run;
    let (mut i, mut s) = (first, ask.along.max(0.0));
    while s > dist(all[i].a, all[i].b) - 1e-6 && all.get(i + 1).is_some_and(|n| n.run == run) {
        s -= dist(all[i].a, all[i].b);
        i += 1;
    }
    let seg = all[i];
    let l = dist(seg.a, seg.b);
    // vom letzten Stück bleibt mindestens etwas übrig
    let s = s.clamp(0.0, (l - 0.1).max(0.0));
    let line = seg.line;
    let raw = words(&code(&lines[line]));
    let mut r = read(lines, line)?;
    let Some(p) = r.pierce.clone() else { return Err(("res.pl.noPos", None)) };
    // Einstechhöhe und -zeit stehen vielleicht erst weiter hinten (die ersten Teile beginnen am Blechrand)
    let whole = read(lines, lines.len()).ok();
    if let Some(w) = &whole {
        r.high = w.high.map(|z| r.high.map_or(z, |h| h.max(z))).or(r.high);
        r.long = r.long.max(w.long);
    }
    let no_pierce = !r.pierces && !whole.is_some_and(|w| w.pierces);
    if !r.st.abs {
        return Err(("res.errRelative", None));
    }
    let motion = raw.iter().find(|w| w.0 == 'G' && w.1 <= 3.0 && w.1.fract() == 0.0).map_or(r.st.motion, |w| w.1);
    // im Bogen geht es nur ab seinem Anfang (der Mittelpunkt steht bezogen darauf im Programm)
    let s = if motion >= 2.0 { 0.0 } else { s };
    let u = [(seg.b[0] - seg.a[0]) / l, (seg.b[1] - seg.a[1]) / l];
    let at = [seg.a[0] + u[0] * s, seg.a[1] + u[1] * s];
    let gap = match ask.side {
        Side::Left => ask.gap.max(0.0),
        Side::Right => -ask.gap.max(0.0),
        Side::On => 0.0,
    };
    let hole = [at[0] - u[1] * gap, at[1] + u[0] * gap];
    let k = r.st.scale;
    let prog = |q: P| q.map(|v| v / k);
    to_pierce(&mut pre, &r, &p, prog(hole), prog(hole));
    // Start am Blechrand zündet auf Schneidhöhe – mitten im Blech wird eingestochen, so hoch wie sonst im Programm
    if let Some(z) = r.high {
        pre.push(format!("G0 Z{}", num(z)));
    }
    pre.push(format!("M{}{}", num(p.state.on.unwrap_or(3.0)), p.state.s.map_or(String::new(), |s| format!(" S{}", num(s)))));
    if r.long > 0.0 {
        pre.push(format!("G4 P{}", num(r.long)));
    }
    if let (Some(z), Some(h)) = (r.st.z, r.high) {
        if (z - h).abs() > 1e-6 {
            pre.push(format!("G1 Z{} F{}", num(z), num(Z_FEED / k)));
        }
    }
    pre.extend(coolant(&r.st));
    let f = r.st.f.map(|f| format!("G1 F{}", num(f)));
    if let Some(f) = f {
        pre.push(f);
    }
    if gap != 0.0 || s > 0.0 {
        let q = prog(at);
        pre.push(format!("G1 X{} Y{}", num(q[0]), num(q[1])));
    }
    pre.extend(outputs(&r.st, false));
    let mut rest = lines[line..].to_vec();
    if !raw.iter().any(|w| w.0 == 'G' && w.1 <= 3.0 && w.1.fract() == 0.0) {
        rest[0] = format!("G{} {}", num(motion), rest[0]);
    }
    // Liegt der Einstich zu nah an einer anderen Bahn, trifft er vielleicht ein Teil
    let near = all.iter().map(|s| to_seg(hole, s).0).fold(f64::INFINITY, f64::min);
    let close = (gap != 0.0 && near < gap.abs() * 0.8).then_some(near);
    Ok(Some(Plan { pre, rest, from: line, cut: Some((at, hole)), close, no_pierce }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l(t: &str) -> Vec<String> {
        t.lines().map(String::from).collect()
    }
    /// zwei Quadrate, abgetastet, grblHAL-Höhenregelung
    fn program() -> Vec<String> {
        l("G21\nG90\nM5\nM64 P2\nG0 Z20\n\
           G0 X10 Y10\nG91 G38.2 Z-40 F300\nG90\nG92 Z0.2\nG0 Z3.8\nM3 S1000\nG4 P0.5\nG1 Z1.5 F600\nM63 P2\nG1 F2500\nG1 X10 Y60\nG1 X60 Y60\nM62 P2\nG1 X60 Y10\nM5\nM62 P2\nG0 Z20\n\
           G0 X100 Y10\nG0 Z3.8\nM3 S1000\nG4 P0.5\nG1 Z1.5 F600\nM63 P2\nG1 F2500\nG1 X100 Y60\nM5\nM62 P2\nG0 Z20\nM30")
    }

    #[test]
    fn pierces_beside_the_path_and_goes_on() {
        let g = program();
        assert!(!burning(&g, 5) && burning(&g, 15) && burning(&g, 18) && !burning(&g, 19));
        // Zeile 16 (nach X60): 20 mm weiter, links der Fahrt = oben
        let p = build(&g, 16, "G54", &Ask { along: 20.0, ..Ask::default() }).unwrap().unwrap();
        assert_eq!(p.cut, Some(([30.0, 60.0], [30.0, 64.0])));
        assert_eq!(p.pre, l("G21 G90 G17 G54 G94\nM5\nM9\nM64 P2\nG0 Z20\nG0 X30 Y64\nG91 G38.2 Z-40 F300\nG90\nG92 Z0.2\nG0 Z3.8\nM3 S1000\nG4 P0.5\nG1 Z1.5 F600\nG1 F2500\nG1 X30 Y60\nM63 P2"));
        assert_eq!((p.rest[0].as_str(), p.from, p.close), ("G1 X60 Y60", 16, None));
        // rechts und auf der Bahn
        let q = |side| build(&g, 16, "", &Ask { along: 20.0, side, gap: 3.0 }).unwrap().unwrap();
        assert_eq!((q(Side::Right).cut.unwrap().1, q(Side::On).cut.unwrap().1), ([30.0, 57.0], [30.0, 60.0]));
        // über das Ende der Zeile hinaus: das nächste Stück desselben Schnitts, mit gesperrter Regelung wie dort
        let p = build(&g, 16, "G54", &Ask { along: 60.0, ..Ask::default() }).unwrap().unwrap();
        assert_eq!((p.from, p.cut.unwrap()), (18, ([60.0, 50.0], [64.0, 50.0])));
        assert_eq!(p.pre.last().unwrap(), "M62 P2");
        // weiter als der Schnitt lang ist: kurz vor seinem Ende
        let end = build(&g, 15, "", &Ask { along: 900.0, ..Ask::default() }).unwrap().unwrap().cut.unwrap().0;
        assert!(end[0] == 60.0 && (end[1] - 10.1).abs() < 1e-9);
    }

    /// Der zweite Schnitt misst im Programm nicht selbst (nah genug am ersten). Nach dem Abbruch muss er es
    #[test]
    fn measures_again_before_the_next_cut() {
        let g = program();
        let p = build(&g, 22, "G54", &Ask::default()).unwrap().unwrap();
        assert_eq!(p.pre, l("G21 G90 G17 G54 G94\nM5\nM9\nM64 P2\nG0 Z20\nG0 X100 Y10\nG91 G38.2 Z-40 F300\nG90\nG92 Z0.2\nG0 Z3.8"));
        assert_eq!((p.rest[0].as_str(), p.cut), ("M3 S1000", None));
        // zwischen Messen und Einstechen dasselbe
        assert_eq!(build(&g, 9, "G54", &Ask::default()).unwrap().unwrap().pre[5], "G0 X10 Y10");
        // nach dem letzten Schnitt gibt es nichts mehr
        assert_eq!(build(&g, 32, "G54", &Ask::default()).err(), Some(("res.pl.nothing", None)));
        // ohne Abtasten und ohne Brenner: wie immer
        let g = l("G21\nG90\nG0 Z20\nG0 X1 Y1\nM3 S1000\nG1 X5 F100\nM5\nG0 X9\nM30");
        assert!(build(&g, 3, "G54", &Ask::default()).unwrap().is_none() && build(&g, 7, "G54", &Ask::default()).unwrap().is_none());
        assert!(build(&g, 5, "G54", &Ask::default()).unwrap().is_some());
    }

    #[test]
    fn external_height_control_and_inches() {
        let g = l("G20\nG90\nM9\nG0 Z1\nG0 X1 Y1\nG0 Z0.15\nM3 S1000\nG4 P0.6\nG1 Z0.06 F24\nM8\nG1 F100\nG1 X3 Y1\nM5\nM9\nG0 Z1");
        let p = build(&g, 11, "G54", &Ask { along: 25.4, side: Side::Left, gap: 2.54 }).unwrap().unwrap();
        assert_eq!(p.pre, l("G20 G90 G17 G54 G94\nM5\nM9\nG0 Z1\nG0 X2 Y1.1\nG0 Z0.15\nM3 S1000\nG4 P0.6\nG1 Z0.06 F23.622\nM8\nG1 F100\nG1 X2 Y1"));
    }

    #[test]
    fn finds_where_the_torch_stopped() {
        let g = program();
        // die Maschine hat schon mehr angenommen, stand aber noch auf der oberen Kante
        assert_eq!(stopped_at(&g, 21, [40.2, 60.1]), Some((16, 29.2)));
        // kurz nach der Ecke: das Zurück geht über sie hinweg
        assert_eq!(stopped_at(&g, 21, [10.4, 60.0]), Some((15, 49.4)));
        // nicht auf einer Bahn, oder auf einer, die noch nicht dran war
        assert_eq!((stopped_at(&g, 21, [40.0, 40.0]), stopped_at(&g, 21, [100.0, 40.0])), (None, None));
        assert_eq!(stopped_at(&g, 30, [100.0, 40.0]), Some((29, 29.0)));
    }

    #[test]
    fn says_when_the_pierce_is_close_to_another_cut() {
        let mut g = program();
        // ein schmaler Schlitz: 3 mm daneben läuft ein anderer Schnitt
        g[22] = "G0 X10 Y63".into();
        g[29] = "G1 X90 Y63".into();
        let p = build(&g, 16, "G54", &Ask { along: 20.0, ..Ask::default() }).unwrap().unwrap();
        assert_eq!(p.close, Some(1.0));
    }

    /// Start am Blechrand (niedrig, kurze Wartezeit): mitten im Blech gilt die volle Einstechhöhe und -zeit
    #[test]
    fn a_cut_from_the_edge_pierces_like_the_others() {
        let mut g = program();
        g[23] = "G0 Z1.5".into();
        g[25] = "G4 P0.3".into();
        g.remove(26);
        let p = build(&g, 28, "G54", &Ask { along: 10.0, ..Ask::default() }).unwrap().unwrap();
        assert!(p.pre.windows(4).any(|w| w == l("G0 Z3.8\nM3 S1000\nG4 P0.5\nG1 Z1.5 F600")), "{:?}", p.pre);
        assert!(!p.no_pierce);
    }

    #[test]
    fn the_pierce_height_may_come_later_in_the_program() {
        // the first part starts at the edge of the sheet, only the second one pierces
        let mut g = program();
        g[9] = "G0 Z1.5".into();
        g[11] = "G4 P0.2".into();
        g.remove(12);
        let p = build(&g, 15, "G54", &Ask { along: 10.0, ..Ask::default() }).unwrap().unwrap();
        assert!(p.pre.windows(4).any(|w| w == l("G0 Z3.8\nM3 S1000\nG4 P0.5\nG1 Z1.5 F600")), "{:?}", p.pre);
        assert!(!p.no_pierce);
        // nothing pierces at all: say so
        g[22] = "G0 Z1.5".into();
        assert!(g[24].starts_with("G4") && g[25].starts_with("G1 Z1.5"), "{:?}", &g[20..28]);
        g.remove(25);
        assert!(build(&g, 15, "G54", &Ask { along: 10.0, ..Ask::default() }).unwrap().unwrap().no_pierce);
    }

    #[test]
    fn a_moving_pierce_becomes_time_standing_still() {
        // 10 mm at 1200 mm/min on the pierce height = 0.5 s, plus 0.2 s waiting; then down to 1.5 mm while moving
        let g = l("G21\nG90\nM5\nG0 Z20\nG0 X10 Y10\nG0 Z3.8\nM3 S1000\nG4 P0.2\nG1 F1200\nG1 X10 Y20\nG1 X10 Y26 Z1.5 F2500\nG1 X10 Y80\nG1 X60 Y80\nM5\nG0 Z20\nM30");
        let p = build(&g, 12, "G54", &Ask { along: 10.0, ..Ask::default() }).unwrap().unwrap();
        assert!(p.pre.windows(4).any(|w| w == l("G0 Z3.8\nM3 S1000\nG4 P0.7\nG1 Z1.5 F600")), "{:?}", p.pre);
        // a height map that sinks slowly on a long cut is no pierce
        let g = l("G21\nG90\nM5\nG0 Z20\nG0 X10 Y10\nG0 Z1.5\nM3 S1000\nG4 P0.2\nG1 F1200\nG1 X10 Y400\nG1 X10 Y800 Z0.8\nG1 X60 Y800\nM5\nG0 Z20\nM30");
        let p = build(&g, 11, "G54", &Ask { along: 10.0, ..Ask::default() }).unwrap().unwrap();
        assert!(p.no_pierce && p.pre.iter().any(|x| x == "G4 P0.2"), "{:?}", p.pre);
    }
}
