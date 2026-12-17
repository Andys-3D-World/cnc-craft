//! TEXT IN EINE FORM GIESSEN – ein Text füllt Reihe für Reihe eine geschlossene Form (Herz, Kreis, Buchstabe, Tier …).
//! Idee aus dem Vergleich mit CncCraft, eigene Rechnung:
//! - Die Form sind alle gewählten geschlossenen Linien zusammen (Gerade/Ungerade: innere Linien sind Löcher).
//! - Je Reihe wird der freie Platz bestimmt: ein Streifen so hoch wie der höchste und tiefste Buchstabe des Textes. Alles,
//!   was eine Kante (plus Rand) in diesem Streifen berührt, ist gesperrt; was übrig bleibt und innen liegt, ist frei. Ein
//!   Wort kann deshalb nie über den Rand ragen. In einer Reihe darf es mehrere freie Stücke geben (oben beim Herz).
//! - Wörter kommen der Reihe nach in die Stücke; gerechnet wird mit Maßen bei 1 mm Buchstabenhöhe, die Umrisse entstehen
//!   erst zum Schluss in der echten Größe.
//! - „So groß wie möglich“ sucht die größte Höhe, bei der alle Wörter Platz haben. „Wiederholen“ füllt bei fester Höhe alles.
//! Fertig ist es eine Textgruppe wie „Text auf Pfad“: an der ersten Form steht `textPath` mit `fill` (Form und Einstellungen)
//! und drei Merkpunkten in `pts`. Die wandern beim Verschieben, Drehen und Strecken mit (shapes.rs), daraus kommt beim
//! Doppelklick die Lage der Form zurück.
use crate::edit::{new_id, polyline};
use crate::editcmd::{picked, ty, Msg, Sel};
use crate::editcmd2::text_defaults;
use crate::fontlib::{self, Fail, Src};
use crate::project::MM_TO_PX;
use crate::shapes::{self, truthy, Pt};
use crate::textshape::{self, FontSrc, TextParams, Word};
use serde_json::{json, Map, Value};

/// kleinste Buchstabenhöhe (mm), bis zu der „so groß wie möglich“ sucht
pub const MIN_H: f64 = 0.5;
/// so viele Buchstaben setzt „Wiederholen“ höchstens
const MAX_LETTERS: usize = 8000;
/// Feinheit der Reihen: so viele mögliche Anfänge je Zeilenabstand
const SUB: usize = 6;
/// mehr Reihen rechnet es nicht (winziger Text in riesiger Form)
const MAX_ROWS: usize = 20_000;
/// kleinste Lücke zwischen Wörtern (Anteil der Buchstabenhöhe)
const GAP: f64 = 0.5;
/// Maße der Wörter werden bei dieser Höhe genommen (mm) und umgerechnet
const REF_H: f64 = 20.0;

type Ring = Vec<[f64; 2]>;

/// Felder des Fensters, die nicht zum Text gehören
#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    /// so groß wie möglich (sonst gilt die eingetragene Höhe)
    pub auto: bool,
    /// Text wiederholen, bis die Form voll ist (nur bei fester Höhe)
    pub repeat: bool,
    /// Rand zur Form (mm)
    pub margin: f64,
    /// Zeilenabstand in % der Buchstabenhöhe
    pub spacing: f64,
    /// "fill" (Reihen bis zum Rand) | "center" | "left" | "right"
    pub align: String,
}

impl Default for Opts {
    fn default() -> Self {
        Opts { auto: true, repeat: false, margin: 2.0, spacing: 150.0, align: "fill".into() }
    }
}

pub const ALIGNS: [&str; 4] = ["fill", "center", "left", "right"];

/// alle Felder
#[derive(Clone, Debug, PartialEq)]
pub struct Fields {
    pub text: TextParams,
    pub o: Opts,
    /// die Form danach löschen
    pub del: bool,
}

/// Ausgangslage: die Form (mm) und was ersetzt wird
#[derive(Clone, Debug, PartialEq)]
pub struct Init {
    pub rings: Vec<Ring>,
    /// Formen des alten Textes (Kennungen)
    pub old: Vec<Value>,
    /// die gewählten Formen (beim Wiederöffnen keine)
    pub outline: Vec<Value>,
}

/// Wort an seinem Platz: Nummer in der Wortliste, linke Kante und Grundlinie (mm)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Put {
    pub word: usize,
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Done {
    /// Linien in mm, geschlossen?
    pub loops: Vec<(Ring, bool)>,
    /// Buchstabenhöhe (mm)
    pub height: f64,
    pub rows: usize,
    pub words: usize,
    /// Wörter ohne Platz
    pub left: usize,
    /// bei MAX_LETTERS aufgehört
    pub capped: bool,
    /// Ersatzschrift genommen
    pub missing: bool,
}

