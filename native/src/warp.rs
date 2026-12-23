//! VERBIEGEN in der Zeichnung – Auswahl, Ergebnis einsetzen, wieder öffnen, Verbiegung entfernen. Gerechnet wird in
//! core/src/warpgeo.rs, das Fenster ist warpwin.rs.
//!
//! Das Ergebnis bleibt änderbar: jede verbogene Form trägt `warp` mit ihrer Gestalt davor (`src`), den Einstellungen und
//! drei Merkpunkten (`pts`), die beim Verschieben, Drehen und Strecken mitwandern (shapes.rs). Beim Wiederöffnen wird aus
//! der alten Gestalt neu gerechnet, nie aus der schon verbogenen – es wird also nicht mit jedem Mal ungenauer. Wer danach
//! einzelne Punkte von Hand ändert, verliert nichts: so eine Form passt nicht mehr zu ihrer Rechnung und gilt als normale.
use crate::edit::new_id;
use crate::editcmd::{picked, pts_value, ty, Msg, Sel};
use crate::fontlib::Fail;
use crate::project::MM_TO_PX;
use crate::shapes::{self, num, truthy, Pt};
use crate::textshape::{self, TextParams, Traced};
use crate::warpgeo::{self, Guide, Opts, Warp, P, TOL};
use serde_json::{json, Map, Value};

/// Gestalt einer Form: das merkt sich `src`
const GEO: [&str; 17] =
    ["type", "points", "closed", "x", "y", "w", "h", "midX", "midY", "rotation", "bez", "radius", "textPath", "textData", "qrData", "warp", "groupId"];
/// gilt nach dem Verbiegen nicht mehr (alte Gestalt, Maße, Bedingungen, Verknüpfung, Generator, Muster)
const GONE: [&str; 21] = [
    "midX", "midY", "rotation", "bez", "radius", "textPath", "textData", "qrData", "tabPts", "gcons", "feat3d", "fx", "cons", "dims", "lineDims", "link",
    "linkFrame", "gen", "ngOut", "from3d", "arr",
];
/// so genau muss eine Form zu ihrer Rechnung passen, sonst wurde sie von Hand geändert (mm)
const SAME: f64 = 0.05;
/// Merkpunkte liegen bei (0,0), (BASE,0), (0,BASE) mm
const BASE: f64 = 100.0;

/// Bewegung nach dem Verbiegen: x' = a·x + c·y + e, y' = b·x + d·y + f (mm)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aff([f64; 6]);

