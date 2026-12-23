//! ZUSCHNITTPLAN – Teile einer Liste auf Platten verteilen.
//!
//! Drei Arten: mit der Säge oder der Blechschere (jeder Schnitt geht durch das ganze Stück, das gerade auf dem Tisch liegt)
//! oder frei mit der Fräse. Die Länge einer Platte ist ihre Maserung, bei Blech die Walzrichtung; ein Teil liegt längs, quer
//! oder darf gedreht werden. Kantenband: im Fertigmaß enthalten, vom Zuschnitt wird seine Dicke abgezogen. Die Blechschere
//! nimmt nichts weg, kennt kein Kantenband und schneidet in einem Zug nur so lang, wie sie breit ist.
//!
//! Gesucht wird Platte für Platte: viele feste Reihenfolgen und Regeln (dazu einige gewürfelte, immer gleich gewürfelte)
//! werden ausprobiert, die am besten gefüllte Platte bleibt. Am Ende gewinnt der Plan mit den wenigsten bzw. billigsten
//! neuen Platten, dann der mit dem größten zusammenhängenden Rest. Gleiche Eingabe = gleicher Plan. Alle Maße in mm.
use serde::{Deserialize, Serialize};

/// so viele Teile rechnet das Programm höchstens (zusammen, mit Anzahl)
pub const MAX_ITEMS: u32 = 1000;
pub const MAX_LEN: f64 = 20000.0;
const EPS: f64 = 1e-6;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "lowercase")]
pub enum Grain {
    /// darf gedreht werden
    #[default]
    Any,
    /// Länge des Teils in Richtung der Maserung
    Along,
    /// Breite des Teils in Richtung der Maserung
    Across,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Part {
    pub name: String,
    /// Fertigmaß
    pub l: f64,
    pub w: f64,
    pub n: u32,
    pub grain: Grain,
    /// Kantenband: vorne, hinten (beide so lang wie das Teil), links, rechts
    pub edges: [bool; 4],
}
impl Default for Part {
    fn default() -> Self {
        Part { name: String::new(), l: 600.0, w: 400.0, n: 1, grain: Grain::Any, edges: [false; 4] }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Board {
    pub name: String,
    /// in Richtung der Maserung
    pub l: f64,
    pub w: f64,
    /// vorhandene Stück, 0 = so viele wie nötig
    pub n: u32,
    /// je Stück, 0 = unbekannt
    pub price: f64,
    /// Reststück: liegt schon da, wird zuerst verbraucht und kostet nichts
    pub rest: bool,
}
impl Default for Board {
    fn default() -> Self {
        Board { name: String::new(), l: 2500.0, w: 1250.0, n: 0, price: 0.0, rest: false }
    }
}

/// Womit geschnitten wird
#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "lowercase")]
pub enum Tool {
    /// Fräse, Laser, Plasma: frei
    #[default]
    Router,
    Saw,
    /// Blechschere
    Shear,
}
/// auch der Stand der ersten Fassung (`saw`: ja oder nein); Unbekanntes = Fräse
fn read_tool<'a, D: serde::Deserializer<'a>>(d: D) -> Result<Tool, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(if v == true || v == "saw" { Tool::Saw } else if v == "shear" { Tool::Shear } else { Tool::Router })
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Opts {
    #[serde(alias = "saw", deserialize_with = "read_tool")]
    pub tool: Tool,
    /// Dicke des Sägeblatts
    pub kerf: f64,
    /// Abstand zwischen zwei Teilen auf der Maschine: Fräser und etwas Luft
    pub gap: f64,
    /// Rand, der ringsum wegfällt (Säge und Fräse)
    pub trim: f64,
    /// dasselbe bei der Blechschere: eine Blechtafel hat meist gute Kanten
    pub rim: f64,
    /// längster Schnitt der Blechschere, 0 = beliebig lang
    pub reach: f64,
    /// Dicke des Kantenbands
    pub band: f64,
    /// Zugabe je Kante beim Kantenband
    pub spare: f64,
}
impl Default for Opts {
    fn default() -> Self {
        Opts { tool: Tool::Router, kerf: 3.2, gap: 8.0, trim: 10.0, rim: 0.0, reach: 0.0, band: 1.0, spare: 40.0 }
    }
}

impl Opts {
    /// so viel fällt zwischen zwei Teilen weg
    pub fn cut(&self) -> f64 {
        match self.tool {
            Tool::Router => self.gap.max(0.0),
            Tool::Saw => self.kerf.max(0.0),
            Tool::Shear => 0.0,
        }
    }
    /// jeder Schnitt geht durch das ganze Stück
    pub fn through(&self) -> bool {
        self.tool != Tool::Router
    }
    pub fn shear(&self) -> bool {
        self.tool == Tool::Shear
    }
    /// Rand, der ringsum wegfällt
    pub fn edge(&self) -> f64 {
        if self.shear() { self.rim } else { self.trim }.max(0.0)
    }
    /// so lang darf ein Schnitt höchstens sein
    fn longest(&self) -> f64 {
        if self.shear() && self.reach > 0.0 { self.reach } else { f64::INFINITY }
    }
    /// Kanten mit Kantenband; an Blech kommt keins, die Haken bleiben für später stehen
    pub fn edges(&self, p: &Part) -> [bool; 4] {
        if self.shear() { [false; 4] } else { p.edges }
    }
    /// Zuschnitt eines Teils: Fertigmaß ohne Kantenband
    pub fn cut_size(&self, p: &Part) -> [f64; 2] {
        let (e, b) = (self.edges(p), self.band.max(0.0));
        let both = |a: bool, c: bool| b * (f64::from(u8::from(a)) + f64::from(u8::from(c)));
        [p.l - both(e[2], e[3]), p.w - both(e[0], e[1])]
    }
    /// Kantenband für ein Stück, mit Zugabe je Kante
    pub fn band_len(&self, p: &Part) -> f64 {
        self.edges(p).iter().zip([p.l, p.l, p.w, p.w]).filter(|(on, _)| **on).map(|(_, len)| len + self.spare.max(0.0)).sum()
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Input {
    pub parts: Vec<Part>,
    pub boards: Vec<Board>,
    pub opts: Opts,
}

/// ein Teil auf der Platte (x in Richtung der Maserung, Nullpunkt vorne links)
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Placed {
    pub part: usize,
    pub x: f64,
    pub y: f64,
    /// Zuschnitt in x und y
    pub dx: f64,
    pub dy: f64,
    /// Länge des Teils liegt in y
    pub turned: bool,
}
/// ein durchgehender Schnitt. `at` = Maß vom Anschlag (linke oder vordere Kante des Stücks) bis zum Blatt oder Messer
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Cut {
    pub a: [f64; 2],
    pub b: [f64; 2],
    pub at: f64,
    /// in Richtung der Maserung
    pub along: bool,
}
impl Cut {
    pub fn len(&self) -> f64 {
        (self.b[0] - self.a[0]) + (self.b[1] - self.a[1])
    }
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub dx: f64,
    pub dy: f64,
}
impl Area {
    fn m2(&self) -> f64 {
        self.dx * self.dy
    }
}
#[derive(Clone, PartialEq, Debug)]
pub struct Sheet {
    pub board: usize,
    /// laufende Nummer der ersten dieser Platten
    pub no: u32,
    /// so viele genau gleiche Platten
    pub n: u32,
    pub items: Vec<Placed>,
    /// in der Reihenfolge des Schneidens (nur Säge und Blechschere)
    pub cuts: Vec<Cut>,
    /// was übrig bleibt, das größte zuerst
    pub rests: Vec<Area>,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Plan {
    pub sheets: Vec<Sheet>,
    /// Teile, die auf keine Platte mehr gepasst haben: (Zeile, Stück)
    pub missing: Vec<(usize, u32)>,
    /// Platten zusammen und davon neue
    pub count: u32,
    pub new_count: u32,
    /// Flächen in mm²
    pub board_area: f64,
    pub part_area: f64,
    /// Summe der Schnitte bzw. der Umrisse
    pub cut_len: f64,
    /// Kantenband mit Zugabe
    pub band_len: f64,
    /// Preis der neuen Platten; None = bei einer davon fehlt er
    pub price: Option<f64>,
}
impl Plan {
    /// Verschnitt in Prozent der benutzten Platten
    pub fn waste(&self) -> f64 {
        if self.board_area > 0.0 { (1.0 - self.part_area / self.board_area) * 100.0 } else { 0.0 }
    }
}

/// Kantenband eines Teils auf der Platte: vorne, hinten, links, rechts (gedreht heißt: gegen den Uhrzeigersinn)
pub fn sides(t: &Placed, e: &[bool; 4]) -> [bool; 4] {
    if t.turned { [e[2], e[3], e[1], e[0]] } else { *e }
}

/// Was an der Eingabe nicht geht
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Bad {
    NoParts,
    NoBoards,
    /// mehr als MAX_ITEMS Stück
    TooMany,
}

fn fine(v: f64) -> bool {
    v.is_finite() && v > EPS && v <= MAX_LEN
}

// ------------------------------------------------------------------ eine Platte füllen

/// Sorte: gleiche Zuschnitte mit gleicher Maserung zählen zusammen
#[derive(Clone)]
struct Kind {
    /// Lagen: (dx, dy, gedreht)
    ways: Vec<(f64, f64, bool)>,
    area: f64,
    /// Zeilen der Liste mit Stückzahl, in dieser Reihenfolge verbraucht
    from: Vec<(usize, u32)>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Fit {
    /// kleinster Rest in der knappen Richtung
    Short,
    /// kleinster Rest in der anderen Richtung
    Long,
    Area,
    /// möglichst weit vorne links
    Low,
}
const FITS: [Fit; 4] = [Fit::Short, Fit::Long, Fit::Area, Fit::Low];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Split {
    /// immer zuerst längs bzw. quer durchsägen
    Along,
    Across,
    /// so, dass das größere Reststück möglichst groß bleibt / die beiden möglichst gleich groß sind
    Big,
    Even,
}
const SPLITS: [Split; 4] = [Split::Along, Split::Across, Split::Big, Split::Even];

/// Rechteck, das noch frei ist. `path` = Platz im Schnittbaum (für die Reihenfolge der Schnitte)
#[derive(Clone, Debug)]
struct Free {
    a: Area,
    node: usize,
}
/// Knoten des Schnittbaums: Schnitte hier, danach die beiden Reststücke
#[derive(Clone, Default, Debug)]
struct Node {
    cuts: Vec<Cut>,
    next: Vec<usize>,
}

#[derive(Clone, Default, Debug)]
struct Filled {
    items: Vec<(usize, Area, bool)>,
    free: Vec<Area>,
    nodes: Vec<Node>,
    value: f64,
    rest: f64,
    cuts: usize,
}
impl Filled {
    /// besser: mehr drauf, dann größerer Rest, dann weniger Schnitte
    fn beats(&self, o: &Filled) -> bool {
        let near = |a: f64, b: f64| (a - b).abs() <= 1e-6 * a.abs().max(b.abs()).max(1.0);
        if !near(self.value, o.value) {
            return self.value > o.value;
        }
        if !near(self.rest, o.rest) {
            return self.rest > o.rest;
        }
        self.cuts < o.cuts
    }
}

fn score(f: Fit, a: &Area, dx: f64, dy: f64) -> (f64, f64) {
    let (rx, ry) = (a.dx - dx, a.dy - dy);
    match f {
        Fit::Short => (rx.min(ry), rx.max(ry)),
        Fit::Long => (rx.max(ry), rx.min(ry)),
        Fit::Area => (a.m2() - dx * dy, rx.min(ry)),
        Fit::Low => (a.y + dy, a.x),
    }
}

/// Reihenfolge `order` (Sorten) auf eine leere Platte legen
struct Fill<'a> {
    kinds: &'a [Kind],
    left: &'a [u32],
    area: Area,
    kerf: f64,
    /// Säge oder Schere: nur durchgehende Schnitte, keiner länger als `longest`
    saw: bool,
    longest: f64,
    /// Wert eines Teils = Fläche hoch `pow`: über 1 kommen große Teile eher dran
    pow: f64,
}

impl Fill<'_> {
    /// `seed` > 0: hin und wieder eine Lage auswürfeln (so entstehen auch Pläne, auf die keine feste Regel kommt)
    fn run(&self, order: &[usize], fit: Fit, split: Split, seed: u64) -> Filled {
        let mut dice = Dice(seed);
        let mut left = self.left.to_vec();
        let mut out = Filled { nodes: vec![Node::default()], ..Filled::default() };
        // Fräse: rechts und hinten gehört zu jedem Teil ein Schnitt, auch am Rand der Fläche
        let grow = if self.saw { 0.0 } else { self.kerf };
        let mut free = vec![Free { a: Area { dx: self.area.dx + grow, dy: self.area.dy + grow, ..self.area }, node: 0 }];
        let mut place = |k: usize, i: usize, way: (f64, f64, bool), free: &mut Vec<Free>| {
            let at = Area { x: free[i].a.x, y: free[i].a.y, dx: way.0, dy: way.1 };
            out.items.push((k, at, way.2));
            out.value += self.kinds[k].area.powf(self.pow);
            if self.saw { self.saw_off(free, i, &at, split, &mut out) } else { cut_out(free, &Area { dx: at.dx + grow, dy: at.dy + grow, ..at }) }
        };
        if order.is_empty() {
            // immer das Teil, das irgendwo am besten passt
            loop {
                let mut best: Option<((f64, f64), usize, usize, (f64, f64, bool))> = None;
                for (k, kind) in self.kinds.iter().enumerate().filter(|(k, _)| left[*k] > 0) {
                    if let Some((s, i, w)) = self.find(&free, kind, fit, grow) {
                        if best.is_none_or(|b| s < b.0) {
                            best = Some((s, k, i, w));
                        }
                    }
                }
                let Some((_, k, i, w)) = best else { break };
                left[k] -= 1;
                place(k, i, w, &mut free);
            }
        }
        for &k in order {
            while left[k] > 0 {
                let kind = &self.kinds[k];
                let odd = if seed > 0 && kind.ways.len() > 1 && dice.next(3) == 0 {
                    let one = Kind { ways: vec![kind.ways[dice.next(2)]], from: vec![], ..*kind };
                    self.find(&free, &one, fit, grow)
                } else {
                    None
                };
                let Some((_, i, w)) = odd.or_else(|| self.find(&free, kind, fit, grow)) else { break };
                left[k] -= 1;
                place(k, i, w, &mut free);
            }
        }
        out.free = if self.saw { free.into_iter().map(|f| f.a).collect() } else { apart(free, grow) };
        out.free.sort_by(|a, b| b.m2().total_cmp(&a.m2()));
        out.rest = out.free.first().map_or(0.0, Area::m2);
        out.cuts = out.nodes.iter().map(|n| n.cuts.len()).sum();
        out
    }

    fn find(&self, free: &[Free], kind: &Kind, fit: Fit, grow: f64) -> Option<((f64, f64), usize, (f64, f64, bool))> {
        let mut best: Option<((f64, f64), usize, (f64, f64, bool))> = None;
        for (i, f) in free.iter().enumerate() {
            for &w in &kind.ways {
                let (dx, dy) = (w.0 + grow, w.1 + grow);
                if dx <= f.a.dx + EPS && dy <= f.a.dy + EPS && (self.longest.is_infinite() || self.short_cuts(&f.a, w, true) || self.short_cuts(&f.a, w, false)) {
                    let s = score(fit, &f.a, dx, dy);
                    if best.is_none_or(|b| s < b.0) {
                        best = Some((s, i, w));
                    }
                }
            }
        }
        best
    }

    /// Geht das Teil `w` mit erlaubten Schnitten vorne links aus `a` heraus, wenn zuerst längs (sonst quer) geschnitten wird?
    fn short_cuts(&self, a: &Area, w: (f64, f64, bool), along: bool) -> bool {
        let (back, right) = (a.dy - w.1 > EPS, a.dx - w.0 > EPS);
        let (l, q) = if along { (a.dx, w.1) } else { (w.0, a.dy) };
        (!back || l <= self.longest + EPS) && (!right || q <= self.longest + EPS)
    }

    /// Säge: das freie Stück `i` durchsägen, sodass `at` vorne links herausfällt
    fn saw_off(&self, free: &mut Vec<Free>, i: usize, at: &Area, split: Split, out: &mut Filled) {
        let f = free.swap_remove(i);
        let a = f.a;
        let (rx, ry) = (a.dx - at.dx, a.dy - at.dy);
        let (sx, sy) = ((rx - self.kerf).max(0.0), (ry - self.kerf).max(0.0));
        let along = match split {
            Split::Along => true,
            Split::Across => false,
            Split::Big | Split::Even => {
                // längs zuerst: hinten bleibt die ganze Länge; quer zuerst: rechts bleibt die ganze Breite
                let (l, q) = ((a.dx * sy).max(sx * at.dy), (a.dy * sx).max(sy * at.dx));
                if split == Split::Big { l >= q } else { l < q }
            }
        };
        // zu lang für die Schere: andersherum anfangen (`find` hat geprüft, dass eines von beiden geht)
        let along = along == self.short_cuts(&a, (at.dx, at.dy, false), along);
        let mut cuts = vec![];
        // Schnitt längs (hinter dem Teil) und quer (rechts davon); was am Rand liegt, braucht keinen
        let ends = |along: bool, whole: bool| {
            if along {
                let y = at.y + at.dy + (self.kerf.min(ry)) / 2.0;
                Cut { a: [a.x, y], b: [a.x + if whole { a.dx } else { at.dx }, y], at: at.dy, along }
            } else {
                let x = at.x + at.dx + (self.kerf.min(rx)) / 2.0;
                Cut { a: [x, a.y], b: [x, a.y + if whole { a.dy } else { at.dy }], at: at.dx, along }
            }
        };
        for (n, dir) in [along, !along].into_iter().enumerate() {
            if (if dir { ry } else { rx }) > EPS {
                cuts.push(ends(dir, n == 0));
            }
        }
        out.nodes[f.node].cuts = cuts;
        let right = Area { x: a.x + at.dx + self.kerf, y: a.y, dx: sx, dy: if along { at.dy } else { a.dy } };
        let back = Area { x: a.x, y: a.y + at.dy + self.kerf, dx: if along { a.dx } else { at.dx }, dy: sy };
        // erst der Streifen, aus dem das Teil kam, dann das andere Stück
        for r in if along { [right, back] } else { [back, right] } {
            if r.dx > EPS && r.dy > EPS {
                let node = out.nodes.len();
                out.nodes.push(Node::default());
                out.nodes[f.node].next.push(node);
                free.push(Free { a: r, node });
            }
        }
    }
}

/// Fräse: `at` aus allen freien Rechtecken herausnehmen; übrig bleiben die größtmöglichen Rechtecke (sie überlappen sich)
fn cut_out(free: &mut Vec<Free>, at: &Area) {
    let mut out: Vec<Area> = Vec::with_capacity(free.len() + 4);
    for f in free.drain(..) {
        let a = f.a;
        let hit = at.x < a.x + a.dx - EPS && at.x + at.dx > a.x + EPS && at.y < a.y + a.dy - EPS && at.y + at.dy > a.y + EPS;
        if !hit {
            out.push(a);
            continue;
        }
        let mut add = |x: f64, y: f64, dx: f64, dy: f64| {
            if dx > EPS && dy > EPS {
                out.push(Area { x, y, dx, dy });
            }
        };
        add(a.x, a.y, at.x - a.x, a.dy);
        add(at.x + at.dx, a.y, a.x + a.dx - at.x - at.dx, a.dy);
        add(a.x, a.y, a.dx, at.y - a.y);
        add(a.x, at.y + at.dy, a.dx, a.y + a.dy - at.y - at.dy);
    }
    let inside = |a: &Area, b: &Area| a.x >= b.x - EPS && a.y >= b.y - EPS && a.x + a.dx <= b.x + b.dx + EPS && a.y + a.dy <= b.y + b.dy + EPS;
    let mut i = 0;
    while i < out.len() {
        let gone = (0..out.len()).any(|j| j != i && inside(&out[i], &out[j]) && (j < i || !inside(&out[j], &out[i])));
        if gone {
            out.remove(i);
        } else {
            i += 1;
        }
    }
    free.extend(out.into_iter().map(|a| Free { a, node: 0 }));
}

/// überlappende freie Rechtecke in getrennte Reststücke zerlegen: immer das größte zuerst. `grow` = Schnitt am Rand der Fläche
fn apart(mut free: Vec<Free>, grow: f64) -> Vec<Area> {
    let mut out = vec![];
    while let Some(b) = free.iter().map(|f| f.a).max_by(|a, b| a.m2().total_cmp(&b.m2())) {
        let a = Area { dx: b.dx - grow, dy: b.dy - grow, ..b };
        if a.dx > EPS && a.dy > EPS {
            out.push(a);
        }
        cut_out(&mut free, &b);
    }
    out
}

/// immer gleiche Zufallszahlen
struct Dice(u64);
impl Dice {
    fn next(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n.max(1) as u64) as usize
    }
}

/// Reihenfolgen, die ausprobiert werden (leer = immer das am besten passende Teil)
fn orders(kinds: &[Kind], left: &[u32]) -> Vec<Vec<usize>> {
    let all: Vec<usize> = (0..kinds.len()).filter(|&k| left[k] > 0).collect();
    let by = |f: &dyn Fn(&Kind) -> (f64, f64)| {
        let mut l = all.clone();
        l.sort_by(|a, b| {
            let (p, q) = (f(&kinds[*b]), f(&kinds[*a]));
            p.0.total_cmp(&q.0).then(p.1.total_cmp(&q.1))
        });
        l
    };
    let long = |k: &Kind| k.ways[0].0.max(k.ways[0].1);
    let short = |k: &Kind| k.ways[0].0.min(k.ways[0].1);
    let mut out = vec![vec![], by(&|k| (k.area, long(k))), by(&|k| (long(k), short(k))), by(&|k| (short(k), long(k))), by(&|k| (long(k) + short(k), k.area)), by(&|k| (k.ways[0].0, k.ways[0].1)), by(&|k| (k.ways[0].1, k.ways[0].0))];
    out.dedup();
    out
}

/// die beste Füllung für eine Platte
fn best_fill(f: &Fill, tries: usize) -> Filled {
    let mut best = Filled::default();
    let list = orders(f.kinds, f.left);
    let mut top: (Vec<usize>, Fit, Split) = (list.get(1).cloned().unwrap_or_default(), Fit::Short, Split::Along);
    let splits = if f.saw { &SPLITS[..] } else { &SPLITS[..1] };
    let mut have = false;
    for o in &list {
        for fit in FITS {
            for &split in splits {
                let r = f.run(o, fit, split, 0);
                if !have || r.beats(&best) {
                    (best, have) = (r, true);
                    if !o.is_empty() {
                        top = (o.clone(), fit, split);
                    }
                }
            }
        }
    }
    // von der besten Reihenfolge aus zwei Sorten tauschen oder Lagen auswürfeln; was besser ist, bleibt
    let n = top.0.len();
    if n > 0 {
        let mut dice = Dice(0x9e37_79b9_7f4a_7c15);
        let mut now = f.run(&top.0, top.1, top.2, 0);
        for t in 1..=tries {
            let seed = if dice.next(2) == 0 { 0 } else { (t as u64).wrapping_mul(0x2545_f491_4f6c_dd1d) | 1 };
            let mut t = top.clone();
            let (i, j) = (dice.next(n), dice.next(n));
            t.0.swap(i, j);
            if dice.next(3) == 0 {
                t.1 = FITS[dice.next(FITS.len())];
                t.2 = splits[dice.next(splits.len())];
            }
            let r = f.run(&t.0, t.1, t.2, seed);
            if !now.beats(&r) {
                if r.beats(&best) {
                    best = r.clone();
                }
                (now, top) = (r, t);
            }
        }
    }
    best
}

// ------------------------------------------------------------------ der ganze Plan

struct Setup<'a> {
    inp: &'a Input,
    kinds: Vec<Kind>,
    start: Vec<u32>,
    /// alle neuen Platten haben einen Preis
    priced: bool,
}

/// Rohplan: je Platte (Zeile, Füllung)
#[derive(Clone, Default)]
struct Raw {
    sheets: Vec<(usize, Filled)>,
    left: Vec<u32>,
    /// Kosten der neuen Platten (Preis oder Fläche)
    cost: f64,
}
impl Raw {
    fn missing(&self, kinds: &[Kind]) -> f64 {
        self.left.iter().zip(kinds).map(|(n, k)| f64::from(*n) * k.area).sum()
    }
    fn beats(&self, o: &Raw, kinds: &[Kind]) -> bool {
        let near = |a: f64, b: f64| (a - b).abs() <= 1e-6 * a.abs().max(b.abs()).max(1.0);
        let (m, n) = (self.missing(kinds), o.missing(kinds));
        if !near(m, n) {
            return m < n;
        }
        if !near(self.cost, o.cost) {
            return self.cost < o.cost;
        }
        if self.sheets.len() != o.sheets.len() {
            return self.sheets.len() < o.sheets.len();
        }
        let big = |r: &Raw| r.sheets.iter().map(|s| s.1.rest).fold(0.0, f64::max);
        let cuts = |r: &Raw| r.sheets.iter().map(|s| s.1.cuts).sum::<usize>();
        if !near(big(self), big(o)) {
            return big(self) > big(o);
        }
        cuts(self) < cuts(o)
    }
}

impl Setup<'_> {
    fn cost(&self, b: &Board) -> f64 {
        if b.rest { 0.0 } else if self.priced { b.price } else { b.l * b.w }
    }
    fn area(&self, b: &Board) -> Area {
        let t = self.inp.opts.edge();
        // den Rand ringsum abschneiden: auch das muss die Schere in einem Zug schaffen
        if t > 0.0 && b.l.max(b.w) > self.inp.opts.longest() + EPS {
            return Area { x: 0.0, y: 0.0, dx: 0.0, dy: 0.0 };
        }
        Area { x: t, y: t, dx: b.l - 2.0 * t, dy: b.w - 2.0 * t }
    }

    /// Platte für Platte füllen. `use_rest[i]` = Reststück-Zeile i darf benutzt werden
    fn run(&self, pow: f64, use_rest: &[bool], tries: usize) -> Raw {
        let o = &self.inp.opts;
        let mut out = Raw { left: self.start.clone(), ..Raw::default() };
        let mut stock: Vec<u32> = self.inp.boards.iter().zip(use_rest).map(|(b, on)| if !on || b.l > MAX_LEN || b.w > MAX_LEN { 0 } else if b.n == 0 && !b.rest { u32::MAX } else { b.n.max(1) }).collect();
        while out.left.iter().any(|n| *n > 0) {
            let fill = |i: usize, left: &[u32]| {
                let b = &self.inp.boards[i];
                let area = self.area(b);
                (area.dx > EPS && area.dy > EPS).then(|| best_fill(&Fill { kinds: &self.kinds, left, area, kerf: o.cut(), saw: o.through(), longest: o.longest(), pow }, tries)).filter(|f| !f.items.is_empty())
            };
            // Reste zuerst, das kleinste zuerst; sonst die Platte, die für ihr Geld am meisten aufnimmt
            let mut rests: Vec<usize> = (0..stock.len()).filter(|&i| stock[i] > 0 && self.inp.boards[i].rest).collect();
            rests.sort_by(|a, b| self.area(&self.inp.boards[*a]).m2().total_cmp(&self.area(&self.inp.boards[*b]).m2()));
            let mut next = None;
            for i in rests {
                next = fill(i, &out.left).map(|f| (i, f));
                if next.is_some() {
                    break;
                }
                stock[i] = 0;
            }
            if next.is_none() {
                let mut best: Option<(f64, usize, Filled)> = None;
                for i in (0..stock.len()).filter(|&i| stock[i] > 0) {
                    let Some(f) = fill(i, &out.left) else { continue };
                    let put: f64 = f.items.iter().map(|t| self.kinds[t.0].area).sum();
                    let v = put / self.cost(&self.inp.boards[i]).max(EPS);
                    if best.as_ref().is_none_or(|b| v > b.0 * (1.0 + 1e-9)) {
                        best = Some((v, i, f));
                    }
                }
                next = best.map(|(_, i, f)| (i, f));
            }
            let Some((i, f)) = next else { break };
            // dieselbe Platte noch einmal, solange genug Teile da sind (spart Rechenzeit und gibt gleiche Platten)
            let mut need = vec![0u32; self.kinds.len()];
            f.items.iter().for_each(|t| need[t.0] += 1);
            loop {
                stock[i] = stock[i].saturating_sub(1);
                need.iter().zip(&mut out.left).for_each(|(n, l)| *l -= n);
                out.cost += self.cost(&self.inp.boards[i]);
                out.sheets.push((i, f.clone()));
                if stock[i] == 0 || need.iter().zip(&out.left).any(|(n, l)| n > l) {
                    break;
                }
            }
        }
        out
    }
}

/// Schnitte in der Reihenfolge des Sägens: erst hier, dann der Streifen, dann das andere Stück
fn walk(nodes: &[Node], i: usize, out: &mut Vec<Cut>) {
    let mut todo = vec![i];
    while let Some(i) = todo.pop() {
        out.extend(&nodes[i].cuts);
        todo.extend(nodes[i].next.iter().rev());
    }
}

/// Plan rechnen
pub fn plan(inp: &Input) -> Result<Plan, Bad> {
    let o = &inp.opts;
    let rows: Vec<(usize, &Part, [f64; 2])> = inp.parts.iter().enumerate().filter(|(_, p)| p.n > 0).map(|(i, p)| (i, p, o.cut_size(p))).collect();
    if rows.iter().map(|r| u64::from(r.1.n)).sum::<u64>() > u64::from(MAX_ITEMS) {
        return Err(Bad::TooMany);
    }
    let good: Vec<_> = rows.iter().filter(|r| fine(r.2[0]) && fine(r.2[1])).collect();
    if good.is_empty() {
        return Err(Bad::NoParts);
    }
    if !inp.boards.iter().any(|b| fine(b.l) && fine(b.w)) {
        return Err(Bad::NoBoards);
    }
    let mut kinds: Vec<Kind> = vec![];
    for (i, p, [l, w]) in good.iter().map(|r| **r) {
        let mut ways = vec![];
        if p.grain != Grain::Across {
            ways.push((l, w, false));
        }
        if p.grain != Grain::Along && (p.grain == Grain::Across || (l - w).abs() > EPS) {
            ways.push((w, l, true));
        }
        match kinds.iter_mut().find(|k| k.ways == ways) {
            Some(k) => k.from.push((i, p.n)),
            None => kinds.push(Kind { ways, area: l * w, from: vec![(i, p.n)] }),
        }
    }
    let start: Vec<u32> = kinds.iter().map(|k| k.from.iter().map(|f| f.1).sum()).collect();
    let total: u32 = start.iter().sum();
    let priced = inp.boards.iter().filter(|b| !b.rest).all(|b| b.price > 0.0);
    let s = Setup { inp, kinds, start, priced };
    // viele Teile: weniger Versuche, damit die Rechnung kurz bleibt
    let tries = if total <= 60 { 600 } else if total <= 200 { 200 } else { 40 };
    let on = vec![true; inp.boards.len()];
    let no_rest: Vec<bool> = inp.boards.iter().map(|b| !b.rest).collect();
    let mut best = s.run(1.0, &on, tries);
    let mut using = on.clone();
    let mut take = |r: Raw, u: &[bool], best: &mut Raw| {
        if r.beats(best, &s.kinds) {
            *best = r;
            using = u.to_vec();
        }
    };
    for pow in [1.15, 1.5] {
        take(s.run(pow, &on, tries), &on, &mut best);
    }
    if no_rest != on {
        for pow in [1.0, 1.15] {
            take(s.run(pow, &no_rest, tries), &no_rest, &mut best);
        }
        // jedes Reststück einmal weglassen: bringt es nichts, bleibt es im Regal
        for i in (0..inp.boards.len()).filter(|&i| inp.boards[i].rest).take(8) {
            if using[i] && best.sheets.iter().any(|b| b.0 == i) {
                let mut u = using.clone();
                u[i] = false;
                let r = s.run(1.0, &u, tries);
                if r.beats(&best, &s.kinds) {
                    best = r;
                    using = u;
                }
            }
        }
    }
    Ok(finish(&s, best, &rows))
}

fn finish(s: &Setup, raw: Raw, rows: &[(usize, &Part, [f64; 2])]) -> Plan {
    let (inp, o) = (s.inp, &s.inp.opts);
    let mut p = Plan::default();
    let mut from: Vec<Vec<(usize, u32)>> = s.kinds.iter().map(|k| k.from.clone()).collect();
    for (board, f) in &raw.sheets {
        let b = &inp.boards[*board];
        let items: Vec<Placed> = f
            .items
            .iter()
            .map(|(k, a, turned)| {
                let row = from[*k].iter_mut().find(|r| r.1 > 0).map_or(0, |r| {
                    r.1 -= 1;
                    r.0
                });
                Placed { part: row, x: a.x, y: a.y, dx: a.dx, dy: a.dy, turned: *turned }
            })
            .collect();
        let mut cuts = vec![];
        if o.through() {
            walk(&f.nodes, 0, &mut cuts);
        }
        p.count += 1;
        p.new_count += u32::from(!b.rest);
        p.board_area += b.l * b.w;
        p.part_area += items.iter().map(|i| i.dx * i.dy).sum::<f64>();
        p.cut_len += if o.through() { cuts.iter().map(Cut::len).sum::<f64>() + if o.edge() > 0.0 { 2.0 * (b.l + b.w) } else { 0.0 } } else { items.iter().map(|i| 2.0 * (i.dx + i.dy)).sum() };
        p.band_len += items.iter().map(|i| o.band_len(&inp.parts[i.part])).sum::<f64>();
        match p.sheets.last_mut() {
            Some(l) if l.board == *board && l.items == items => l.n += 1,
            _ => p.sheets.push(Sheet { board: *board, no: p.count, n: 1, items, cuts, rests: f.free.clone() }),
        }
    }
    let new = || raw.sheets.iter().map(|r| &inp.boards[r.0]).filter(|b| !b.rest);
    p.price = new().all(|b| b.price > 0.0).then(|| new().map(|b| b.price).sum());
    // übrig: was nirgends gepasst hat, dazu Teile, die durch das Kantenband auf nichts schrumpfen
    p.missing = from.iter().flatten().filter(|r| r.1 > 0).copied().collect();
    p.missing.extend(rows.iter().filter(|r| !(fine(r.2[0]) && fine(r.2[1]))).map(|r| (r.0, r.1.n)));
    p.missing.sort_unstable();
    p
}

/// Schnitte einer Platte zusammengefasst: gleiche hintereinander zählen als einer mit Stückzahl
pub fn cut_steps(cuts: &[Cut]) -> Vec<(Cut, u32)> {
    let mut out: Vec<(Cut, u32)> = vec![];
    for c in cuts {
        match out.last_mut() {
            Some((l, n)) if l.along == c.along && (l.at - c.at).abs() < 0.05 => *n += 1,
            _ => out.push((*c, 1)),
        }
    }
    out
}

// ------------------------------------------------------------------ Liste einlesen

/// Teile aus einer Tabelle (kopiert oder CSV): je Zeile Name, Länge, Breite, Anzahl; dazu, wenn vorhanden, Maserung und
/// Kantenband. Trennzeichen: Tabulator, Strichpunkt oder Komma. `len` liest ein Maß, `words` = Wörter für „egal“, „längs“,
/// „quer“. Zweiter Wert: Zeilen, die nicht zu lesen waren (die Überschrift zählt nicht).
pub fn read_list(text: &str, len: &dyn Fn(&str) -> Option<f64>, words: &[String; 3]) -> (Vec<Part>, usize) {
    let (mut out, mut bad) = (vec![], 0);
    for (i, line) in text.lines().map(str::trim).filter(|l| !l.is_empty()).enumerate() {
        let sep = if line.contains('\t') { '\t' } else if line.contains(';') { ';' } else { ',' };
        let mut cells: Vec<&str> = line.split(sep).map(|c| c.trim().trim_matches('"').trim()).collect();
        // „Seite 600 x 400 x 2“
        let loose: Vec<&str>;
        if cells.len() == 1 {
            loose = line.split([' ', 'x', 'X', '×', '*']).map(str::trim).filter(|c| !c.is_empty() && *c != "mm").collect();
            let at = loose.iter().rposition(|c| len(c).is_none()).map_or(0, |p| p + 1);
            if at > 0 {
                cells = vec![line[..line.find(loose[at.min(loose.len() - 1)]).unwrap_or(line.len())].trim()];
                cells.extend(&loose[at..]);
            } else {
                cells = loose.clone();
            }
        }
        let mut p = Part { name: String::new(), grain: Grain::Any, ..Part::default() };
        let mut nums: Vec<(usize, f64)> = vec![];
        for (k, c) in cells.iter().enumerate().filter(|(_, c)| !c.is_empty()) {
            let low = c.to_lowercase();
            if nums.len() >= 2 && c.len() == 4 && c.chars().all(|x| x == '0' || x == '1') {
                for (e, x) in p.edges.iter_mut().zip(c.chars()) {
                    *e = x == '1';
                }
            } else if let Some(v) = len(c) {
                nums.push((k, v));
            } else if let Some(g) = [Grain::Any, Grain::Along, Grain::Across].into_iter().zip(["any", "along", "across"]).zip(words).find(|((_, en), w)| nums.len() >= 2 && (low == *en || low == w.to_lowercase())).map(|((g, _), _)| g) {
                p.grain = g;
            } else if p.name.is_empty() {
                p.name = c.chars().filter(|x| !x.is_control()).take(60).collect();
            }
        }
        // „2; Seite; 600; 400“: die Anzahl steht vor dem Namen
        if nums.len() >= 3 && nums[0].0 == 0 && nums[1].0 > 1 {
            nums.rotate_left(1);
        }
        let n = nums.get(2).map_or(1.0, |v| v.1.round());
        if nums.len() < 2 || !fine(nums[0].1) || !fine(nums[1].1) || !(1.0..=f64::from(MAX_ITEMS)).contains(&n) {
            bad += usize::from(i > 0 || !nums.is_empty());
            continue;
        }
        (p.l, p.w, p.n) = (nums[0].1, nums[1].1, n as u32);
        out.push(p);
    }
    (out, bad)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(l: f64, w: f64, n: u32) -> Part {
        Part { name: format!("{l}x{w}"), l, w, n, ..Part::default() }
    }
    fn board(l: f64, w: f64) -> Board {
        Board { l, w, ..Board::default() }
    }
    fn by(saw: bool) -> Tool {
        if saw { Tool::Saw } else { Tool::Router }
    }
    fn input(parts: Vec<Part>, saw: bool) -> Input {
        Input { parts, boards: vec![board(2500.0, 1250.0)], opts: Opts { tool: by(saw), gap: 3.2, trim: 0.0, ..Opts::default() } }
    }
    fn shear(parts: Vec<Part>, b: Board, reach: f64) -> Input {
        Input { parts, boards: vec![b], opts: Opts { tool: Tool::Shear, reach, ..Opts::default() } }
    }

    /// Lässt sich die Platte mit durchgehenden Schnitten zerlegen? Ganz ohne den Rechenweg von oben: eine Linie suchen, die
    /// kein Teil trifft und Platz fürs Sägeblatt hat, dann beide Hälften genauso
    fn sawable(items: &[Placed], kerf: f64) -> bool {
        if items.len() < 2 {
            return true;
        }
        for along in [true, false] {
            let (lo, hi) = (|p: &Placed| if along { p.y } else { p.x }, |p: &Placed| if along { p.y + p.dy } else { p.x + p.dx });
            for e in items.iter().map(hi) {
                let (a, b): (Vec<Placed>, Vec<Placed>) = items.iter().partition(|p| hi(p) <= e + EPS);
                if !b.is_empty() && b.iter().all(|p| lo(p) >= e + kerf - EPS) {
                    return sawable(&a, kerf) && sawable(&b, kerf);
                }
            }
        }
        false
    }

    /// alles, was für jeden Plan gelten muss
    fn check(inp: &Input, p: &Plan) {
        let (o, rim) = (&inp.opts, inp.opts.edge());
        let mut seen: Vec<u32> = vec![0; inp.parts.len()];
        let mut stock = vec![0; inp.boards.len()];
        let mut no = 1;
        for s in &p.sheets {
            let b = &inp.boards[s.board];
            assert_eq!(s.no, no);
            no += s.n;
            stock[s.board] += s.n;
            for (i, t) in s.items.iter().enumerate() {
                seen[t.part] += s.n;
                let q = &inp.parts[t.part];
                let c = o.cut_size(q);
                assert_eq!([t.dx, t.dy], if t.turned { [c[1], c[0]] } else { c }, "size");
                assert!(!(q.grain == Grain::Along && t.turned || q.grain == Grain::Across && !t.turned), "grain");
                assert!(t.x >= rim - EPS && t.y >= rim - EPS && t.x + t.dx <= b.l - rim + EPS && t.y + t.dy <= b.w - rim + EPS, "edge {t:?}");
                for u in &s.items[i + 1..] {
                    let gap = (u.x - t.x - t.dx).max(t.x - u.x - u.dx).max(u.y - t.y - t.dy).max(t.y - u.y - u.dy);
                    assert!(gap >= o.cut() - EPS, "gap {gap}: {t:?} {u:?}");
                }
            }
            // Reste: frei, in der Fläche, ohne Überlappung
            for (i, r) in s.rests.iter().enumerate() {
                assert!(r.x >= rim - EPS && r.y >= rim - EPS && r.x + r.dx <= b.l - rim + EPS && r.y + r.dy <= b.w - rim + EPS, "rest edge {r:?}");
                let hit = |x: f64, y: f64, dx: f64, dy: f64| r.x < x + dx - EPS && x < r.x + r.dx - EPS && r.y < y + dy - EPS && y < r.y + r.dy - EPS;
                assert!(!s.items.iter().any(|t| hit(t.x, t.y, t.dx, t.dy)) && !s.rests[i + 1..].iter().any(|t| hit(t.x, t.y, t.dx, t.dy)), "rest {r:?}");
            }
            if o.through() {
                assert!(sawable(&s.items, o.cut()), "saw {:?}", s.items);
                assert!(s.cuts.iter().all(|c| c.len() <= o.longest() + EPS), "too long {:?}", s.cuts);
                // kein Schnitt geht durch ein Teil
                for c in &s.cuts {
                    assert!(!s.items.iter().any(|t| c.a[0] < t.x + t.dx - EPS && c.b[0] > t.x + EPS && c.a[1] < t.y + t.dy - EPS && c.b[1] > t.y + EPS), "cut {c:?}");
                }
            } else {
                assert!(s.cuts.is_empty());
            }
        }
        for (b, n) in inp.boards.iter().zip(stock) {
            assert!(b.n == 0 && !b.rest || n <= b.n.max(1), "stock");
        }
        p.missing.iter().for_each(|m| seen[m.0] += m.1);
        assert_eq!(seen, inp.parts.iter().map(|p| p.n).collect::<Vec<_>>(), "every part once");
    }
    fn run(inp: &Input) -> Plan {
        let p = plan(inp).unwrap();
        check(inp, &p);
        p
    }

    #[test]
    fn parts_that_just_fit_fill_the_board() {
        // zwei Spalten, zwei Reihen, dazwischen genau ein Schnitt
        for saw in [true, false] {
            let p = run(&input(vec![part(1248.4, 623.4, 4)], saw));
            assert_eq!((p.count, p.missing.len()), (1, 0), "{saw}");
            // ein Hundertstel mehr, und es braucht zwei
            assert_eq!(run(&input(vec![part(1248.41, 623.4, 4)], saw)).count, 2, "{saw}");
            // genau eine ganze Platte
            let p = run(&input(vec![part(2500.0, 1250.0, 3)], saw));
            assert_eq!((p.count, p.sheets.len(), p.sheets[0].n), (3, 1, 3));
            assert!(p.waste().abs() < 1e-9 && p.sheets[0].cuts.is_empty() && p.sheets[0].rests.is_empty());
        }
    }

    #[test]
    fn grain_is_kept() {
        // quer zur Maserung passt 1300 nicht, längs schon
        let t = |grain| Input { parts: vec![Part { grain, ..part(1300.0, 300.0, 1) }], ..input(vec![], true) };
        assert_eq!(run(&t(Grain::Along)).count, 1);
        assert!(!run(&t(Grain::Along)).sheets[0].items[0].turned);
        let p = run(&t(Grain::Across));
        assert_eq!((p.count, p.missing), (0, vec![(0, 1)]));
        // vier Streifen 1200 × 600: gedreht 4 nebeneinander, längs 2 × 2
        let q = |grain| Input { parts: vec![Part { grain, ..part(1200.0, 620.0, 4) }], ..input(vec![], true) };
        assert!(run(&q(Grain::Across)).sheets[0].items.iter().all(|i| i.turned));
        assert_eq!(run(&q(Grain::Along)).count, 1);
    }

    #[test]
    fn a_saw_needs_through_cuts_a_router_does_not() {
        // Windmühle: fünf Teile, die nur ohne durchgehende Schnitte auf eine Platte passen
        let mut i = Input { parts: vec![part(600.0, 400.0, 4), part(200.0, 200.0, 1)], boards: vec![board(1000.0, 1000.0)], opts: Opts { kerf: 0.0, gap: 0.0, trim: 0.0, ..Opts::default() } };
        let free = run(&i);
        assert_eq!(free.count, 1);
        assert!(!sawable(&free.sheets[0].items, 0.0), "the checker sees the windmill");
        i.opts.tool = Tool::Saw;
        assert_eq!(run(&i).count, 2);
    }

    #[test]
    fn a_shear_takes_nothing_away() {
        // vier Teile füllen die Tafel ganz: Säge und Fräser brauchen Platz dazwischen, die Schere nicht
        let mut i = shear(vec![part(1000.0, 500.0, 4)], board(2000.0, 1000.0), 0.0);
        let p = run(&i);
        assert_eq!((p.count, p.sheets[0].cuts.len()), (1, 3));
        assert!(p.waste().abs() < 1e-9 && p.sheets[0].rests.is_empty());
        for t in [Tool::Saw, Tool::Router] {
            i.opts.tool = t;
            assert!(run(&i).count > 1, "{t:?}");
        }
        // Säge und Schere merken sich ihren Rand getrennt
        assert_eq!((i.opts.trim, i.opts.rim), (10.0, 0.0));
    }

    #[test]
    fn no_cut_is_longer_than_the_shear() {
        // Tafel 2000 × 1000, Schere 1000: erst quer in Stücke, nie die ganze Länge
        let strips = |reach| run(&shear(vec![part(900.0, 200.0, 10)], board(2000.0, 1000.0), reach));
        let p = strips(1000.0);
        assert_eq!((p.count, p.missing.len()), (1, 0));
        assert!(!p.sheets[0].cuts[0].along);
        // ein Teil, das nur mit einem Schnitt von 1500 herauskommt
        let long = |reach, w| run(&shear(vec![part(1500.0, w, 1)], board(2000.0, 1000.0), reach));
        assert_eq!(long(1499.0, 400.0).missing, vec![(0, 1)]);
        assert_eq!(long(1500.0, 400.0).count, 1);
        assert_eq!(long(1000.0, 1000.0).count, 1, "as wide as the sheet: only one short cut");
        // keine Tafel passt in die Schere
        assert_eq!(run(&shear(vec![part(300.0, 200.0, 2)], board(2500.0, 1250.0), 1000.0)).count, 0);
        // Rand abschneiden: die lange Kante muss auch hinein
        let mut i = shear(vec![part(300.0, 200.0, 2)], board(2000.0, 1000.0), 1000.0);
        i.opts.rim = 5.0;
        assert_eq!(run(&i).count, 0);
        i.opts.reach = 2000.0;
        assert_eq!(run(&i).count, 1);
        // bei Säge und Fräse zählt der Wert nicht
        (i.opts.reach, i.opts.tool) = (100.0, Tool::Saw);
        assert_eq!(run(&i).count, 1);
    }

    #[test]
    fn older_plans_keep_their_tool() {
        let t = |s: &str| serde_json::from_str::<Opts>(s).unwrap().tool;
        assert_eq!([t("{\"saw\":true}"), t("{\"saw\":false}"), t("{}")], [Tool::Saw, Tool::Router, Tool::Router]);
        assert_eq!([t("{\"tool\":\"shear\"}"), t("{\"tool\":\"saw\"}"), t("{\"tool\":\"axe\"}"), t("{\"tool\":7}")], [Tool::Shear, Tool::Saw, Tool::Router, Tool::Router]);
        for tool in [Tool::Router, Tool::Saw, Tool::Shear] {
            let o = Opts { tool, ..Opts::default() };
            assert_eq!(serde_json::from_value::<Opts>(serde_json::to_value(&o).unwrap()).unwrap(), o);
        }
    }

    #[test]
    fn edge_band_shrinks_the_cut_and_is_counted() {
        let p = Part { edges: [true, false, true, true], ..part(800.0, 300.0, 2) };
        let mut i = Input { opts: Opts { band: 2.0, ..input(vec![], true).opts }, ..input(vec![p.clone()], true) };
        assert_eq!(i.opts.cut_size(&p), [796.0, 298.0]);
        assert_eq!(i.opts.band_len(&p), 800.0 + 300.0 + 300.0 + 120.0);
        assert_eq!(run(&i).band_len, 2.0 * 1520.0);
        // an Blech kommt keins, die Haken bleiben aber stehen
        i.opts.tool = Tool::Shear;
        assert_eq!((i.opts.cut_size(&p), run(&i).band_len, i.parts[0].edges), ([800.0, 300.0], 0.0, p.edges));
        // dickes Band an einem schmalen Teil: nichts übrig
        let i = Input { opts: Opts { band: 10.0, ..Opts::default() }, ..input(vec![Part { edges: [true, true, false, false], ..part(800.0, 20.0, 2) }, part(100.0, 100.0, 1)], true) };
        assert_eq!(run(&i).missing, vec![(0, 2)]);
    }

    #[test]
    fn leftovers_come_first_but_only_if_they_help() {
        let rest = |l, w| Board { rest: true, n: 1, ..board(l, w) };
        // passt ganz auf den Rest: keine neue Platte
        let mut i = input(vec![part(500.0, 300.0, 2)], true);
        i.boards.push(rest(1100.0, 400.0));
        let p = run(&i);
        assert_eq!((p.count, p.new_count, p.sheets[0].board, p.price), (1, 0, 1, Some(0.0)));
        // eine neue Platte braucht es sowieso, dort ist Platz: der Rest bleibt im Regal
        let mut i = input(vec![part(2400.0, 600.0, 1), part(500.0, 300.0, 2)], true);
        i.boards.push(rest(1100.0, 400.0));
        let p = run(&i);
        assert_eq!((p.count, p.new_count), (1, 1));
        // nur Reste da, zu wenig Platz: was fehlt, steht im Plan
        let i = Input { boards: vec![rest(1100.0, 400.0)], ..input(vec![part(500.0, 300.0, 3)], true) };
        let p = run(&i);
        assert_eq!((p.count, p.missing), (1, vec![(0, 1)]));
    }

    #[test]
    fn the_cheaper_board_wins() {
        let mut i = input(vec![part(1200.0, 600.0, 2)], true);
        i.boards = vec![Board { price: 60.0, ..board(2800.0, 2070.0) }, Board { price: 30.0, ..board(2500.0, 1250.0) }];
        let p = run(&i);
        assert_eq!((p.sheets[0].board, p.price), (1, Some(30.0)));
        i.boards[0].price = 0.0;
        assert_eq!(run(&i).sheets[0].board, 1, "without prices the smaller one");
        i.boards.remove(1);
        assert_eq!(run(&i).price, None);
        // von der billigen nur eine da
        let i = Input { boards: vec![Board { price: 60.0, ..board(2800.0, 2070.0) }, Board { price: 30.0, n: 1, ..board(2500.0, 1250.0) }], ..input(vec![part(2400.0, 1200.0, 2)], true) };
        let p = run(&i);
        assert_eq!((p.count, p.missing.len()), (2, 0));
    }

    #[test]
    fn saw_steps_are_in_a_workable_order() {
        let i = Input { opts: Opts { tool: Tool::Saw, kerf: 3.0, trim: 0.0, ..Opts::default() }, boards: vec![board(1000.0, 600.0)], ..input(vec![Part { grain: Grain::Along, ..part(300.0, 200.0, 3) }], true) };
        let p = run(&i);
        let s = &p.sheets[0];
        let steps = cut_steps(&s.cuts);
        // ein Streifen, dann dreimal ablängen – oder drei Stück untereinander; auf jeden Fall zwei Sorten Schnitte
        assert_eq!(steps.len(), 2, "{steps:?}");
        assert_eq!(steps.iter().map(|x| x.1).sum::<u32>() as usize, s.cuts.len());
        // der erste Schnitt geht über die ganze Platte
        assert!([1000.0, 600.0].contains(&s.cuts[0].len()), "{:?}", s.cuts[0]);
        // jeder Schnitt bleibt in einem Stück, das die Schnitte davor übrig gelassen haben: er kreuzt keinen davon
        for (k, c) in s.cuts.iter().enumerate() {
            for d in &s.cuts[..k] {
                let cross = c.along != d.along && c.a[0] < d.a[0] - 2.0 && c.b[0] > d.b[0] + 2.0 && d.a[1] < c.a[1] - 2.0 && d.b[1] > c.a[1] + 2.0;
                assert!(!cross, "{c:?} {d:?}");
            }
        }
    }

    #[test]
    fn many_mixed_lists_keep_all_rules() {
        let mut dice = Dice(42);
        for round in 0..90 {
            let mut parts = vec![];
            for _ in 0..1 + dice.next(9) {
                let mut p = part(60.0 + dice.next(1300) as f64, 40.0 + dice.next(800) as f64, 1 + dice.next(7) as u32);
                p.grain = [Grain::Any, Grain::Along, Grain::Across][dice.next(3)];
                p.edges = std::array::from_fn(|_| dice.next(2) == 1);
                parts.push(p);
            }
            let mut boards = vec![board(2500.0, 1250.0)];
            if dice.next(2) == 1 {
                boards.push(Board { rest: true, n: 1 + dice.next(2) as u32, ..board(700.0 + dice.next(900) as f64, 500.0) });
            }
            let tool = [Tool::Router, Tool::Saw, Tool::Shear][round % 3];
            let reach = [0.0, 1250.0, 1600.0, 2500.0][dice.next(4)];
            let i = Input { parts, boards, opts: Opts { tool, kerf: dice.next(9) as f64, gap: dice.next(9) as f64, trim: dice.next(3) as f64 * 10.0, rim: dice.next(2) as f64 * 5.0, reach, band: dice.next(3) as f64, spare: 40.0 } };
            let p = run(&i);
            assert_eq!(p, plan(&i).unwrap(), "always the same plan");
            // nie mehr als doppelt so viele neue Platten, wie die Fläche allein braucht (plus eine); große Teile, von denen
            // keine zwei auf eine Platte passen, zählen extra
            let least = p.part_area / (2500.0 * 1250.0);
            let (rx, ry) = (2500.0 - 2.0 * i.opts.edge() - i.opts.cut(), 1250.0 - 2.0 * i.opts.edge() - i.opts.cut());
            let alone = |q: &&Part| {
                let [l, w] = i.opts.cut_size(q);
                let big = |x: f64, y: f64| 2.0 * x > rx && 2.0 * y > ry;
                (q.grain == Grain::Across || big(l, w)) && (q.grain == Grain::Along || big(w, l))
            };
            let big: u32 = i.parts.iter().filter(alone).map(|q| q.n).sum();
            assert!(tool == Tool::Shear && reach > 0.0 || f64::from(p.new_count) <= 2.0 * least.ceil() + 1.0 + f64::from(big), "{} for {least} and {big}", p.new_count);
        }
    }

    #[test]
    fn a_kitchen_uses_few_boards() {
        // typische Schrankteile, 2800 × 2070: zusammen 88 % von zwei Platten
        let parts = vec![part(720.0, 560.0, 8), part(764.0, 560.0, 4), part(764.0, 540.0, 4), part(715.0, 396.0, 8), part(764.0, 100.0, 8), part(500.0, 150.0, 6)];
        let area: f64 = parts.iter().map(|p| p.l * p.w * f64::from(p.n)).sum();
        for saw in [true, false] {
            let i = Input { parts: parts.clone(), boards: vec![board(2800.0, 2070.0)], opts: Opts { tool: by(saw), ..Opts::default() } };
            let p = run(&i);
            assert_eq!(p.count, (area / (2780.0 * 2050.0)).ceil() as u32, "waste {:.1} %", p.waste());
        }
    }

    #[test]
    fn nothing_to_plan_is_said() {
        assert_eq!(plan(&input(vec![], true)), Err(Bad::NoParts));
        assert_eq!(plan(&input(vec![part(0.0, 10.0, 1), part(10.0, 10.0, 0)], true)), Err(Bad::NoParts));
        assert_eq!(plan(&Input { boards: vec![], ..input(vec![part(10.0, 10.0, 1)], true) }), Err(Bad::NoBoards));
        assert_eq!(plan(&input(vec![part(10.0, 10.0, MAX_ITEMS + 1)], true)), Err(Bad::TooMany));
        assert_eq!(plan(&input(vec![part(f64::NAN, 10.0, 1)], true)), Err(Bad::NoParts));
        // Rand größer als die Platte
        let p = plan(&Input { opts: Opts { trim: 900.0, ..Opts::default() }, ..input(vec![part(10.0, 10.0, 1)], true) }).unwrap();
        assert_eq!((p.count, p.missing), (0, vec![(0, 1)]));
    }

    #[test]
    fn lists_from_a_table() {
        let len = |s: &str| s.trim_end_matches("mm").trim().replace(',', ".").parse::<f64>().ok();
        let words = ["egal", "längs", "quer"].map(String::from);
        let t = "Name;Länge;Breite;Anzahl\nSeite;720;560,5;2;längs;1100\n\"Boden\";764;560;1\n3;Tür;715;396\nRückwand;800;700\nkaputt;abc;10\n";
        let (l, bad) = read_list(t, &len, &words);
        assert_eq!(bad, 1);
        assert_eq!(l.iter().map(|p| (p.name.as_str(), p.l, p.w, p.n)).collect::<Vec<_>>(), [("Seite", 720.0, 560.5, 2), ("Boden", 764.0, 560.0, 1), ("Tür", 715.0, 396.0, 3), ("Rückwand", 800.0, 700.0, 1)]);
        assert_eq!((l[0].grain, l[0].edges), (Grain::Along, [true, true, false, false]));
        let (l, bad) = read_list("Regal lang 600 x 400 x 2\n300x200\nA\t10\t20\t3\tacross\nx, 5, 6, 7", &len, &words);
        assert_eq!((bad, l.len()), (0, 4));
        assert_eq!((l[0].name.as_str(), l[0].l, l[0].w, l[0].n), ("Regal lang", 600.0, 400.0, 2));
        assert_eq!((l[1].l, l[1].w, l[1].n, l[2].grain), (300.0, 200.0, 1, Grain::Across));
        // unsinnige Zahlen kommen nicht hinein
        let (l, bad) = read_list("a;-5;10\nb;1e9;10\nc;10;10;99999", &len, &words);
        assert_eq!((l.len(), bad), (0, 3));
    }

    /// Rechenzeit: cargo test --release panelplan_speed -- --ignored --nocapture
    #[test]
    #[ignore]
    fn panelplan_speed() {
        for (kinds, n, saw) in [(6, 5, true), (6, 5, false), (30, 6, true), (30, 6, false), (60, 16, true), (60, 16, false)] {
            let mut d = Dice(7);
            let parts = (0..kinds).map(|_| part(150.0 + d.next(900) as f64, 80.0 + d.next(600) as f64, n)).collect();
            let i = input(parts, saw);
            let t = std::time::Instant::now();
            let p = run(&i);
            println!("{kinds} x {n} saw {saw}: {:?}, {} boards, waste {:.1} %", t.elapsed(), p.count, p.waste());
        }
    }
}