// ------------------------------------------------------------------ freier Platz

struct Area {
    rings: Vec<Ring>,
    lo: [f64; 2],
    hi: [f64; 2],
}

impl Area {
    fn new(rings: &[Ring]) -> Option<Area> {
        let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for q in rings.iter().flatten() {
            for k in 0..2 {
                lo[k] = lo[k].min(q[k]);
                hi[k] = hi[k].max(q[k]);
            }
        }
        let ok = (0..2).all(|k| lo[k].is_finite() && hi[k].is_finite() && hi[k] - lo[k] > 1e-6);
        ok.then(|| Area { rings: rings.to_vec(), lo, hi })
    }

    fn edges(&self) -> impl Iterator<Item = ([f64; 2], [f64; 2])> + '_ {
        self.rings.iter().flat_map(|r| (0..r.len()).map(move |i| (r[i], r[(i + 1) % r.len()])))
    }

    fn inside(&self, x: f64, y: f64) -> bool {
        self.edges().filter(|(a, b)| (a[1] > y) != (b[1] > y) && x < (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]) + a[0]).count() % 2 == 1
    }

    /// Inhalt ohne Löcher (nur zum Schätzen der größten Höhe): Summe der Streifen
    fn size(&self) -> f64 {
        let n = 64;
        let d = (self.hi[1] - self.lo[1]) / n as f64;
        (0..n)
            .map(|i| {
                let y = self.lo[1] + (i as f64 + 0.5) * d;
                let mut x: Vec<f64> = self.edges().filter(|(a, b)| (a[1] > y) != (b[1] > y)).map(|(a, b)| (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]) + a[0]).collect();
                x.sort_by(f64::total_cmp);
                x.chunks_exact(2).map(|c| c[1] - c[0]).sum::<f64>() * d
            })
            .sum()
    }

    /// freie Stücke (x von, bis) im Streifen y0..y1 mit Rand `m`
    fn free(&self, y0: f64, y1: f64, m: f64) -> Vec<(f64, f64)> {
        let (a0, a1) = (y0 - m, y1 + m);
        let mut shut: Vec<(f64, f64)> = Vec::new();
        for (a, b) in self.edges() {
            let (p, q) = if a[1] <= b[1] { (a, b) } else { (b, a) };
            if q[1] <= a0 || p[1] >= a1 {
                continue;
            }
            let at = |y: f64| if q[1] - p[1] < 1e-12 { None } else { Some(p[0] + (q[0] - p[0]) * (y - p[1]) / (q[1] - p[1])) };
            let xa = if p[1] < a0 { at(a0).unwrap_or(p[0]) } else { p[0] };
            let xb = if q[1] > a1 { at(a1).unwrap_or(q[0]) } else { q[0] };
            shut.push((xa.min(xb) - m, xa.max(xb) + m));
        }
        shut.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut out = Vec::new();
        let Some(&(_, mut end)) = shut.first() else { return out };
        let mid = (y0 + y1) / 2.0;
        for &(s, e) in &shut[1..] {
            if s > end + 1e-9 && self.inside((s + end) / 2.0, mid) {
                out.push((end, s));
            }
            end = end.max(e);
        }
        out
    }
}

// ------------------------------------------------------------------ Wörter setzen

/// Wort in der Reihenfolge des Textes; `brk` = danach neue Zeile
#[derive(Clone, Copy, Debug, PartialEq)]
struct Item {
    word: usize,
    brk: bool,
}

/// Text in Wörter zerlegen: verschiedene Wörter und die Reihenfolge. Leere Zeilen zählen nicht
fn split(text: &str) -> (Vec<String>, Vec<Item>) {
    let (mut words, mut items): (Vec<String>, Vec<Item>) = (Vec::new(), Vec::new());
    for line in text.lines() {
        for w in line.split_whitespace() {
            let word = words.iter().position(|x| x == w).unwrap_or_else(|| {
                words.push(w.to_string());
                words.len() - 1
            });
            items.push(Item { word, brk: false });
        }
        if let Some(l) = items.last_mut() {
            l.brk = true;
        }
    }
    (words, items)
}

/// Maße bei 1 mm Buchstabenhöhe
struct Size {
    w: Vec<f64>,
    letters: Vec<usize>,
    /// tiefster und höchster Punkt aller Wörter zur Grundlinie
    lo: f64,
    hi: f64,
}

