//! X/Y ANTASTEN – Rechnung und Ablauf ohne Oberfläche (Kante, Außenecke, Innenecke, Mitte einer Bohrung; dazu clean_xy,
//! sides_centre, zero_line). Früher src/xyProbe.ts. Gefahren wird über `Io`: im Fenster die Maschine (src-ui/xyph.rs),
//! in den Tests eine nachgebaute Maschine bzw. aufgezeichnete Antworten (`tests/fixtures/xyprobe-cases.json.gz`).
//!
//! SICHERHEIT
//!  - Z wird NIE bewegt: Man stellt die Spitze selbst auf die richtige Höhe neben (bzw. in) das Teil. Alles bleibt auf dieser Höhe.
//!  - Jede Fahrt ist überwacht: Meldet der Taster unterwegs Kontakt, wird sofort angehalten.
//!  - Gefahren wird in kurzen Stücken ($J=G91 …), von denen nie mehr als AHEAD_S Sekunden in der Maschine liegen. Reißt die
//!    Verbindung ab oder schläft das Fenster ein, bleibt sie nach diesem kleinen Rest von selbst stehen.
//!  - Nichts geht weiter als der eingestellte Suchweg; wird nichts gefunden, geht es zurück zum Anfang.
//!  - Nach einem Abbruch kommt keine Fahrt mehr.
//!  - Der Nullpunkt wird erst gesetzt, wenn alle Messungen zusammenpassen – und zwar dort, wo die Spitze gerade steht
//!    (kein Anfahren der Ecke nötig).

use crate::gcodesim::{hypot2, mn, mx};
use crate::jsmath::to_fixed;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{json, Value};

