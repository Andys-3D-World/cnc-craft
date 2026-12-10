//! KNOTEN-EDITOR: was es an Knoten gibt – Name, Gruppe, Zeichen, Ein-/Ausgänge, Einstellungen – und die mitgelieferten
//! Vorlagen. Gerechnet werden die Knoten in nodegraph.rs, die Regeln der Leitungen stehen in noderules.rs; das Fenster
//! (src/nodes/nodeDefs.ts) ergänzt nur, was es allein kann (Zeichenfläche, Formen auf dem Bett, Listen der Einstellungen).
//! Texte: Name „ng.n.<typ>“, Ein-/Ausgänge „ng.port.<name>“, Einstellungen „ng.p.<key>“ (oder `label`),
//! Vorlagen „ng.tpl.<id>“.

use crate::nodegraph::{
    HINGE_PATTERNS, MANDALA_CENTERS, MANDALA_EDGES, MOTIFS, PUZZLE_SHAPES, RASTER_METHODS,
    VENT_PATTERNS,
};
use serde_json::{json, Map, Value};
use std::sync::OnceLock;

/// Anschluss; `need` = ohne Leitung kommt nichts Sinnvolles heraus (Hinweis am Knoten)
pub struct Port {
    pub name: &'static str,
    pub kind: &'static str,
    pub need: bool,
}

/// Einstellung. kind: number | select | check | button (ohne Wert) | data (nicht sichtbar) | text
pub struct Param {
    pub key: &'static str,
    pub kind: &'static str,
    pub def: Value,
    min: Option<f64>,
    max: Option<f64>,
    step: Option<f64>,
    /// Wert und Schlüssel seines Texts für t()
    options: Vec<(String, String)>,
    /// Liste, die das Fenster hinten anhängt ("layers" = Laser-Ebenen, "fonts" = mitgelieferte Schriften)
    more: &'static str,
    /// Zahl lässt sich auch über einen Eingang setzen
    pub port: bool,
    label: &'static str,
    /// nur zeigen, wenn das zutrifft
    when: Option<fn(&Map<String, Value>) -> bool>,
}

pub struct Def {
    pub kind: &'static str,
    cat: &'static str,
    icon: &'static str,
    pub inputs: Vec<Port>,
    pub outputs: Vec<Port>,
    pub params: Vec<Param>,
}

impl Def {
    /// Eingänge: feste + Zahlen-Eingänge der Einstellungen (Name, Typ)
    pub fn all_inputs(&self) -> Vec<(&'static str, &'static str)> {
        let ports = self
            .params
            .iter()
            .filter(|p| p.port)
            .map(|p| (p.key, "number"));
        self.inputs
            .iter()
            .map(|p| (p.name, p.kind))
            .chain(ports)
            .collect()
    }
}

/// CELL_METHODS (raster/dither.ts): Verfahren mit Zellgröße und Winkel
const CELL_METHODS: [&str; 6] = [
    "halftone",
    "lines",
    "stipple",
    "spiral",
    "waves",
    "crosshatch",
];

// ---- Kurzschreibweise für die Tabelle ----