impl Size {
    fn of(words: &[String], drawn: &[Word]) -> Size {
        let f = |k: fn(&Word) -> f64, start: f64, g: fn(f64, f64) -> f64| drawn.iter().filter(|w| !w.loops.is_empty()).map(k).fold(start, g) / REF_H;
        let (lo, hi) = (f(|w| w.lo, f64::INFINITY, f64::min), f(|w| w.hi, f64::NEG_INFINITY, f64::max));
        let (lo, hi) = if lo < hi { (lo, hi) } else { (0.0, 1.0) };
        Size { w: drawn.iter().map(|w| w.width / REF_H).collect(), letters: words.iter().map(|w| w.chars().count()).collect(), lo, hi }
    }
}

struct Laid {
    puts: Vec<Put>,
    /// belegte Reihen (Nummer der feinen Reihen)
    first: usize,
    last: usize,
    rows: usize,
    left: usize,
    capped: bool,
}

/// Alle feinen Reihen einer Höhe: freier Platz und Grundlinie
struct Rows {
    free: Vec<Vec<(f64, f64)>>,
    base: Vec<f64>,
}

fn rows(a: &Area, s: &Size, h: f64, o: &Opts) -> Rows {
    let step = h * o.spacing.max(20.0) / 100.0 / SUB as f64;
    let top = a.hi[1] - o.margin - s.hi * h;
    let end = a.lo[1] + o.margin - s.lo * h;
    let n = if top < end { 0 } else { (((top - end) / step + 1e-9).floor() as usize + 1).min(MAX_ROWS) };
    let base: Vec<f64> = (0..n).map(|j| top - j as f64 * step).collect();
    Rows { free: base.iter().map(|y| a.free(y + s.lo * h, y + s.hi * h, o.margin)).collect(), base }
}

/// ab der feinen Reihe `start` setzen
fn place(r: &Rows, s: &Size, items: &[Item], h: f64, o: &Opts, start: usize) -> Laid {
    let gap = GAP * h;
    let repeat = o.repeat && !o.auto;
    let mut out = Laid { puts: Vec::new(), first: usize::MAX, last: 0, rows: 0, left: 0, capped: false };
    let (mut next, mut letters) = (0usize, 0usize);
    let mut j = start;
    'rows: while j < r.free.len() {
        let mut used = false;
        for &(x0, x1) in &r.free[j] {
            let room = x1 - x0;
            let mut seg: Vec<usize> = Vec::new();
            let mut sum = 0.0;
            let mut brk = false;
            loop {
                if next >= items.len() {
                    if !repeat {
                        break;
                    }
                    next = 0;
                }
                let need = |i: Item| s.w[i.word] * h + if seg.is_empty() { 0.0 } else { gap };
                let mut pick = next;
                if sum + need(items[pick]) > room + 1e-9 {
                    // beim Wiederholen darf in ein leeres Stück das nächste Wort, das hineinpasst
                    if !(repeat && seg.is_empty()) {
                        break;
                    }
                    let Some(k) = (1..items.len()).map(|k| (next + k) % items.len()).find(|&k| need(items[k]) <= room + 1e-9) else { break };
                    pick = k;
                }
                let it = items[pick];
                sum += need(it);
                seg.push(it.word);
                letters += s.letters[it.word];
                next = pick + 1;
                if letters >= MAX_LETTERS {
                    out.capped = true;
                    break;
                }
                if it.brk && !repeat {
                    brk = true;
                    break;
                }
            }
            if !seg.is_empty() {
                used = true;
                let slack = (room - sum).max(0.0);
                // letzte Zeile und Zeilen vor einem Umbruch nicht auseinanderziehen
                let full = o.align == "fill" && seg.len() > 1 && !brk && (repeat || next < items.len());
                let g = if full { gap + slack / (seg.len() - 1) as f64 } else { gap };
                let mut x = x0
                    + match o.align.as_str() {
                        _ if full => 0.0,
                        "left" => 0.0,
                        "right" => slack,
                        _ => slack / 2.0,
                    };
                for w in seg {
                    out.puts.push(Put { word: w, x, y: r.base[j] });
                    x += s.w[w] * h + g;
                }
            }
            if brk || out.capped {
                break;
            }
        }
        if used {
            out.first = out.first.min(j);
            out.last = j;
            out.rows += 1;
        }
        if out.capped || (!repeat && next >= items.len()) {
            break 'rows;
        }
        j += SUB;
    }
    out.left = if repeat { if out.puts.is_empty() { items.len() } else { 0 } } else { items.len() - next };
    out
}