fn nan_num<'de, D: Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
    Ok(Option::<f64>::deserialize(d)?.unwrap_or(f64::NAN))
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
pub struct XYState {
    #[serde(deserialize_with = "nan_num")]
    pub x: f64,
    #[serde(deserialize_with = "nan_num")]
    pub y: f64,
    pub contact: bool,
    pub state: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Fail {
    /// XYFail mit Code (wie im Fenster)
    Code(&'static str),
    /// anderer Fehler (ein Aufruf an die Maschine warf)
    Other,
    /// nur in den Tests: Nachspielen weicht ab, Rust hätte etwas anderes geschickt
    #[allow(dead_code)]
    Replay(String),
}
pub type R<T> = Result<T, Fail>;

/// Verbindung zur Maschine. Fehler eines Aufrufs = Fail::Other
#[allow(async_fn_in_trait)]
pub trait Io {
    /// kurze relative Fahrt; true, wenn die Maschine sie angenommen hat (false = Fehler/Alarm)
    async fn jog(&mut self, dx: f64, dy: f64, feed: f64) -> R<bool>;
    /// frischer Statusbericht (None = Verbindung weg oder kein Bericht)
    async fn status(&mut self) -> R<Option<XYState>>;
    /// Jog-Abbruch
    async fn cancel(&mut self) -> R<()>;
    fn aborted(&mut self) -> R<bool>;
    /// Uhr in ms
    fn now(&mut self) -> R<f64>;
}

#[derive(Deserialize, Clone, Copy, Debug)]
pub struct XYOpts {
    pub tip: f64,
    pub side: f64,
    pub search: f64,
    pub along: f64,
}

pub const FAST: f64 = 100.0;
pub const SLOW: f64 = 25.0;
pub const TRAVEL: f64 = 200.0;
pub const AHEAD_S: f64 = 0.8;
const CHUNK_S: f64 = 0.4;
const BACK: f64 = 2.0;
const BACK_MAX: f64 = 8.0;

#[derive(Clone, Copy, Debug)]
struct Dir {
    x: f64,
    y: f64,
}

fn good<I: Io>(io: &mut I, s: Option<XYState>) -> R<XYState> {
    if io.aborted()? {
        return Err(Fail::Code("aborted"));
    }
    let Some(s) = s else { return Err(Fail::Code("lost")) };
    if s.state.starts_with("Alarm") {
        return Err(Fail::Code("alarm"));
    }
    Ok(s)
}

/// Warten, bis die Maschine steht (zwei Berichte „Idle“)
async fn still<I: Io>(io: &mut I) -> R<XYState> {
    let end = io.now()? + 10000.0;
    let mut idle = 0;
    loop {
        let st = io.status().await?;
        let s = good(io, st)?;
        idle = if s.state.starts_with("Idle") { idle + 1 } else { 0 };
        if idle >= 2 {
            return Ok(s);
        }
        if io.now()? > end {
            return Err(Fail::Code("timeout"));
        }
    }
}

#[derive(PartialEq, Clone, Copy)]
enum Until {
    End,
    Contact,
    Free,
}

/// Überwachte Fahrt
async fn drive<I: Io>(io: &mut I, d: Dir, dist: f64, feed: f64, until: Until) -> R<(bool, XYState)> {
    let from = still(io).await?;
    if !(dist > 1e-4) {
        return Ok((false, from));
    }
    let v = feed / 60.0;
    let chunk = mx(0.05, v * CHUNK_S);
    let limit = io.now()? + (dist / v) * 1000.0 * 3.0 + 10000.0;
    let (mut sent, mut hits, mut begun): (f64, u32, f64) = (0.0, 0, 0.0);
    let mut seen = from.clone();
    let done = |s: &XYState| (s.x - from.x) * d.x + (s.y - from.y) * d.y;
    loop {
        loop {
            let c = mn(chunk, dist - sent);
            if !(c > 1e-6) || sent + c - done(&seen) > v * AHEAD_S + 1e-6 {
                break;
            }
            if io.aborted()? {
                return Err(Fail::Code("aborted"));
            }
            if !io.jog(d.x * c, d.y * c, feed).await? {
                io.cancel().await?;
                return Err(Fail::Code(if io.aborted()? { "aborted" } else { "jog" }));
            }
            sent += c;
            // if (!begun): 0 oder NaN
            if begun == 0.0 || begun.is_nan() {
                begun = io.now()?;
            }
        }
        // ein Fehler beim Bericht: erst Jog-Abbruch (dessen Fehler zählt nicht), dann weiterreichen
        let st = match io.status().await {
            Ok(st) => good(io, st),
            Err(e) => Err(e),
        };
        let st = match st {
            Ok(s) => s,
            Err(Fail::Replay(m)) => return Err(Fail::Replay(m)),
            Err(e) => {
                match io.cancel().await {
                    Err(Fail::Replay(m)) => return Err(Fail::Replay(m)),
                    _ => {}
                }
                return Err(e);
            }
        };
        seen = st.clone();
        let s = st;
        let want = if until == Until::Free { !s.contact } else { s.contact };
        hits = if want { hits + 1 } else { 0 };
        if hits >= 2 {
            io.cancel().await?;
            let at = still(io).await?;
            if until != Until::End {
                return Ok((true, at));
            }
            return Err(Fail::Code("contactOnWay"));
        }
        if sent >= dist - 1e-6 && s.state.starts_with("Idle") && (done(&s) > dist - 0.05 || io.now()? - begun > (dist / v) * 1000.0 + 3000.0) {
            return Ok((false, still(io).await?));
        }
        if io.now()? > limit {
            io.cancel().await?;
            return Err(Fail::Code("timeout"));
        }
    }
}

/// Math.sign
fn sign(v: f64) -> f64 {
    if v > 0.0 {
        1.0
    } else if v < 0.0 {
        -1.0
    } else {
        v // 0, -0 oder NaN
    }
}

/// Überwachte Fahrt zu einer Stelle, erst X, dann Y oder umgekehrt
async fn go_to<I: Io>(io: &mut I, x: f64, y: f64, x_first: bool) -> R<()> {
    for a_is_x in if x_first { [true, false] } else { [false, true] } {
        let s = still(io).await?;
        let diff = if a_is_x { x - s.x } else { y - s.y };
        let d = if a_is_x { Dir { x: sign(diff), y: 0.0 } } else { Dir { x: 0.0, y: sign(diff) } };
        drive(io, d, diff.abs(), TRAVEL, Until::End).await?;
    }
    Ok(())
}

/// Weg vom Kontakt: 2 mm, ist der Taster dann noch zu, weiter bis höchstens 8 mm
async fn back_off<I: Io>(io: &mut I, d: Dir) -> R<f64> {
    let a = still(io).await?;
    let away = Dir { x: -d.x, y: -d.y };
    if !drive(io, away, BACK_MAX, TRAVEL / 2.0, Until::Free).await?.0 {
        return Err(Fail::Code("stuck"));
    }
    let r = match drive(io, away, BACK, TRAVEL / 2.0, Until::End).await {
        Err(Fail::Code("contactOnWay")) => return Err(Fail::Code("stuck")),
        x => x?,
    };
    Ok(hypot2(r.1.x - a.x, r.1.y - a.y))
}

/// Suchen bis Kontakt. Störimpuls: hielt an, der Taster ist aber offen → mit dem Rest weitersuchen
async fn seek<I: Io>(io: &mut I, d: Dir, len: f64, feed: f64) -> R<Option<XYState>> {
    let mut left = len;
    let mut glitch = 0;
    while glitch < 10 && left > 0.02 {
        let a = still(io).await?;
        let (hit, at) = drive(io, d, left, feed, Until::Contact).await?;
        if !hit {
            return Ok(None);
        }
        let st = io.status().await?;
        let s1 = good(io, st)?;
        let st = io.status().await?;
        let s2 = good(io, st)?;
        if s1.contact && s2.contact {
            return Ok(Some(at));
        }
        left -= mx(0.0, (at.x - a.x) * d.x + (at.y - a.y) * d.y);
        glitch += 1;
    }
    Ok(None)
}

/// Schnell suchen, zurück, langsam messen. Rückgabe: Lage der Spitzen-MITTE beim Kontakt
async fn touch<I: Io>(io: &mut I, d: Dir, dist: f64) -> R<XYState> {
    let Some(p1) = seek(io, d, dist, FAST).await? else { return Err(Fail::Code("noContact")) };
    let back = back_off(io, d).await?;
    let Some(p2) = seek(io, d, back + 1.0, SLOW).await? else { return Err(Fail::Code("unstable")) };
    if (p2.x - p1.x) * d.x + (p2.y - p1.y) * d.y > 0.5 || hypot2(p2.x - p1.x, p2.y - p1.y) > 3.0 {
        return Err(Fail::Code("unstable"));
    }
    back_off(io, d).await?;
    Ok(p2)
}

/// Wird nichts gefunden, zurück zum Anfang (die zuletzt gefahrene Achse zuerst)
async fn with_return<I: Io, T>(io: &mut I, f: impl AsyncFnOnce(&mut I, &XYState) -> R<T>) -> R<T> {
    let s0 = still(io).await?;
    let r = f(io, &s0).await;
    if let Err(Fail::Code(c)) = &r {
        if matches!(*c, "noContact" | "unstable" | "size") && !io.aborted()? {
            // Fehler auf dem Rückweg zählen nicht (bleibt stehen) – nur ein abweichendes Nachspielen
            let back = match still(io).await {
                Ok(s) => go_to(io, s0.x, s0.y, !((s.x - s0.x).abs() < (s.y - s0.y).abs())).await,
                Err(e) => Err(e),
            };
            if let Err(Fail::Replay(m)) = back {
                return Err(Fail::Replay(m));
            }
        }
    }
    r
}

fn dir_of(name: &str) -> Option<Dir> {
    Some(match name {
        "xp" => Dir { x: 1.0, y: 0.0 },
        "xn" => Dir { x: -1.0, y: 0.0 },
        "yp" => Dir { x: 0.0, y: 1.0 },
        "yn" => Dir { x: 0.0, y: -1.0 },
        _ => return None,
    })
}

pub async fn probe_edge<I: Io>(io: &mut I, dir: &str, o: &XYOpts) -> R<f64> {
    let d = dir_of(dir).ok_or_else(|| Fail::Replay(format!("unknown direction {dir}")))?;
    with_return(io, async |io, s0| {
        let p = touch(io, d, o.search).await?;
        go_to(io, s0.x, s0.y, true).await?;
        Ok(if d.x != 0.0 { p.x + d.x * (o.tip / 2.0 + o.side) } else { p.y + d.y * (o.tip / 2.0 + o.side) })
    }).await
}

#[derive(Deserialize, Clone, Copy, Debug)]
pub struct Corner {
    pub cx: f64,
    pub cy: f64,
}

pub async fn probe_outer_corner<I: Io>(io: &mut I, c: Corner, o: &XYOpts) -> R<(f64, f64)> {
    with_return(io, async |io, s0| {
        let (ix, iy, off) = (-c.cx, -c.cy, o.tip / 2.0 + o.side);
        drive(io, Dir { x: 0.0, y: iy }, o.along, TRAVEL, Until::End).await?;
        let px = touch(io, Dir { x: ix, y: 0.0 }, o.search).await?;
        go_to(io, s0.x, s0.y, true).await?;
        drive(io, Dir { x: ix, y: 0.0 }, o.along, TRAVEL, Until::End).await?;
        let py = touch(io, Dir { x: 0.0, y: iy }, o.search).await?;
        go_to(io, s0.x, s0.y, false).await?;
        Ok((px.x + ix * off, py.y + iy * off))
    }).await
}

/// Ecke eines schief liegenden Teils: zwei Punkte an der Kante entlang X (Abstand `span`), einer an der Kante entlang Y.
/// Rückgabe: Winkel in Grad und die Ecke. Zwischen den Punkten geht es immer erst vom Teil weg, dann an ihm entlang.
pub async fn probe_turned_corner<I: Io>(io: &mut I, c: Corner, span: f64, o: &XYOpts) -> R<(f64, f64, f64)> {
    with_return(io, async |io, s0| {
        let (ix, iy) = (-c.cx, -c.cy);
        let mut p = Vec::with_capacity(3);
        for way in [o.along, span] {
            drive(io, Dir { x: ix, y: 0.0 }, way, TRAVEL, Until::End).await?;
            let x = still(io).await?.x;
            let r = touch(io, Dir { x: 0.0, y: iy }, o.search).await;
            // auch ohne Kontakt gerade zurück: seitwärts läge das Teil im Weg
            if matches!(r, Ok(_) | Err(Fail::Code("noContact" | "unstable"))) {
                go_to(io, x, s0.y, false).await?;
            }
            p.push(r?);
        }
        go_to(io, s0.x, s0.y, false).await?;
        drive(io, Dir { x: 0.0, y: iy }, o.along, TRAVEL, Until::End).await?;
        let y = still(io).await?.y;
        let r = touch(io, Dir { x: ix, y: 0.0 }, o.search).await;
        if matches!(r, Ok(_) | Err(Fail::Code("noContact" | "unstable"))) {
            go_to(io, s0.x, y, true).await?;
        }
        p.push(r?);
        go_to(io, s0.x, s0.y, true).await?;
        let (w, x, y) = crate::turnjob::corner(c.cx, c.cy, o.tip / 2.0, (p[0].x, p[0].y), (p[1].x, p[1].y), (p[2].x, p[2].y));
        if !(w.abs() <= crate::turnjob::MAX_DEG) {
            return Err(Fail::Code("turnFar"));
        }
        Ok((w, x, y))
    }).await
}

pub async fn probe_inner_corner<I: Io>(io: &mut I, c: Corner, o: &XYOpts) -> R<(f64, f64)> {
    with_return(io, async |io, s0| {
        let px = touch(io, Dir { x: c.cx, y: 0.0 }, o.search).await?;
        go_to(io, s0.x, s0.y, true).await?;
        let py = touch(io, Dir { x: 0.0, y: c.cy }, o.search).await?;
        go_to(io, s0.x, s0.y, false).await?;
        Ok((px.x + c.cx * o.tip / 2.0, py.y + c.cy * o.tip / 2.0))
    }).await
}

pub async fn probe_hole<I: Io>(io: &mut I, o: &XYOpts) -> R<(f64, f64, f64, f64)> {
    with_return(io, async |io, s0| {
        let l = touch(io, Dir { x: -1.0, y: 0.0 }, o.search).await?;
        go_to(io, s0.x, s0.y, true).await?;
        let r = touch(io, Dir { x: 1.0, y: 0.0 }, o.search).await?;
        let x = (l.x + r.x) / 2.0;
        let w = r.x - l.x + o.tip;
        go_to(io, x, s0.y, true).await?;
        let f = touch(io, Dir { x: 0.0, y: -1.0 }, o.search).await?;
        go_to(io, x, s0.y, false).await?;
        let b = touch(io, Dir { x: 0.0, y: 1.0 }, o.search).await?;
        let y = (f.y + b.y) / 2.0;
        let h = b.y - f.y + o.tip;
        if !(w > o.tip && h > o.tip) {
            return Err(Fail::Code("size"));
        }
        go_to(io, x, y, false).await?;
        Ok((x, y, w, h))
    }).await
}

// ---------------------------------------------------------------------
// Kleine Rechnungen
// ---------------------------------------------------------------------

/// String(v) in JavaScript für das, was in gespeicherten Einstellungen stehen kann
fn js_string(v: &Value) -> String {
    match v {
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => crate::jsmath::js_num(n.as_f64().unwrap_or(f64::NAN)),
        Value::String(s) => s.clone(),
        Value::Array(a) => a.iter().map(|e| if e.is_null() { String::new() } else { js_string(e) }).collect::<Vec<_>>().join(","),
        Value::Object(_) => "[object Object]".into(),
    }
}
/// Einstellungen säubern: Zahl (oder Text, der mit einer Zahl beginnt) in die Grenzen, sonst der Standard
pub fn clean_xy(o: &Value) -> Value {
    let lim = [("tip", 3.0, 0.0, 25.0), ("side", 0.0, 0.0, 60.0), ("search", 15.0, 2.0, 100.0), ("along", 10.0, 3.0, 40.0)];
    let mut out = serde_json::Map::new();
    for (k, d, lo, hi) in lim {
        let n = match o.get(k) {
            Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
            // fehlt = undefined → parseFloat("undefined") = NaN
            None => f64::NAN,
            Some(v) => crate::importdxf::parse_float(&js_string(v)),
        };
        out.insert(k.into(), json!(if n.is_finite() { mx(lo, mn(hi, n)) } else { d }));
    }
    Value::Object(out)
}

/// Mitte eines Teils aus einzelnen Kanten
pub fn sides_centre(left: Option<f64>, right: Option<f64>, front: Option<f64>, back: Option<f64>) -> Value {
    let mut out = serde_json::Map::new();
    if let (Some(l), Some(r)) = (left, right) {
        if r > l {
            out.insert("x".into(), json!((l + r) / 2.0));
            out.insert("w".into(), json!(r - l));
        }
    }
    if let (Some(f), Some(b)) = (front, back) {
        if b > f {
            out.insert("y".into(), json!((f + b) / 2.0));
            out.insert("h".into(), json!(b - f));
        }
    }
    Value::Object(out)
}

/// Nullpunkt so setzen, dass die gemessene Stelle den Wert val bekommt (G10 L20), None = nichts gemessen
pub fn zero_line(pos: (f64, f64), found: (Option<f64>, Option<f64>), val: (f64, f64)) -> Option<String> {
    let mut parts = vec![];
    if let Some(x) = found.0 {
        parts.push(format!("X{}", to_fixed(pos.0 - x + val.0, 3)));
    }
    if let Some(y) = found.1 {
        parts.push(format!("Y{}", to_fixed(pos.1 - y + val.1, 3)));
    }
    if parts.is_empty() {
        None
    } else {
        Some(format!("G10 L20 P0 {}", parts.join(" ")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    /// Ein Aufruf an die Maschine und was zurückkam (err = der Aufruf warf einen Fehler)
    #[derive(Deserialize, Clone, Debug)]
    #[serde(tag = "c", rename_all = "lowercase")]
    pub enum Call {
        Jog {
            #[serde(deserialize_with = "nan_num")]
            dx: f64,
            #[serde(deserialize_with = "nan_num")]
            dy: f64,
            #[serde(deserialize_with = "nan_num")]
            feed: f64,
            #[serde(default)]
            r: Option<bool>,
            #[serde(default)]
            err: bool,
        },
        Status {
            #[serde(default)]
            r: Option<XYState>,
            #[serde(default)]
            err: bool,
        },
        Cancel {
            #[serde(default)]
            err: bool,
        },
        Aborted {
            r: bool,
        },
        Now {
            #[serde(deserialize_with = "nan_num")]
            r: f64,
        },
    }

    /// Die aufgezeichneten Antworten der Maschine, in der Reihenfolge der Aufrufe
    struct Replay<'a> {
        log: &'a [Call],
        at: usize,
    }
    fn kind(c: &Call) -> &'static str {
        match c {
            Call::Jog { .. } => "jog",
            Call::Status { .. } => "status",
            Call::Cancel { .. } => "cancel",
            Call::Aborted { .. } => "aborted",
            Call::Now { .. } => "now",
        }
    }
    fn close(a: f64, b: f64) -> bool {
        a == b || (a - b).abs() <= 1e-9 * (1.0 + a.abs()) || (a.is_nan() && b.is_nan())
    }
    impl<'a> Replay<'a> {
        fn new(log: &'a [Call]) -> Self {
            Replay { log, at: 0 }
        }
        fn next(&mut self, want: &str) -> R<&'a Call> {
            let Some(c) = self.log.get(self.at) else {
                return Err(Fail::Replay(format!("call {}: Rust calls {want}, the window made no more calls", self.at)));
            };
            if kind(c) != want {
                return Err(Fail::Replay(format!("call {}: Rust calls {want}, the window called {}", self.at, kind(c))));
            }
            self.at += 1;
            Ok(c)
        }
    }
    impl Io for Replay<'_> {
        async fn jog(&mut self, dx: f64, dy: f64, feed: f64) -> R<bool> {
            let at = self.at;
            let Call::Jog { dx: x, dy: y, feed: f, r, err } = self.next("jog")? else { unreachable!() };
            if !close(dx, *x) || !close(dy, *y) || !close(feed, *f) {
                return Err(Fail::Replay(format!("call {at}: Rust jogs {dx} {dy} F{feed}, the window jogged {x} {y} F{f}")));
            }
            if *err {
                return Err(Fail::Other);
            }
            Ok(r.unwrap_or(false))
        }
        async fn status(&mut self) -> R<Option<XYState>> {
            let Call::Status { r, err } = self.next("status")? else { unreachable!() };
            if *err {
                return Err(Fail::Other);
            }
            Ok(r.clone())
        }
        async fn cancel(&mut self) -> R<()> {
            let Call::Cancel { err } = self.next("cancel")? else { unreachable!() };
            if *err {
                return Err(Fail::Other);
            }
            Ok(())
        }
        fn aborted(&mut self) -> R<bool> {
            let Call::Aborted { r } = self.next("aborted")? else { unreachable!() };
            Ok(*r)
        }
        fn now(&mut self) -> R<f64> {
            let Call::Now { r } = self.next("now")? else { unreachable!() };
            Ok(*r)
        }
    }

    #[derive(Deserialize, Debug)]
    #[serde(tag = "kind", rename_all = "lowercase")]
    enum Move {
        Edge { dir: String, opts: XYOpts },
        Outer { corner: Corner, opts: XYOpts },
        Inner { corner: Corner, opts: XYOpts },
        Hole { opts: XYOpts },
    }
    async fn go<I: Io>(io: &mut I, m: &Move) -> R<Value> {
        match m {
            Move::Edge { dir, opts } => probe_edge(io, dir, opts).await.map(|v| json!(v)),
            Move::Outer { corner, opts } => probe_outer_corner(io, *corner, opts).await.map(|(x, y)| json!({ "x": x, "y": y })),
            Move::Inner { corner, opts } => probe_inner_corner(io, *corner, opts).await.map(|(x, y)| json!({ "x": x, "y": y })),
            Move::Hole { opts } => probe_hole(io, opts).await.map(|(x, y, w, h)| json!({ "x": x, "y": y, "w": w, "h": h })),
        }
    }
    /// in den Tests wartet nie etwas: einmal anstoßen genügt
    fn now<T>(f: impl std::future::Future<Output = T>) -> T {
        let mut f = std::pin::pin!(f);
        match f.as_mut().poll(&mut std::task::Context::from_waker(std::task::Waker::noop())) {
            std::task::Poll::Ready(v) => v,
            std::task::Poll::Pending => panic!("a test machine never waits"),
        }
    }
    /// Ablauf mit den aufgezeichneten Antworten nachspielen: {ok: Ergebnis} oder {err: Code}; "error" = ein Aufruf warf.
    /// Weicht ein Aufruf ab oder bleiben Aufrufe übrig: {replay: wo}
    fn replay(m: &Move, log: &[Call]) -> Value {
        let mut io = Replay::new(log);
        match now(go(&mut io, m)) {
            Err(Fail::Replay(m)) => json!({ "replay": m }),
            _ if io.at != log.len() => json!({ "replay": format!("Rust stops after {} calls, the log has {}", io.at, log.len()) }),
            Ok(v) => json!({ "ok": v }),
            Err(Fail::Code(c)) => json!({ "err": c }),
            Err(Fail::Other) => json!({ "err": "error" }),
        }
    }

    /// Zahlen auf 1e-9, der Rest genau
    fn same(a: &Value, b: &Value, at: &str) {
        match (a, b) {
            (Value::Number(x), Value::Number(y)) => {
                let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
                assert!((x - y).abs() <= 1e-9 * (1.0 + x.abs()), "{at}: {x} vs {y}");
            }
            (Value::Array(x), Value::Array(y)) => {
                assert_eq!(x.len(), y.len(), "{at}: length");
                for (k, (p, q)) in x.iter().zip(y).enumerate() {
                    same(p, q, &format!("{at}[{k}]"));
                }
            }
            (Value::Object(x), Value::Object(y)) => {
                let (mut kx, mut ky): (Vec<_>, Vec<_>) = (x.keys().collect(), y.keys().collect());
                kx.sort();
                ky.sort();
                assert_eq!(kx, ky, "{at}: keys {a} vs {b}");
                for (k, p) in x {
                    same(p, &y[k], &format!("{at}.{k}"));
                }
            }
            _ => assert_eq!(a, b, "{at}"),
        }
    }

    #[test]
    fn same_moves_as_recorded() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures");
        let mut text = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(dir.join("xyprobe-cases.json.gz")).unwrap()).read_to_string(&mut text).unwrap();
        let all: Value = serde_json::from_str(&text).unwrap();
        let cases = all["cases"].as_array().unwrap();
        assert!(cases.len() >= 40);
        for c in cases {
            let job: Move = serde_json::from_value(c["job"].clone()).unwrap();
            let log: Vec<Call> = serde_json::from_value(c["log"].clone()).unwrap();
            same(&replay(&job, &log), &c["want"], &format!("{}", c["name"]));
        }
        for c in all["cleans"].as_array().unwrap() {
            same(&clean_xy(&c["o"]), &c["want"], &format!("cleanXY {}", c["o"]));
        }
        for c in all["sides"].as_array().unwrap() {
            let g = |k: &str| c["s"][k].as_f64();
            same(&sides_centre(g("left"), g("right"), g("front"), g("back")), &c["want"], &format!("sidesCentre {}", c["s"]));
        }
        for c in all["zeros"].as_array().unwrap() {
            let f = |v: &Value, k: &str| v[k].as_f64();
            let got = zero_line((c["pos"]["x"].as_f64().unwrap(), c["pos"]["y"].as_f64().unwrap()), (f(&c["found"], "x"), f(&c["found"], "y")),
                (c["val"]["x"].as_f64().unwrap(), c["val"]["y"].as_f64().unwrap()));
            same(&json!(got), &c["want"], &format!("zeroLine {}", c["pos"]));
        }
        // ein Aufruf anders als im Fenster: das Nachspielen meldet die Stelle
        let c = &cases[0];
        let job: Move = serde_json::from_value(c["job"].clone()).unwrap();
        let mut log: Vec<Call> = serde_json::from_value(c["log"].clone()).unwrap();
        let k = log.iter().position(|e| matches!(e, Call::Jog { .. })).unwrap();
        if let Call::Jog { dx, .. } = &mut log[k] {
            *dx += 0.01;
        }
        assert!(replay(&job, &log)["replay"].as_str().unwrap().contains(&format!("call {k}:")));
        log.truncate(k);
        assert!(replay(&job, &log)["replay"].is_string());
        // der Fenster-Ablauf rief danach noch etwas auf: auch das meldet das Nachspielen
        let mut log: Vec<Call> = serde_json::from_value(c["log"].clone()).unwrap();
        log.push(Call::Aborted { r: false });
        assert!(replay(&job, &log)["replay"].as_str().unwrap().contains("Rust stops after"));
    }

    /// Nachgebaute Maschine: fährt die Warteschlange mit echtem Tempo ab; der Taster meldet, wenn der Kreis der Spitze
    /// das Teil (solids) bzw. die Wand der Bohrung (hole) berührt
    #[derive(Default)]
    struct Fake {
        x: f64,
        y: f64,
        t: f64,
        /// Richtung x/y, Rest in mm, mm je Sekunde
        queue: std::collections::VecDeque<(f64, f64, f64, f64)>,
        solids: Vec<[f64; 4]>,
        hole: Option<[f64; 4]>,
        /// Teil gedreht um seine Ecke (x0, y0)
        lean: f64,
        latency: f64,
        n: usize,
        glitch: Vec<usize>,
        stop: bool,
        dead: bool,
        alarm: bool,
        /// beim n-ten Bericht passiert etwas
        at: Option<(usize, fn(&mut Fake))>,
        stuck: bool,
        closed: bool,
        max_queue: f64,
        deepest: f64,
        far: f64,
    }
    const PART: [f64; 4] = [100.0, 50.0, 180.0, 110.0];
    const HOLE: [f64; 4] = [20.0, 30.0, 70.0, 60.0];
    const O: XYOpts = XYOpts { tip: 3.0, side: 0.0, search: 15.0, along: 10.0 };
    impl Fake {
        fn new(x: f64, y: f64, solids: &[[f64; 4]]) -> Fake {
            Fake { x, y, solids: solids.to_vec(), latency: 30.0, far: x, ..Default::default() }
        }
        fn in_hole(x: f64, y: f64) -> Fake {
            Fake { hole: Some(HOLE), ..Fake::new(x, y, &[]) }
        }
        fn depth(&self) -> f64 {
            let (r, mut d) = (O.tip / 2.0, 0.0f64);
            for [x0, y0, x1, y1] in &self.solids {
                let (sx, sy) = if self.lean == 0.0 { (self.x, self.y) } else { crate::turnjob::turned((self.x, self.y), -self.lean, [*x0, *y0]) };
                let (px, py) = (sx.clamp(*x0, *x1), sy.clamp(*y0, *y1));
                let dist = if px == sx && py == sy {
                    -(sx - x0).min(x1 - sx).min(sy - y0).min(y1 - sy)
                } else {
                    (px - sx).hypot(py - sy)
                };
                d = d.max(r - dist);
            }
            if let Some([x0, y0, x1, y1]) = self.hole {
                d = d.max(r - (self.x - x0).min(x1 - self.x).min(self.y - y0).min(y1 - self.y));
            }
            d
        }
        fn run(&mut self, ms: f64) {
            let end = self.t + ms;
            while self.t < end {
                let dt = (end - self.t).min(2.0);
                self.t += dt;
                let mut left = dt / 1000.0;
                while left > 1e-12 {
                    let Some(q) = self.queue.front_mut() else { break };
                    let s = q.2.min(q.3 * left);
                    self.x += q.0 * s;
                    self.y += q.1 * s;
                    q.2 -= s;
                    left -= s / q.3;
                    if q.2 <= 1e-9 {
                        self.queue.pop_front();
                    }
                }
                self.deepest = self.deepest.max(self.depth());
                self.far = self.far.max(self.x);
            }
        }
    }
    impl Io for Fake {
        async fn jog(&mut self, dx: f64, dy: f64, feed: f64) -> R<bool> {
            assert!(!self.stop, "jog after abort");
            self.run(5.0);
            if self.alarm {
                return Ok(false);
            }
            let l = dx.hypot(dy);
            self.queue.push_back((dx / l, dy / l, l, feed / 60.0));
            self.max_queue = self.max_queue.max(self.queue.iter().map(|q| q.2 / q.3).sum());
            Ok(true)
        }
        async fn status(&mut self) -> R<Option<XYState>> {
            self.run(self.latency);
            self.n += 1;
            if let Some((n, f)) = self.at.filter(|(n, _)| *n == self.n) {
                let _ = n;
                f(self);
            }
            if self.dead {
                return Ok(None);
            }
            let touching = self.depth() > 0.0;
            self.closed |= touching;
            let contact = touching || self.glitch.contains(&self.n) || (self.stuck && self.closed);
            let state = if self.alarm {
                "Alarm"
            } else if self.queue.is_empty() {
                "Idle"
            } else {
                "Jog"
            };
            Ok(Some(XYState { x: self.x, y: self.y, contact, state: state.into() }))
        }
        async fn cancel(&mut self) -> R<()> {
            self.queue.clear();
            Ok(())
        }
        fn aborted(&mut self) -> R<bool> {
            Ok(self.stop)
        }
        fn now(&mut self) -> R<f64> {
            Ok(self.t)
        }
    }
    #[track_caller]
    fn near(a: f64, b: f64, tol: f64) {
        assert!((a - b).abs() <= tol, "{a} vs {b}");
    }
    fn fail<T>(r: R<T>) -> Fail {
        r.err().expect("should fail")
    }

    #[test]
    fn edge_from_all_sides() {
        for (dir, x, y, want) in [("xp", 92.0, 80.0, 100.0), ("xn", 190.0, 80.0, 180.0), ("yp", 140.0, 40.0, 50.0), ("yn", 140.0, 120.0, 110.0)] {
            let mut f = Fake::new(x, y, &[PART]);
            near(now(probe_edge(&mut f, dir, &O)).unwrap(), want, 0.06);
            // wieder am Anfang, nie fest ins Teil gedrückt
            near(f.x, x, 0.01);
            near(f.y, y, 0.01);
            assert!(f.deepest < 0.4, "pressed {}", f.deepest);
        }
        // Platte 5 mm vor dem Teil: die Kante des TEILS kommt heraus
        let mut f = Fake::new(85.0, 80.0, &[[95.0, 50.0, 100.0, 110.0]]);
        near(now(probe_edge(&mut f, "xp", &XYOpts { side: 5.0, ..O })).unwrap(), 100.0, 0.06);
    }

    /// Schiefes Teil, Ecke vorne links bei (100, 50): Winkel und Ecke kommen heraus, die Spitze steht wieder am Anfang
    #[test]
    fn corner_of_a_crooked_part() {
        for lean in [0.0, 2.0, -3.0, 8.0] {
            let mut f = Fake { lean, ..Fake::new(94.0, 40.0, &[PART]) };
            let o = XYOpts { search: 25.0, along: 14.0, ..O };
            let (w, x, y) = now(probe_turned_corner(&mut f, Corner { cx: -1.0, cy: -1.0 }, 50.0, &o)).unwrap();
            near(w, lean, 0.12);
            near(x, 100.0, 0.08);
            near(y, 50.0, 0.08);
            near(f.x, 94.0, 0.01);
            near(f.y, 40.0, 0.01);
            assert!(f.deepest < 0.4, "pressed {}", f.deepest);
        }
        // zweiter Punkt neben dem Teil (80 breit): nichts gefunden, gerade zurück und an den Anfang – ohne anzustoßen
        let mut f = Fake::new(94.0, 40.0, &[PART]);
        assert_eq!(fail(now(probe_turned_corner(&mut f, Corner { cx: -1.0, cy: -1.0 }, 100.0, &O))), Fail::Code("noContact"));
        near(f.x, 94.0, 0.01);
        near(f.y, 40.0, 0.01);
        // steht das Teil so schief, dass die Spitze auf dem Weg anstößt: sofort halt
        let mut f = Fake { lean: -15.0, ..Fake::new(94.0, 40.0, &[PART]) };
        assert_eq!(fail(now(probe_turned_corner(&mut f, Corner { cx: -1.0, cy: -1.0 }, 60.0, &O))), Fail::Code("contactOnWay"));
        assert!(f.deepest < 0.7, "pressed {}", f.deepest);
        // Stopp unterwegs: keine Fahrt mehr
        let mut f = Fake { at: Some((40, |f| f.stop = true)), ..Fake::new(94.0, 40.0, &[PART]) };
        assert_eq!(fail(now(probe_turned_corner(&mut f, Corner { cx: -1.0, cy: -1.0 }, 60.0, &O))), Fail::Code("aborted"));
    }

    #[test]
    fn corners_and_hole() {
        for cx in [-1.0, 1.0] {
            for cy in [-1.0, 1.0] {
                let pick = |v: f64, a: f64, b: f64| if v < 0.0 { a } else { b };
                let (x, y) = (pick(cx, 94.0, 186.0), pick(cy, 44.0, 116.0));
                let mut f = Fake::new(x, y, &[PART]);
                let r = now(probe_outer_corner(&mut f, Corner { cx, cy }, &O)).unwrap();
                near(r.0, pick(cx, 100.0, 180.0), 0.06);
                near(r.1, pick(cy, 50.0, 110.0), 0.06);
                near(f.x, x, 0.01);
                near(f.y, y, 0.01);
                assert!(f.deepest < 0.4);
                let mut f = Fake::in_hole(pick(cx, 30.0, 60.0), pick(cy, 38.0, 52.0));
                let r = now(probe_inner_corner(&mut f, Corner { cx, cy }, &O)).unwrap();
                near(r.0, pick(cx, 20.0, 70.0), 0.06);
                near(r.1, pick(cy, 30.0, 60.0), 0.06);
            }
        }
        let mut f = Fake::in_hole(41.0, 48.0);
        let r = now(probe_hole(&mut f, &XYOpts { search: 40.0, ..O })).unwrap();
        near(r.0, 45.0, 0.06);
        near(r.1, 45.0, 0.06);
        near(r.2, 50.0, 0.12);
        near(r.3, 30.0, 0.12);
        // steht in der Mitte
        near(f.x, 45.0, 0.06);
        near(f.y, 45.0, 0.06);
    }

    #[test]
    fn nothing_found_goes_back_contact_on_the_way_stops() {
        let mut f = Fake::new(50.0, 80.0, &[]);
        assert_eq!(fail(now(probe_edge(&mut f, "xp", &O))), Fail::Code("noContact"));
        assert!(f.far <= 50.0 + O.search + 0.01);
        near(f.x, 50.0, 0.01);
        // Spitze steht zu nah: beim Fahren am Teil entlang liegt ein Klotz im Weg
        let mut f = Fake::new(94.0, 44.0, &[PART, [90.0, 50.0, 98.0, 60.0]]);
        assert_eq!(fail(now(probe_outer_corner(&mut f, Corner { cx: -1.0, cy: -1.0 }, &O))), Fail::Code("contactOnWay"));
        assert!(f.deepest < 0.6 && f.queue.is_empty(), "pressed {}", f.deepest);
    }

    /// Stopp zu jedem Zeitpunkt: danach wird keine Fahrt mehr geschickt (Fake::jog prüft das)
    #[test]
    fn stop_at_any_moment() {
        for k in 1..400 {
            let mut f = Fake::new(94.0, 44.0, &[PART]);
            f.at = Some((k, |f| {
                f.stop = true;
                f.queue.clear();
            }));
            match now(probe_outer_corner(&mut f, Corner { cx: -1.0, cy: -1.0 }, &O)) {
                Ok(_) => assert!(f.n < k),
                Err(e) => {
                    assert_eq!(e, Fail::Code("aborted"));
                    assert!(f.queue.is_empty());
                }
            }
        }
    }

    /// Verbindung weg oder Alarm: es liegt nur ein kleiner Rest in der Maschine
    #[test]
    fn lost_or_alarm_leaves_little_to_drive() {
        let mut f = Fake::new(50.0, 80.0, &[]);
        f.at = Some((60, |f| f.dead = true));
        assert_eq!(fail(now(probe_edge(&mut f, "xp", &XYOpts { search: 60.0, ..O }))), Fail::Code("lost"));
        let at = f.x;
        f.run(5000.0);
        assert!(f.x - at <= AHEAD_S * TRAVEL / 60.0 + 0.01);
        let mut a = Fake::new(50.0, 80.0, &[]);
        a.at = Some((60, |f| {
            f.alarm = true;
            f.queue.clear();
        }));
        assert_eq!(fail(now(probe_edge(&mut a, "xp", &O))), Fail::Code("alarm"));
        assert!(f.max_queue <= AHEAD_S + 0.05 && a.max_queue <= AHEAD_S + 0.05);
    }

    #[test]
    fn noise_is_ignored_a_stuck_probe_is_reported() {
        for glitch in [vec![20, 40, 55, 90, 130], vec![30, 31]] {
            let mut f = Fake { glitch, ..Fake::new(92.0, 80.0, &[PART]) };
            near(now(probe_edge(&mut f, "xp", &O)).unwrap(), 100.0, 0.06);
        }
        let mut slow = Fake { latency: 150.0, ..Fake::new(92.0, 80.0, &[PART]) };
        near(now(probe_edge(&mut slow, "xp", &O)).unwrap(), 100.0, 0.2);
        assert!(slow.deepest < 1.0);
        let mut f = Fake { stuck: true, ..Fake::new(92.0, 80.0, &[PART]) };
        assert_eq!(fail(now(probe_edge(&mut f, "xp", &O))), Fail::Code("stuck"));
    }
}