fn param(key: &'static str, kind: &'static str, def: Value) -> Param {
    Param {
        key,
        kind,
        def,
        min: None,
        max: None,
        step: None,
        options: vec![],
        more: "",
        port: false,
        label: "",
        when: None,
    }
}
/// Zahl mit Schrittweite
fn num(key: &'static str, def: f64, step: f64) -> Param {
    Param {
        step: Some(step),
        ..param(key, "number", json!(def))
    }
}
fn check(key: &'static str, def: bool) -> Param {
    param(key, "check", json!(def))
}
/// Auswahl mit den Texten „ng.p.<key>.<wert>“
fn select(key: &'static str, def: &str, list: &[&str]) -> Param {
    select_text(key, def, list, &format!("ng.p.{key}."))
}
/// Auswahl mit den Texten „<prefix><wert>“
fn select_text(key: &'static str, def: &str, list: &[&str], prefix: &str) -> Param {
    Param {
        options: list
            .iter()
            .map(|v| (v.to_string(), format!("{prefix}{v}")))
            .collect(),
        ..param(key, "select", json!(def))
    }
}
impl Param {
    fn min(mut self, v: f64) -> Param {
        self.min = Some(v);
        self
    }
    fn range(mut self, a: f64, b: f64) -> Param {
        self.min = Some(a);
        self.max = Some(b);
        self
    }
    fn port(mut self) -> Param {
        self.port = true;
        self
    }
    fn label(mut self, k: &'static str) -> Param {
        self.label = k;
        self
    }
    fn when(mut self, f: fn(&Map<String, Value>) -> bool) -> Param {
        self.when = Some(f);
        self
    }
    fn shown(&self, p: &Map<String, Value>) -> bool {
        self.kind != "data" && self.when.is_none_or(|f| f(p))
    }
    fn json(&self) -> Value {
        let mut m = Map::new();
        m.insert("key".into(), json!(self.key));
        m.insert("kind".into(), json!(self.kind));
        m.insert("def".into(), self.def.clone());
        for (k, v) in [("min", self.min), ("max", self.max), ("step", self.step)] {
            if let Some(v) = v {
                m.insert(k.into(), json!(v));
            }
        }
        if self.port {
            m.insert("port".into(), json!(true));
        }
        if !self.label.is_empty() {
            m.insert("label".into(), json!(self.label));
        }
        if !self.options.is_empty() {
            let list: Vec<Value> = self
                .options
                .iter()
                .map(|(v, k)| json!({ "value": v, "key": k }))
                .collect();
            m.insert("options".into(), json!(list));
        }
        if !self.more.is_empty() {
            m.insert("more".into(), json!(self.more));
        }
        Value::Object(m)
    }
}