/// bester Anfang bei dieser Höhe: alles untergebracht und oben/unten gleich viel Luft, sonst möglichst viele Wörter
fn best(r: &Rows, s: &Size, items: &[Item], h: f64, o: &Opts) -> Laid {
    let n = r.free.len();
    let mut top: Option<(f64, Laid)> = None;
    for j in 0..n.max(1) {
        let l = place(r, s, items, h, o, j);
        if j >= SUB && l.left > 0 {
            break; // weiter unten wird es nur weniger
        }
        let gone = if o.repeat && !o.auto { -(l.puts.len() as f64) } else { l.left as f64 };
        // Luft oben: bis zur ersten belegten Reihe, unten: von der letzten bis zum Ende
        let uneven = if l.puts.is_empty() { 1.0 } else { (l.first as f64 - (n - 1 - l.last) as f64).abs() / n as f64 };
        let score = gone + uneven * 0.5;
        if top.as_ref().is_none_or(|(b, _)| score < *b - 1e-12) {
            top = Some((score, l));
        }
        if o.repeat && !o.auto && j + 1 >= SUB {
            break;
        }
    }
    top.map(|t| t.1).unwrap_or(Laid { puts: Vec::new(), first: 0, last: 0, rows: 0, left: items.len(), capped: false })
}

/// größte Höhe, bei der alle Wörter Platz haben (None = auch bei MIN_H nicht)
fn biggest(a: &Area, s: &Size, items: &[Item], o: &Opts) -> Option<f64> {
    let fits = |h: f64| {
        let r = rows(a, s, h, o);
        (0..SUB.min(r.free.len())).any(|j| place(&r, s, items, h, o, j).left == 0)
    };
    let ink = s.hi - s.lo;
    let wide: f64 = items.iter().map(|i| s.w[i.word]).sum();
    let most = items.iter().map(|i| s.w[i.word]).fold(0.0, f64::max);
    let mut h = (a.hi[1] - a.lo[1]) / ink;
    if most > 0.0 {
        h = h.min((a.hi[0] - a.lo[0]) / most).min((a.size() / (wide * ink.min(o.spacing / 100.0))).sqrt());
    }
    let mut hit = None;
    while h > MIN_H {
        if fits(h) {
            hit = Some(h);
            break;
        }
        h /= 1.02;
    }
    let Some(mut ok) = hit else { return fits(MIN_H).then_some(MIN_H) };
    let mut bad = ok * 1.02;
    for _ in 0..6 {
        let m = (ok + bad) / 2.0;
        if fits(m) {
            ok = m;
        } else {
            bad = m;
        }
    }
    // glatter Wert nach unten; passt der zufällig nicht, der genaue
    let flat = (ok * 100.0).floor() / 100.0;
    Some(if flat >= MIN_H && fits(flat) { flat } else { ok })
}

/// Wörter zeichnen: Schrift suchen und Umrisse bei dieser Höhe. true = Ersatzschrift
fn draw(words: &[String], p: &TextParams, h: f64, wait: bool) -> Result<(Vec<Word>, bool), Fail> {
    let got = fontlib::resolve(&p.font, p.bold, p.italic, wait)?;
    let p = TextParams { height_mm: h, ..p.clone() };
    let list = match &got.src {
        Src::SingleLine => textshape::words(FontSrc::SingleLine, &p, words),
        Src::Bytes(b) => textshape::words(FontSrc::Bytes(b), &p, words),
    };
    Ok((list.map_err(Fail::Load)?, got.missing))
}

/// Text in die Form setzen. `wait` = auf die Liste der Systemschriften warten
pub fn run(rings: &[Ring], f: &Fields, wait: bool) -> Result<Done, Fail> {
    let (words, items) = split(&f.text.text);
    let Some(a) = Area::new(rings).filter(|_| !items.is_empty()) else { return Ok(Done::default()) };
    let o = Opts { margin: f.o.margin.max(0.0), ..f.o.clone() };
    let (drawn, missing) = draw(&words, &f.text, REF_H, wait)?;
    let s = Size::of(&words, &drawn);
    let h = if o.auto { biggest(&a, &s, &items, &o).unwrap_or(MIN_H) } else { f.text.height_mm.max(MIN_H) };
    let l = best(&rows(&a, &s, h, &o), &s, &items, h, &o);
    let (drawn, _) = draw(&words, &f.text, h, wait)?;
    let mut loops = Vec::new();
    for p in &l.puts {
        for (r, closed) in &drawn[p.word].loops {
            loops.push((r.iter().map(|q| [q[0] + p.x, q[1] + p.y]).collect(), *closed));
        }
    }
    Ok(Done { loops, height: h, rows: l.rows, words: l.puts.len(), left: l.left, capped: l.capped, missing })
}