impl Aff {
    pub const ID: Aff = Aff([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
    pub fn at(&self, q: P) -> P {
        let [a, b, c, d, e, f] = self.0;
        [a * q[0] + c * q[1] + e, b * q[0] + d * q[1] + f]
    }
    fn marks(&self) -> Value {
        json!([[0.0, 0.0], [BASE, 0.0], [0.0, BASE]].map(|q| {
            let p = self.at(q);
            json!({ "x": p[0] * MM_TO_PX, "y": p[1] * MM_TO_PX })
        }))
    }
    fn read(v: &Value) -> Option<Aff> {
        let [o, x, y] = [0, 1, 2].map(|i| [v[i]["x"].as_f64(), v[i]["y"].as_f64()].map(|n| n.map(|n| n / MM_TO_PX)));
        let (o, x, y) = ([o[0]?, o[1]?], [x[0]?, x[1]?], [y[0]?, y[1]?]);
        let a = Aff([(x[0] - o[0]) / BASE, (x[1] - o[1]) / BASE, (y[0] - o[0]) / BASE, (y[1] - o[1]) / BASE, o[0], o[1]]);
        (a.0.iter().all(|n| n.is_finite()) && a.det().abs() > 1e-9).then_some(a)
    }
    fn det(&self) -> f64 {
        self.0[0] * self.0[3] - self.0[1] * self.0[2]
    }
    /// eine Form genauso bewegen: strecken, scheren, drehen, schieben (Kreise und Bögen bleiben welche, wo es geht)
    fn go(&self, s: &mut Value) {
        let [a, b, c, d, e, f] = self.0;
        let turn = crate::jsmath::atan2(b, a);
        let (sn, cs) = (crate::jsmath::sin(turn), crate::jsmath::cos(turn));
        let (sx, sy) = (a.hypot(b), d * cs - c * sn);
        let shear = (c * cs + d * sn) / sy;
        if (sx - 1.0).abs() > 1e-9 || (sy - 1.0).abs() > 1e-9 {
            let sy = if (sx - sy.abs()).abs() < 1e-7 { sx * sy.signum() } else { sy };
            shapes::scale_shape(s, 0.0, 0.0, sx, sy);
        }
        if shear.abs() > 1e-7 {
            shapes::shear_shape(s, 0.0, 0.0, shear, 0.0);
        }
        if turn.abs() > 1e-9 {
            shapes::rotate_shape(s, 0.0, 0.0, turn);
        }
        if e != 0.0 || f != 0.0 {
            shapes::translate_shape(s, e * MM_TO_PX, f * MM_TO_PX);
        }
    }
}

/// was eine verbogene Form über sich weiß
#[derive(Clone, Debug, PartialEq)]
struct Old {
    id: String,
    src: Value,
    a: Aff,
    o: Opts,
    frame: [f64; 4],
    guide: Option<Guide>,
    /// die Gruppe hat das Verbiegen angelegt
    own: bool,
}

#[derive(Clone, Debug, PartialEq)]
struct Pick {
    now: Value,
    old: Option<Old>,
}

/// mögliche zweite Form mit den Kennungen, aus denen sie besteht
#[derive(Clone, Debug, PartialEq)]
struct Cand {
    ids: Vec<Value>,
    guide: Guide,
}

/// Ausgangslage
#[derive(Clone, Debug, PartialEq)]
pub struct Init {
    picks: Vec<Pick>,
    cands: Vec<Cand>,
    /// bei offenem Fenster in der Zeichnung angeklickte Formen: gelten zuerst
    extra: Vec<Cand>,
    /// von Hand geänderte Formen derselben Verbiegung: bleiben, wie sie sind
    pub skipped: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Fields {
    pub o: Opts,
    /// welche der möglichen zweiten Formen
    pub pick: usize,
    /// zweite Form danach löschen
    pub del: bool,
    /// geänderter Text
    pub text: Option<TextParams>,
}

#[derive(Clone, Debug, PartialEq)]
struct Part {
    /// Aussehen (Werkzeug, Ebene …) von dieser gewählten Form
    pick: usize,
    /// ersetzt sie an Ort und Stelle (sonst neuer Buchstabe)
    keep: bool,
    src: Value,
    pts: Vec<P>,
    closed: bool,
    a: Aff,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Done {
    /// Werte, mit denen gerechnet wurde
    pub o: Opts,
    parts: Vec<Part>,
    /// neue Linien (mm), je Teil eine; geschlossen?
    pub lines: Vec<(Vec<P>, bool)>,
    frame: [f64; 4],
    guide: Option<Guide>,
    guide_ids: Vec<Value>,
    /// die zweite Form, wie sie auf dem Bett liegt
    pub guide_lines: Vec<(Vec<P>, bool)>,
    /// Text vor der Änderung (None = kein einzelner Text dabei)
    pub text: Option<TextParams>,
    /// Hinweis zur Form oder Linie
    pub note: Option<&'static str>,
    /// irgendwo klappt es um: Linien überschneiden sich
    pub folds: bool,
    /// Ersatzschrift genommen
    pub missing: bool,
}

/// warum nichts herauskommt
#[derive(Clone, Debug, PartialEq)]
pub enum Stop {
    Why(&'static str),
    Font(Fail),
}

pub type TraceFn<'a> = &'a dyn Fn(&TextParams) -> Result<(Traced, bool), Fail>;

// ------------------------------------------------------------------ lesen

fn path_mm(s: &Value) -> Option<(Vec<P>, bool)> {
    let p = shapes::shape_to_paths(s).into_iter().next().filter(|p| p.pts.len() >= 2)?;
    Some((p.pts.iter().map(|q| [q.x / MM_TO_PX, q.y / MM_TO_PX]).collect(), p.closed))
}
fn geometry(s: &Value) -> Value {
    Value::Object(GEO.iter().filter_map(|k| s.get(*k).filter(|v| !v.is_null()).map(|v| (k.to_string(), v.clone()))).collect::<Map<_, _>>())
}
fn group(s: &Value) -> Option<&str> {
    s.get("groupId").and_then(Value::as_str).filter(|g| !g.is_empty())
}
/// Bohrung: bleibt rund, nur ihre Mitte wandert
fn drill(s: &Value) -> bool {
    ty(s) == "circle" && s["millingMode"] == "drill"
}
fn centre(s: &Value) -> P {
    [num(s, "x") / MM_TO_PX, num(s, "y") / MM_TO_PX]
}

fn old_of(s: &Value) -> Option<Old> {
    let w = s.get("warp").filter(|w| w.is_object())?;
    Some(Old {
        id: w["id"].as_str()?.to_string(),
        src: w.get("src").filter(|s| s.is_object())?.clone(),
        a: Aff::read(&w["pts"])?,
        o: Opts::default().read(&w["o"]),
        frame: serde_json::from_value::<[f64; 4]>(w["frame"].clone()).ok().filter(|f| f.iter().all(|n| n.is_finite()))?,
        guide: Guide::from_json(&w["guide"]),
        own: w["own"] == true,
    })
}

/// größter Abstand der Punkte zu einer Linie
fn apart(pts: &[P], line: &[P], closed: bool) -> f64 {
    let n = line.len();
    let to = |q: &P| {
        (0..if closed { n } else { n - 1 })
            .map(|i| shapes::seg_dist(q[0], q[1], Pt { x: line[i][0], y: line[i][1] }, Pt { x: line[(i + 1) % n][0], y: line[(i + 1) % n][1] }))
            .fold(f64::INFINITY, f64::min)
    };
    pts.iter().map(to).fold(0.0, f64::max)
}

/// Alle Formen einer Verbiegung: die noch zu ihrer Rechnung passen, und wie viele nicht. None = keine Verbiegung dabei
fn reopen(list: Vec<Value>) -> Option<(Vec<Pick>, usize)> {
    let mut olds: Vec<(Value, Option<Old>)> = list.into_iter().map(|s| (s.clone(), old_of(&s))).collect();
    let id = olds.iter().find_map(|(_, o)| o.as_ref().map(|o| o.id.clone()))?;
    if olds.iter().any(|(_, o)| o.as_ref().is_none_or(|o| o.id != id)) {
        return None;
    }
    let guide = olds.iter().find_map(|(_, o)| o.as_ref().and_then(|o| o.guide.clone()));
    // Bohrungen haben keine mitwandernden Merkpunkte: sie nehmen die Bewegung der anderen
    let lead = olds.iter().find(|(s, _)| ty(s) == "polyline").and_then(|(_, o)| o.as_ref().map(|o| o.a));
    let mut warp: Option<(Opts, [f64; 4], Warp)> = None;
    let mut skipped = 0;
    olds.retain_mut(|(s, o)| {
        let Some(o) = o.as_mut() else { return false };
        o.guide = guide.clone().filter(|g| o.o.guided() && g.fits(&o.o.kind));
        if warp.as_ref().is_none_or(|w| w.0 != o.o || w.1 != o.frame) {
            warp = Warp::new(&o.o, o.frame, o.guide.as_ref()).ok().map(|w| (o.o.clone(), o.frame, w));
        }
        let Some((_, _, w)) = &warp else {
            skipped += 1;
            return false;
        };
        let ok = if ty(&o.src) == "circle" && ty(s) == "circle" {
            let (c, now) = (w.at(centre(&o.src)), centre(s));
            let near = |a: &Aff| (0..2).all(|k| (a.at(c)[k] - now[k]).abs() < SAME);
            o.a = lead.filter(near).unwrap_or(Aff([1.0, 0.0, 0.0, 1.0, now[0] - c[0], now[1] - c[1]]));
            true
        } else {
            let (Some((src, closed)), Some((now, shut))) = (path_mm(&o.src), path_mm(s)) else { return false };
            let line: Vec<P> = w.outline(&src, closed, TOL).iter().map(|q| o.a.at(*q)).collect();
            let far = SAME * o.a.det().abs().sqrt().max(1.0);
            closed == shut && line.len() >= 2 && apart(&now, &line, closed) < far && apart(&line, &now, closed) < far
        };
        skipped += usize::from(!ok);
        ok
    });
    let picks: Vec<Pick> = olds.into_iter().map(|(now, old)| Pick { now, old }).collect();
    (!picks.is_empty()).then_some((picks, skipped))
}

/// Mögliche zweite Formen in der Reihenfolge, in der sie am ehesten gemeint sind
fn candidates(list: &[Value], leave: bool) -> Vec<Cand> {
    let free: Vec<(&Value, Vec<P>, bool)> = list
        .iter()
        .filter(|s| !truthy(s.get("textData")) && !truthy(s.get("warp")) && !truthy(s.get("foldLine")) && !drill(s))
        .filter_map(|s| path_mm(s).map(|(p, c)| (s, p, c)))
        .collect();
    let size = |p: &[P], closed: bool| if closed { crate::polyoffset::polygon_area(p).abs() } else { p.windows(2).map(|w| (w[0][0] - w[1][0]).hypot(w[0][1] - w[1][1])).sum() };
    let sorted = |shut: bool, lone: Option<bool>| {
        let mut l: Vec<_> = free.iter().filter(|(s, _, c)| *c == shut && lone.is_none_or(|w| group(s).is_none() == w)).collect();
        l.sort_by(|a, b| size(&b.1, shut).total_cmp(&size(&a.1, shut)));
        l.truncate(12);
        l
    };
    let slim = |p: &[P]| crate::polyoffset::simplify_polyline(p, 0.005);
    let area = |(s, p, _): &&(&Value, Vec<P>, bool)| Cand { ids: vec![s["id"].clone()], guide: Guide::Area(p.clone()) };
    let lines = sorted(false, None);
    let mut out: Vec<Cand> = lines.iter().map(|(s, p, _)| Cand { ids: vec![s["id"].clone()], guide: Guide::Line(slim(p)) }).collect();
    out.extend(sorted(true, Some(true)).iter().map(area));
    if let [a, b, ..] = lines[..] {
        out.push(Cand { ids: vec![a.0["id"].clone(), b.0["id"].clone()], guide: Guide::Rails(slim(&a.1), slim(&b.1)) });
    }
    out.extend(sorted(true, Some(false)).iter().map(area));
    // es muss noch etwas zum Verbiegen übrig sein
    out.retain(|c| !leave || c.ids.len() < list.len());
    out
}

impl Init {
    fn fits(&self, kind: &str) -> Vec<&Cand> {
        self.extra.iter().chain(&self.cands).filter(|c| c.guide.fits(kind)).collect()
    }
    /// so viele zweite Formen stehen für diese Art zur Wahl
    pub fn choices(&self, kind: &str) -> usize {
        self.fits(kind).len()
    }
    /// ist das eine Verbiegung, die man wieder entfernen kann?
    pub fn bent(&self) -> bool {
        !self.picks.is_empty() && self.picks.iter().all(|p| p.old.is_some())
    }
    pub fn ids(&self) -> impl Iterator<Item = &Value> {
        self.picks.iter().map(|p| &p.now["id"])
    }
    /// Bei offenem Fenster wurde etwas anderes angeklickt: das ist die zweite Form. true = neu
    pub fn offer(&mut self, shapes: &[Value], sel: &Sel) -> bool {
        let list: Vec<Value> = sel.iter().filter_map(|&i| shapes.get(i)).filter(|s| ty(s) != "image" && !self.ids().any(|id| *id == s["id"])).cloned().collect();
        let mut new = candidates(&list, false);
        // zwei Linien zusammen zuerst
        new.sort_by_key(|c| std::cmp::Reverse(c.ids.len()));
        if new.is_empty() || new == self.extra {
            return false;
        }
        self.extra = new;
        true
    }
    /// Die Formen haben sich seit dem Öffnen geändert (verschoben, rückgängig …): neu lesen. true = es war so
    pub fn sync(&mut self, shapes: &[Value]) -> bool {
        let at = |id: &Value| shapes.iter().position(|s| s["id"] == *id);
        let same = |c: &Cand| c.ids.iter().all(|id| at(id).is_some());
        let n = self.extra.len();
        self.extra.retain(same);
        if self.extra.len() == n && self.picks.iter().all(|p| at(&p.now["id"]).is_some_and(|i| shapes[i] == p.now)) {
            return false;
        }
        let sel: Sel = self.ids().filter_map(at).collect();
        if let Ok((new, _)) = from_selection(shapes, &sel, &Opts::default()) {
            *self = Init { extra: std::mem::take(&mut self.extra), ..new };
        }
        true
    }
}

/// Aus der Auswahl. `last` = zuletzt benutzte Einstellungen
pub fn from_selection(shapes: &[Value], sel: &Sel, last: &Opts) -> Result<(Init, Fields), Msg> {
    let list = picked(shapes, sel);
    if list.is_empty() {
        return Err(Msg::new("wp.select"));
    }
    if list.iter().any(|s| ty(s) == "image" || path_mm(s).is_none()) {
        return Err(Msg::new("wp.noImage"));
    }
    let cands = candidates(&list, true);
    // verbogene Formen und sonst höchstens eine zweite Form: die alte Verbiegung ändern
    let (bent, rest): (Vec<Value>, Vec<Value>) = list.iter().cloned().partition(|s| truthy(s.get("warp")));
    let guides = rest.is_empty() || cands.iter().any(|c| c.ids.len() == rest.len() && rest.iter().all(|s| c.ids.contains(&s["id"])));
    if let Some((mut picks, skipped)) = Some(bent).filter(|b| guides && !b.is_empty()).and_then(reopen) {
        let mut o = picks[0].old.as_ref().map(|o| o.o.clone()).unwrap_or_default();
        let lines = rest.iter().filter(|s| !shapes::is_closed_shape(s)).count();
        if !rest.is_empty() && !o.guided() {
            o.kind = if lines == 1 { "along" } else { "fill" }.into();
        }
        picks.extend(rest.into_iter().map(|now| Pick { now, old: None }));
        return Ok((Init { picks, cands, extra: Vec::new(), skipped }, Fields { o, pick: 0, del: false, text: None }));
    }
    let mut o = last.clone();
    let init = Init { picks: list.into_iter().map(|now| Pick { now, old: None }).collect(), cands, extra: Vec::new(), skipped: 0 };
    // ein Text und dazu eine Form oder Linie: dann ist die gemeint
    let text = init.picks.iter().any(|p| truthy(p.now.get("textData")));
    if text && !init.cands.is_empty() {
        if !o.guided() || init.choices(&o.kind) == 0 {
            o.kind = if matches!(init.cands[..], [Cand { guide: Guide::Line(_), .. }]) { "along" } else { "fill" }.into();
        }
    } else if o.guided() && init.choices(&o.kind) == 0 {
        o.kind = Opts::default().kind;
    }
    Ok((init, Fields { o, pick: 0, del: false, text: None }))
}

/// Doppelklick auf eine verbogene Form: ihre ganze Verbiegung. None = keine, oder von Hand geändert
pub fn from_members(shapes: &[Value], i: usize) -> Option<(Init, Fields)> {
    let s = shapes.get(i)?;
    let id = s.get("warp")?.get("id")?;
    let list: Vec<Value> = match group(s) {
        Some(g) => shapes.iter().filter(|x| group(x) == Some(g) && x.get("warp").and_then(|w| w.get("id")) == Some(id)).cloned().collect(),
        None => vec![s.clone()],
    };
    let (picks, skipped) = reopen(list)?;
    let o = picks.iter().find(|p| p.now["id"] == s["id"])?.old.as_ref()?.o.clone();
    Some((Init { picks, cands: Vec::new(), extra: Vec::new(), skipped }, Fields { o, pick: 0, del: false, text: None }))
}

// ------------------------------------------------------------------ rechnen

/// Text mit anderem Inhalt an derselben Stelle: Mitte und Unterkante bleiben, eine geänderte Größe auch
fn new_letters(parts: &mut Vec<Part>, was: &TextParams, now: &TextParams, trace: TraceFn) -> Result<bool, Fail> {
    let (t, missing) = trace(now)?;
    let Some(first) = parts.iter().position(|p| textshape::is_text(&p.src)) else { return Ok(missing) };
    let b = warpgeo::frame(parts.iter().filter(|p| textshape::is_text(&p.src)).flat_map(|p| &p.pts)).unwrap_or([0.0; 4]);
    let before = trace(was)?.0;
    let k = if before.height > 1e-9 && b[3] - b[1] > 1e-9 { (b[3] - b[1]) / before.height } else { 1.0 };
    let (x, y) = ((b[0] + b[2] - t.width * k) / 2.0, b[1]);
    let like = parts[first].clone();
    let made: Vec<Part> = t
        .loops
        .iter()
        .enumerate()
        .filter(|(_, l)| l.len() >= 2)
        .map(|(i, l)| {
            let closed = t.closed.get(i).copied().unwrap_or(true);
            let pts: Vec<P> = l.iter().map(|q| [x + q[0] * k, y + q[1] * k]).collect();
            let px: Vec<Pt> = pts.iter().map(|q| Pt { x: q[0] * MM_TO_PX, y: q[1] * MM_TO_PX }).collect();
            let mut src = json!({ "type": "polyline", "points": pts_value(&px), "closed": closed, "textData": now.to_json() });
            if let Some(g) = like.src.get("groupId") {
                src["groupId"] = g.clone();
            }
            shapes::update_polyline_bounds(&mut src);
            Part { pick: like.pick, keep: false, src, pts, closed, a: like.a }
        })
        .collect();
    parts.retain(|p| !textshape::is_text(&p.src));
    let at = first.min(parts.len());
    parts.splice(at..at, made);
    Ok(missing)
}

/// alles neu rechnen
pub fn run(init: &Init, f: &Fields, trace: TraceFn) -> Result<Done, Stop> {
    let fits = init.fits(&f.o.kind);
    let cand = fits.get(f.pick % fits.len().max(1));
    let guide_ids: Vec<Value> = cand.map(|c| c.ids.clone()).unwrap_or_default();
    let used: Vec<(usize, &Pick)> = init.picks.iter().enumerate().filter(|(_, p)| !guide_ids.contains(&p.now["id"])).collect();
    let bent = !used.is_empty() && used.iter().all(|(_, p)| p.old.is_some());
    let stored = used.iter().find_map(|(_, p)| p.old.as_ref()).filter(|_| bent);
    let guide = match cand {
        Some(c) => Some(c.guide.clone()),
        None => stored.and_then(|o| o.guide.clone()).filter(|g| f.o.guided() && g.fits(&f.o.kind)),
    };
    let mut parts: Vec<Part> = Vec::new();
    for (i, p) in &used {
        let (src, a) = match &p.old {
            // in eine neue Form: die liegt schon richtig, die alte Bewegung zählt nicht mehr
            Some(o) if bent => (o.src.clone(), if cand.is_some() { Aff::ID } else { o.a }),
            _ => (geometry(&p.now), Aff::ID),
        };
        let Some((pts, closed)) = path_mm(&src) else { continue };
        parts.push(Part { pick: *i, keep: true, src, pts, closed, a });
    }
    let letters: Vec<&Part> = parts.iter().filter(|p| textshape::is_text(&p.src)).collect();
    let one = letters.windows(2).all(|w| w[0].src["textData"] == w[1].src["textData"] && w[0].src.get("groupId") == w[1].src.get("groupId"));
    // Kopien tragen dieselben Buchstaben noch einmal: Ein neuer Wortlaut ersetzte beide durch einen Text
    let mut seen = std::collections::HashSet::new();
    let one = one && letters.iter().all(|p| seen.insert(p.src.to_string()));
    let text = letters.first().filter(|_| one).map(|p| textshape::params_of(&p.src));
    let mut missing = false;
    let mut frame = stored.map(|o| o.frame);
    if let (Some(was), Some(now)) = (&text, &f.text) {
        if was != now {
            missing = new_letters(&mut parts, was, now, trace).map_err(Stop::Font)?;
            frame = None;
        }
    }
    let Some(frame) = frame.or_else(|| warpgeo::frame(parts.iter().flat_map(|p| &p.pts))) else { return Err(Stop::Why("topath.empty")) };
    let o = Opts { seam: parts.iter().any(|p| textshape::is_text(&p.src)), ..f.o.clone() };
    let w = Warp::new(&o, frame, guide.as_ref()).map_err(Stop::Why)?;
    let look = |p: &Part| drill(&init.picks[p.pick].now) && ty(&p.src) == "circle";
    let lines = parts
        .iter()
        .map(|p| {
            let new: Vec<P> = if look(p) {
                let (c, to) = (centre(&p.src), w.at(centre(&p.src)));
                p.pts.iter().map(|q| [q[0] + to[0] - c[0], q[1] + to[1] - c[1]]).collect()
            } else {
                w.outline(&p.pts, p.closed, TOL)
            };
            (new.iter().map(|q| p.a.at(*q)).collect(), p.closed)
        })
        .collect();
    let all: usize = parts.iter().map(|p| p.pts.len()).sum();
    let folds = parts.iter().flat_map(|p| &p.pts).step_by(all / 3000 + 1).any(|q| w.folds(*q));
    let ga = parts.first().map(|p| p.a).unwrap_or(Aff::ID);
    let guide_lines = guide.iter().flat_map(|g| g.lines()).map(|(l, c)| (l.iter().map(|q| ga.at(*q)).collect(), c)).collect();
    Ok(Done { o, parts, lines, frame, guide, guide_ids, guide_lines, text, note: w.note, folds, missing })
}

impl Done {
    /// füllt eine geschlossene Form (nicht den Raum zwischen zwei Linien)
    pub fn is_area(&self) -> bool {
        matches!(self.guide, Some(Guide::Area(_)))
    }
}

/// alles gerade, solange für „In eine Form“ und „An eine Linie“ noch die Form oder Linie fehlt
pub fn straight(init: &Init, f: &Fields, trace: TraceFn) -> Option<Done> {
    let o = Opts { kind: "arch".into(), arch: 0.0, ..f.o.clone() };
    run(init, &Fields { o, ..f.clone() }, trace).ok()
}

/// Zeile unter den Feldern; true = Warnung
pub fn info(d: &Done, skipped: usize) -> (Msg, bool) {
    if d.folds {
        return (Msg::new("wp.folds"), true);
    }
    if let Some(k) = d.note {
        return (Msg::new(k), true);
    }
    if skipped > 0 {
        return (Msg::new("wp.skipped").var("n", skipped.to_string()), true);
    }
    let b = warpgeo::frame(d.lines.iter().flat_map(|l| &l.0)).unwrap_or([0.0; 4]);
    let f = |v: f64| crate::jsmath::to_fixed(v, 1);
    (Msg::new("wp.size").var("w", f(b[2] - b[0])).var("h", f(b[3] - b[1])), false)
}

// ------------------------------------------------------------------ einsetzen

/// Die Formen durch ihre verbogenen ersetzen (gleicher Platz, gleiche Kennung), danach sind sie ausgewählt
pub fn apply(shapes: &mut Vec<Value>, sel: &mut Sel, seed: &mut u64, init: &Init, f: &Fields, d: &Done) -> Vec<Msg> {
    let olds = |p: &Part| init.picks[p.pick].old.as_ref();
    let id = d.parts.iter().find_map(olds).filter(|_| d.parts.iter().all(|p| olds(p).is_some())).map(|o| o.id.clone()).unwrap_or_else(|| new_id(seed));
    // mehrere Teile gehören zusammen: gemeinsame Gruppe, wenn sie noch keine haben
    let now = |p: &Part| group(&init.picks[p.pick].now).map(String::from);
    let same = d.parts.windows(2).all(|w| now(&w[0]) == now(&w[1]));
    let fresh = (d.parts.len() > 1 && (!same || now(&d.parts[0]).is_none())).then(|| format!("warp-{}", new_id(seed)));
    let guide = d.guide.as_ref().map(|g| g.to_json());
    let slim = d.guide.as_ref().is_some_and(|g| g.lines().iter().map(|l| l.0.len()).sum::<usize>() * d.parts.len() <= 50_000);
    let mut made: Vec<(Option<Value>, Value)> = Vec::new();
    for (i, (p, (line, closed))) in d.parts.iter().zip(&d.lines).enumerate() {
        let like = &init.picks[p.pick].now;
        let mut s = like.clone();
        let round = drill(like) && ty(&p.src) == "circle";
        let Some(o) = s.as_object_mut() else { continue };
        for k in GONE {
            o.shift_remove(k);
        }
        if !p.keep {
            o.insert("id".into(), new_id(seed).into());
        }
        if let Some(g) = &fresh {
            o.insert("groupId".into(), g.clone().into());
        }
        let own = fresh.is_some() || olds(p).is_some_and(|o| o.own);
        let mut w = json!({ "id": id, "o": d.o.to_json(), "frame": d.frame, "pts": p.a.marks(), "src": p.src });
        if own {
            w["own"] = true.into();
        }
        // Form oder Linie an jedem Teil, damit sie noch da ist, wenn ein anderer Buchstabe gelöscht wird. Bei sehr großen
        // nur am ersten, sonst würde die Datei zu groß
        if let Some(g) = guide.as_ref().filter(|_| i == 0 || slim) {
            w["guide"] = g.clone();
        }
        o.insert("warp".into(), w);
        if round {
            let c = |k: usize| line.iter().map(|q| q[k]).fold(f64::INFINITY, f64::min) + line.iter().map(|q| q[k]).fold(f64::NEG_INFINITY, f64::max);
            shapes::translate_shape(&mut s, c(0) / 2.0 * MM_TO_PX - num(like, "x"), c(1) / 2.0 * MM_TO_PX - num(like, "y"));
        } else {
            let px: Vec<Pt> = line.iter().map(|q| Pt { x: q[0] * MM_TO_PX, y: q[1] * MM_TO_PX }).collect();
            o.insert("type".into(), "polyline".into());
            o.insert("points".into(), pts_value(&px));
            o.insert("closed".into(), (*closed).into());
            if o.get("tabMode").and_then(Value::as_str) == Some("manual") {
                o.insert("tabMode".into(), "auto".into());
            }
            shapes::update_polyline_bounds(&mut s);
        }
        made.push((p.keep.then(|| like["id"].clone()), s));
    }
    put(shapes, sel, init, made, &d.guide_ids, f.del);
    vec![Msg::new("wp.done")]
}

/// Verbiegung wieder entfernen: die alten Formen an ihrem heutigen Platz
pub fn remove(shapes: &mut Vec<Value>, sel: &mut Sel, seed: &mut u64, init: &Init) -> Vec<Msg> {
    let mut groups: Vec<(String, String)> = Vec::new();
    let mut made = Vec::new();
    for p in &init.picks {
        let Some(old) = &p.old else { continue };
        let mut geo = old.src.clone();
        old.a.go(&mut geo);
        let mut s = p.now.clone();
        let (Some(o), Some(g)) = (s.as_object_mut(), geo.as_object_mut()) else { continue };
        let before = g.shift_remove("groupId").and_then(|v| v.as_str().map(String::from));
        for k in GEO.iter().filter(|k| **k != "groupId") {
            o.shift_remove(*k);
        }
        o.extend(std::mem::take(g));
        if old.own {
            // eigene neue Namen: eine Kopie darf nicht in die Gruppe des Originals rutschen
            match before {
                Some(b) => {
                    let n = groups.iter().find(|x| x.0 == b).map(|x| x.1.clone()).unwrap_or_else(|| {
                        let n = format!("{}-{}", if b.starts_with("text-") { "text" } else { "grp" }, new_id(seed));
                        groups.push((b, n.clone()));
                        n
                    });
                    o.insert("groupId".into(), n.into());
                }
                None => drop(o.shift_remove("groupId")),
            }
        }
        made.push((Some(p.now["id"].clone()), s));
    }
    put(shapes, sel, init, made, &[], false);
    vec![Msg::new("wp.removed")]
}

/// Neue Formen an die Stelle der alten; `None` = neuer Buchstabe, kommt an die Stelle des ersten, der wegfällt
fn put(shapes: &mut Vec<Value>, sel: &mut Sel, init: &Init, made: Vec<(Option<Value>, Value)>, guide: &[Value], del: bool) {
    let kept: Vec<Value> = made.iter().filter_map(|m| m.0.clone()).collect();
    let (mut fresh, mut slot): (Vec<Value>, Vec<(Value, Value)>) = (Vec::new(), Vec::new());
    for (id, s) in made {
        match id {
            Some(id) => slot.push((id, s)),
            None => fresh.push(s),
        }
    }
    let used: Vec<&Value> = init.ids().filter(|id| !guide.contains(id)).collect();
    let mut new_ids: Vec<Value> = slot.iter().chain(&[]).map(|(_, s)| s["id"].clone()).chain(fresh.iter().map(|s| s["id"].clone())).collect();
    let mut out = Vec::with_capacity(shapes.len() + fresh.len());
    for s in shapes.drain(..) {
        let id = &s["id"];
        if let Some(k) = slot.iter().position(|(a, _)| a == id) {
            out.push(slot.swap_remove(k).1);
        } else if used.contains(&id) && !kept.contains(id) {
            out.append(&mut fresh);
        } else if !(del && guide.contains(id)) {
            out.push(s);
        }
    }
    out.append(&mut fresh);
    *shapes = out;
    new_ids.dedup();
    *sel = (0..shapes.len()).filter(|&i| new_ids.contains(&shapes[i]["id"])).collect();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::textshape::tests::font_bytes;
    use crate::textshape::FontSrc;

    /// Text mit der mitgelieferten Schrift, ohne die Liste der Systemschriften
    fn trace(p: &TextParams) -> Result<(Traced, bool), Fail> {
        let b = font_bytes("opensans/OpenSans-Variable.ttf");
        textshape::trace(FontSrc::Bytes(&b), p).map(|t| (t, false)).map_err(Fail::Load)
    }
    fn text(s: &str, seed: &mut u64) -> Vec<Value> {
        let p = TextParams { text: s.into(), height_mm: 20.0, ..TextParams::default() };
        let mut l = textshape::text_shapes(&p, &trace(&p).unwrap().0, 100.0, 200.0, Some("vcarve"), seed);
        l.iter_mut().for_each(|s| s["toolId"] = "t7".into());
        l
    }
    fn poly(id: &str, pts: &[P], closed: bool) -> Value {
        let px: Vec<Pt> = pts.iter().map(|q| Pt { x: q[0] * MM_TO_PX, y: q[1] * MM_TO_PX }).collect();
        let mut s = json!({ "id": id, "type": "polyline", "points": pts_value(&px), "closed": closed, "millingMode": "on-line" });
        shapes::update_polyline_bounds(&mut s);
        s
    }
    fn ring(id: &str, r: f64) -> Value {
        json!({ "id": id, "type": "circle", "x": 300.0 * MM_TO_PX, "y": 80.0 * MM_TO_PX, "w": r * MM_TO_PX, "h": r * MM_TO_PX, "millingMode": "outside" })
    }
    fn every(l: &[Value]) -> Sel {
        (0..l.len()).collect()
    }
    fn bend(l: &mut Vec<Value>, sel: &Sel, seed: &mut u64, set: impl Fn(&mut Fields)) -> Done {
        let (init, mut f) = from_selection(l, sel, &Opts::default()).unwrap();
        set(&mut f);
        let d = run(&init, &f, &trace).unwrap();
        apply(l, &mut sel.clone(), seed, &init, &f, &d);
        d
    }
    fn mm(s: &Value) -> Vec<P> {
        path_mm(s).unwrap().0
    }
    fn box_of(l: &[Value]) -> [f64; 4] {
        warpgeo::frame(l.iter().flat_map(mm).collect::<Vec<_>>().iter()).unwrap()
    }
    #[track_caller]
    fn close(a: &[P], b: &[P], tol: f64) {
        assert_eq!(a.len(), b.len());
        let bad = a.iter().zip(b).find(|(p, q)| (p[0] - q[0]).abs() >= tol || (p[1] - q[1]).abs() >= tol);
        assert!(bad.is_none(), "{bad:?}");
    }

    #[test]
    fn text_keeps_its_settings_and_can_be_opened_again() {
        let mut seed = 1;
        let mut l = text("Hallo", &mut seed);
        let was = l.clone();
        bend(&mut l, &every(&was), &mut seed, |f| (f.o.kind, f.o.angle) = ("arc".into(), 180.0));
        assert_eq!(l.len(), was.len());
        for (a, b) in l.iter().zip(&was) {
            // gleiche Kennung, Gruppe, Werkzeug und Bearbeitung; kein gewöhnlicher Text mehr
            for k in ["id", "groupId", "toolId", "millingMode", "closed"] {
                assert_eq!(a[k], b[k], "{k}");
            }
            assert!(a.get("textData").is_none() && a["warp"]["src"]["textData"]["text"] == "Hallo");
        }
        assert_ne!(box_of(&l), box_of(&was));
        // Doppelklick auf einen Buchstaben: alle, mit denselben Werten
        let (init, f) = from_members(&l, 2).unwrap();
        assert_eq!((init.picks.len(), init.skipped, f.o.kind.as_str(), f.o.angle), (l.len(), 0, "arc", 180.0));
        // gleiche Werte = gleiche Linien (nicht noch einmal gebogen)
        let mut again = l.clone();
        apply(&mut again, &mut Sel::new(), &mut seed, &init, &f, &run(&init, &f, &trace).unwrap());
        assert_eq!(again, l);
        // die Auswahl mit dem Befehl tut dasselbe
        assert_eq!(from_selection(&l, &every(&l), &Opts::default()).unwrap().1.o, f.o);
        // Verbiegung entfernen: genau wie vorher
        let mut back = l.clone();
        remove(&mut back, &mut Sel::new(), &mut seed, &init);
        for (a, b) in back.iter().zip(&was) {
            assert_eq!((&a["points"], &a["textData"], &a["groupId"], a.get("warp")), (&b["points"], &b["textData"], &b["groupId"], None));
        }
    }

    #[test]
    fn moved_turned_and_scaled_it_still_fits() {
        let mut seed = 5;
        let mut l = text("Ab", &mut seed);
        let n = l.len();
        l.push(ring("k", 6.0));
        let all = every(&l);
        bend(&mut l, &all, &mut seed, |f| f.o.kind = "wave".into());
        let straight = l.clone();
        for s in l.iter_mut() {
            shapes::rotate_shape(s, 500.0, 200.0, 0.7);
            shapes::scale_shape(s, 100.0, 50.0, -1.5, 0.8);
            shapes::translate_shape(s, 33.0, -70.0);
        }
        let (init, mut f) = from_members(&l, 0).unwrap();
        assert_eq!((init.picks.len(), init.skipped), (n + 1, 0));
        let go = init.picks[0].old.as_ref().unwrap().a;
        let d = run(&init, &f, &trace).unwrap();
        for (a, s) in d.lines.iter().zip(&l) {
            close(&a.0, &mm(s), 1e-6);
        }
        // andere Werte: dieselbe Bewegung auf das neue Ergebnis
        f.o.wave = 60.0;
        let d = run(&init, &f, &trace).unwrap();
        let (flat, g) = from_members(&straight, 0).unwrap();
        let e = run(&flat, &Fields { o: f.o.clone(), ..g }, &trace).unwrap();
        for (a, b) in d.lines.iter().zip(&e.lines) {
            close(&a.0, &b.0.iter().map(|q| go.at(*q)).collect::<Vec<_>>(), 1e-6);
        }
        // entfernen: der gerade Text, genauso gedreht und gestreckt
        let mut plain = text("Ab", &mut 5);
        plain.push(ring("k", 6.0));
        plain.iter_mut().for_each(|s| go.go(s));
        remove(&mut l, &mut Sel::new(), &mut seed, &init);
        for (i, (a, b)) in l.iter().zip(&plain).enumerate() {
            close(&mm(a), &mm(b), 1e-6);
            let src = init.picks[i].old.as_ref().unwrap().src.clone();
            let to: Vec<P> = mm(&src).iter().map(|q| go.at(*q)).collect();
            if i < n {
                close(&mm(a), &to, 1e-6);
            } else {
                // der gestreckte Kreis fängt an einer anderen Stelle an: jeder Punkt liegt auf derselben Ellipse
                let far = to.iter().map(|q| mm(a).iter().map(|p| (p[0] - q[0]).hypot(p[1] - q[1])).fold(f64::MAX, f64::min)).fold(0.0, f64::max);
                assert!(far < 0.5, "{far}");
                let (p, q) = (warpgeo::frame(mm(a).iter()).unwrap(), warpgeo::frame(to.iter()).unwrap());
                assert!((0..4).all(|k| (p[k] - q[k]).abs() < 0.05), "{p:?} {q:?}");
            }
        }
        // der Kreis war allein, die Buchstaben wieder in ihrer eigenen Gruppe
        assert!(l[n].get("groupId").is_none() && group(&l[0]).unwrap().starts_with("text-"));
    }

    #[test]
    fn a_text_fills_a_circle_and_can_get_other_letters() {
        let mut seed = 2;
        let mut l = text("Mia", &mut seed);
        let n = l.len();
        l.push(ring("c", 40.0));
        let all = every(&l);
        let (_, f) = from_selection(&l, &all, &Opts::default()).unwrap();
        assert_eq!(f.o.kind, "fill");
        bend(&mut l, &all, &mut seed, |f| f.o.margin = 3.0);
        assert_eq!(l.len(), n + 1);
        assert_eq!(l[n]["type"], "circle");
        assert!(l[..n].iter().flat_map(mm).all(|q| (q[0] - 300.0).hypot(q[1] - 80.0) < 37.1));
        let b = box_of(&l[..n]);
        assert!(b[3] - b[1] > 70.0 && b[2] - b[0] > 65.0, "{b:?}");
        // der Kreis ist weg: er steckt in der Verbiegung
        l.pop();
        let (init, mut f) = from_members(&l, 0).unwrap();
        f.text = Some(TextParams { text: "Leon".into(), ..textshape::params_of(&l[0]["warp"]["src"]) });
        let d = run(&init, &f, &trace).unwrap();
        let mut sel = Sel::new();
        apply(&mut l, &mut sel, &mut seed, &init, &f, &d);
        let letters = trace(&TextParams { text: "Leon".into(), ..TextParams::default() }).unwrap().0.loops.len();
        assert_eq!((l.len(), sel.len()), (letters, letters));
        assert!(l.iter().all(|s| s["warp"]["src"]["textData"]["text"] == "Leon" && s["toolId"] == "t7" && s["groupId"] == l[0]["groupId"]));
        let ids: std::collections::BTreeSet<String> = l.iter().map(|s| s["id"].to_string()).collect();
        assert_eq!(ids.len(), letters);
        let c = box_of(&l);
        // unten und an den Seiten bis zum Rand; oben in der Mitte stehen jetzt nur niedrige Buchstaben
        assert!((0..3).all(|k| (b[k] - c[k]).abs() < 2.0) && c[3] < b[3] - 10.0, "{b:?} {c:?}");
        // und noch einmal öffnen geht auch danach
        assert_eq!(from_members(&l, 1).unwrap().0.picks.len(), letters);
    }

    #[test]
    fn text_all_the_way_round_keeps_a_gap() {
        let mut seed = 8;
        let t = text("Rundherum", &mut seed);
        // größte Lücke rund um die Mitte, als Länge auf dem Kreis mit dem Radius der Grundlinie
        let gap = |l: &[Value], c: P, r: f64| {
            let mut a: Vec<f64> = l.iter().flat_map(mm).map(|q| (q[1] - c[1]).atan2(q[0] - c[0])).collect();
            a.sort_by(f64::total_cmp);
            let down = -std::f64::consts::FRAC_PI_2;
            let (hi, lo) = (a.iter().copied().find(|v| *v > down).unwrap(), a.iter().rev().copied().find(|v| *v < down).unwrap_or(a[a.len() - 1] - std::f64::consts::TAU));
            (hi - lo) * r
        };
        let mut l = t.clone();
        l.push(ring("c", 40.0));
        let all = every(&l);
        bend(&mut l, &all, &mut seed, |f| (f.o.kind, f.o.fit) = ("along".into(), true));
        let h = box_of(&t)[3] - box_of(&t)[1];
        let g = gap(&l[..t.len()], [300.0, 80.0], 40.0);
        assert!(g > 0.3 * h && g < 0.7 * h, "{g} {h}");
        // wieder geöffnet passt alles, und die Größe des Rahmens wächst nicht mit
        let (init, f) = from_members(&l, 0).unwrap();
        assert_eq!((init.picks.len(), init.skipped), (t.len(), 0));
        let d = run(&init, &f, &trace).unwrap();
        d.lines.iter().zip(&l).for_each(|(a, s)| close(&a.0, &mm(s), 1e-6));
        let mut back = l.clone();
        remove(&mut back, &mut Sel::new(), &mut seed, &init);
        assert_eq!(box_of(&back[..t.len()]), box_of(&t));
        // Formen ohne Text schließen sich dagegen ganz
        let list = vec![poly("p", &[[0.0, 0.0], [90.0, 0.0], [90.0, 10.0], [0.0, 10.0]], true)];
        for (l, some) in [(&t, true), (&list, false)] {
            let (init, f) = from_selection(l, &every(l), &Opts::default()).unwrap();
            assert_eq!(run(&init, &f, &trace).unwrap().o.seam, some);
        }
    }

    #[test]
    fn guides_are_found_and_can_be_changed() {
        let mut seed = 3;
        let line = |id: &str, y: f64| poly(id, &[[0.0, y], [50.0, y + 10.0], [120.0, y]], false);
        let mut l = text("Ab", &mut seed);
        let n = l.len();
        l.extend([line("a", 0.0), line("b", 60.0)]);
        // eine Linie: daran entlang; zwei: dazwischen
        let one: Sel = (0..n + 1).collect();
        assert_eq!(from_selection(&l, &one, &Opts::default()).unwrap().1.o.kind, "along");
        // nur der Text: die zweite Form fehlt noch, bis dahin ist er gerade zu sehen
        let (init, mut f) = from_selection(&l, &(0..n).collect(), &Opts::default()).unwrap();
        for (kind, why) in [("fill", "wp.needShape"), ("along", "wp.needLine")] {
            f.o.kind = kind.into();
            assert_eq!(run(&init, &f, &trace), Err(Stop::Why(why)));
            let d = straight(&init, &f, &trace).unwrap();
            assert_eq!(d.text.as_ref().map(|t| t.text.as_str()), Some("Ab"));
            let (a, b) = (box_of(&l[..n]), warpgeo::frame(d.lines.iter().flat_map(|l| &l.0)).unwrap());
            assert!((0..4).all(|k| (a[k] - b[k]).abs() < 0.02), "{a:?} {b:?}");
        }
        let (init, mut f) = from_selection(&l, &every(&l), &Opts::default()).unwrap();
        assert_eq!((init.choices("along"), init.choices("fill"), init.choices("arc")), (2, 1, 0));
        f.o = Opts { kind: "fill".into(), margin: 0.0, ..Opts::default() };
        let d = run(&init, &f, &trace).unwrap();
        assert_eq!((d.lines.len(), d.guide_lines.len(), d.is_area()), (n, 2, false));
        // ohne zweite Form biegt sich alles Gewählte
        f.o.kind = "arch".into();
        assert_eq!(run(&init, &f, &trace).unwrap().lines.len(), n + 2);
        // die Linie danach löschen
        let mut m = l.clone();
        bend(&mut m, &one, &mut seed, |f| f.del = true);
        assert_eq!(m.iter().filter(|s| s.get("warp").is_none()).map(|s| s["id"].clone()).collect::<Vec<_>>(), vec![json!("b")]);
        // schon verbogen und verschoben, dann mit der anderen Linie zusammen gewählt: die gilt jetzt, genau dort, wo sie liegt
        m.iter_mut().take(n).for_each(|s| shapes::translate_shape(s, 500.0, 500.0));
        let all = every(&m);
        let d = bend(&mut m, &all, &mut seed, |_| ());
        assert_eq!(d.guide_ids, vec![json!("b")]);
        assert!(box_of(&m[..n])[1] > 55.0 && box_of(&m[..n])[3] < 100.0, "{:?}", box_of(&m[..n]));
        // eine Form bei offenem Fenster anklicken
        let (mut init, mut f) = from_members(&m, 0).unwrap();
        m.push(ring("c", 40.0));
        let k = m.len() - 1;
        assert!(!init.offer(&m, &Sel::from([0])) && init.offer(&m, &Sel::from([k])) && !init.offer(&m, &Sel::from([k])));
        f.o.kind = "fill".into();
        let d = run(&init, &f, &trace).unwrap();
        assert!(d.is_area() && d.lines.iter().flat_map(|l| &l.0).all(|q| (q[0] - 300.0).hypot(q[1] - 80.0) < 40.1));
        // verschoben bei offenem Fenster: neu gelesen, die angeklickte Form bleibt
        assert!(!init.sync(&m));
        m.iter_mut().take(n).for_each(|s| shapes::translate_shape(s, 5.0, 0.0));
        assert!(init.sync(&m) && !init.sync(&m) && init.choices("fill") == 1 && init.bent());
    }

    #[test]
    fn hand_made_changes_are_not_lost() {
        let mut seed = 4;
        let mut l = text("Hi", &mut seed);
        let all = every(&l);
        bend(&mut l, &all, &mut seed, |f| f.o.kind = "arch".into());
        l[1]["points"][3]["x"] = json!(num(&l[1]["points"][3], "x") + 4.0);
        // der geänderte Teil allein gilt als normale Form, die anderen lassen sich weiter ändern
        assert!(from_members(&l, 1).is_none());
        let (init, _) = from_members(&l, 0).unwrap();
        assert_eq!((init.picks.len(), init.skipped), (l.len() - 1, 1));
        // allein mit dem Befehl: eine neue Verbiegung aus der Form, wie sie jetzt ist
        let one = Sel::from([1]);
        let (init, f) = from_selection(&l, &one, &Opts::default()).unwrap();
        assert!(!init.bent());
        let (now, mut m) = (l[1].clone(), l.clone());
        apply(&mut m, &mut one.clone(), &mut seed, &init, &f, &run(&init, &f, &trace).unwrap());
        let (init, _) = from_members(&m, 1).unwrap();
        remove(&mut m, &mut one.clone(), &mut seed, &init);
        assert_eq!((&m[1]["points"], &m[1]["warp"]["src"]), (&now["points"], &now["warp"]["src"]));
        // Bearbeiten nimmt das Merkmal mit weg
        assert!(crate::editcmd::as_polyline(&l[0], &[Pt { x: 0.0, y: 0.0 }, Pt { x: 9.0, y: 0.0 }], false, &mut seed).get("warp").is_none());
    }

    /// Text und seine Kopie zusammen ausgewählt: kein Feld für den Wortlaut (es würde die Kopie löschen)
    #[test]
    fn a_text_with_its_copy_keeps_both() {
        let mut seed = 6;
        let mut l = text("Ab", &mut seed);
        let all = every(&l);
        bend(&mut l, &all, &mut seed, |f| (f.o.kind, f.o.arch) = ("arch".into(), 60.0));
        let wording = |l: &[Value]| {
            let (init, f) = from_selection(l, &every(l), &Opts::default()).unwrap();
            (init.picks.len(), run(&init, &f, &trace).unwrap().text)
        };
        assert_eq!(wording(&l).1.map(|t| t.text), Some("Ab".to_string()));
        let c = crate::editcmd::make_copies(&l, &mut seed);
        let n = l.len();
        l.extend(c.into_iter().map(|mut s| {
            s["groupId"] = l[0]["groupId"].clone();
            s
        }).collect::<Vec<_>>());
        assert!(matches!(wording(&l), (k, None) if k == 2 * n));
    }

    #[test]
    fn copies_drills_and_other_shapes() {
        let mut seed = 6;
        let mut hole = ring("d", 2.0);
        hole["millingMode"] = "drill".into();
        let mut l = vec![json!({ "id": "r", "type": "rect", "x": 0.0, "y": 0.0, "w": 100.0 * MM_TO_PX, "h": 20.0 * MM_TO_PX, "tabMode": "manual", "tabPts": [0.5], "gen": { "id": "g" } }), hole];
        shapes::translate_shape(&mut l[1], (10.0 - 300.0) * MM_TO_PX, (15.0 - 80.0) * MM_TO_PX);
        let all = every(&l);
        bend(&mut l, &all, &mut seed, |f| (f.o.kind, f.o.arch) = ("arch".into(), 100.0));
        // Bohrung bleibt rund und wandert mit; das Rechteck wird ein Linienzug ohne alte Stege und Generator
        assert_eq!((ty(&l[1]), num(&l[1], "w")), ("circle", 2.0 * MM_TO_PX));
        assert!((centre(&l[1])[1] - (15.0 + 0.75 * 20.0 * 4.0 * 0.1 * 0.9)).abs() < 1e-6, "{:?}", centre(&l[1]));
        assert_eq!((ty(&l[0]), &l[0]["tabMode"], l[0].get("tabPts"), l[0].get("gen")), ("polyline", &json!("auto"), None, None));
        assert!(group(&l[0]).unwrap().starts_with("warp-") && l[0]["groupId"] == l[1]["groupId"]);
        // eine Kopie ist für sich änderbar und mischt sich nicht ins Original
        let mut c = crate::editcmd::make_copies(&l, &mut seed);
        c.iter_mut().for_each(|s| shapes::translate_shape(s, 0.0, 400.0));
        l.extend(c);
        let (init, _) = from_members(&l, 2).unwrap();
        assert_eq!((init.picks.len(), init.skipped), (2, 0));
        let was = l[..2].to_vec();
        remove(&mut l, &mut Sel::new(), &mut seed, &init);
        assert_eq!(l[..2], was);
        assert_eq!((ty(&l[2]), ty(&l[3]), l[2].get("groupId")), ("rect", "circle", None));
        assert!((centre(&l[3])[1] - 15.0 - 400.0 / MM_TO_PX).abs() < 1e-6);
        // nichts und Bilder
        assert_eq!(from_selection(&l, &Sel::new(), &Opts::default()).unwrap_err().key, "wp.select");
        let img = vec![json!({ "id": "i", "type": "image", "x": 0, "y": 0, "w": 9, "h": 9 })];
        assert_eq!(from_selection(&img, &every(&img), &Opts::default()).unwrap_err().key, "wp.noImage");
    }

    #[test]
    fn a_long_text_is_quick_enough_for_the_sliders() {
        let mut seed = 7;
        let l = text("Franz jagt im komplett verwahrlosten Taxi quer durch Bayern\nThe quick brown fox jumps over the lazy dog", &mut seed);
        let (init, f) = from_selection(&l, &every(&l), &Opts::default()).unwrap();
        let t = std::time::Instant::now();
        let d = run(&init, &f, &trace).unwrap();
        let ms = t.elapsed().as_millis();
        println!("{} Teile, {} Punkte, {ms} ms", d.lines.len(), d.lines.iter().map(|l| l.0.len()).sum::<usize>());
        assert!(ms < 1000, "{ms} ms");
    }
}