/// Anschlüsse aus „name“ (Formen), „name:typ“, mit „!“ am Ende = nötig
fn ports(list: &[&'static str]) -> Vec<Port> {
    list.iter()
        .map(|s| {
            let (s, need) = s.strip_suffix('!').map_or((*s, false), |s| (s, true));
            let (name, kind) = s.split_once(':').unwrap_or((s, "shapes"));
            Port { name, kind, need }
        })
        .collect()
}
fn def(
    kind: &'static str,
    cat: &'static str,
    icon: &'static str,
    inputs: &[&'static str],
    outputs: &[&'static str],
    params: Vec<Param>,
) -> Def {
    Def {
        kind,
        cat,
        icon,
        inputs: ports(inputs),
        outputs: ports(outputs),
        params,
    }
}
fn method_in(p: &Map<String, Value>, list: &[&str]) -> bool {
    p.get("method")
        .and_then(|v| v.as_str())
        .is_some_and(|m| list.contains(&m))
}

/// Alle Knoten in der Reihenfolge der Knoten-Liste (die Ausgabe ist der letzte)
pub fn table() -> &'static [Def] {
    static T: OnceLock<Vec<Def>> = OnceLock::new();
    T.get_or_init(build)
}
pub fn find(kind: &str) -> Option<&'static Def> {
    table().iter().find(|d| d.kind == kind)
}

#[rustfmt::skip]
fn build() -> Vec<Def> {
    let (none, shapes, image): (&[&'static str], &[&'static str], &[&'static str]) =
        (&[], &["shapes"], &["image:image"]);
    let value: &[&'static str] = &["value:number"];
    let cells = |p: &Map<String, Value>| method_in(p, &CELL_METHODS);
    vec![
        // ---- Quellen ----
        // shapes = übernommene Formen (Kopien), take = Knopf „Auswahl übernehmen“ (der Editor füllt shapes),
        // live: stattdessen die Formen mit denselben Kennungen, wie sie gerade auf dem Bett liegen (fehlen sie, gilt die Kopie)
        def("source", "source", "📥", none, &["shapes", "image:image"],
            vec![param("take", "button", Value::Null), check("live", false), param("shapes", "data", json!([]))]),
        def("rect", "source", "▭", none, shapes,
            vec![num("w", 80.0, 1.0).min(0.1).port(), num("h", 50.0, 1.0).min(0.1).port(), num("r", 0.0, 0.5).min(0.0).port()]),
        def("circle", "source", "◯", none, shapes, vec![num("d", 50.0, 1.0).min(0.1).port()]),
        def("polygon", "source", "⬡", none, shapes, vec![num("sides", 6.0, 1.0).range(3.0, 64.0).port(), num("d", 50.0, 1.0).min(0.1).port()]),
        // ---- Zahlen ----
        def("number", "number", "#", none, value, vec![num("value", 10.0, 1.0)]),
        def("math", "number", "±", none, value,
            vec![num("a", 10.0, 1.0).port(), select("op", "add", &["add", "sub", "mul", "div", "min", "max"]), num("b", 2.0, 1.0).port()]),
        // ---- Formen bearbeiten ----
        def("transform", "shape", "✥", shapes, shapes,
            vec![
                num("dx", 0.0, 1.0).port(), num("dy", 0.0, 1.0).port(), num("angle", 0.0, 15.0).port(), num("scale", 100.0, 5.0).min(1.0).port(),
                select("mirror", "none", &["none", "h", "v"]),
            ]),
        // an eine feste Stelle schieben: Ecke unten links (oder Mitte) auf x/y
        def("place", "shape", "⌖", shapes, shapes,
            vec![num("x", 10.0, 1.0).port(), num("y", 10.0, 1.0).port(), select("anchor", "bl", &["bl", "c"])]),
        def("offset", "shape", "⧉", shapes, shapes,
            vec![num("dist", 2.0, 0.5).min(0.01).port(), select("dir", "out", &["out", "in", "both"]), check("keep", false)]),
        def("boolean", "shape", "◑", &["a", "b"], shapes, vec![select("op", "union", &["union", "subtract", "intersect", "xor"])]),
        def("fillet", "shape", "◜", shapes, shapes, vec![num("r", 3.0, 0.5).min(0.01).port(), check("chamfer", false)]),
        def("array", "shape", "⊞", shapes, shapes,
            vec![
                num("cols", 3.0, 1.0).range(1.0, 100.0).port(), num("rows", 2.0, 1.0).range(1.0, 100.0).port(), num("gapX", 5.0, 0.5).port(),
                num("gapY", 5.0, 0.5).port(),
            ]),
        def("pattern", "shape", "▦", &["area", "motif"], shapes,
            vec![num("gapX", 3.0, 0.5).min(0.0).port(), num("gapY", 3.0, 0.5).min(0.0).port(), check("brick", false), check("clip", false)]),
        def("nest", "shape", "🧩", shapes, shapes,
            vec![
                num("gap", 3.0, 0.5).min(0.0).port(), num("margin", 5.0, 0.5).min(0.0).port(), select("rotate", "90", &["none", "90", "45", "auto"]),
                check("holes", true),
            ]),
        // Die Kacheln liegen etwas auseinander (Vorschau). Mit toBeds bekommt jede ngBed = Nummer (0, 1, 2 …) und
        // ngShift = so weit wird sie beim Übernehmen zurückgeschoben (Kachel-Ecke an den Nullpunkt, eigenes Bett)
        def("tiles", "shape", "▤", shapes, shapes,
            vec![num("w", 300.0, 10.0).min(1.0).port(), num("h", 300.0, 10.0).min(1.0).port(), check("toBeds", true)]),
        def("layer", "shape", "🎨", shapes, shapes, {
            let keep = || (String::new(), "ng.keep".to_string());
            let mode = [
                ("outside", "mode.part"),
                ("inside", "mode.hole"),
                ("on-line", "mode.engrave"),
                ("pocket", "mode.pocket"),
            ];
            let modes = mode
                .iter()
                .map(|(v, k)| (v.to_string(), k.to_string()));
            vec![
                Param {
                    options: vec![keep()],
                    more: "layers",
                    ..param("laser", "select", json!(""))
                },
                Param {
                    options: std::iter::once(keep()).chain(modes).collect(),
                    ..param("mode", "select", json!(""))
                },
                num("depth", 0.0, 0.5),
            ]
        }),
        def("merge", "shape", "⊕", &["a", "b", "c"], shapes, vec![]),
        // ---- Bild ----
        def("bgRemove", "image", "✂", image, image, vec![num("tol", 25.0, 1.0).range(0.0, 100.0).port()]),
        // Bildkurve aus drei Reglern: Tiefen / Mitten / Lichter verschieben (−50 … 50)
        def("curve", "image", "〜", image, image,
            vec![
                num("shadows", 0.0, 5.0).range(-50.0, 50.0).port(), num("mids", 0.0, 5.0).range(-50.0, 50.0).port(),
                num("lights", 0.0, 5.0).range(-50.0, 50.0).port(),
            ]),
        def("adjust", "image", "◐", image, image,
            vec![
                num("brightness", 0.0, 5.0).range(-100.0, 100.0).port(), num("contrast", 0.0, 5.0).range(-100.0, 100.0).port(),
                num("gamma", 1.0, 0.1).range(0.3, 3.0).port(), num("sharpen", 0.0, 5.0).range(0.0, 100.0).port(), check("invert", false),
            ]),
        def("engrave", "image", "▒", image, image,
            vec![
                select_text("method", "jarvis", &RASTER_METHODS, "eng.m."), num("interval", 0.1, 0.01).range(0.02, 2.0).port(),
                num("threshold", 50.0, 5.0).range(0.0, 100.0).when(|p| method_in(p, &["threshold"])),
                num("cell", 6.0, 1.0).range(2.0, 40.0).when(cells), num("angle", 0.0, 15.0).range(-90.0, 90.0).when(cells),
            ]),
        // Breite in mm (Höhe passt sich an), Ecke unten links auf x/y
        def("imgSize", "image", "⤢", image, image,
            vec![num("w", 100.0, 5.0).min(1.0).port(), num("x", 10.0, 1.0).port(), num("y", 10.0, 1.0).port()]),
        def("mask", "image", "◎", &["image:image", "shapes"], image, vec![]),
        // ---- Quellen: Text, Stern, Formen-Bibliothek ----
        def(
            "text",
            "source",
            "🔤",
            none,
            shapes,
            vec![
                param("text", "text", json!("CNC Craft")),
                Param {
                    more: "fonts",
                    ..param("font", "select", json!("Open Sans")).label("text.font")
                },
                num("size", 20.0, 1.0).min(0.5).port().label("text.height"),
                check("bold", false).label("text.bold"),
                num("spacing", 0.0, 0.1).port().label("text.letterSpacing"),
            ],
        ),
        def("star", "source", "★", none, shapes,
            vec![
                num("points", 5.0, 1.0).range(3.0, 64.0).port(), num("d", 60.0, 1.0).min(0.1).port(),
                num("inner", 45.0, 5.0).range(5.0, 100.0).port(),
            ]),
        def("libShape", "source", "🔷", none, shapes, {
            let lib = crate::shapelib::shapes();
            let ids: Vec<&str> = lib.iter().map(|s| s.id).collect();
            vec![
                select_text("shape", "heart", &ids, "sl."),
                num("size", 50.0, 5.0).min(1.0).port().label("ng.p.libSize"),
            ]
        }),
        // ---- Generatoren ----
        def("gear", "gen", "⚙", none, shapes,
            vec![
                num("teeth", 20.0, 1.0).range(6.0, 300.0).port().label("gear.teeth"),
                num("module", 2.0, 0.5).range(0.2, 20.0).port().label("gear.module"), num("bore", 6.0, 1.0).min(0.0).port(),
                num("holes", 0.0, 1.0).range(0.0, 12.0).label("gear.holes"),
            ]),
        def("mandala", "gen", "❂", none, shapes, {
            let motifs: Vec<&str> = std::iter::once("mixed").chain(MOTIFS).collect();
            vec![
                num("d", 150.0, 10.0).min(20.0).port(),
                num("sym", 12.0, 1.0)
                    .range(4.0, 36.0)
                    .port()
                    .label("mand.n"),
                num("rings", 4.0, 1.0)
                    .range(1.0, 8.0)
                    .port()
                    .label("mand.rings"),
                num("web", 2.0, 0.5).min(0.3).label("mand.web"),
                select_text("motif", "mixed", &motifs, "mand.motif.").label("mand.motif"),
                select_text("edge", "petals", &MANDALA_EDGES, "mand.edge.").label("mand.edge"),
                select_text("center", "flower", &MANDALA_CENTERS, "mand.center.")
                    .label("mand.center"),
                num("seed", 1.0, 1.0).min(1.0).port(),
            ]
        }),
        def("puzzle", "gen", "🧩", none, shapes,
            vec![
                num("w", 200.0, 10.0).min(20.0).port(), num("h", 150.0, 10.0).min(20.0).port(), num("cols", 6.0, 1.0).range(1.0, 40.0).port(),
                num("rows", 4.0, 1.0).range(1.0, 40.0).port(), select_text("outline", "rect", &PUZZLE_SHAPES, "pz.shape.").label("pz.shape"),
                num("seed", 1.0, 1.0).min(1.0).port(),
            ]),
        def("vent", "gen", "▦", none, shapes,
            vec![
                num("w", 120.0, 5.0).min(10.0).port(), num("h", 80.0, 5.0).min(10.0).port(),
                select_text("holePattern", "hex", &VENT_PATTERNS, "vent.pattern.").label("vent.pattern"), num("hole", 6.0, 0.5).min(0.5).port(),
                num("web", 1.5, 0.5).min(0.3).label("mand.web"), num("margin", 6.0, 1.0).min(0.0), check("plate", true).label("vent.plate"),
            ]),
        def("hinge", "gen", "〰", none, shapes,
            vec![
                num("w", 200.0, 10.0).min(10.0).port(), num("h", 100.0, 10.0).min(10.0).port(), num("zone", 60.0, 5.0).min(5.0).port(),
                select_text("cuts", "lines", &HINGE_PATTERNS, "hinge.pattern.").label("hinge.pattern"), num("thick", 3.0, 0.5).min(0.5).port(),
                check("plate", true).label("hinge.panel"),
            ]),
        // ---- Formen bearbeiten ----
        // Mittelpunkt des Kreises: `radius` mm unter der Mitte der Formen (0 = die Formen drehen sich um die eigene Mitte)
        def("polar", "shape", "✺", shapes, shapes,
            vec![
                num("count", 8.0, 1.0).range(1.0, 360.0).port().label("array.count"), num("radius", 40.0, 5.0).min(0.0).port(),
                num("total", 360.0, 15.0).range(-360.0, 360.0).port().label("array.total"), check("turn", true).label("array.rotate"),
            ]),
        def("onPath", "shape", "∿", &["shapes!", "path!"], shapes,
            vec![
                num("count", 8.0, 1.0).range(1.0, 1000.0).port().label("array.count"), check("turn", true).label("pathcopy.rotate"),
                check("keepPath", false),
            ]),
        def("perforate", "shape", "┄", shapes, shapes,
            vec![num("cut", 5.0, 0.5).min(0.1).port().label("perf.cut"), num("bridge", 1.0, 0.1).min(0.05).port().label("perf.gap")]),
        def("dogbone", "shape", "◔", shapes, shapes,
            vec![num("tool", 3.0, 0.5).min(0.1).port(), select_text("bone", "dogbone", &["dogbone", "tbone"], "bone.kind.").label("bone.kind")]),
        def("simplify", "shape", "⌇", shapes, shapes, vec![num("tolerance", 0.1, 0.05).range(0.01, 5.0).port().label("simplify.tol")]),
        def("frame", "shape", "▢", shapes, shapes,
            vec![
                num("margin", 8.0, 1.0).port(), select("frameShape", "rect", &["rect", "oval"]),
                num("r", 4.0, 0.5).min(0.0).port().when(|p| p.get("frameShape").and_then(|v| v.as_str()) != Some("oval")), check("keepIn", true),
            ]),
        // Größe = längere Seite der Form in mm; 0 = keine Grenze
        def("filter", "shape", "⏷", shapes, shapes,
            vec![
                select("pick", "all", &["all", "closed", "open"]), num("minSize", 0.0, 1.0).min(0.0).port(), num("maxSize", 0.0, 1.0).min(0.0).port(),
            ]),
        def("measure", "number", "📏", shapes, &["width:number", "height:number"], vec![]),
        // ---- Ausgabe ----
        // removeSrc: beim Übernehmen die Originale der Quell-Knoten vom Bett nehmen
        def("output", "output", "📤", &["shapes", "image:image"], none, vec![check("removeSrc", false)]),
    ]
}

// ---------------------------------------------------------------------
// Mitgelieferte Vorlagen: fertige Abläufe zum Ausprobieren und Abwandeln
// ---------------------------------------------------------------------

/// Knoten: Typ, x, y, Einstellungen (übrige: Standard)
type Step = (&'static str, f64, f64, Value);
/// Leitung: Knoten-Nummer, Ausgang, Knoten-Nummer, Eingang
type Wire = (usize, &'static str, usize, &'static str);
pub struct Recipe {
    pub id: &'static str,
    icon: &'static str,
    pub steps: Vec<Step>,
    pub wires: Vec<Wire>,
}

/// Startpunkt eines neuen Graphen (Quelle → Ausgabe), keine Vorlage
pub const START: &str = "start";

pub fn recipes() -> &'static [Recipe] {
    static T: OnceLock<Vec<Recipe>> = OnceLock::new();
    T.get_or_init(build_recipes)
}

/// Leitungen für Formen: Knoten-Nummern der Reihe nach verbunden
fn line(list: &[usize], port: &'static str) -> Vec<Wire> {
    list.windows(2).map(|w| (w[0], port, w[1], port)).collect()
}

#[rustfmt::skip]
fn build_recipes() -> Vec<Recipe> {
    let s = "shapes";
    let r = |id, icon, steps, wires| Recipe { id, icon, steps, wires };
    vec![
        r(START, "", vec![("source", 40.0, 60.0, json!({})), ("output", 420.0, 60.0, json!({}))], vec![(0, s, 1, s), (0, "image", 1, "image")]),
        // Untersetzer: Kreis → 3 × 2 Kopien
        r("coasters", "◯",
            vec![
                ("circle", 40.0, 40.0, json!({ "d": 90 })), ("array", 300.0, 40.0, json!({ "cols": 3, "rows": 2, "gapX": 6, "gapY": 6 })),
                ("output", 560.0, 40.0, json!({})),
            ],
            line(&[0, 1, 2], s)),
        // Schild mit zwei Löchern zum Aufhängen
        r("sign", "▭",
            vec![
                ("rect", 40.0, 40.0, json!({ "w": 120, "h": 60, "r": 6 })), ("circle", 40.0, 330.0, json!({ "d": 6 })),
                ("place", 300.0, 260.0, json!({ "x": 10, "y": 50, "anchor": "c" })),
                ("place", 300.0, 480.0, json!({ "x": 110, "y": 50, "anchor": "c" })), ("merge", 560.0, 330.0, json!({})),
                ("boolean", 800.0, 120.0, json!({ "op": "subtract" })), ("output", 1040.0, 120.0, json!({})),
            ],
            vec![(1, s, 2, s), (1, s, 3, s), (2, s, 4, "a"), (3, s, 4, "b"), (0, s, 5, "a"), (4, s, 5, "b"), (5, s, 6, s)]),
        // Namensschild: Text → Rahmen drumherum (der Rahmen wächst mit dem Text)
        r("nameTag", "🔤",
            vec![
                ("text", 40.0, 40.0, json!({ "text": "Anna", "size": 20 })), ("frame", 300.0, 40.0, json!({ "margin": 8, "r": 5 })),
                ("output", 560.0, 40.0, json!({})),
            ],
            line(&[0, 1, 2], s)),
        // Blume: Kreis → 8 Kopien im Kreis → zu einem Umriss verbinden
        r("flower", "✿",
            vec![
                ("circle", 40.0, 40.0, json!({ "d": 30 })), ("polar", 300.0, 40.0, json!({ "count": 8, "radius": 22 })),
                ("boolean", 560.0, 40.0, json!({ "op": "union" })), ("output", 820.0, 40.0, json!({})),
            ],
            vec![(0, s, 1, s), (1, s, 2, "a"), (2, s, 3, s)]),
        // Nahtlinie: abgerundetes Rechteck + perforierte Linie 4 mm innen
        r("stitch", "┄",
            vec![
                ("rect", 40.0, 40.0, json!({ "w": 100, "h": 60, "r": 8 })), ("offset", 300.0, 200.0, json!({ "dist": 4, "dir": "in" })),
                ("perforate", 560.0, 200.0, json!({ "cut": 3, "bridge": 2 })), ("merge", 820.0, 40.0, json!({})), ("output", 1080.0, 40.0, json!({})),
            ],
            vec![(0, s, 1, s), (1, s, 2, s), (2, s, 3, "a"), (0, s, 3, "b"), (3, s, 4, s)]),
        // Mandala-Untersetzer: Mandala → 2 × 2 Kopien
        r("mandalaSet", "❂",
            vec![
                ("mandala", 40.0, 40.0, json!({ "d": 90, "rings": 3 })),
                ("array", 300.0, 40.0, json!({ "cols": 2, "rows": 2, "gapX": 6, "gapY": 6 })), ("output", 560.0, 40.0, json!({})),
            ],
            line(&[0, 1, 2], s)),
        // Sterne auf einem Kreis verteilt (der Kreis bleibt als Linie dabei)
        r("starRing", "★",
            vec![
                ("star", 40.0, 40.0, json!({ "d": 12 })), ("circle", 40.0, 330.0, json!({ "d": 100 })),
                ("onPath", 300.0, 120.0, json!({ "count": 12, "keepPath": true })), ("output", 560.0, 120.0, json!({})),
            ],
            vec![(0, s, 2, s), (1, s, 2, "path"), (2, s, 3, s)]),
        // Foto auf Schiefer / dunklem Material: umkehren, Mitten heller, fein gerastert
        r("slate", "🪨",
            vec![
                ("source", 40.0, 40.0, json!({})), ("adjust", 300.0, 40.0, json!({ "invert": true, "contrast": 15, "sharpen": 30 })),
                ("curve", 560.0, 40.0, json!({ "mids": 15 })), ("engrave", 820.0, 40.0, json!({ "method": "jarvis", "interval": 0.1 })),
                ("output", 1080.0, 40.0, json!({})),
            ],
            line(&[0, 1, 2, 3, 4], "image")),
        // Foto rund ausschneiden: Bild 80 mm breit, nur im Kreis graviert, Kreis als Schnittkontur dazu
        r("photoRound", "◎",
            vec![
                ("source", 40.0, 40.0, json!({})), ("bgRemove", 300.0, 40.0, json!({ "tol": 20 })),
                ("engrave", 560.0, 40.0, json!({ "method": "jarvis", "interval": 0.1 })),
                ("imgSize", 820.0, 40.0, json!({ "w": 80, "x": 0, "y": 0 })), ("circle", 560.0, 380.0, json!({ "d": 76 })),
                ("place", 820.0, 380.0, json!({ "x": 40, "y": 40, "anchor": "c" })), ("mask", 1080.0, 120.0, json!({})),
                ("output", 1340.0, 120.0, json!({})),
            ],
            vec![
                (0, "image", 1, "image"), (1, "image", 2, "image"), (2, "image", 3, "image"), (4, s, 5, s), (3, "image", 6, "image"), (5, s, 6, s),
                (6, "image", 7, "image"), (5, s, 7, s),
            ]),
        // Teile eng aufs Bett legen (die Originale werden ersetzt)
        r("nest", "🧩",
            vec![
                ("source", 40.0, 40.0, json!({})), ("nest", 300.0, 40.0, json!({ "gap": 3, "margin": 5, "rotate": "90" })),
                ("output", 560.0, 40.0, json!({ "removeSrc": true })),
            ],
            line(&[0, 1, 2], s)),
        // Großes Motiv in Kacheln, jede auf ihrem Bett
        r("tiles", "▤",
            vec![
                ("source", 40.0, 40.0, json!({})), ("tiles", 300.0, 40.0, json!({ "w": 300, "h": 300, "toBeds": true })),
                ("output", 560.0, 40.0, json!({ "removeSrc": true })),
            ],
            line(&[0, 1, 2], s)),
    ]
}

/// Befehl "node_defs": `{}` → `{ defs: [Knoten], recipes: [{ id, icon }] }`;
/// `{ shown: Typ, params }` → Einstellungen, die gerade zu sehen sind (`[key]`)
pub fn run(a: &Value) -> Value {
    if let Some(kind) = a.get("shown").and_then(|v| v.as_str()) {
        let empty = Map::new();
        let p = a
            .get("params")
            .and_then(|v| v.as_object())
            .unwrap_or(&empty);
        return json!(find(kind)
            .map(|d| d
                .params
                .iter()
                .filter(|q| q.shown(p))
                .map(|q| q.key)
                .collect::<Vec<_>>())
            .unwrap_or_default());
    }
    let port = |p: &Port| {
        if p.need {
            json!({ "name": p.name, "type": p.kind, "need": true })
        } else {
            json!({ "name": p.name, "type": p.kind })
        }
    };
    let defs: Vec<Value> = table()
        .iter()
        .map(|d| {
            json!({
                "type": d.kind, "cat": d.cat, "icon": d.icon, "inputs": d.inputs.iter().map(port).collect::<Vec<_>>(), "outputs": d.outputs.iter().map(port).collect::<Vec<_>>(),
                "params": d.params.iter().map(|p| p.json()).collect::<Vec<_>>(), "anyWhen": d.params.iter().any(|p| p.when.is_some()),
            })
        })
        .collect();
    let recipes: Vec<Value> = recipes()
        .iter()
        .filter(|r| r.id != START)
        .map(|r| json!({ "id": r.id, "icon": r.icon }))
        .collect();
    json!({ "defs": defs, "recipes": recipes })
}