/// Hinweis im Fenster; true = Warnung
pub fn info(d: &Done, font: &str) -> (Msg, bool) {
    if d.missing {
        return (Msg::new("text.fontMissing").var("font", font.to_string()).var("fallback", textshape::FALLBACK_FONT.into()), true);
    }
    if d.loops.is_empty() && d.left == 0 {
        return (Msg::new("topath.empty"), true);
    }
    let h = crate::jsmath::to_fixed(d.height, 2);
    if d.left > 0 {
        return (Msg::new("tf.left").var("n", d.left.to_string()).var("h", h), true);
    }
    let m = Msg::new(if d.capped { "tf.capped" } else { "tf.info" });
    (m.var("h", h).var("rows", d.rows.to_string()).var("words", d.words.to_string()), d.capped)
}

// ------------------------------------------------------------------ Auswahl, Wiederöffnen, Einfügen

fn px(r: &Ring) -> Value {
    Value::Array(r.iter().map(|q| json!([q[0] * MM_TO_PX, q[1] * MM_TO_PX])).collect())
}

/// Einstellungen eines Textes, der schon in einer Form steht
fn opts_of(fill: &Value) -> Opts {
    let d = Opts::default();
    let n = |k: &str, v: f64| fill[k].as_f64().filter(|x| x.is_finite() && *x >= 0.0).unwrap_or(v);
    Opts {
        auto: fill["auto"].as_bool().unwrap_or(d.auto),
        repeat: fill["repeat"].as_bool().unwrap_or(d.repeat),
        margin: n("margin", d.margin),
        spacing: n("spacing", d.spacing).clamp(50.0, 1000.0),
        align: fill["align"].as_str().filter(|a| ALIGNS.contains(a)).unwrap_or("fill").to_string(),
    }
}

fn params(t: Option<&Value>) -> TextParams {
    TextParams::from_json(t.unwrap_or(&text_defaults()))
}

/// Aus der Auswahl: geschlossene Formen und dazu höchstens Texte. Nur ein schon gegossener Text: den wieder öffnen
pub fn from_selection(shapes: &[Value], sel: &Sel, o: &Opts) -> Result<(Init, Fields), Msg> {
    let list = picked(shapes, sel);
    let is_text = |s: &&Value| truthy(s.get("textData"));
    let texts: Vec<&Value> = list.iter().filter(is_text).collect();
    let mut rings = Vec::new();
    let mut outline = Vec::new();
    for s in list.iter().filter(|s| !is_text(s)) {
        if ty(s) == "image" || truthy(s.get("foldLine")) || !shapes::is_closed_shape(s) {
            return Err(Msg::new("tf.select"));
        }
        rings.extend(shapes::shape_to_paths(s).into_iter().filter(|p| p.closed && p.pts.len() >= 3).map(|p| p.pts.iter().map(|q| [q.x / MM_TO_PX, q.y / MM_TO_PX]).collect()));
        outline.push(s["id"].clone());
    }
    if outline.is_empty() {
        if let Some(r) = sel.iter().find_map(|&i| from_members(shapes, i)) {
            return Ok(r);
        }
    }
    if rings.is_empty() {
        return Err(Msg::new("tf.select"));
    }
    let text = params(texts.first().and_then(|t| t.get("textData")));
    let init = Init { rings, old: texts.iter().map(|s| s["id"].clone()).collect(), outline };
    Ok((init, Fields { text, o: o.clone(), del: false }))
}

/// Doppelklick: die Gruppe von `i` wieder öffnen. None = kein Text in einer Form
pub fn from_members(shapes: &[Value], i: usize) -> Option<(Init, Fields)> {
    let s = shapes.get(i)?;
    let gid = s.get("groupId").and_then(|g| g.as_str()).filter(|g| !g.is_empty());
    let members: Vec<&Value> = match gid {
        Some(g) => shapes.iter().filter(|x| x.get("groupId").and_then(|v| v.as_str()) == Some(g)).collect(),
        None => vec![s],
    };
    let carrier = members.iter().find(|m| m.get("textPath").and_then(|t| t.get("fill")).is_some_and(|f| f.is_object()))?;
    let (tp, fill) = (&carrier["textPath"], &carrier["textPath"]["fill"]);
    // drei Merkpunkte vorher (ref) und jetzt (pts): die Bewegung dazwischen auf die Form anwenden
    let now: Vec<[f64; 2]> = tp["pts"].as_array()?.iter().map(|q| [shapes::num(q, "x"), shapes::num(q, "y")]).collect();
    let was: Vec<[f64; 2]> = serde_json::from_value(fill["ref"].clone()).ok()?;
    let (&[a, b, c], &[p, q, r]) = (was.as_slice(), now.as_slice()) else { return None };
    let det = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
    if !(det.abs() > 1e-9) {
        return None;
    }
    let old: Vec<Ring> = serde_json::from_value(fill["rings"].clone()).ok()?;
    let go = |w: &[f64; 2]| {
        let (x, y) = (w[0] - a[0], w[1] - a[1]);
        let u = (x * (c[1] - a[1]) - y * (c[0] - a[0])) / det;
        let v = (y * (b[0] - a[0]) - x * (b[1] - a[1])) / det;
        [0, 1].map(|k| (p[k] + u * (q[k] - p[k]) + v * (r[k] - p[k])) / MM_TO_PX)
    };
    let rings = old.iter().map(|l| l.iter().map(go).collect()).collect();
    let init = Init { rings, old: members.iter().map(|m| m["id"].clone()).collect(), outline: Vec::new() };
    Some((init, Fields { text: params(carrier.get("textData")), o: opts_of(fill), del: false }))
}

/// Was vom alten Text bleibt (Werkzeug, Ebene, Tiefe). Von der Form selbst nichts: die wird oft durchgeschnitten
const KEEP: [&str; 5] = ["toolId", "laserLayerId", "plasmaCutId", "millingDepth", "source"];

/// Einfügen: alter Text (und auf Wunsch die Form) weg, die neuen Linien hinten an, ausgewählt. Err = nichts zu setzen
pub fn apply(shapes: &mut Vec<Value>, sel: &mut Sel, seed: &mut u64, init: &Init, f: &Fields, d: &Done) -> Result<Vec<Msg>, Msg> {
    let Some(a) = Area::new(&init.rings).filter(|_| !d.loops.is_empty()) else { return Err(Msg::new("topath.empty")) };
    let first = init.old.first().and_then(|id| shapes.iter().find(|s| s["id"] == *id)).cloned().unwrap_or(Value::Null);
    let mode = first.get("millingMode").and_then(|m| m.as_str()).filter(|m| !m.is_empty()).unwrap_or("on-line").to_string();
    let text = TextParams { height_mm: if f.o.auto { d.height } else { f.text.height_mm }, ..f.text.clone() };
    let mut extra: Map<String, Value> = KEEP.iter().filter_map(|k| first.get(*k).map(|v| (k.to_string(), v.clone()))).collect();
    extra.insert("groupId".into(), format!("text-{}", new_id(seed)).into());
    extra.insert("textData".into(), text.to_json());
    let mut made: Vec<Value> = d
        .loops
        .iter()
        .map(|(l, closed)| {
            let pts: Vec<Pt> = l.iter().map(|q| Pt { x: q[0] * MM_TO_PX, y: q[1] * MM_TO_PX }).collect();
            let mut s = polyline(seed, &pts, *closed, &mode);
            if let Some(m) = s.as_object_mut() {
                m.extend(extra.clone());
            }
            s
        })
        .collect();
    let marks: Ring = vec![a.lo, [a.hi[0], a.lo[1]], [a.lo[0], a.hi[1]]];
    let o = &f.o;
    made[0]["textPath"] = json!({
        "pts": marks.iter().map(|q| json!({ "x": q[0] * MM_TO_PX, "y": q[1] * MM_TO_PX })).collect::<Vec<_>>(),
        "fill": { "ref": px(&marks), "rings": init.rings.iter().map(px).collect::<Vec<_>>(), "auto": o.auto, "repeat": o.repeat,
                  "margin": o.margin, "spacing": o.spacing, "align": o.align },
    });
    shapes.retain(|s| !init.old.contains(&s["id"]) && !(f.del && init.outline.contains(&s["id"])));
    let start = shapes.len();
    shapes.extend(made);
    *sel = (start..shapes.len()).collect();
    Ok(vec![Msg::new("tf.done")])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Ring {
        vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]]
    }
    fn circle(r: f64) -> Ring {
        (0..180).map(|i| (i as f64).to_radians() * 2.0).map(|t| [r * t.cos(), r * t.sin()]).collect()
    }
    fn heart(k: f64) -> Ring {
        (0..240)
            .map(|i| i as f64 / 240.0 * std::f64::consts::TAU)
            .map(|t| [k * 16.0 * t.sin().powi(3), k * (13.0 * t.cos() - 5.0 * (2.0 * t).cos() - 2.0 * (3.0 * t).cos() - (4.0 * t).cos())])
            .collect()
    }
    fn fields(text: &str, o: Opts) -> Fields {
        Fields { text: TextParams { text: text.into(), height_mm: 5.0, ..TextParams::default() }, o, del: false }
    }
    const NAMES: &str = "Anna Paul Emma Jörg Mia Leon Lena Ben Sophie Max";

    /// Abstand eines Punktes zum Rand, außen negativ
    fn room(rings: &[Ring], q: [f64; 2]) -> f64 {
        let a = Area::new(rings).unwrap();
        let d = a
            .edges()
            .map(|(p, r)| {
                let (dx, dy) = (r[0] - p[0], r[1] - p[1]);
                let t = (((q[0] - p[0]) * dx + (q[1] - p[1]) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
                (q[0] - p[0] - t * dx).hypot(q[1] - p[1] - t * dy)
            })
            .fold(f64::INFINITY, f64::min);
        if a.inside(q[0], q[1]) { d } else { -d }
    }
    fn least(rings: &[Ring], d: &Done) -> f64 {
        d.loops.iter().flat_map(|l| &l.0).map(|q| room(rings, *q)).fold(f64::INFINITY, f64::min)
    }

    #[test]
    fn free_room_in_a_row() {
        let a = Area::new(&[rect(0.0, 0.0, 100.0, 50.0)]).unwrap();
        assert_eq!(a.free(20.0, 30.0, 2.0), vec![(2.0, 98.0)]);
        // der Rand gilt auch nach oben und unten
        assert!(a.free(1.0, 10.0, 2.0).is_empty());
        // Loch in der Mitte teilt die Reihe
        let a = Area::new(&[rect(0.0, 0.0, 100.0, 50.0), rect(40.0, 20.0, 20.0, 10.0)]).unwrap();
        assert_eq!(a.free(22.0, 28.0, 1.0), vec![(1.0, 39.0), (61.0, 99.0)]);
        assert_eq!(a.free(2.0, 10.0, 1.0), vec![(1.0, 99.0)]);
    }

    #[test]
    fn words_and_breaks() {
        let (w, i) = split("Anna und\n\nPaul und  Mia\n");
        assert_eq!(w, ["Anna", "und", "Paul", "Mia"]);
        assert_eq!(i.iter().map(|i| (i.word, i.brk)).collect::<Vec<_>>(), [(0, false), (1, true), (2, false), (1, false), (3, true)]);
        assert!(split(" \n ").1.is_empty());
    }

    #[test]
    fn biggest_text_stays_inside_with_the_margin() {
        for ring in [circle(40.0), heart(3.0), rect(0.0, 0.0, 90.0, 60.0)] {
            let rings = [ring];
            let d = run(&rings, &fields(NAMES, Opts::default()), true).unwrap();
            assert_eq!((d.left, d.words), (0, 10));
            assert!(d.height > 4.0, "{}", d.height);
            assert!(least(&rings, &d) > 1.95, "{}", least(&rings, &d));
            // etwas größer passt nicht mehr
            let f = Fields { text: TextParams { text: NAMES.into(), height_mm: d.height * 1.03, ..TextParams::default() }, o: Opts { auto: false, ..Opts::default() }, del: false };
            assert!(run(&rings, &f, true).unwrap().left > 0);
        }
    }

    #[test]
    fn repeats_until_full() {
        let rings = [heart(4.0)];
        let d = run(&rings, &fields("Anna Paul", Opts { auto: false, repeat: true, ..Opts::default() }), true).unwrap();
        assert!(d.words > 40 && d.left == 0 && !d.capped, "{}", d.words);
        assert!((d.height - 5.0).abs() < 1e-9);
        assert!(least(&rings, &d) > 1.95);
        // bei „so groß wie möglich“ wird nicht wiederholt
        assert_eq!(run(&rings, &fields("Anna Paul", Opts { repeat: true, ..Opts::default() }), true).unwrap().words, 2);
        // winzig in einer riesigen Form: es hört auf, statt ewig zu rechnen
        let big = [rect(0.0, 0.0, 2000.0, 2000.0)];
        assert!(run(&big, &fields("Anna Paul", Opts { auto: false, repeat: true, ..Opts::default() }), true).unwrap().capped);
    }

    #[test]
    fn holes_stay_free_and_lines_reach_the_edge() {
        let rings = [rect(0.0, 0.0, 120.0, 80.0), rect(50.0, 30.0, 20.0, 20.0)];
        let d = run(&rings, &fields(NAMES, Opts { auto: false, repeat: true, ..Opts::default() }), true).unwrap();
        assert!(least(&rings, &d) > 1.95);
        let (lo, hi) = d.loops.iter().flat_map(|l| &l.0).fold((f64::INFINITY, 0.0f64), |m, q| (m.0.min(q[0]), m.1.max(q[0])));
        assert!((lo - 2.0).abs() < 0.05 && (hi - 118.0).abs() < 0.05, "{lo} {hi}");
    }

    #[test]
    fn line_breaks_start_a_new_row_in_the_middle() {
        let rings = [rect(0.0, 0.0, 100.0, 100.0)];
        let d = run(&rings, &fields("Anna\nund Paul", Opts { auto: false, ..Opts::default() }), true).unwrap();
        assert_eq!((d.rows, d.words, d.left), (2, 3, 0));
        let (x0, x1, y0, y1) = d.loops.iter().flat_map(|l| &l.0).fold((1e9f64, 0.0f64, 1e9f64, 0.0f64), |m, q| (m.0.min(q[0]), m.1.max(q[0]), m.2.min(q[1]), m.3.max(q[1])));
        assert!(((x0 + x1) / 2.0 - 50.0).abs() < 0.1 && ((y0 + y1) / 2.0 - 50.0).abs() < 2.0, "{x0} {x1} {y0} {y1}");
    }

    #[test]
    fn too_much_text_says_how_much_is_left() {
        let d = run(&[rect(0.0, 0.0, 30.0, 12.0)], &fields(NAMES, Opts { auto: false, ..Opts::default() }), true).unwrap();
        assert!(d.left > 0 && d.left < 10);
        let (m, warn) = info(&d, "");
        assert!(warn && m.key == "tf.left");
        assert_eq!(run(&[], &fields("A", Opts::default()), true).unwrap(), Done::default());
        assert_eq!(run(&[circle(10.0)], &fields("  ", Opts::default()), true).unwrap(), Done::default());
    }

    #[test]
    fn single_line_font_works_too() {
        let rings = [circle(30.0)];
        let mut f = fields(NAMES, Opts::default());
        f.text.font = textshape::SINGLE_LINE_FONT.into();
        let d = run(&rings, &f, true).unwrap();
        assert_eq!(d.left, 0);
        assert!(d.loops.iter().any(|l| !l.1) && least(&rings, &d) > 1.95);
    }

    #[test]
    fn opens_again_after_moving_and_turning() {
        let mut seed = 5;
        let ring: Vec<Pt> = heart(3.0).iter().map(|q| Pt { x: (q[0] + 100.0) * MM_TO_PX, y: (q[1] + 100.0) * MM_TO_PX }).collect();
        let mut shapes = vec![polyline(&mut seed, &ring, true, "outside")];
        shapes[0]["millingDepth"] = json!(-18.0);
        let mut sel: Sel = [0].into();
        let (init, mut f) = from_selection(&shapes, &sel, &Opts::default()).unwrap();
        f.text.text = NAMES.into();
        let d = run(&init.rings, &f, true).unwrap();
        apply(&mut shapes, &mut sel, &mut seed, &init, &f, &d).unwrap();
        assert_eq!(shapes.len(), 1 + d.loops.len());
        assert_eq!(sel.len(), d.loops.len());
        assert_ne!(shapes[1]["millingDepth"], json!(-18.0), "die Tiefe der Form gilt nicht für den Text");
        // unverändert wieder geöffnet: gleiches Ergebnis
        let (again, g) = from_members(&shapes, 3).unwrap();
        assert_eq!(again.old.len(), d.loops.len());
        assert_eq!((g.o.clone(), g.text.text.clone()), (f.o.clone(), f.text.text.clone()));
        assert_eq!(run(&again.rings, &g, true).unwrap().height, d.height);
        // um 10 mm geschoben und um 90° gedreht: die gemerkte Form geht mit
        for s in shapes.iter_mut().skip(1) {
            shapes::translate_shape(s, 20.0, 0.0);
            shapes::rotate_shape(s, 0.0, 0.0, std::f64::consts::FRAC_PI_2);
        }
        let (moved, _) = from_members(&shapes, 1).unwrap();
        for (a, b) in init.rings[0].iter().zip(&moved.rings[0]) {
            let turned = [-a[1], a[0] + 10.0];
            let back = [a[1], -(a[0] + 10.0)];
            let near = |t: [f64; 2]| (t[0] - b[0]).hypot(t[1] - b[1]) < 1e-6;
            assert!(near(turned) || near(back), "{a:?} {b:?}");
        }
        // ersetzen statt verdoppeln
        let n = shapes.len();
        apply(&mut shapes, &mut sel, &mut seed, &again, &g, &d).unwrap();
        assert_eq!(shapes.len(), n);
    }

    #[test]
    fn needs_a_closed_shape() {
        let mut seed = 1;
        let open = polyline(&mut seed, &[Pt { x: 0.0, y: 0.0 }, Pt { x: 50.0, y: 0.0 }], false, "on-line");
        assert!(from_selection(&[open], &[0].into(), &Opts::default()).is_err());
        assert!(from_selection(&[], &Sel::new(), &Opts::default()).is_err());
    }
}
